use std::collections::HashMap;
use std::f32::consts::TAU;

// Screen

/// Ownership of text emitted by a corner HUD panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HudCorner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// A rectangle in terminal-cell coordinates (0-based, exclusive end).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellRect {
    pub x0: usize,
    pub y0: usize,
    pub x1: usize,
    pub y1: usize,
}

impl CellRect {
    pub fn contains(self, col: usize, row: usize) -> bool {
        col >= self.x0 && col < self.x1 && row >= self.y0 && row < self.y1
    }
}

/// Visible text spans for the handful of rows occupied by each HUD group.
#[derive(Default)]
pub struct HudBounds {
    rows: [Vec<CellRect>; 4],
}

impl HudBounds {
    pub fn clear(&mut self) {
        for rows in &mut self.rows {
            rows.clear();
        }
    }

    pub fn rows(&self, corner: HudCorner) -> &[CellRect] {
        &self.rows[corner as usize]
    }

    pub fn record(&mut self, corner: HudCorner, row: usize, start: usize, end: usize) {
        let rows = &mut self.rows[corner as usize];
        if let Some(span) = rows.iter_mut().find(|r| r.y0 == row) {
            span.x0 = span.x0.min(start);
            span.x1 = span.x1.max(end);
        } else {
            rows.push(CellRect {
                x0: start,
                x1: end,
                y0: row,
                y1: row + 1,
            });
        }
    }
}

/// Text-layer cell
#[derive(Clone, PartialEq, Eq)]
pub struct TextCell {
    pub ch: char,
    pub fg: u32,
    pub bg: u32,
    pub bold: bool,
    /// Use the framebuffer behind the glyph as its background.
    pub scene_bg: bool,
    pub hud_corner: Option<HudCorner>,
}

/// Half-block truecolor framebuffer.
/// One terminal cell = '▀' with fg=top pixel, bg=bottom pixel.
/// Physical pixels: W × H  (H = rows*2).
pub struct Screen {
    pub cols: usize,
    pub rows: usize,
    /// Maps larger logical battlefield coordinates into native output pixels.
    pub coord_scale: i32,
    /// pixel framebuffer width/height
    pub pw: usize,
    pub ph: usize,
    /// current pixel buffer (flat, row-major)
    pub cur: Vec<u32>,
    /// previous pixel buffer for diff
    old: Vec<u32>,
    /// text overlay: (row, col) -> TextCell
    pub tx: HashMap<(usize, usize), TextCell>,
    pub hud_corner: Option<HudCorner>,
    pub hud_bounds: HudBounds,
    old_tx: HashMap<(usize, usize), TextCell>,
    text_rows: Vec<bool>,
    full_redraw: bool,
    output: Vec<u8>,
}

impl Screen {
    pub fn new(cols: usize, rows: usize) -> Self {
        Self::new_scaled(cols, rows, 1)
    }

    pub fn new_scaled(cols: usize, rows: usize, coord_scale: i32) -> Self {
        assert!(coord_scale > 0);
        let pw = cols;
        let ph = rows * 2;
        let n = pw * ph;
        Self {
            cols,
            rows,
            coord_scale,
            pw,
            ph,
            cur: vec![0u32; n],
            old: Vec::new(),
            tx: HashMap::new(),
            hud_corner: None,
            hud_bounds: HudBounds::default(),
            old_tx: HashMap::new(),
            text_rows: vec![false; rows],
            full_redraw: true,
            output: Vec::new(),
        }
    }

    pub fn resize(&mut self, cols: usize, rows: usize) {
        self.cols = cols;
        self.rows = rows;
        self.pw = cols;
        self.ph = rows * 2;
        let n = self.pw * self.ph;
        self.cur = vec![0u32; n];
        self.old.clear();
        self.tx.clear();
        self.old_tx.clear();
        self.hud_bounds.clear();
        self.text_rows = vec![false; rows];
        self.full_redraw = true;
        self.output.clear();
    }

    /// Write a text string to the text overlay.
    pub fn text(&mut self, row: usize, col: usize, s: &str, fg: u32, bg: u32) {
        self.styled_text(row, col, s, fg, bg, false);
    }

