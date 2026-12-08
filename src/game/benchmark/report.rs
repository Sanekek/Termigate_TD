//! Collect frame submissions and summarize them after the workload ends.

use super::*;
use std::fmt::Write as _;

type Grid = (usize, usize);
const SLOW_FRAME_MS: f64 = 50.0;

fn milliseconds(time: Duration) -> f64 {
    time.as_secs_f64() * 1000.0
}

pub(super) struct Recorder {
    started: Instant,
    started_unix: Duration,
    duration: Duration,
    start_grid: Grid,
    end_grid: Grid,
    resizes: usize,
    fps_limit: f64,
    pending: Option<Duration>,
    frames: Vec<Frame>,
}

struct Frame {
    started_at: Duration,
    submitted_at: Duration,
    grid: Grid,
}

impl Recorder {
    pub(super) fn new(grid: Grid, fps_limit: f64, duration: Duration) -> Self {
        Self {
            started: Instant::now(),
            started_unix: SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap_or_default(),
            duration,
            start_grid: grid,
            end_grid: grid,
            resizes: 0,
            fps_limit,
            pending: None,
            frames: Vec::with_capacity(duration.as_secs() as usize * 240),
        }
    }

    pub(super) fn begin_frame(&mut self, grid: Grid) -> Duration {
        let elapsed = self.started.elapsed();
        self.pending = (elapsed < self.duration).then_some(elapsed);
        if self.pending.is_some() && grid != self.end_grid {
            self.end_grid = grid;
            self.resizes += 1;
        }
        elapsed
    }

    pub(super) fn frame_submitted(&mut self) {
        if let Some(started_at) = self.pending.take() {
            self.frames.push(Frame {
                started_at,
                submitted_at: self.started.elapsed(),
                grid: self.end_grid,
            });
        }
    }

    pub(super) fn finish(self, preset: &'static Preset) -> Report {
        let finished_after = self.started.elapsed();
        let measured = self
            .frames
            .partition_point(|frame| frame.submitted_at < self.duration);
        let frames = &self.frames[..measured];
        let overall = Statistics::new(frames, self.duration.as_secs());
        let phases = preset
            .phases(self.duration)
            .into_iter()
            .map(|(index, name, start, end)| {
                let boundary = |seconds| {
                    frames.partition_point(|frame| frame.started_at < Duration::from_secs(seconds))
                };
                PhaseResult {
                    name,
                    start,
                    end,
                    target_enemies: (preset.workload == Workload::Battle)
                        .then_some(preset.counts[index]),
                    stats: Statistics::new(&frames[boundary(start)..boundary(end)], end - start),
                }
            })
            .collect();
        Report {
            preset,
            started_unix: self.started_unix,
            duration: self.duration,
            start_grid: self.start_grid,
            end_grid: self.end_grid,
            resizes: self.resizes,
            fps_limit: self.fps_limit,
            finished_after,
            overall,
            phases,
            frames: self.frames,
            export_status: String::new(),
            #[cfg(target_arch = "wasm32")]
            download_requested: false,
        }
    }
}

impl Preset {
    fn phases(&self, duration: Duration) -> Vec<(usize, &'static str, u64, u64)> {
        let end = duration.as_secs();
        match self.workload {
            Workload::Battle => {
                let starts = battle_phase_starts(duration);
                (0..PHASES.len())
                    .map(|index| {
                        (
                            index,
                            PHASES[index],
                            starts[index],
                            starts.get(index + 1).copied().unwrap_or(end),
                        )
                    })
                    .collect()
            }
            Workload::Runeweave => vec![(0, "Symbol wave", 0, end)],
        }
    }
}

#[derive(Default)]
struct Distribution {
    samples: usize,
    min: f64,
    mean: f64,
    p50: f64,
    p95: f64,
    p99: f64,
    max: f64,
}

impl Distribution {
    fn new(mut samples: Vec<f64>) -> Self {
        let count = samples.len();
        if count == 0 {
            return Self::default();
        }
        samples.sort_unstable_by(f64::total_cmp);
        let percentile = |p: usize| samples[(count * p).div_ceil(100) - 1];
        Self {
            samples: count,
            min: samples[0],
            mean: samples.iter().sum::<f64>() / count as f64,
            p50: percentile(50),
            p95: percentile(95),
            p99: percentile(99),
            max: samples[count - 1],
        }
    }

    fn describe(&self) -> String {
        if self.samples == 0 {
            return "N/A (no samples)".to_string();
        }
        format!(
            "min {:.3} | mean {:.3} | median {:.3} | P95 {:.3} | P99 {:.3} | max {:.3} | n={}",
            self.min, self.mean, self.p50, self.p95, self.p99, self.max, self.samples
        )
    }

    fn format(&self, value: f64) -> String {
        if self.samples == 0 {
            "N/A".to_string()
        } else {
            format!("{value:.2}")
        }
    }
}

