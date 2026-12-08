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
    pub(super) fn new(grid: Grid, fps_limit: f64) -> Self {
        Self {
            started: Instant::now(),
            started_unix: SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap_or_default(),
            start_grid: grid,
            end_grid: grid,
            resizes: 0,
            fps_limit,
            pending: None,
            frames: Vec::with_capacity(4800),
        }
    }

    pub(super) fn begin_frame(&mut self, grid: Grid) -> Duration {
        let elapsed = self.started.elapsed();
        self.pending = (elapsed < DURATION).then_some(elapsed);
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
            .partition_point(|frame| frame.submitted_at < DURATION);
        let frames = &self.frames[..measured];
        let overall = Statistics::new(frames, DURATION.as_secs());
        let phases = preset
            .phases()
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
            start_grid: self.start_grid,
            end_grid: self.end_grid,
            resizes: self.resizes,
            fps_limit: self.fps_limit,
            finished_after,
            overall,
            phases,
            frames: self.frames,
            #[cfg(not(target_arch = "wasm32"))]
            export_status: String::new(),
        }
    }
}

impl Preset {
    fn phases(&self) -> impl Iterator<Item = (usize, &'static str, u64, u64)> {
        let (names, starts): (&[_], &[_]) = match self.workload {
            Workload::Battle => (&PHASES, &PHASE_STARTS),
            Workload::Runeweave => (&["Rune field"], &[0]),
        };
        names
            .iter()
            .zip(starts)
            .enumerate()
            .map(|(i, (&name, &start))| {
                (
                    i,
                    name,
                    start,
                    starts.get(i + 1).copied().unwrap_or(DURATION.as_secs()),
                )
            })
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
    start_grid: Grid,
    end_grid: Grid,
    resizes: usize,
    fps_limit: f64,
    finished_after: Duration,
    overall: Statistics,
    phases: Vec<PhaseResult>,
    frames: Vec<Frame>,
    #[cfg(not(target_arch = "wasm32"))]
    export_status: String,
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
            self.preset.name, self.started_unix.as_secs_f64(), DURATION.as_secs(),
            self.finished_after.as_secs_f64(), self.grid(), self.resizes, self.frame_limit(), environment
        );
        match self.preset.workload {
            Workload::Battle => {
                let _ = writeln!(out, "Scene: campaign level 1\nTowers: {}\nDragons per wave: 1\nEnemy movement: authored speed\nCloud shadows: drifting\nSimulation: {TICKS_PER_SECOND} ticks/s\nEnemy deployment: {} s ramp per phase, losses replaced\nSeed: 0x{SEED:08X}", TOWERS.len(), DEPLOY_TICKS / TICKS_PER_SECOND);
            }
            Workload::Runeweave => {
                let _ = writeln!(out, "Scene: kingdom courtyard\nWorkload: full-grid animated glyphs\nAnimation speed: {RUNEWEAVE_SPEED}x");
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
            "The frame limit and browser display scheduling can cap the measured FPS.\n",
            "Compare runs with the same revision, workload, renderer, grid, and frame limit.\n",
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
                frame.submitted_at < DURATION
            );
            previous = Some(frame.submitted_at);
        }
        out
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
        use crate::data::{UI_BG, UI_CYAN, UI_DIM};
        use crate::gfx::{rect_fill, rect_outline, Clip};

        fb.cur.fill(UI_BG);
        fb.tx.clear();
        let width = fb.cols.min(76);
        let height = fb.rows.min(21);
        let col = (fb.cols - width) / 2;
        let row = (fb.rows - height) / 2;
        let clip = Clip::full(fb.pw, fb.ph);
        let bounds = (
            col as i32,
            (row * 2) as i32,
            (col + width) as i32,
            ((row + height) * 2) as i32,
        );
        rect_fill(fb, bounds.0, bounds.1, bounds.2, bounds.3, UI_PANEL, clip);
        rect_outline(fb, bounds.0, bounds.1, bounds.2, bounds.3, UI_GOLD, clip);

        let actions = height.saturating_sub(2);
        let mut line = |offset, text: &str, color| {
            if offset < actions {
                let text: String = text.chars().take(width.saturating_sub(4)).collect();
                fb.text(row + offset, col + 2, &text, color, UI_PANEL);
            }
        };
        let stats = &self.overall;
        line(1, "BENCHMARK RESULTS", UI_GOLD);
        line(
            2,
            &format!("Termigate TD v{PROJECT_VERSION} | Benchmark revision {BENCHMARK_REVISION}"),
            UI_FG,
        );
        line(
            4,
            &format!(
                "{}  /  Completed  /  {} s",
                self.preset.name,
                DURATION.as_secs()
            ),
            UI_FG,
        );
        line(
            5,
            &format!(
                "{:.1} FPS average   |   {} frames submitted",
                stats.fps, stats.frames
            ),
            UI_CYAN,
        );
        line(
            6,
            &format!(
                "Frame intervals (ms)  Median {}  P95 {}  P99 {}",
                stats.gaps.format(stats.gaps.p50),
                stats.gaps.format(stats.gaps.p95),
                stats.gaps.format(stats.gaps.p99)
            ),
            UI_FG,
        );
        line(
            7,
            &format!(
                "Grid {}   |   Cap {}   |   {} intervals >50 ms",
                self.grid(),
                self.frame_limit(),
                stats.slow_gaps
            ),
            UI_DIM,
        );
        if actions >= 13 {
            for (i, phase) in self.phases.iter().enumerate() {
                line(
                    9 + i,
                    &format!(
                        "{:<10} {:>2}–{:<2} s    {:>6.1} FPS    {:>5} frames",
                        phase.name, phase.start, phase.end, phase.stats.fps, phase.stats.frames
                    ),
                    UI_FG,
                );
            }
        }
        if actions >= 16 {
            for (i, warning) in self.warnings().iter().enumerate() {
                line(13 + i, warning, UI_GOLD);
            }
        }
        if !self.export_status.is_empty() && actions > 8 {
            line(actions - 1, &self.export_status, UI_FG);
        }
        let shortcuts: String = "[D] Save report here    [Esc] Back"
            .chars()
            .take(width.saturating_sub(4))
            .collect();
        fb.text(row + actions, col + 2, &shortcuts, UI_GOLD, UI_PANEL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_counts_submissions_inside_the_deadline_and_attributes_phase_by_workload() {
        let grid = (80, 24);
        let mut recorder = Recorder::new(grid, 60.0);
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
            ("seconds", (DURATION.as_secs() as f64).into()),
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