    /// Draw the portion of a signed text run inside a terminal-cell clip.
    pub fn text_clipped(&mut self, row: i32, col: i32, text: &str, fg: u32, bg: u32, clip: Clip) {
        let start = col.max(clip.x0).max(0);
        let end = clip.x1.min(self.cols as i32);
        if row < clip.y0 || row >= clip.y1 || start >= end {
            return;
        }
        let mut chars = text.chars();
        for _ in col..start {
            if chars.next().is_none() {
                return;
            }
        }
        let visible = chars.as_str();
        let bytes = visible
            .char_indices()
            .nth((end - start) as usize)
            .map_or(visible.len(), |(byte, _)| byte);
        self.text(row as usize, start as usize, &visible[..bytes], fg, bg);
    }

    /// Attribute only the text written in this scope to a HUD panel.
    pub fn hud_group(&mut self, corner: Option<HudCorner>, draw: impl FnOnce(&mut Self)) {
        let previous = std::mem::replace(&mut self.hud_corner, corner);
        draw(self);
        self.hud_corner = previous;
    }

    pub fn text_bold(&mut self, row: usize, col: usize, s: &str, fg: u32, bg: u32) {
        self.styled_text(row, col, s, fg, bg, true);
    }

    fn styled_text(&mut self, row: usize, col: usize, s: &str, fg: u32, bg: u32, bold: bool) {
        if row >= self.rows || col >= self.cols {
            return;
        }
        let mut end = col;
        for ch in s.chars().take(self.cols - col) {
            self.tx.insert(
                (row, end),
                TextCell {
                    ch,
                    fg,
                    bg,
                    bold,
                    scene_bg: false,
                    hud_corner: self.hud_corner,
                },
            );
            end += 1;
        }
        if let Some(corner) = self.hud_corner.filter(|_| end > col) {
            self.hud_bounds.record(corner, row, col, end);
        }
    }

    /// Render framebuffer + text overlay to stdout, diffing against previous frame.
    pub fn present(&mut self, out: &mut impl std::io::Write) -> std::io::Result<()> {
        let buf = &mut self.output;
        buf.clear();

        // synchronized update start
        buf.extend_from_slice(b"\x1b[?2026h");
        if self.full_redraw {
            buf.extend_from_slice(b"\x1b[2J");
        }

        let cols = self.cols;
        let rows = self.rows;

        self.text_rows.fill(false);
        for &(r, _) in self.tx.keys() {
            if r < rows {
                self.text_rows[r] = true;
            }
        }
        for &(r, _) in self.old_tx.keys() {
            if r < rows {
                self.text_rows[r] = true;
            }
        }

        let mut last_fg = u32::MAX;
        let mut last_bg = u32::MAX;
        let mut last_bold = false;
        let mut last_next = None;

        for r in 0..rows {
            let top_base = (2 * r) * cols;
            let bot_base = (2 * r + 1) * cols;
            let has_t = self.text_rows[r];

            // quick dirty-check for pixel rows (skip text rows since those may have changed)
            if !self.full_redraw && !has_t {
                let top_eq =
                    self.cur[top_base..top_base + cols] == self.old[top_base..top_base + cols];
                let bot_eq =
                    self.cur[bot_base..bot_base + cols] == self.old[bot_base..bot_base + cols];
                if top_eq && bot_eq {
                    continue;
                }
            }

            for c in 0..cols {
                let tc = if has_t { self.tx.get(&(r, c)) } else { None };

                let (ch, fg, bg, bold) = if let Some(cell) = tc {
                    // A terminal glyph has one background color for both halves.
                    let scene_bg = |pixels: &[u32]| {
                        mix_colors(pixels[top_base + c], pixels[bot_base + c], 0.5)
                    };
                    let bg = if cell.scene_bg {
                        scene_bg(&self.cur)
                    } else {
                        cell.bg
                    };
                    if !self.full_redraw
                        && self.old_tx.get(&(r, c)) == Some(cell)
                        && (!cell.scene_bg || scene_bg(&self.old) == bg)
                    {
                        continue;
                    }
                    (cell.ch, cell.fg, bg, cell.bold)
                } else {
                    let f = self.cur[top_base + c];
                    let b = self.cur[bot_base + c];
                    if !self.full_redraw
                        && f == self.old[top_base + c]
                        && b == self.old[bot_base + c]
                        && !(has_t && self.old_tx.contains_key(&(r, c)))
                    {
                        continue;
                    }
                    ('▀', f, b, false)
                };

                // position
                if last_next != Some((r, c)) {
                    buf.extend_from_slice(b"\x1b[");
                    push_decimal(buf, r + 1);
                    buf.push(b';');
                    push_decimal(buf, c + 1);
                    buf.push(b'H');
                }
                // colour
                if fg != last_fg || bg != last_bg {
                    push_sgr(
                        buf,
                        (fg != last_fg).then_some(fg),
                        (bg != last_bg).then_some(bg),
                    );
                    last_fg = fg;
                    last_bg = bg;
                }
                if bold != last_bold {
                    buf.extend_from_slice(if bold { b"\x1b[1m" } else { b"\x1b[22m" });
                    last_bold = bold;
                }
                // character
                let mut tmp = [0u8; 4];
                buf.extend_from_slice(ch.encode_utf8(&mut tmp).as_bytes());
                last_next = if c + 1 < cols { Some((r, c + 1)) } else { None };
            }
        }

        if buf.len() > b"\x1b[?2026h".len() {
            if last_bold {
                buf.extend_from_slice(b"\x1b[22m");
            }
            buf.extend_from_slice(b"\x1b[?2026l");
            out.write_all(buf)?;
            out.flush()?;
        }
        // Offscreen scene buffers never present and need no previous frame.
        if self.full_redraw {
            self.old.resize(self.cur.len(), 0);
        }

        // swap buffers
        std::mem::swap(&mut self.cur, &mut self.old);
        std::mem::swap(&mut self.tx, &mut self.old_tx);
        self.tx.clear();
        self.full_redraw = false;
        Ok(())
    }