struct Statistics {
    frames: usize,
    fps: f64,
    gaps: Distribution,
    work: Distribution,
    slow_gaps: usize,
}

impl Statistics {
    fn new(frames: &[Frame], seconds: u64) -> Self {
        let gaps: Vec<_> = frames
            .windows(2)
            .map(|pair| milliseconds(pair[1].submitted_at - pair[0].submitted_at))
            .collect();
        let slow_gaps = gaps.iter().filter(|&&gap| gap > SLOW_FRAME_MS).count();
        Self {
            frames: frames.len(),
            fps: frames.len() as f64 / seconds as f64,
            gaps: Distribution::new(gaps),
            work: Distribution::new(
                frames
                    .iter()
                    .map(|frame| milliseconds(frame.submitted_at - frame.started_at))
                    .collect(),
            ),
            slow_gaps,
        }
    }

    fn write(&self, out: &mut String) {
        let _ = writeln!(
            out,
            "  Submitted frames: {}\n  Average FPS: {:.2}\n  Submission intervals (ms): {}\n  Frame build and submission (ms): {}\n  Intervals over {SLOW_FRAME_MS:.0} ms: {}",
            self.frames, self.fps, self.gaps.describe(), self.work.describe(), self.slow_gaps
        );
    }
}

struct PhaseResult {
    name: &'static str,
    start: u64,
    end: u64,
    target_enemies: Option<usize>,
    stats: Statistics,
}

pub(crate) struct Report {
    preset: &'static Preset,
    started_unix: Duration,
    duration: Duration,
    start_grid: Grid,
    end_grid: Grid,
    resizes: usize,
    fps_limit: f64,
    finished_after: Duration,
    overall: Statistics,
    phases: Vec<PhaseResult>,
    frames: Vec<Frame>,
    export_status: String,
    /// Set when the player presses `D` in the browser. The web frontend picks
    /// it up and downloads the same text the native build writes to disk.
    #[cfg(target_arch = "wasm32")]
    download_requested: bool,
}

fn grid_label((cols, rows): Grid) -> String {
    format!("{cols} x {rows}")
}

impl Report {
    fn grid(&self) -> String {
        let start = grid_label(self.start_grid);
        if self.resizes == 0 {
            start
        } else {
            format!("{start} -> {}", grid_label(self.end_grid))
        }
    }

    fn frame_limit(&self) -> String {
        if self.fps_limit > 0.0 {
            format!("{} FPS", self.fps_limit)
        } else {
            "Uncapped".to_string()
        }
    }