    #[inline]
    pub fn put_px(&mut self, x: i32, y: i32, c: u32) {
        let scale = self.coord_scale;
        if x >= 0 && y >= 0 {
            // Logical coordinates are a multiple of the output resolution. Map
            // every coordinate onto its nearest lower output pixel instead of
            // dropping off-grid points (single-pixel effects would flicker).
            let px = x / scale;
            let py = y / scale;
            if (px as usize) < self.pw && (py as usize) < self.ph {
                self.cur[py as usize * self.pw + px as usize] = c;
            }
        }
    }
}

fn push_sgr(buf: &mut Vec<u8>, fg: Option<u32>, bg: Option<u32>) {
    buf.extend_from_slice(b"\x1b[");
    if let Some(color) = fg {
        buf.extend_from_slice(b"38;2;");
        push_rgb(buf, color);
        if bg.is_some() {
            buf.push(b';');
        }
    }
    if let Some(color) = bg {
        buf.extend_from_slice(b"48;2;");
        push_rgb(buf, color);
    }
    buf.push(b'm');
}

fn push_rgb(buf: &mut Vec<u8>, color: u32) {
    for shift in [16, 8, 0] {
        let channel = (color >> shift) as u8;
        if channel >= 100 {
            buf.push(b'0' + channel / 100);
        }
        if channel >= 10 {
            buf.push(b'0' + channel / 10 % 10);
        }
        buf.push(b'0' + channel % 10);
        if shift != 0 {
            buf.push(b';');
        }
    }
}

fn push_decimal(buf: &mut Vec<u8>, mut value: usize) {
    let mut digits = [0u8; 20];
    let mut len = 0;
    loop {
        digits[len] = b'0' + (value % 10) as u8;
        len += 1;
        value /= 10;
        if value == 0 {
            break;
        }
    }
    buf.extend(digits[..len].iter().rev());
}

// Clip

#[derive(Clone, Copy)]
pub struct Clip {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl Clip {
    pub fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x0 && x < self.x1 && y >= self.y0 && y < self.y1
    }
    /// Convert visible screen bounds to the grid that samples their pixels.
    pub fn sampled(self, dx: i32, dy: i32) -> Self {
        Self {
            x0: (self.x0 + dx - 1) / dx,
            x1: (self.x1 + dx - 1) / dx,
            y0: (self.y0 + dy - 1) / dy,
            y1: (self.y1 + dy - 1) / dy,
        }
    }
    pub fn full(pw: usize, ph: usize) -> Self {
        Self {
            x0: 0,
            y0: 0,
            x1: pw as i32,
            y1: ph as i32,
        }
    }
}

// Drawing primitives

#[inline]
pub fn put(fb: &mut Screen, x: i32, y: i32, c: u32, clip: Clip) {
    if clip.contains(x, y) {
        fb.put_px(x, y, c);
    }
}

pub fn put_blended(fb: &mut Screen, x: i32, y: i32, c: u32, opacity: f32, clip: Clip) {
    if clip.contains(x, y) {
        let scale = fb.coord_scale;
        if x >= 0 && y >= 0 {
            let px = x / scale;
            let py = y / scale;
            if (px as usize) < fb.pw && (py as usize) < fb.ph {
                let index = py as usize * fb.pw + px as usize;
                fb.cur[index] = mix_colors(fb.cur[index], c, opacity);
            }
        }
    }
}

pub fn rect_fill(fb: &mut Screen, x0: i32, y0: i32, x1: i32, y1: i32, c: u32, clip: Clip) {
    if x0.max(clip.x0) >= x1.min(clip.x1) || y0.max(clip.y0) >= y1.min(clip.y1) {
        return;
    }
    let scale = fb.coord_scale as usize;
    let x0 = (x0.max(clip.x0).max(0) as usize / scale).min(fb.pw);
    let y0 = (y0.max(clip.y0).max(0) as usize / scale).min(fb.ph);
    let x1 = (x1.min(clip.x1).max(0) as usize).div_ceil(scale).min(fb.pw);
    let y1 = (y1.min(clip.y1).max(0) as usize).div_ceil(scale).min(fb.ph);
    for y in y0..y1 {
        fb.cur[y * fb.pw + x0..y * fb.pw + x1].fill(c);
    }
}

pub fn rect_outline(fb: &mut Screen, x0: i32, y0: i32, x1: i32, y1: i32, c: u32, clip: Clip) {
    for x in x0..x1 {
        put(fb, x, y0, c, clip);
        put(fb, x, y1 - 1, c, clip);
    }
    for y in y0..y1 {
        put(fb, x0, y, c, clip);
        put(fb, x1 - 1, y, c, clip);
    }
}

pub fn ellipse_fill(fb: &mut Screen, cx: i32, cy: i32, rx: i32, ry: i32, c: u32, clip: Clip) {
    if ry == 0 {
        return;
    }
    for dy in -ry..=ry {
        let y = cy + dy;
        if y < clip.y0 || y >= clip.y1 {
            continue;
        }
        let f = 1.0 - (dy as f32 / (ry as f32 + 0.5)).powi(2);
        let hw = (rx as f32 * f.max(0.0).sqrt() + 0.5) as i32;
        let xa = (cx - hw).max(clip.x0);
        let xb = (cx + hw + 1).min(clip.x1);
        for x in xa..xb {
            fb.put_px(x, y, c);
        }
    }
}

pub fn ellipse_shade(fb: &mut Screen, cx: i32, cy: i32, rx: i32, ry: i32, f: f32, clip: Clip) {
    if ry == 0 {
        return;
    }
    let scale = fb.coord_scale.max(1);
    for dy in -ry..=ry {
        let y = cy + dy;
        if y < clip.y0 || y >= clip.y1 || y.rem_euclid(scale) != 0 {
            continue;
        }
        let fr = 1.0 - (dy as f32 / (ry as f32 + 0.5)).powi(2);
        let hw = (rx as f32 * fr.max(0.0).sqrt() + 0.5) as i32;
        let xa = (cx - hw).max(clip.x0);
        let xb = (cx + hw + 1).min(clip.x1);
        let py = y / scale;
        for x in xa..xb {
            if x < 0 || x.rem_euclid(scale) != 0 {
                continue;
            }
            let px = x / scale;
            if (px as usize) < fb.pw && (py as usize) < fb.ph {
                let idx = py as usize * fb.pw + px as usize;
                let pixel = fb.cur[idx];
                // Keep the surface's terrain tag for the later darkness pass.
                fb.cur[idx] = shade_color(pixel, f) | (pixel & 0xff00_0000);
            }
        }
    }
}