    fn warnings(&self) -> Vec<&'static str> {
        let mut warnings = Vec::new();
        if self.resizes > 0 {
            warnings.push("The terminal grid changed during the run.");
        }
        if self.overall.gaps.samples == 0 {
            warnings.push("Too few frames were submitted to measure frame pacing.");
        }
        warnings
    }

    pub(crate) fn filename(&self) -> String {
        format!(
            "termigate-td-benchmark-v{PROJECT_VERSION}-{}-{}.txt",
            self.preset.name.to_ascii_lowercase(),
            self.started_unix.as_millis()
        )
    }

    pub(crate) fn text(&self, environment: &str, extra_warnings: &str) -> String {
        let mut out = format!(
            "TERMIGATE TD | BENCHMARK REPORT\n\nProject version: {PROJECT_VERSION}\nBenchmark revision: {BENCHMARK_REVISION}\nReport format: 1\nWorkload: {}\nStatus: Completed\nStarted at (Unix UTC seconds): {:.3}\nMeasurement window: {} s\nDeadline checked at: {:.3} s\n\nRUN CONFIGURATION\nTerminal grid (columns x rows): {}\nGrid changes: {}\nFrame limit: {}\n{}\n",
            self.preset.name, self.started_unix.as_secs_f64(), self.duration.as_secs(),
            self.finished_after.as_secs_f64(), self.grid(), self.resizes, self.frame_limit(), environment
        );
        match self.preset.workload {
            Workload::Battle => {
                let _ = writeln!(out, "Scene: campaign level 1\nTowers: {}\nDragons per wave: 1\nEnemy movement: authored speed\nCloud shadows: drifting\nSimulation: {TICKS_PER_SECOND} ticks/s\nEnemy deployment: {} s ramp per phase, losses replaced\nSeed: 0x{SEED:08X}", TOWERS.len(), DEPLOY_TICKS / TICKS_PER_SECOND);
            }
            Workload::Runeweave => {
                let _ = writeln!(out, "Scene: kingdom courtyard at night\nWorkload: full-grid animated glyphs\nFireflies: {FIREFLY_COUNT}\nAnimation speed: {RUNEWEAVE_SPEED}x");
            }
        }
        let warnings = self.warnings();
        if !warnings.is_empty() || !extra_warnings.is_empty() {
            out.push_str("\nRUN CONDITIONS\n");
            for warning in warnings.into_iter().chain(extra_warnings.lines()) {
                let _ = writeln!(out, "- {warning}");
            }
        }
        out.push_str("\nOVERALL RESULTS\n");
        self.overall.write(&mut out);
        let _ = writeln!(
            out,
            "  Submissions outside the measurement window: {}",
            self.frames.len() - self.overall.frames
        );
        out.push_str("\nBY PHASE\n");
        for phase in &self.phases {
            let _ = write!(out, "{} ({}–{} s)", phase.name, phase.start, phase.end);
            if let Some(count) = phase.target_enemies {
                let _ = write!(out, " | target enemies: {count}");
            }
            out.push('\n');
            phase.stats.write(&mut out);
        }
        out.push_str(concat!(
            "\nMETHOD\n",
            "The monotonic clock starts with the first workload frame. Startup frames are included.\n",
            "Average FPS is submissions within the window divided by its scheduled duration.\n",
            "The phase comes from the frame's workload start. Phase timing uses successive submissions within that phase.\n",
            "Intervals use submission timestamps. Percentiles use nearest rank. Larger intervals indicate longer waits between frames.\n",
            "Frame build and submission covers scene generation and submitting output to the renderer.\n",
            "Display scanout, compositor latency, and GPU completion are outside the measurement.\n",
            "Display scheduling and terminal throughput can cap the measured FPS.\n",
            "Compare runs with the same revision, workload, renderer, and grid.\n",
            "\nFRAME SAMPLES (CSV)\n",
            "frame,phase,started_ms,submitted_ms,interval_ms,build_and_submit_ms,columns,rows,in_window\n"
        ));
        let mut previous = None;
        for (index, frame) in self.frames.iter().enumerate() {
            let interval = previous
                .map(|time| format!("{:.3}", milliseconds(frame.submitted_at - time)))
                .unwrap_or_default();
            let phase = self
                .phases
                .iter()
                .find(|phase| frame.started_at.as_secs() < phase.end)
                .expect("workload frames begin within the measurement window");
            let _ = writeln!(
                out,
                "{},{},{:.3},{:.3},{},{:.3},{},{},{}",
                index + 1,
                phase.name,
                milliseconds(frame.started_at),
                milliseconds(frame.submitted_at),
                interval,
                milliseconds(frame.submitted_at - frame.started_at),
                frame.grid.0,
                frame.grid.1,
                frame.submitted_at < self.duration
            );
            previous = Some(frame.submitted_at);
        }
        out
    }
}

#[cfg(not(target_arch = "wasm32"))]
struct ReportLayout {
    row: usize,
    footer: usize,
    inner_x: usize,
    inner_w: usize,
    inner_right: usize,
}

/// Write text clipped to a column budget so report rows never spill outside
/// the panel on narrow terminals.
#[cfg(not(target_arch = "wasm32"))]
fn put(fb: &mut Screen, row: usize, col: usize, limit: usize, text: &str, fg: u32, bg: u32) {
    if limit == 0 {
        return;
    }
    let text: String = text.chars().take(limit).collect();
    fb.text(row, col, &text, fg, bg);
}

#[cfg(not(target_arch = "wasm32"))]
fn put_bold(fb: &mut Screen, row: usize, col: usize, limit: usize, text: &str, fg: u32, bg: u32) {
    if limit == 0 {
        return;
    }
    let text: String = text.chars().take(limit).collect();
    fb.text_bold(row, col, &text, fg, bg);
}