pub fn circle(fb: &mut Screen, cx: i32, cy: i32, r: f32, c: u32, clip: Clip, dashed: bool) {
    ellipse(fb, cx, cy, r, r, c, clip, dashed);
}

/// Draw an ellipse outline in logical coordinates. `rx` and `ry` are the
/// horizontal and vertical radii.
pub fn ellipse(
    fb: &mut Screen,
    cx: i32,
    cy: i32,
    rx: f32,
    ry: f32,
    c: u32,
    clip: Clip,
    dashed: bool,
) {
    let n = (((rx + ry) * std::f32::consts::PI) as usize).max(12);
    for i in 0..n {
        if dashed && (i & 1) != 0 {
            continue;
        }
        let a = TAU * i as f32 / n as f32;
        let x = (cx as f32 + rx * a.cos()).round() as i32;
        let y = (cy as f32 + ry * a.sin()).round() as i32;
        put(fb, x, y, c, clip);
    }
}

#[cfg(test)]
pub fn blit(fb: &mut Screen, px: &[(i16, i16, u32)], x0: i32, y0: i32, clip: Clip, dither: bool) {
    let scale = fb.coord_scale;
    let anchor_x = x0.div_euclid(scale);
    let anchor_y = y0.div_euclid(scale);
    let (cx0, cy0, cx1, cy1) = (clip.x0, clip.y0, clip.x1, clip.y1);
    for &(dx, dy, c) in px {
        let logical_x = x0 + dx as i32 * scale;
        let logical_y = y0 + dy as i32 * scale;
        if logical_x < cx0 || logical_x >= cx1 || logical_y < cy0 || logical_y >= cy1 {
            continue;
        }
        let x = anchor_x + dx as i32;
        let y = anchor_y + dy as i32;
        if dither && ((x + y) & 1) != 0 {
            continue;
        }
        if x >= 0 && y >= 0 && (x as usize) < fb.pw && (y as usize) < fb.ph {
            fb.cur[y as usize * fb.pw + x as usize] = c;
        }
    }
}

/// Fill an ellipse with a soft radial falloff. `opacity` is the strength at
/// the centre; pixels fade towards the rim. Used for light pools, where the
/// hard edge of `ellipse_fill` would read as a solid UI shape.
pub fn ellipse_glow(
    fb: &mut Screen,
    cx: i32,
    cy: i32,
    rx: i32,
    ry: i32,
    c: u32,
    opacity: f32,
    clip: Clip,
) {
    if rx <= 0 || ry <= 0 {
        return;
    }
    let opacity = opacity.clamp(0.0, 1.0);
    if opacity <= 0.0 {
        return;
    }

    let scale = fb.coord_scale;
    let center_x = (cx + scale / 2) / scale;
    let center_y = (cy + scale / 2) / scale;
    let radius_x = rx as f32 / scale as f32;
    let radius_y = ry as f32 / scale as f32;
    if radius_x <= 0.0 || radius_y <= 0.0 {
        return;
    }

    let y0 = (center_y as f32 - radius_y).floor() as i32;
    let y1 = (center_y as f32 + radius_y).ceil() as i32;
    for y in y0..=y1 {
        let ny = (y - center_y) as f32 / radius_y;
        if ny.abs() >= 1.0 {
            continue;
        }
        let row_fall = 1.0 - ny * ny;
        let half_width = radius_x * row_fall.sqrt();
        let xa = (center_x as f32 - half_width).round() as i32;
        let xb = (center_x as f32 + half_width).round() as i32;
        for x in xa..=xb {
            let nx = (x - center_x) as f32 / radius_x;
            let fall = (1.0 - nx * nx - ny * ny).max(0.0);
            let alpha = opacity * fall.sqrt();
            if alpha <= 0.0 {
                continue;
            }
            if !clip.contains(x * scale, y * scale)
                || x < 0
                || y < 0
                || x as usize >= fb.pw
                || y as usize >= fb.ph
            {
                continue;
            }
            let index = y as usize * fb.pw + x as usize;
            fb.cur[index] = mix_colors(fb.cur[index], c, alpha);
        }
    }
}

pub fn ellipse_blended(
    fb: &mut Screen,
    cx: i32,
    cy: i32,
    rx: f32,
    ry: f32,
    c: u32,
    opacity: f32,
    clip: Clip,
    dashed: bool,
) {
    let scale = fb.coord_scale;
    let center_x = (cx + scale / 2) / scale;
    let center_y = (cy + scale / 2) / scale;
    let radius_x = rx / scale as f32;
    let radius_y = ry / scale as f32;
    let n = (((radius_x + radius_y) * std::f32::consts::PI) as usize).max(12);
    let opacity = opacity.clamp(0.0, 1.0);
    let (cr, cg, cb) = ((c >> 16) & 0xff, (c >> 8) & 0xff, c & 0xff);

    for i in 0..n {
        if dashed && (i & 1) != 0 {
            continue;
        }
        let angle = TAU * i as f32 / n as f32;
        let x = (center_x as f32 + radius_x * angle.cos()).round() as i32;
        let y = (center_y as f32 + radius_y * angle.sin()).round() as i32;
        let logical_x = x * scale;
        let logical_y = y * scale;
        if !clip.contains(logical_x, logical_y)
            || x < 0
            || y < 0
            || x as usize >= fb.pw
            || y as usize >= fb.ph
        {
            continue;
        }

        let pixel = &mut fb.cur[y as usize * fb.pw + x as usize];
        let (pr, pg, pb) = ((*pixel >> 16) & 0xff, (*pixel >> 8) & 0xff, *pixel & 0xff);
        let blend = |foreground: u32, background: u32| {
            (foreground as f32 * opacity + background as f32 * (1.0 - opacity)).round() as u32
        };
        *pixel = (blend(cr, pr) << 16) | (blend(cg, pg) << 8) | blend(cb, pb);
    }
}

// Colour helpers

#[inline]
pub fn shade_color(c: u32, f: f32) -> u32 {
    let q = (f * 32.0) as u32;
    let r = ((((c >> 16) & 0xff) * q) >> 5).min(255);
    let g = ((((c >> 8) & 0xff) * q) >> 5).min(255);
    let b = (((c & 0xff) * q) >> 5).min(255);
    (r << 16) | (g << 8) | b
}

#[inline]
pub fn mix_colors(a: u32, b: u32, t: f32) -> u32 {
    let ar = (a >> 16) & 0xff;
    let br = (b >> 16) & 0xff;
    let ag = (a >> 8) & 0xff;
    let bg_ = (b >> 8) & 0xff;
    let ab = a & 0xff;
    let bb = b & 0xff;
    let r = (ar as f32 + (br as f32 - ar as f32) * t) as u32;
    let g = (ag as f32 + (bg_ as f32 - ag as f32) * t) as u32;
    let bl = (ab as f32 + (bb as f32 - ab as f32) * t) as u32;
    (r << 16) | (g << 8) | bl
}

// Lighting

static LIGHT_COLS: [(u32, u32, u32); 6] = [
    (248, 176, 99),  // 0 warm torch
    (189, 128, 226), // 1 arcane
    (255, 229, 163), // 2 holy
    (251, 154, 83),  // 3 fire
    (180, 210, 112), // 4 firefly
    (142, 207, 235), // 5 ghost
];

fn lit_color(c: u32, k: u32, gid: usize, opacity: f32) -> u32 {
    let (lr, lg, lb) = LIGHT_COLS[gid];
    let f = k as f32 * 0.07 * opacity;
    let r = (((c >> 16) & 0xff) + (lr as f32 * f) as u32).min(255);
    let g = (((c >> 8) & 0xff) + (lg as f32 * f) as u32).min(255);
    let b = ((c & 0xff) + (lb as f32 * f) as u32).min(255);
    (r << 16) | (g << 8) | b
}