/// Right-align `text` between `left` and `right`, dropping it when it cannot
/// fit rather than overwriting whatever shares the row.
#[cfg(not(target_arch = "wasm32"))]
fn put_right(fb: &mut Screen, row: usize, left: usize, right: usize, text: &str, fg: u32, bg: u32) {
    let available = right.saturating_sub(left);
    let len = text.chars().count();
    if len <= available {
        fb.text(row, right - len, text, fg, bg);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn draw_rule(fb: &mut Screen, row: usize, col: usize, width: usize, color: u32, bg: u32) {
    if width == 0 {
        return;
    }
    let rule = "─".repeat(width);
    fb.text(row, col, &rule, color, bg);
}

/// Two small columns of label/value text, aligned with the phase table.
#[cfg(not(target_arch = "wasm32"))]
fn put_labeled(
    fb: &mut Screen,
    row: usize,
    col: usize,
    width: usize,
    label: &str,
    text: &str,
    fg: u32,
) {
    use crate::data::{UI_LOCKED, UI_PANEL};
    const LABEL_W: usize = 11;
    put(
        fb,
        row,
        col,
        width,
        &format!("{label:<9}  "),
        UI_LOCKED,
        UI_PANEL,
    );
    if width > LABEL_W {
        put(fb, row, col + LABEL_W, width - LABEL_W, text, fg, UI_PANEL);
    }
}

/// Four metric cards sharing a single box-drawing frame.
#[cfg(not(target_arch = "wasm32"))]
fn draw_metric_cards(
    fb: &mut Screen,
    row: usize,
    col: usize,
    width: usize,
    metrics: &[(&str, String, u32, bool)],
) {
    use crate::data::{UI_LOCKED, UI_PANEL};
    let count = metrics.len();
    if count == 0 {
        return;
    }
    let inner = width.saturating_sub(count + 1);
    if inner < count {
        return;
    }
    let base = inner / count;
    let extra = inner % count;
    let widths: Vec<usize> = (0..count)
        .map(|index| base + usize::from(index < extra))
        .collect();

    let mut top = String::from("┌");
    let mut bottom = String::from("└");
    for (index, &card_width) in widths.iter().enumerate() {
        top.push_str(&"─".repeat(card_width));
        bottom.push_str(&"─".repeat(card_width));
        let last = index + 1 == count;
        top.push(if last { '┐' } else { '┬' });
        bottom.push(if last { '┘' } else { '┴' });
    }
    fb.text(row, col, &top, UI_LOCKED, UI_PANEL);
    fb.text(row + 3, col, &bottom, UI_LOCKED, UI_PANEL);

    let mut cursor = col;
    fb.text(row + 1, cursor, "│", UI_LOCKED, UI_PANEL);
    fb.text(row + 2, cursor, "│", UI_LOCKED, UI_PANEL);
    for (index, (label, value, fg, bold)) in metrics.iter().enumerate() {
        let card_width = widths[index];
        let next_border = cursor + 1 + card_width;
        let content = cursor + 2;
        let content_width = card_width.saturating_sub(1);
        put(
            fb,
            row + 1,
            content,
            content_width,
            label,
            UI_LOCKED,
            UI_PANEL,
        );
        if *bold {
            put_bold(fb, row + 2, content, content_width, value, *fg, UI_PANEL);
        } else {
            put(fb, row + 2, content, content_width, value, *fg, UI_PANEL);
        }
        cursor = next_border;
        fb.text(row + 1, cursor, "│", UI_LOCKED, UI_PANEL);
        fb.text(row + 2, cursor, "│", UI_LOCKED, UI_PANEL);
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Report {
    pub(crate) fn save_file(&mut self) {
        use std::io::Write;

        if self.export_status.starts_with("Saved ") {
            return;
        }
        let filename = self.filename();
        let environment = format!(
            "Platform: native ({}/{})\nRenderer: ANSI truecolor terminal output\nTerminal type: {}\nTerminal program: {}\nTerminal program version: {}",
            std::env::consts::OS,
            std::env::consts::ARCH,
            std::env::var("TERM").unwrap_or_else(|_| "Unavailable".to_string()),
            std::env::var("TERM_PROGRAM").unwrap_or_else(|_| "Unavailable".to_string()),
            std::env::var("TERM_PROGRAM_VERSION").unwrap_or_else(|_| "Unavailable".to_string())
        );
        let result = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&filename);
        self.export_status = match result {
            Ok(mut file) => {
                if file
                    .write_all(self.text(&environment, "").as_bytes())
                    .is_ok()
                {
                    format!("Saved {filename}")
                } else {
                    drop(file);
                    let _ = std::fs::remove_file(&filename);
                    "Could not finish writing the report".to_string()
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                "A report with this filename already exists".to_string()
            }
            Err(error) => format!("Could not save the report here ({})", error.kind()),
        };
    }

    pub(in crate::game) fn draw(&self, fb: &mut Screen) {
        use crate::data::{UI_BG, UI_GOLD, UI_PANEL};
        use crate::gfx::{rect_fill, rect_outline, Clip};

        fb.cur.fill(UI_BG);
        fb.tx.clear();
        let width = fb.cols.saturating_sub(4).min(84);
        let width = if width < 24 { fb.cols } else { width };
        let height = fb.rows.saturating_sub(3).min(21);
        let height = if height < 7 { fb.rows } else { height };
        if width < 8 || height < 4 {
            return;
        }
        let col = (fb.cols - width) / 2;
        let row = (fb.rows - height) / 2;
        let layout = ReportLayout {
            row,
            footer: row + height - 2,
            inner_x: col + 2,
            inner_w: width.saturating_sub(4),
            inner_right: col + width - 2,
        };

        let clip = Clip::full(fb.pw, fb.ph);
        let bounds = (
            col as i32,
            (row * 2) as i32,
            (col + width) as i32,
            ((row + height) * 2) as i32,
        );
        rect_fill(fb, bounds.0, bounds.1, bounds.2, bounds.3, UI_PANEL, clip);
        rect_outline(fb, bounds.0, bounds.1, bounds.2, bounds.3, UI_GOLD, clip);

        if height < 20 || layout.inner_w < 60 {
            self.draw_compact(fb, &layout);
        } else {
            self.draw_full(fb, &layout);
        }
    }

    /// Spacious report used by the usual 80x24-and-up terminal: metric cards,
    /// aligned interval/setup detail and a phase table with FPS bars.
    fn draw_full(&self, fb: &mut Screen, layout: &ReportLayout) {
        use crate::data::{UI_CYAN, UI_DIM, UI_FG, UI_GOLD, UI_GREEN, UI_LOCKED, UI_PANEL};
        let stats = &self.overall;

        fb.text_bold(
            layout.row + 1,
            layout.inner_x,
            "TERMIGATE TD",
            UI_GOLD,
            UI_PANEL,
        );
        put_right(
            fb,
            layout.row + 1,
            layout.inner_x,
            layout.inner_right,
            "BENCHMARK RESULTS",
            UI_DIM,
            UI_PANEL,
        );
        put(
            fb,
            layout.row + 2,
            layout.inner_x,
            layout.inner_w,
            &format!("v{PROJECT_VERSION}  ·  revision {BENCHMARK_REVISION}"),
            UI_LOCKED,
            UI_PANEL,
        );
        put_right(
            fb,
            layout.row + 2,
            layout.inner_x,
            layout.inner_right,
            &format!("COMPLETED  ·  {} s", self.duration.as_secs()),
            UI_GREEN,
            UI_PANEL,
        );
        draw_rule(
            fb,
            layout.row + 3,
            layout.inner_x,
            layout.inner_w,
            UI_LOCKED,
            UI_PANEL,
        );

        let note = match self.preset.workload {
            Workload::Battle => format!(
                "{} → {} → {} enemies",
                self.preset.counts[0], self.preset.counts[1], self.preset.counts[2]
            ),
            Workload::Runeweave => "night glyph field · fireflies".to_string(),
        };
        put_bold(
            fb,
            layout.row + 5,
            layout.inner_x,
            layout.inner_w,
            self.preset.name,
            UI_GOLD,
            UI_PANEL,
        );
        put_right(
            fb,
            layout.row + 5,
            layout.inner_x,
            layout.inner_right,
            &note,
            UI_DIM,
            UI_PANEL,
        );

        let metrics = [
            ("AVG FPS", format!("{:.1}", stats.fps), UI_GOLD, true),
            ("FRAMES", stats.frames.to_string(), UI_CYAN, false),
            (
                "MEDIAN",
                format!("{} ms", stats.gaps.format(stats.gaps.p50)),
                UI_FG,
                false,
            ),
            (
                "P99",
                format!("{} ms", stats.gaps.format(stats.gaps.p99)),
                UI_FG,
                false,
            ),
        ];
        draw_metric_cards(fb, layout.row + 6, layout.inner_x, layout.inner_w, &metrics);

        let intervals = if layout.inner_w >= 68 {
            format!(
                "min {} ms · P95 {} ms · max {} ms · {} over 50 ms",
                stats.gaps.format(stats.gaps.min),
                stats.gaps.format(stats.gaps.p95),
                stats.gaps.format(stats.gaps.max),
                stats.slow_gaps
            )
        } else {
            format!(
                "min {} · P95 {} · max {} ms · {} > 50 ms",
                stats.gaps.format(stats.gaps.min),
                stats.gaps.format(stats.gaps.p95),
                stats.gaps.format(stats.gaps.max),
                stats.slow_gaps
            )
        };
        put_labeled(
            fb,
            layout.row + 11,
            layout.inner_x,
            layout.inner_w,
            "INTERVALS",
            &intervals,
            UI_FG,
        );
        put_labeled(
            fb,
            layout.row + 12,
            layout.inner_x,
            layout.inner_w,
            "SETUP",
            &format!(
                "Grid {}  ·  Cap {}  ·  {} grid changes",
                self.grid(),
                self.frame_limit(),
                self.resizes
            ),
            UI_FG,
        );

        put(
            fb,
            layout.row + 14,
            layout.inner_x,
            layout.inner_w,
            "PHASES",
            UI_LOCKED,
            UI_PANEL,
        );
        let max_fps = self
            .phases
            .iter()
            .map(|phase| phase.stats.fps)
            .fold(0.0, f64::max);
        let bar_w = layout.inner_w.saturating_sub(49).clamp(6, 24);
        for (index, phase) in self.phases.iter().enumerate() {
            let row = layout.row + 15 + index;
            if row >= layout.footer {
                break;
            }
            put(
                fb,
                row,
                layout.inner_x,
                12,
                &format!("{:<12}", phase.name),
                UI_FG,
                UI_PANEL,
            );
            put(
                fb,
                row,
                layout.inner_x + 13,
                8,
                &format!("{:>2}–{:<2} s", phase.start, phase.end),
                UI_DIM,
                UI_PANEL,
            );
            let bar_x = layout.inner_x + 22;
            let filled = if max_fps > 0.0 {
                ((phase.stats.fps / max_fps) * bar_w as f64).round() as usize
            } else {
                0
            }
            .min(bar_w);
            put(
                fb,
                row,
                bar_x,
                bar_w,
                &"█".repeat(filled),
                UI_CYAN,
                UI_PANEL,
            );
            if filled < bar_w {
                put(
                    fb,
                    row,
                    bar_x + filled,
                    bar_w - filled,
                    &"░".repeat(bar_w - filled),
                    UI_LOCKED,
                    UI_PANEL,
                );
            }
            let fps = if phase.stats.frames == 0 {
                "—".to_string()
            } else {
                format!("{:.1} FPS", phase.stats.fps)
            };
            let fps_x = bar_x + bar_w + 2;
            put(fb, row, fps_x, 10, &fps, UI_FG, UI_PANEL);
            let frames_x = fps_x + 11;
            put(
                fb,
                row,
                frames_x,
                layout.inner_right.saturating_sub(frames_x),
                &format!("{} frames", phase.stats.frames),
                UI_DIM,
                UI_PANEL,
            );
        }

        let note_row = layout.footer.saturating_sub(1);
        let last_phase_row = layout.row + 15 + self.phases.len().saturating_sub(1);
        if let Some((text, color)) = self.report_note() {
            if note_row > last_phase_row && note_row < layout.footer {
                put(
                    fb,
                    note_row,
                    layout.inner_x,
                    layout.inner_w,
                    &text,
                    color,
                    UI_PANEL,
                );
            }
        }
        self.draw_footer(fb, layout);
    }

    /// Export feedback wins over a run warning for the single note line above
    /// the footer; the saved report always carries the full warning list.
    fn report_note(&self) -> Option<(String, u32)> {
        use crate::data::{UI_GOLD, UI_GREEN, UI_RED};
        if !self.export_status.is_empty() {
            let color = if self.export_status.starts_with("Saved") {
                UI_GREEN
            } else {
                UI_RED
            };
            return Some((self.export_status.clone(), color));
        }
        let warnings = self.warnings();
        let first = *warnings.first()?;
        let mut text = format!("! {first}");
        if warnings.len() > 1 {
            text.push_str(&format!("  (+{} more)", warnings.len() - 1));
        }
        Some((text, UI_GOLD))
    }

    /// Tighter report for small terminals: the same hierarchy without cards or
    /// FPS bars, collapsing sections that do not fit.
    fn draw_compact(&self, fb: &mut Screen, layout: &ReportLayout) {
        use crate::data::{UI_CYAN, UI_DIM, UI_FG, UI_GOLD, UI_GREEN, UI_LOCKED, UI_PANEL};
        let stats = &self.overall;
        let note = self.report_note();
        // Keep one row free for export feedback or a run warning.
        let content_end = layout.footer.saturating_sub(usize::from(note.is_some()));
        let mut y = layout.row + 1;

        if y < content_end {
            fb.text_bold(y, layout.inner_x, "TERMIGATE TD", UI_GOLD, UI_PANEL);
            put_right(
                fb,
                y,
                layout.inner_x,
                layout.inner_right,
                &format!("v{PROJECT_VERSION} · r{BENCHMARK_REVISION}"),
                UI_LOCKED,
                UI_PANEL,
            );
            y += 1;
        }
        if y < content_end {
            put_bold(
                fb,
                y,
                layout.inner_x,
                layout.inner_w,
                self.preset.name,
                UI_GOLD,
                UI_PANEL,
            );
            put_right(
                fb,
                y,
                layout.inner_x,
                layout.inner_right,
                &format!("COMPLETED · {} s", self.duration.as_secs()),
                UI_GREEN,
                UI_PANEL,
            );
            y += 1;
        }
        if y < content_end && content_end.saturating_sub(y) > 4 {
            draw_rule(fb, y, layout.inner_x, layout.inner_w, UI_LOCKED, UI_PANEL);
            y += 1;
        }
        if y < content_end {
            put(
                fb,
                y,
                layout.inner_x,
                layout.inner_w,
                &format!("{:.1} FPS  ·  {} frames", stats.fps, stats.frames),
                UI_CYAN,
                UI_PANEL,
            );
            y += 1;
        }
        if y < content_end {
            put(
                fb,
                y,
                layout.inner_x,
                layout.inner_w,
                &format!(
                    "P50 {} ms  ·  P99 {} ms",
                    stats.gaps.format(stats.gaps.p50),
                    stats.gaps.format(stats.gaps.p99)
                ),
                UI_FG,
                UI_PANEL,
            );
            y += 1;
        }
        if y < content_end {
            put(
                fb,
                y,
                layout.inner_x,
                layout.inner_w,
                &format!("Grid {}  ·  Cap {}", self.grid(), self.frame_limit()),
                UI_DIM,
                UI_PANEL,
            );
            y += 1;
        }
        for phase in &self.phases {
            if y >= content_end {
                break;
            }
            let line = if layout.inner_w >= 50 {
                format!(
                    "{:<12} {:>2}–{:<2} s   {:>6.1} FPS   {} frames",
                    phase.name, phase.start, phase.end, phase.stats.fps, phase.stats.frames
                )
            } else {
                format!(
                    "{:<12} {:>2}–{:<2} s   {:.1} FPS",
                    phase.name, phase.start, phase.end, phase.stats.fps
                )
            };
            put(
                fb,
                y,
                layout.inner_x,
                layout.inner_w,
                &line,
                UI_FG,
                UI_PANEL,
            );
            y += 1;
        }
        if let Some((text, color)) = note {
            if y < layout.footer {
                put(
                    fb,
                    y,
                    layout.inner_x,
                    layout.inner_w,
                    &text,
                    color,
                    UI_PANEL,
                );
            }
        }
        self.draw_footer(fb, layout);
    }

    fn draw_footer(&self, fb: &mut Screen, layout: &ReportLayout) {
        use crate::game::ui::draw_panel_shortcuts;

        draw_panel_shortcuts(
            fb,
            layout.footer,
            layout.inner_x..layout.inner_right,
            &[("[D]", "Save report here"), ("[Esc]", "Back")],
            if layout.inner_w < 50 { "  " } else { "   " },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_counts_submissions_inside_the_deadline_and_attributes_phase_by_workload() {
        let grid = (80, 24);
        let mut recorder = Recorder::new(grid, 60.0, Duration::from_secs(40));
        recorder.frames = [
            (0, 10),
            (10, 30),
            (14_990, 15_010),
            (15_010, 15_050),
            (39_990, 40_010),
        ]
        .into_iter()
        .map(|(start, end)| Frame {
            started_at: Duration::from_millis(start),
            submitted_at: Duration::from_millis(end),
            grid,
        })
        .collect();
        let report = recorder.finish(&PRESETS[0]);
        assert_eq!(report.overall.frames, 4);
        assert_eq!(report.overall.fps, 0.1);
        assert_eq!(report.overall.gaps.p50, 40.0);
        assert_eq!(report.overall.gaps.p99, 14_980.0);
        assert_eq!(report.overall.slow_gaps, 1);
        assert_eq!(report.phases[0].stats.frames, 3);
        assert_eq!(report.phases[1].stats.frames, 1);
        assert_eq!(report.phases[1].stats.gaps.samples, 0);
        assert_eq!(report.phases[2].stats.frames, 0);
        let text = report.text("Platform: test", "");
        assert!(text.contains(&format!("Project version: {PROJECT_VERSION}")));
        assert!(text.contains("Submissions outside the measurement window: 1"));
        assert!(text.contains("5,Peak,39990.000,40010.000,24960.000,20.000,80,24,false"));
    }

    fn sample_report(preset: &'static Preset, grid: (usize, usize)) -> Report {
        let mut recorder = Recorder::new(grid, 0.0, Duration::from_secs(40));
        recorder.frames = (0..4800)
            .map(|index| {
                let start = index * 8;
                Frame {
                    started_at: Duration::from_millis(start),
                    submitted_at: Duration::from_millis(start + 7),
                    grid,
                }
            })
            .collect();
        recorder.finish(preset)
    }

    fn rendered(report: &Report, cols: usize, rows: usize) -> Vec<String> {
        let mut screen = Screen::new(cols, rows);
        report.draw(&mut screen);
        let mut text = vec![vec![' '; cols]; rows];
        for (&(row, col), cell) in &screen.tx {
            text[row][col] = cell.ch;
        }
        text.into_iter()
            .map(|row| row.into_iter().collect())
            .collect()
    }

    #[test]
    fn full_report_lays_out_header_metrics_and_phases_inside_the_panel() {
        let report = sample_report(&PRESETS[0], (80, 24));
        let page = rendered(&report, 80, 24);
        let text = page.join("\n");
        for needle in [
            "TERMIGATE TD",
            "BENCHMARK RESULTS",
            "COMPLETED",
            "BattleBench",
            "32 → 56 → 88 enemies",
            "AVG FPS",
            "FRAMES",
            "MEDIAN",
            "P99",
            "INTERVALS",
            "SETUP",
            "Uncapped",
            "PHASES",
            "Normal",
            "Heavy",
            "Peak",
            "[D]",
            "[Esc]",
        ] {
            assert!(text.contains(needle), "missing {needle:?}\n{text}");
        }
        assert!(text.contains('█') && text.contains('░'), "{text}");
        // The panel is 76 columns wide at column 2 and 21 rows tall at row 1;
        // every glyph must stay in the padded inner area.
        let mut screen = Screen::new(80, 24);
        report.draw(&mut screen);
        for &(row, col) in screen.tx.keys() {
            assert!(
                (2..=20).contains(&row) && (4..76).contains(&col),
                "{row},{col}"
            );
        }
    }

    #[test]
    fn symbol_wave_report_uses_the_new_workload_name() {
        let report = sample_report(&PRESETS[1], (80, 24));
        let text = rendered(&report, 80, 24).join("\n");
        assert!(text.contains("SymbolWaveBench"), "{text}");
        assert!(text.contains("Symbol wave"), "{text}");
        assert!(text.contains("night glyph field · fireflies"), "{text}");
        let saved = report.text("Platform: test", "");
        assert!(saved.contains("Workload: SymbolWaveBench"), "{saved}");
        assert!(saved.contains("Symbol wave (0–40 s)"), "{saved}");
    }

    #[test]
    fn report_records_the_selected_duration() {
        let grid = (80, 24);
        let mut recorder = Recorder::new(grid, 0.0, Duration::from_secs(20));
        recorder.frames = (0..2400)
            .map(|index| {
                let start = index * 8;
                Frame {
                    started_at: Duration::from_millis(start),
                    submitted_at: Duration::from_millis(start + 7),
                    grid,
                }
            })
            .collect();
        let report = recorder.finish(&PRESETS[0]);
        let text = report.text("Platform: test", "");
        assert!(text.contains("Measurement window: 20 s"), "{text}");
        assert!(text.contains("Normal (0–7 s)"), "{text}");
        assert!(text.contains("Heavy (7–15 s)"), "{text}");
        assert!(text.contains("Peak (15–20 s)"), "{text}");
        let page = rendered(&report, 80, 24).join("\n");
        assert!(
            page.contains("COMPLETED") && page.contains("20 s"),
            "{page}"
        );
    }

    #[test]
    fn compact_report_fits_a_minimum_terminal() {
        let mut report = sample_report(&PRESETS[0], (40, 10));
        let page = rendered(&report, 40, 10);
        let text = page.join("\n");
        for needle in ["TERMIGATE TD", "BattleBench", "COMPLETED", "[D]", "Back"] {
            assert!(text.contains(needle), "missing {needle:?}\n{text}");
        }
        report.export_status = "Saved report file".to_string();
        let text = rendered(&report, 40, 10).join("\n");
        assert!(text.contains("Saved report file"), "{text}");
        let mut screen = Screen::new(40, 10);
        report.draw(&mut screen);
        for &(row, col) in screen.tx.keys() {
            assert!(
                (2..=6).contains(&row) && (4..36).contains(&col),
                "{row},{col}"
            );
        }
    }
}

#[cfg(target_arch = "wasm32")]
impl Report {
    pub(crate) fn browser_summary(&self) -> wasm_bindgen::JsValue {
        use js_sys::{Array, Object, Reflect};
        use wasm_bindgen::JsValue;

        fn object(fields: &[(&str, JsValue)]) -> Object {
            let obj = Object::new();
            for (key, value) in fields {
                Reflect::set(&obj, &(*key).into(), value).expect("setting plain object property");
            }
            obj
        }

        let phases: Array = self
            .phases
            .iter()
            .map(|phase| {
                object(&[
                    ("name", phase.name.into()),
                    ("start", (phase.start as f64).into()),
                    ("end", (phase.end as f64).into()),
                    ("fps", phase.stats.fps.into()),
                    ("frames", (phase.stats.frames as f64).into()),
                    ("p95", phase.stats.gaps.format(phase.stats.gaps.p95).into()),
                ])
            })
            .collect();
        let stats = &self.overall;
        object(&[
            ("version", PROJECT_VERSION.into()),
            ("revision", BENCHMARK_REVISION.into()),
            ("workload", self.preset.name.into()),
            ("startedMs", (self.started_unix.as_millis() as f64).into()),
            ("seconds", (self.duration.as_secs() as f64).into()),
            ("grid", self.grid().into()),
            ("frameLimit", self.frame_limit().into()),
            ("fps", stats.fps.into()),
            ("frames", (stats.frames as f64).into()),
            ("median", stats.gaps.format(stats.gaps.p50).into()),
            ("p95", stats.gaps.format(stats.gaps.p95).into()),
            ("p99", stats.gaps.format(stats.gaps.p99).into()),
            ("slowGaps", (stats.slow_gaps as f64).into()),
            (
                "warnings",
                self.warnings()
                    .into_iter()
                    .map(JsValue::from)
                    .collect::<Array>()
                    .into(),
            ),
            ("phases", phases.into()),
        ])
        .into()
    }
}