/// Pre-computed glow mask: Vec<(dx, dy, level)>
pub struct GlowMask(Vec<(i32, i32, u32)>);

impl GlowMask {
    pub fn new(r: i32, it: u32) -> Self {
        let r2 = (r * r) as f32;
        let mut v = Vec::new();
        for dy in -r..=r {
            for dx in -r..=r {
                let d2 = (dx * dx + dy * dy) as f32;
                if d2 >= r2 {
                    continue;
                }
                let f = 1.0 - d2.sqrt() / r as f32;
                let k = (f * f * it as f32 + 0.5) as u32;
                if k > 0 {
                    v.push((dx, dy, k));
                }
            }
        }
        Self(v)
    }
}

pub fn apply_light(fb: &mut Screen, clip: Clip, lx: i32, ly: i32, mask: &GlowMask, gid: usize) {
    apply_light_with_opacity(fb, clip, lx, ly, mask, gid, 1.0);
}

pub fn apply_light_with_opacity(
    fb: &mut Screen,
    clip: Clip,
    lx: i32,
    ly: i32,
    mask: &GlowMask,
    gid: usize,
    opacity: f32,
) {
    let (cx0, cy0, cx1, cy1) = (clip.x0, clip.y0, clip.x1, clip.y1);
    let scale = fb.coord_scale;
    for &(dx, dy, k) in &mask.0 {
        let x = lx + dx;
        let y = ly + dy;
        if x < cx0 || x >= cx1 || y < cy0 || y >= cy1 || x % scale != 0 || y % scale != 0 {
            continue;
        }
        let idx = (y / scale) as usize * fb.pw + (x / scale) as usize;
        fb.cur[idx] = lit_color(fb.cur[idx], k, gid, opacity);
    }
}

#[cfg(test)]
mod tests {
    use super::{ellipse_blended, ellipse_shade, shade_color, Clip, Screen};
    use crate::data::GROUND_VERTICAL_RATIO;

    #[test]
    fn truecolor_output_encodes_both_colors_exactly() {
        let mut output = Vec::new();
        super::push_sgr(&mut output, Some(0x0009ff), Some(0x800a63));
        assert_eq!(output, b"\x1b[38;2;0;9;255;48;2;128;10;99m");
    }

    #[test]
    fn truecolor_updates_only_the_changed_channel_group() {
        let mut output = Vec::new();
        super::push_sgr(&mut output, None, Some(0x00ff7f));
        super::push_sgr(&mut output, Some(0xff09aa), None);
        assert_eq!(output, b"\x1b[48;2;0;255;127m\x1b[38;2;255;9;170m");
    }

    #[test]
    fn bold_is_reset_between_cells_and_after_a_style_only_update() {
        let mut screen = Screen::new(2, 1);
        let mut output = Vec::new();

        screen.text_bold(0, 0, "A", 1, 2);
        screen.text(0, 1, "B", 1, 2);
        screen.present(&mut output).unwrap();
        assert!(std::str::from_utf8(&output)
            .unwrap()
            .contains("\x1b[1mA\x1b[22mB"));

        output.clear();
        screen.text_bold(0, 0, "AB", 1, 2);
        screen.present(&mut output).unwrap();
        assert!(std::str::from_utf8(&output)
            .unwrap()
            .ends_with("\x1b[1mB\x1b[22m\x1b[?2026l"));
    }

    #[test]
    fn transparent_text_repaints_when_the_scene_behind_it_changes() {
        let mut screen = Screen::new(1, 1);
        let mut output = Vec::new();
        for (top, expected) in [(0x804020, "64;32;16"), (0x402010, "32;16;8")] {
            screen.cur.copy_from_slice(&[top, 0]);
            screen.text(0, 0, "A", 0xffcc99, 0);
            screen.tx.get_mut(&(0, 0)).unwrap().scene_bg = true;
            screen.present(&mut output).unwrap();
            assert!(std::str::from_utf8(&output)
                .unwrap()
                .contains(&format!("38;2;255;204;153;48;2;{expected}mA")));
            output.clear();
        }
    }

    #[test]
    fn clipped_rectangle_spans_match_logical_pixels() {
        let clip = Clip {
            x0: -1,
            y0: 1,
            x1: 9,
            y1: 8,
        };
        for scale in 1..=3 {
            for (x0, y0, x1, y1) in [
                (-4, -3, 17, 20),
                (1, 1, 5, 5),
                (3, 3, 3, 3),
                (1, 2, 2, 3),
                (12, 2, 15, 6),
            ] {
                let mut expected = Screen::new_scaled(6, 3, scale);
                let mut actual = Screen::new_scaled(6, 3, scale);
                for y in y0..y1 {
                    for x in x0..x1 {
                        super::put(&mut expected, x, y, 1, clip);
                    }
                }
                super::rect_fill(&mut actual, x0, y0, x1, y1, 1, clip);
                assert_eq!(actual.cur, expected.cur);
            }
        }
    }

    #[test]
    fn scaled_scene_coordinates_map_to_output_pixels() {
        let mut screen = Screen::new_scaled(4, 3, 2);

        screen.put_px(2, 4, 0x123456);
        assert_eq!(screen.cur[2 * screen.pw + 1], 0x123456);

        // Off-grid logical coordinates share the pixel of the even coordinate
        // before them instead of being dropped.
        screen.put_px(3, 5, 0xffffff);
        assert_eq!(screen.cur[2 * screen.pw + 1], 0xffffff);
        assert_eq!(screen.cur[2 * screen.pw + 2], 0);

        screen.put_px(4, 4, 0x00ff00);
        assert_eq!(screen.cur[2 * screen.pw + 2], 0x00ff00);
    }

    #[test]
    fn shaded_ellipse_applies_once_per_output_pixel_on_scaled_scene() {
        let mut screen = Screen::new_scaled(8, 8, 2);
        screen.cur.fill(0xffffff);

        ellipse_shade(&mut screen, 8, 8, 6, 6, 0.5, Clip::full(16, 16));

        let center = 4 * screen.pw + 4;
        assert_eq!(screen.cur[center], shade_color(0xffffff, 0.5));
    }

    #[test]
    fn tower_range_ellipse_matches_the_ground_vertical_ratio() {
        let mut screen = Screen::new(40, 30);
        screen.cur.fill(0);
        let rx = 12.0;
        ellipse_blended(
            &mut screen,
            20,
            15,
            rx,
            rx * GROUND_VERTICAL_RATIO,
            0xffffff,
            1.0,
            Clip::full(40, 30),
            false,
        );

        let points: Vec<(usize, usize)> = screen
            .cur
            .iter()
            .enumerate()
            .filter(|(_, &pixel)| pixel != 0)
            .map(|(index, _)| (index % screen.pw, index / screen.pw))
            .collect();
        let (min_x, max_x) = points
            .iter()
            .map(|&(x, _)| x)
            .fold((usize::MAX, 0), |(min, max), x| (min.min(x), max.max(x)));
        let (min_y, max_y) = points
            .iter()
            .map(|&(_, y)| y)
            .fold((usize::MAX, 0), |(min, max), y| (min.min(y), max.max(y)));

        let width = max_x - min_x;
        let height = max_y - min_y;
        assert!((width as f32 * GROUND_VERTICAL_RATIO - height as f32).abs() <= 1.0);
    }

    #[test]
    fn skips_unchanged_pixels_and_restores_removed_text() {
        let mut screen = Screen::new(3, 1);
        let mut output = Vec::new();

        screen.cur.fill(0x123456);
        screen.present(&mut output).unwrap();
        assert!(output.windows("▀".len()).any(|cell| cell == "▀".as_bytes()));

        output.clear();
        screen.cur.fill(0x123456);
        screen.present(&mut output).unwrap();
        assert!(output.is_empty());

        screen.text(0, 1, "X", 0xffffff, 0x000000);
        output.clear();
        screen.present(&mut output).unwrap();
        assert!(output.windows(1).any(|byte| byte == b"X"));

        output.clear();
        screen.present(&mut output).unwrap();
        assert!(output.windows("▀".len()).any(|cell| cell == "▀".as_bytes()));
    }
}
