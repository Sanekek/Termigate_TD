//! Battlefield rendering. Half-block pixels are written straight into the scene buffer.

use std::collections::HashSet;

use crate::data::*;
use crate::gfx::*;
use crate::sprites::{night_tint, Px, SpriteMap};
use crate::world::h2;

use super::entities::*;
use super::fx::*;
use super::hub::{MoteLayer, Wanderer};
use super::pond::{
    color_value, BreezeRipples, LapFrame, LILY_PADS, PAD_COLORS, POND_PADDING, POND_PIXEL,
    RIPPLE_PERIOD, RIPPLE_TICKS, SURFACE_COLORS, WATER_COLORS, WATER_HZ,
};
use super::{Game, Scene};

const ENEMY_DAMAGE_TINT: u32 = 0x68222a;
const PLACEMENT_OK: u32 = 0xfde6a0;
const PLACEMENT_BLOCKED: u32 = UI_RED;
const PLACEMENT_UNAFFORDABLE: u32 = 0xb3b3b3;
const TOWER_HOVER_RANGE: u32 = 0x7acbe7;
const TARGET_MARKER: u32 = 0xfa6f5c;
const RIFT_PULSE: u32 = 0x67448d;
const RIFT_RITUAL: u32 = 0xaf4c7d;

/// Colour for the placement frame, range ellipse and barracks spawn marker.
pub(in crate::game) fn placement_color(buildable: bool, affordable: bool) -> u32 {
    if !buildable {
        PLACEMENT_BLOCKED
    } else if affordable {
        PLACEMENT_OK
    } else {
        PLACEMENT_UNAFFORDABLE
    }
}

pub(in crate::game) fn enemy_damage_tint(color: u32) -> u32 {
    mix_colors(color, ENEMY_DAMAGE_TINT, 0.75)
}

pub(in crate::game) fn enemy_health_tint(color: u32, hp_fraction: f32) -> u32 {
    mix_colors(
        color,
        ENEMY_DAMAGE_TINT,
        0.4 * (1.0 - hp_fraction.clamp(0.0, 1.0)),
    )
}

pub(in crate::game) fn draw_spawn_marker(
    fb: &mut Screen,
    cx: i32,
    cy: i32,
    color: u32,
    opacity: f32,
    clip: Clip,
) {
    let points = [
        (-6, -4),
        (-4, -4),
        (-6, -2),
        (4, -4),
        (6, -4),
        (6, -2),
        (-6, 2),
        (-6, 4),
        (-4, 4),
        (6, 2),
        (6, 4),
        (4, 4),
        (0, -2),
        (-2, 0),
        (0, 0),
        (2, 0),
        (0, 2),
    ];
    let scale = fb.coord_scale;
    let center_x = (cx + scale / 2) / scale;
    let center_y = (cy + scale / 2) / scale;
    let (cr, cg, cb) = ((color >> 16) & 0xff, (color >> 8) & 0xff, color & 0xff);

    for &(dx, dy) in &points {
        let x = center_x + dx / scale;
        let y = center_y + dy / scale;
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

pub(in crate::game) fn shade_enemy_shadow(
    fb: &mut Screen,
    left: i32,
    top: i32,
    width: i32,
    brightness: f32,
    clip: Clip,
) {
    let scale = fb.coord_scale.max(1);
    let width = width.max(3);
    let darkness = (1.0 - brightness).clamp(0.0, 1.0);
    if darkness <= 0.0 {
        return;
    }

    // Three rows form a soft ellipse: a narrow leading edge, a full-width
    // core, and a narrow trailing edge. A parabolic falloff lightens the
    // rounded ends so the shadow melts into the ground instead of reading as
    // a hard bar. This is only a few dozen pixels per enemy.
    for (row, strength, inset) in [(0, 0.55f32, 1), (1, 1.0, 0), (2, 0.45, 1)] {
        let span = (width - inset * 2).max(1);
        let y = (top + row) * scale;
        if y < clip.y0 || y >= clip.y1 {
            continue;
        }
        let py = y / scale;
        let center = (span - 1) as f32 * 0.5;
        for col in 0..span {
            let x = (left + inset + col) * scale;
            if x < clip.x0 || x >= clip.x1 {
                continue;
            }
            let px = x / scale;
            if px < 0 || py < 0 || px as usize >= fb.pw || py as usize >= fb.ph {
                continue;
            }
            let dx = if center > 0.0 {
                (col as f32 - center) / center
            } else {
                0.0
            };
            let edge = (1.0 - dx * dx).clamp(0.0, 1.0);
            let factor = 1.0 - darkness * strength * (0.45 + 0.55 * edge);
            let index = py as usize * fb.pw + px as usize;
            fb.cur[index] = shade_color(fb.cur[index], factor);
        }
    }
}

pub(in crate::game) fn blit_sprite_pixels(
    fb: &mut Screen,
    px: &[Px],
    x0: i32,
    y0: i32,
    clip: Clip,
    dither: bool,
    mut tint: impl FnMut(u32) -> u32,
) {
    let scale = fb.coord_scale;
    // Floor the anchor onto the output grid. Truncating division would shift
    // sprites whose anchor is negative and odd one pixel into the viewport.
    let anchor_x = x0.div_euclid(scale);
    let anchor_y = y0.div_euclid(scale);
    for pixel in px {
        let logical_x = x0 + pixel.x as i32 * scale;
        let logical_y = y0 + pixel.y as i32 * scale;
        if logical_x < clip.x0
            || logical_x >= clip.x1
            || logical_y < clip.y0
            || logical_y >= clip.y1
        {
            continue;
        }
        let x = anchor_x + pixel.x as i32;
        let y = anchor_y + pixel.y as i32;
        if dither && ((x + y) & 1) != 0 {
            continue;
        }
        if x >= 0 && y >= 0 && (x as usize) < fb.pw && (y as usize) < fb.ph {
            fb.cur[y as usize * fb.pw + x as usize] = tint(pixel.c);
        }
    }
}

fn emerge_pixel_visible(x: i32, y: i32, seed: u64, progress: f32) -> bool {
    if progress >= 1.0 {
        return true;
    }
    let mut hash = (x as u32).wrapping_mul(0x9e37_79b9)
        ^ (y as u32).wrapping_mul(0x85eb_ca6b)
        ^ (seed as u32).wrapping_mul(0xc2b2_ae35);
    hash ^= hash >> 16;
    hash = hash.wrapping_mul(0x7feb_352d);
    hash ^= hash >> 15;
    let threshold = (hash % 1000) as f32 / 1000.0;
    // Keep a ghost of the silhouette visible from the first frame, then fill
    // it in as the enemy solidifies.
    threshold < 0.12 + 0.88 * progress.clamp(0.0, 1.0)
}

/// Blit a sprite that is condensing out of a spawn rift. The output grid is
/// walked exactly like `blit_sprite_pixels`, but pixels appear in a stable,
/// seeded order as `progress` approaches 1.0.
fn blit_sprite_pixels_emerging(
    fb: &mut Screen,
    px: &[Px],
    x0: i32,
    y0: i32,
    clip: Clip,
    seed: u64,
    progress: f32,
    mut tint: impl FnMut(u32) -> u32,
) {
    let scale = fb.coord_scale;
    let anchor_x = x0.div_euclid(scale);
    let anchor_y = y0.div_euclid(scale);
    for pixel in px {
        let logical_x = x0 + pixel.x as i32 * scale;
        let logical_y = y0 + pixel.y as i32 * scale;
        if logical_x < clip.x0
            || logical_x >= clip.x1
            || logical_y < clip.y0
            || logical_y >= clip.y1
        {
            continue;
        }
        let x = anchor_x + pixel.x as i32;
        let y = anchor_y + pixel.y as i32;
        if !emerge_pixel_visible(x, y, seed, progress) {
            continue;
        }
        if x >= 0 && y >= 0 && (x as usize) < fb.pw && (y as usize) < fb.ph {
            fb.cur[y as usize * fb.pw + x as usize] = tint(pixel.c);
        }
    }
}

/// Draw a sprite with an alpha-like blend against the scene. Used for the
/// placement ghost so it reads as a translucent tower instead of a dither.
pub(in crate::game) fn blit_sprite_pixels_blended(
    fb: &mut Screen,
    px: &[Px],
    x0: i32,
    y0: i32,
    clip: Clip,
    opacity: f32,
    mut tint: impl FnMut(u32) -> u32,
) {
    let scale = fb.coord_scale;
    let anchor_x = x0.div_euclid(scale);
    let anchor_y = y0.div_euclid(scale);
    for pixel in px {
        let logical_x = x0 + pixel.x as i32 * scale;
        let logical_y = y0 + pixel.y as i32 * scale;
        if logical_x < clip.x0
            || logical_x >= clip.x1
            || logical_y < clip.y0
            || logical_y >= clip.y1
        {
            continue;
        }
        let x = anchor_x + pixel.x as i32;
        let y = anchor_y + pixel.y as i32;
        if x >= 0 && y >= 0 && (x as usize) < fb.pw && (y as usize) < fb.ph {
            let index = y as usize * fb.pw + x as usize;
            fb.cur[index] = mix_colors(fb.cur[index], tint(pixel.c), opacity);
        }
    }
}

pub(in crate::game) const GHOST_OPACITY: f32 = 0.5;

/// Convert a tower sprite colour to a flat grey when unaffordable, or a warm
/// (yellowish) grey when affordable.
pub(in crate::game) fn tower_ghost_tint(color: u32, affordable: bool) -> u32 {
    let r = ((color >> 16) & 0xff) as f32;
    let g = ((color >> 8) & 0xff) as f32;
    let b = (color & 0xff) as f32;
    let lum = (0.299 * r + 0.587 * g + 0.114 * b).round();
    let (r, g, b) = if affordable {
        (lum, (lum * 0.94).round(), (lum * 0.58).round())
    } else {
        (lum, lum, lum)
    };
    ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

pub(in crate::game) fn blit_scaled_sprite_pixels(
    fb: &mut Screen,
    px: &[Px],
    x0: i32,
    y0: i32,
    scale: i32,
    clip: Clip,
    mut tint: impl FnMut(u32) -> u32,
) {
    let w = fb.pw as i32;
    let h = fb.ph as i32;
    let (cx0, cy0, cx1, cy1) = (clip.x0, clip.y0, clip.x1, clip.y1);
    for pixel in px {
        for j in 0..scale {
            let y = y0 + pixel.y as i32 * scale + j;
            if y < cy0 || y >= cy1 || y < 0 || y >= h {
                continue;
            }
            for i in 0..scale {
                let x = x0 + pixel.x as i32 * scale + i;
                if x < cx0 || x >= cx1 || x < 0 || x >= w {
                    continue;
                }
                fb.cur[y as usize * fb.pw + x as usize] = tint(pixel.c);
            }
        }
    }
}

pub(in crate::game) fn blit_organ_pixels(
    fb: &mut Screen,
    pixels: &[(i16, i16, u32)],
    x0: i32,
    y0: i32,
    clip: Clip,
    flip_x: bool,
    night: bool,
    dissolve: f32,
) {
    let scale = fb.coord_scale;
    let anchor_x = x0.div_euclid(scale);
    let anchor_y = y0.div_euclid(scale);
    let max_x = pixels.iter().map(|&(x, _, _)| x).max().unwrap_or(0);
    for &(source_x, source_y, source_color) in pixels {
        let x = if flip_x { max_x - source_x } else { source_x };
        if !gore_pixel_visible(x as i32, source_y as i32, source_color, dissolve) {
            continue;
        }
        let logical_x = x0 + x as i32 * scale;
        let logical_y = y0 + source_y as i32 * scale;
        if logical_x < clip.x0
            || logical_x >= clip.x1
            || logical_y < clip.y0
            || logical_y >= clip.y1
        {
            continue;
        }
        let x = anchor_x + x as i32;
        let y = anchor_y + source_y as i32;
        if x >= 0 && y >= 0 && (x as usize) < fb.pw && (y as usize) < fb.ph {
            let color = if night {
                night_tint(source_color)
            } else {
                source_color
            };
            fb.cur[y as usize * fb.pw + x as usize] = color;
        }
    }
}

fn draw_particle(fb: &mut Screen, p: &Particle, clip: Clip, ox: i32, oy: i32, night: bool) {
    let idx = ((1.0 - p.life / p.maxlife) * (p.cols.len() - 1) as f32 + 0.5) as usize;
    let idx = idx.clamp(0, p.cols.len() - 1);
    let c = if night && !p.emis {
        night_tint(p.cols[idx])
    } else {
        p.cols[idx]
    };
    let px = ox + p.x as i32;
    let py = oy + p.y as i32;
    if p.size > 1 {
        rect_fill(fb, px, py, px + p.size, py + p.size - 1, c, clip);
    } else {
        put(fb, px, py, c, clip);
    }
}

// Tower

impl Game {
    // Drawing

    pub fn draw_startup(
        &mut self,
        fb: &mut Screen,
        scene: &mut Screen,
        sprites: &mut SpriteMap,
        elapsed: f32,
        cache: &mut crate::startup::RevealCache,
    ) {
        self.draw_battle(scene, sprites);
        std::mem::swap(&mut fb.cur, &mut scene.cur);
        let (x, y) = self.fountain_position();
        crate::startup::reveal(
            fb,
            x / scene.coord_scale,
            y / scene.coord_scale,
            elapsed,
            cache,
        );
        if elapsed >= crate::startup::HUD_START {
            self.draw_hub_nameplates(scene, None);
            self.draw_hub_gate_label(scene);
            self.draw_kingdom_ui(scene);
            crate::startup::reveal_hud(scene, elapsed);
            self.draw_hud_background(fb, scene, true);
            self.overlay_hud_text(fb, scene);
        }
    }

    pub fn draw(&mut self, fb: &mut Screen, scene_fb: &mut Screen, sprites: &mut SpriteMap) {
        self.hud_panels.clear();
        // Benchmarks are uncapped by definition; the helper keeps the report
        // and both frame loops on the same rule.
        let cap = self.effective_fps_limit();
        if let Some(run) = &mut self.benchmark {
            if run.draw(fb, scene_fb, sprites, self.fps, cap) {
                return;
            }
            self.benchmark_report = Some(run.finish());
            self.benchmark = None;
        }
        if let Some(report) = &self.benchmark_report {
            report.draw(fb);
            return;
        }
        if matches!(self.menu_page(), super::MenuPage::Benchmark { .. }) {
            self.draw_menu(fb);
            return;
        }
        if self.too_small {
            self.draw_too_small(fb);
            if !self.tutorial_active() {
                self.draw_menu(fb);
            }
            return;
        }

        if self.tutorial_active() {
            self.draw_tutorial(fb, sprites);
            return;
        }

        self.draw_scene(fb, scene_fb, sprites, true);
    }

    pub(super) fn draw_scene(
        &mut self,
        fb: &mut Screen,
        scene_fb: &mut Screen,
        sprites: &mut SpriteMap,
        shade_hud: bool,
    ) {
        match self.scene {
            Scene::Hub => {
                self.draw_battle(scene_fb, sprites);
                std::mem::swap(&mut fb.cur, &mut scene_fb.cur);
                if self.hub_upgrade_menu_open() {
                    self.draw_hub_upgrade_menu(fb);
                } else {
                    self.draw_hub_nameplates(fb, None);
                    self.draw_hub_gate_label(fb);
                    self.draw_kingdom_ui(scene_fb);
                    self.draw_hud_background(fb, scene_fb, shade_hud);
                    self.overlay_hud_text(fb, scene_fb);
                }
                self.draw_war_table(fb);
            }
            Scene::Battle => {
                self.draw_battle(scene_fb, sprites);
                self.draw_upcoming_entrances(scene_fb);
                std::mem::swap(&mut fb.cur, &mut scene_fb.cur);
                self.draw_health_bars(fb, sprites);
                self.draw_cursor_frame(fb);
                self.draw_float_labels(fb);
                self.draw_hud(scene_fb);
                self.draw_hud_background(fb, scene_fb, shade_hud);
                self.draw_entrance_tooltip(fb);
                self.overlay_hud_text(fb, scene_fb);
                self.draw_tower_menu(fb);
                self.draw_level_banner(fb);
            }
            Scene::Bestiary if self.asset_preview.is_some() => {
                self.asset_preview.as_mut().unwrap().draw(fb, sprites);
            }
            Scene::Bestiary => self.draw_bestiary(fb, sprites),
        }
        self.draw_menu(fb);
    }

    pub(super) fn draw_entrance_tooltip(&self, fb: &mut Screen) {
        if self.menu.is_some() || self.tower_menu.is_some() || self.drag.is_some() {
            return;
        }
        let tile = if let Some((col, row)) = self.pointer_cell {
            if self.hud_contains(col, row) || row >= fb.rows || col >= fb.cols {
                return;
            }
            let (x, y) = (col as i32 * 2, row as i32 * 4);
            if !self.clip.contains(x, y) {
                return;
            }
            (
                (x - self.ox).div_euclid(TILE),
                (y - self.oy).div_euclid(TILE),
            )
        } else {
            self.cursor
        };
        let Some(&(id, _)) = self.world.spawn_points.iter().find(|(_, pos)| *pos == tile) else {
            return;
        };
        let Some((number, wave)) = self.upcoming_wave() else {
            return;
        };
        let mut lines = vec![format!("Wave {number} · Entrance {id}")];
        for &kind in ORDER {
            let count: u64 = wave
                .groups
                .iter()
                .filter(|g| g.spawn == id && g.kind == kind)
                .map(|g| u64::from(g.count))
                .sum();
            if count > 0 {
                lines.push(format!("{} × {count}", kind.data().name));
            }
        }
        if lines.len() == 1 {
            return;
        }
        let width = lines.iter().map(|s| s.chars().count()).max().unwrap() + 2;
        let left = (self.ox + tile.0 * TILE).div_euclid(2);
        let right = left + TILE / 2;
        let col = if right + width as i32 <= fb.cols as i32 {
            right
        } else {
            left - width as i32
        };
        let col = col.clamp(0, fb.cols.saturating_sub(width) as i32) as usize;
        let top = ((self.oy + tile.1 * TILE).div_euclid(4))
            .clamp(2, fb.rows.saturating_sub(2 + lines.len()).max(2) as i32)
            as usize;
        for (i, line) in lines.iter().enumerate() {
            let fg = if i == 0 { UI_GOLD } else { UI_FG };
            fb.text(
                top + i,
                col,
                &format!(" {line:<w$} ", w = width - 2),
                fg,
                UI_PANEL,
            );
        }
    }

    pub(in crate::game) fn draw_too_small(&self, fb: &mut Screen) {
        let n = fb.pw * fb.ph;
        fb.cur[..n].fill(UI_BG);
        let msg = format!(
            "Terminal too small - need at least 40x10 cells (have {}x{})",
            fb.cols, fb.rows
        );
        fb.text(
            fb.rows / 2,
            (fb.cols.saturating_sub(msg.len())) / 2,
            &msg,
            UI_GOLD,
            UI_BG,
        );
        let hint = "Resize the window or press Ctrl+C to quit";
        fb.text(
            fb.rows / 2 + 1,
            fb.cols.saturating_sub(hint.len()) / 2,
            hint,
            UI_DIM,
            UI_BG,
        );
        self.draw_nav_bar(fb, None);
    }

    fn draw_cloud_shadows(&self, fb: &mut Screen, clip: Clip) {
        for &(cx, cy, s) in &self.cloud {
            ellipse_shade(
                fb,
                self.ox + cx as i32,
                self.oy + cy as i32,
                (34.0 * s) as i32,
                (13.0 * s) as i32,
                0.93,
                clip,
            );
            ellipse_shade(
                fb,
                self.ox + cx as i32,
                self.oy + cy as i32,
                (26.0 * s) as i32,
                (9.0 * s) as i32,
                0.90,
                clip,
            );
        }
    }

    pub(in crate::game) fn draw_battle(&mut self, fb: &mut Screen, sprites: &mut SpriteMap) {
        if self.background_dirty {
            self.build_backgrounds(self.viewport_cols, self.viewport_rows);
            self.background_dirty = false;
        }
        // copy background
        let bg = if self.night {
            &self.bg_night
        } else {
            &self.bg_day
        };
        fb.cur.copy_from_slice(bg);

        let clip = self.clip;
        let ox = self.ox;
        let oy = self.oy;
        let t = self.t;
        let night = self.night;
        let geometry = self.hub_geometry();
        let hub_bounds = if self.scene == Scene::Hub {
            geometry.bounds
        } else {
            None
        };
        let mut lights = std::mem::take(&mut self.draw_lights);
        lights.clear();

        let scale = fb.coord_scale;
        // Follow the background's sampling grid as the camera moves. Only the
        // wet channels catch the traveling red pulse, beneath all scenery.
        let blood_glint = if night { 0xa14756 } else { 0xb34c3e };
        for &(wx, wy, phase) in &self.spawn_blood {
            let (x, y) = (ox + wx, oy + wy);
            if x.rem_euclid(scale) == 0 && y.rem_euclid(scale) == 0 && clip.contains(x, y) {
                let pulse = (t * 1.55 - phase).cos().max(0.0).powi(3);
                put_blended(fb, x, y, blood_glint, pulse * 0.72, clip);
            }
        }
        for &(tx, ty) in self.world.towers.keys() {
            if self.world.plaza.contains(&(tx, ty)) || self.world.courtyard.contains(&(tx, ty)) {
                continue;
            }
            let base_x = self.tile_left_on_grid(tx, scale);
            let base_y = oy + ty * TILE;
            if base_x >= clip.x1
                || base_y >= clip.y1
                || base_x + TILE <= clip.x0
                || base_y + TILE <= clip.y0
            {
                continue;
            }
            let sample_x = (tx * TILE + TILE / 2) as usize;
            let sample_y = (ty * TILE + TILE / 2) as usize;
            let ground = self.terrain[sample_y * self.world.pw as usize + sample_x];
            let local_color = self.night_c(ground);
            for dy in (0..TILE).step_by(scale as usize) {
                for dx in (0..TILE).step_by(scale as usize) {
                    let edge = dx.min(TILE - 1 - dx).min(dy.min(TILE - 1 - dy));
                    let opacity = (edge as f32 / 6.0).min(1.0) * 0.55;
                    put_blended(fb, base_x + dx, base_y + dy, local_color, opacity, clip);
                }
            }
        }

        // Ponds
        let shade_ponds = self.scene != Scene::Hub || hub_bounds.is_some();
        for (pond, art) in self.world.ponds.iter().zip(&self.pond_art) {
            self.draw_pond(fb, pond, art, t, clip, Some(&mut *sprites), shade_ponds);
        }

        for (&(tx, ty), tower) in &self.world.towers {
            let left = self.tile_left_on_grid(tx, scale);
            if tower.kind == TowerKind::Catapult {
                // Keep the shadow under the chassis in both recoil poses.
                let width = match tower.level {
                    3.. => 10,
                    2 => 9,
                    _ => 8,
                };
                let center = (left + TILE / 2).div_euclid(scale);
                shade_enemy_shadow(
                    fb,
                    center - width / 2,
                    (oy + (ty + 1) * TILE - 2).div_euclid(scale),
                    width,
                    if night { 0.76 } else { 0.65 },
                    clip,
                );
                continue;
            }
            let brightness = match (tower.kind, night) {
                (TowerKind::Archer, true) => 0.80,
                (TowerKind::Archer, false) => 0.65,
                (_, true) => 0.77,
                (_, false) => 0.60,
            };
            shade_enemy_shadow(
                fb,
                (left + 3).div_euclid(scale),
                (oy + (ty + 1) * TILE - 2).div_euclid(scale),
                (TILE + 1) / scale,
                brightness,
                clip,
            );
        }
        self.draw_spawn_flares(fb, t, clip, ox, oy, night, &mut lights);

        // Blood stains stay on the ground, beneath world sprites. They belong
        // to a battle run and must never leak into the peaceful hub.
        if self.scene != Scene::Hub {
            for splat in &self.blood_splats {
                let dissolve = (splat.age / splat.max_age).clamp(0.0, 1.0);
                let color = splat.color;
                let color = if night { night_tint(color) } else { color };
                for py in 0..splat.size {
                    for px in 0..splat.size {
                        if gore_pixel_visible(splat.x + px, splat.y + py, splat.color, dissolve) {
                            let x = ox + splat.x + px * fb.coord_scale;
                            let y = oy + splat.y + py * fb.coord_scale;
                            rect_fill(
                                fb,
                                x,
                                y,
                                x + fb.coord_scale,
                                y + fb.coord_scale,
                                color,
                                clip,
                            );
                        }
                    }
                }
            }
        }

        // Soft ground shadows keep the hub buildings anchored to the courtyard.
        if self.scene == Scene::Hub {
            if !night {
                self.draw_cloud_shadows(fb, clip);
            }
            self.draw_hub_building_shadows(fb, clip);
            self.draw_hub_ground_light(fb, clip);
            self.draw_hub_selection_motes(fb, clip, MoteLayer::Behind);
        }

        // Y-sorted items
        // 0=decor 1=tower 2=gate 3=enemy 4=defender 5=organ 6=particle
        // 7=wall 8=hub building 9=particle drawn in front at equal depth
        // 10=villager 11=intruder 12=hub sheep 13=hub wool particle
        // 14=hub kikimora 15=hub boar/wolf 16=hub villager
        // 17=hub fountain 18=hub keep
        let mut items = std::mem::take(&mut self.draw_items);
        items.clear();
        let mut n = 0u32;
        let decor_len = self.world.decor.len();
        for i in 0..decor_len {
            items.push((self.world.decor[i].ybase, n, 0, i));
            n += 1;
        }
        for (key, tw) in &self.world.towers {
            items.push((
                tw.ty * TILE + 15,
                n,
                1,
                (key.0 as usize) << 16 | key.1 as usize,
            ));
            n += 1;
        }
        let (cx, cy) = self.world.castle;
        if self.scene != Scene::Hub {
            // The recess sits behind passing sprites. Draw the masonry at wall depth.
            let opening = sprites.get_mut("gate_opening").unwrap();
            let top = oy + (cy + 1) * TILE - opening.h * 2;
            blit_sprite_pixels(
                fb,
                opening.get(0, false, night, false),
                ox + cx * TILE,
                top,
                clip,
                false,
                |c| c,
            );
        }
        items.push((cy * TILE + 15, n, 2, 0));
        n += 1;
        for (index, &(_, wy)) in self.world.walls.iter().enumerate() {
            items.push((wy * TILE + 15, n, 7, index));
            n += 1;
        }
        if self.scene == Scene::Hub {
            for (index, &(_, (_, ty))) in self.world.kingdom_buildings.iter().enumerate() {
                items.push((ty * TILE + 47, n, 8, index));
                n += 1;
            }
            items.push((super::hub::keep_sort_y(), n, 18, 0));
            n += 1;
            items.push((super::hub::fountain_sort_y(), n, 17, 0));
            n += 1;
            for (index, sheep) in self.hub_sheep.sheep.iter().enumerate() {
                items.push((sheep.feet_y(), n, 12, index));
                n += 1;
            }
            for (index, particle) in self.hub_sheep.particles.iter().enumerate() {
                items.push((particle.ground_y as i32, n, 13, index));
                n += 1;
            }
            for (index, kikimora) in self.hub_kikimora.kikimoras.iter().enumerate() {
                items.push((kikimora.feet_y(), n, 14, index));
                n += 1;
            }
            for (index, beast) in self.hub_wild.beasts.iter().enumerate() {
                items.push((beast.feet_y(), n, 15, index));
                n += 1;
            }
            for (index, person) in self.hub_villagers.people.iter().enumerate() {
                items.push((person.feet_y(), n, 16, index));
                n += 1;
            }
        }
        if self.scene != Scene::Hub {
            for (i, enemy) in self.villagers.intruders.iter().enumerate() {
                items.push((enemy.y.round() as i32, n, 11, i));
                n += 1;
            }
            for (i, person) in self.villagers.people.iter().enumerate() {
                if let Some((_, y)) = person.feet() {
                    items.push((y, n, 10, i));
                    n += 1;
                }
            }
            for i in 0..self.enemies.len() {
                items.push((self.enemies[i].y as i32 + 7, n, 3, i));
                n += 1;
            }
            for i in 0..self.defenders.len() {
                items.push((self.defenders[i].y as i32 + 7, n, 4, i));
                n += 1;
            }
            for i in 0..self.organs.len() {
                items.push((self.organs[i].ground_y as i32 + 7, n, 5, i));
                n += 1;
            }
            for (i, particle) in self.parts.iter().enumerate() {
                let kind = if particle.in_front_at_equal_depth {
                    9
                } else {
                    6
                };
                items.push((particle.ground_y as i32, n, kind, i));
                n += 1;
            }
        }
        items.sort_unstable_by_key(|&(y, seq, kind, _)| {
            let layer_priority = match kind {
                5 | 6 => 0,
                9 | 13 => 2,
                _ => 1,
            };
            (y, layer_priority, seq)
        });

        let mut tower_pixels = HashSet::new();
        for (_, _, kind, idx) in &items {
            match kind {
                0 => {
                    let d = &self.world.decor[*idx];
                    let sp = sprites.get_mut(d.name).unwrap();
                    let (spw, sph) = (sp.w, sp.h);
                    let x0 = ox + d.xcenter - spw;
                    let y0 = oy + d.ybase - sph * 2 + 1;
                    if x0 >= clip.x1
                        || y0 >= clip.y1
                        || x0 + spw * scale <= clip.x0
                        || y0 + sph * scale <= clip.y0
                    {
                        continue;
                    }
                    let px = sp.get(0, false, night, false);
                    if !tower_pixels.is_empty() && d.is_tree() {
                        for pixel in px {
                            let x = x0 + pixel.x as i32 * scale;
                            let y = y0 + pixel.y as i32 * scale;
                            if tower_pixels.contains(&(x.div_euclid(scale), y.div_euclid(scale))) {
                                put_blended(fb, x, y, pixel.c, 0.4, clip);
                            } else {
                                put(fb, x, y, pixel.c, clip);
                            }
                        }
                    } else {
                        blit_sprite_pixels(fb, px, x0, y0, clip, false, |color| color);
                    }
                }
                1 => {
                    let key = ((*idx >> 16) as i32, (*idx & 0xffff) as i32);
                    self.draw_tower(fb, sprites, key, &mut lights, &mut tower_pixels);
                }
                2 => {
                    if self.scene == Scene::Hub {
                        // The hub draws a full gatehouse over the wall after
                        // the y-sorted pass so it can cover the wall tiles.
                        continue;
                    }
                    let sp = sprites.get_mut("gate_stone").unwrap();
                    let sph = sp.h * 2;
                    let px = sp.get(0, false, night, false);
                    let x0 = ox + cx * TILE;
                    let y0 = oy + cy * TILE + 15 - sph + 1;
                    blit_sprite_pixels(fb, px, x0, y0, clip, false, |color| color);
                    // torches
                    for tx_ in [3i32, 12] {
                        let fx_ = x0 + tx_;
                        let fy_ = y0 + 8;
                        put(fb, fx_, fy_, self.night_c(0x553a28), clip);
                        let f = (t * 14.0 + tx_ as f32) as i32 % 3;
                        put(fb, fx_, fy_ - 1, 0xfcd487, clip);
                        put(fb, fx_, fy_ - 2, 0xffaf5b, clip);
                        put(fb, fx_ + f - 1, fy_ - 2, 0xf38f43, clip);
                        put(fb, fx_, fy_ - 3 - (f & 1), 0xe37a3e, clip);
                        lights.push(Light {
                            x: fx_,
                            y: fy_ - 2,
                            r: 18 + f,
                            gid: 0,
                            it: 8,
                        });
                    }
                }
                3 => {
                    let i = *idx;
                    self.draw_enemy_at(fb, sprites, i, &mut lights);
                }
                4 => {
                    let i = *idx;
                    self.draw_defender_at(fb, sprites, i);
                }
                5 => {
                    let organ = &self.organs[*idx];
                    let pixels = organ.kind.pixels(organ.enemy_kind);
                    let dissolve = ((organ.maxlife - organ.life) / organ.maxlife).clamp(0.0, 1.0);
                    blit_organ_pixels(
                        fb,
                        pixels,
                        ox + organ.x.round() as i32,
                        oy + organ.y.round() as i32,
                        clip,
                        organ.flip_x,
                        night,
                        dissolve,
                    );
                }
                10 | 11 => {
                    let (name, frame, x, y, flip) = if *kind == 10 {
                        let v = &self.villagers.people[*idx];
                        let Some((x, y)) = v.feet() else { continue };
                        (v.sprite, 0, x + v.recoil.round() as i32, y, v.flip)
                    } else {
                        let e = &self.villagers.intruders[*idx];
                        (
                            e.kind.sprite_name(),
                            e.animation as usize,
                            (e.x + e.lunge()).round() as i32,
                            (e.y - e.lift).round() as i32,
                            e.flip,
                        )
                    };
                    let sp = sprites.get_mut(name).unwrap();
                    let (w, h) = (sp.w, sp.h);
                    let px = sp.get(frame, flip, night, false);
                    blit_sprite_pixels(
                        fb,
                        px,
                        ox + x - w * scale / 2,
                        oy + y - (h - 1) * scale,
                        clip,
                        false,
                        |c| c,
                    );
                }
                6 | 9 => {
                    draw_particle(fb, &self.parts[*idx], clip, ox, oy, night);
                }
                7 => {
                    let (wx, wy) = self.world.walls[*idx];
                    let name = geometry.wall_sprites[*idx];
                    let sp = sprites.get_mut(name).unwrap();
                    let (sprite_w, sprite_h) = (sp.w, sp.h);
                    let px = sp.get(0, false, night, false);
                    let x0 = ox + wx * TILE;
                    // The horizontal reference tile is one pixel taller than
                    // the tile grid and is anchored one pixel above its tile.
                    let y0 = if name == "wall_tower" {
                        oy + wy * TILE + TILE - sprite_h * 2
                    } else if name == "wall_h" {
                        oy + wy * TILE - 1
                    } else {
                        oy + wy * TILE
                    };
                    blit_sprite_pixels(fb, px, x0, y0, clip, false, |color| color);
                    let seed = h2(wx, wy) as usize;
                    if name != "wall_v" && seed % 3 == 0 {
                        let moss = sprites.get_mut("wall_moss").unwrap();
                        // Anchor the patch to the same sprite pixels as the masonry.
                        let offset = (seed >> 8) as i32 % (sprite_w - moss.w + 1);
                        let (mx, my) = (x0 + offset * scale, y0 + (sprite_h - moss.h) * scale);
                        let pixels = moss.get(seed >> 2, seed & 1 != 0, night, false);
                        blit_sprite_pixels(fb, pixels, mx, my, clip, false, |c| c);
                    }
                    if self.scene == Scene::Hub && name == "wall_tower" {
                        let banner = sprites.get_mut("tower_banner").unwrap();
                        let phase = (wx * 31 + wy * 17).unsigned_abs() as usize;
                        let frame = ((t * 4.0) as usize + phase) % banner.nframes;
                        let pixels = banner.get(frame, false, night, false);
                        blit_sprite_pixels(fb, pixels, x0 + 2, y0 + 16, clip, false, |c| c);
                    }
                }
                8 => {
                    let (building, (tx, ty)) = self.world.kingdom_buildings[*idx];
                    self.draw_building_pixels(fb, building, tx, ty, clip);
                }
                12 => {
                    self.draw_hub_sheep_at(fb, sprites, *idx);
                }
                13 => {
                    draw_particle(fb, &self.hub_sheep.particles[*idx], clip, ox, oy, night);
                }
                14 => {
                    self.draw_hub_kikimora_at(fb, sprites, *idx);
                }
                15 => {
                    self.draw_hub_wild_at(fb, sprites, *idx);
                }
                16 => {
                    self.draw_hub_villager_at(fb, sprites, *idx);
                }
                17 => {
                    self.draw_hub_fountain(fb, clip);
                }
                18 => {
                    self.draw_hub_keep(fb, clip);
                }
                _ => {}
            }
        }
        self.draw_items = items;

        if self.scene == Scene::Hub {
            self.draw_hub_gatehouse(fb, sprites, clip);
        } else if !night {
            self.draw_cloud_shadows(fb, clip);
        }

        // Lighting (night)
        if night {
            for light in &lights {
                let mask = self
                    .glow_cache
                    .entry((light.r, light.it))
                    .or_insert_with(|| GlowMask::new(light.r, light.it));
                apply_light(fb, clip, light.x, light.y, mask, light.gid);
            }
            self.draw_fireflies(fb, clip);
        }
        self.draw_lights = lights;

        match self.scene {
            Scene::Hub => {
                if let Some(bounds) = hub_bounds {
                    self.draw_hub_darkness(fb, clip, bounds);
                }
            }
            _ => self.draw_battle_darkness(fb, clip),
        }

        // Foreground selection motes are drawn after the night lighting pass so they keep
        // their warm glow instead of being tinted by the surrounding dark.
        if self.scene == Scene::Hub {
            self.draw_hub_selection_motes(fb, clip, MoteLayer::Front);
        }

        if self.scene != Scene::Hub {
            // Projectiles
            for p in &self.projs {
                Self::draw_proj_static(fb, p, clip, ox, oy, night);
            }

            // FX
            for f in &self.fx {
                Self::draw_fx_static(fb, f, clip, ox, oy, self.oy, night, &mut self.glow_cache);
            }

            self.draw_cursor(fb, sprites);
        }
    }

    /// Draw the portal flare that opens while a boss-tier enemy is emerging.
    /// Idle spawn points stay quiet; their charred ground, blood, and bones
    /// are baked into the terrain instead.
    pub(in crate::game) fn draw_spawn_flares(
        &self,
        fb: &mut Screen,
        t: f32,
        clip: Clip,
        ox: i32,
        oy: i32,
        night: bool,
        lights: &mut Vec<Light>,
    ) {
        for e in &self.enemies {
            if !(e.alive && e.emerge < 1.0 && e.kind.has_ritual_spawn()) {
                continue;
            }
            let Some(route) = self.world.routes.get(e.route) else {
                continue;
            };
            let (sx, sy) = route.spawn;
            let cx = ox + sx * TILE + TILE / 2;
            let cy = oy + sy * TILE + TILE / 2;
            let charge = (1.0 - e.emerge).clamp(0.0, 1.0);
            let breathe = 0.5 + 0.5 * (t * 7.0).sin();
            ellipse_glow(
                fb,
                cx,
                cy,
                (15.0 + charge * 5.0) as i32,
                (7.0 + charge * 2.0) as i32,
                RIFT_PULSE,
                0.10 + charge * 0.20,
                clip,
            );
            ellipse_blended(
                fb,
                cx,
                cy,
                8.0 + charge * 4.0,
                4.0 + charge * 2.0,
                RIFT_RITUAL,
                0.30 + charge * 0.35,
                clip,
                true,
            );

            if night {
                lights.push(Light {
                    x: cx,
                    y: cy,
                    r: 18 + (breathe * 6.0) as i32,
                    gid: 1,
                    it: 8 + (charge * 6.0) as u32,
                });
                lights.push(Light {
                    x: cx,
                    y: cy,
                    r: 10,
                    gid: 3,
                    it: 4 + (charge * 3.0) as u32,
                });
            }
        }
    }

    pub(in crate::game) fn draw_pond(
        &self,
        fb: &mut Screen,
        pond: &crate::world::Pond,
        art: &super::pond::PondArt,
        t: f32,
        clip: Clip,
        mut sprites: Option<&mut SpriteMap>,
        shade_pond: bool,
    ) {
        let (min_x, min_y, max_x, max_y) = pond.bounds;

        let scale = fb.coord_scale;
        let x0 = (min_x - POND_PADDING).max(clip.x0.max(0) - self.ox);
        let x1 = (max_x + POND_PADDING + 1).min(clip.x1.min(fb.pw as i32 * scale) - self.ox);
        let y0 = (min_y - POND_PADDING).max(clip.y0.max(0) - self.oy);
        let y1 = (max_y + POND_PADDING + 1).min(clip.y1.min(fb.ph as i32 * scale) - self.oy);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        // Sample the same logical point in each output pixel as the terrain.
        let first_sample = |start: i32, offset: i32| start + (-(start + offset)).rem_euclid(scale);
        let tag = if shade_pond { POND_PIXEL } else { 0 };
        let pond_color = |c| self.night_c(c) | tag;
        let surface_palette = SURFACE_COLORS.map(pond_color);
        let water_palette = &surface_palette[..WATER_COLORS.len()];
        let thresholds: [u32; WATER_COLORS.len() - 1] = std::array::from_fn(|i| {
            color_value(water_palette[i]) + color_value(water_palette[i + 1])
        });
        let blend_water = |fb: &mut Screen, x, y, light: f32, opacity: f32| {
            let (x, y) = (x + self.ox, y + self.oy);
            if !clip.contains(x, y) || x < 0 || y < 0 {
                return;
            }
            let (px, py) = ((x / scale) as usize, (y / scale) as usize);
            if px < fb.pw && py < fb.ph {
                let pixel = &mut fb.cur[py * fb.pw + px];
                let base = color_value(*pixel) as f32;
                let value = (2.0 * (base + (light - base) * opacity)) as u32;
                *pixel = water_palette[thresholds.partition_point(|&threshold| value > threshold)];
            }
        };
        let tick = (t.max(0.0) * 12.0) as u32;
        let water_tick = (t * WATER_HZ) as u32;
        let lap_frame = LapFrame::new(water_tick);
        for y in (first_sample(y0.max(art.top), self.oy)..y1).step_by(scale as usize) {
            let Some(row) = art.rows.get((y - art.top) as usize) else {
                break;
            };
            let row_start = ((y + self.oy) / scale) as usize * fb.pw;
            for span in &row.spans {
                let start = first_sample(x0.max(span.x), self.ox);
                let end = x1.min(span.x + span.pixels.len() as i32);
                if start >= end {
                    continue;
                }
                let source = &span.pixels[(start - span.x) as usize..(end - span.x) as usize];
                let dest = row_start + ((start + self.ox) / scale) as usize;
                let samples = source.iter().step_by(scale as usize);
                for (pixel, &index) in fb.cur[dest..].iter_mut().zip(samples) {
                    *pixel = surface_palette[index as usize];
                }
            }
            for lap in &row.laps {
                let x = lap.x + self.ox;
                if (x0..x1).contains(&lap.x) && x % scale == 0 {
                    if let Some(index) = lap.index(&lap_frame, &art.lap_influences) {
                        fb.cur[row_start + (x / scale) as usize] = water_palette[index as usize];
                    }
                }
            }
        }

        const CREST: [u8; 16] = [4, 3, 2, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3];
        const GUST: [u8; 8] = [2, 2, 3, 4, 4, 3, 2, 2];
        let sheen = color_value(self.night_c(0x93c9cb)) as f32;
        let first = art
            .breeze
            .partition_point(|b| b.y + BreezeRipples::HEIGHT <= y0);
        let last = art.breeze.partition_point(|b| b.y < y1);
        for patch in &art.breeze[first..last] {
            let phase = water_tick.wrapping_add(patch.phase as u32) as usize;
            let gust = GUST[(phase / 6) & 7];
            let left = first_sample(x0.max(patch.x), self.ox);
            let right = x1.min(patch.x + BreezeRipples::WIDTH);
            let top = first_sample(y0.max(patch.y), self.oy);
            let bottom = y1.min(patch.y + BreezeRipples::HEIGHT);
            for y in (top..bottom).step_by(scale as usize) {
                let row = (y - patch.y) * BreezeRipples::WIDTH;
                for x in (left..right).step_by(scale as usize) {
                    let sample = patch.samples[(row + x - patch.x) as usize];
                    let crest = CREST[(phase.wrapping_sub((sample & 15) as usize)) & 15];
                    let steps = ((sample >> 4) * crest * gust + 8) / 16;
                    if steps != 0 {
                        blend_water(fb, x, y, sheen, steps as f32 / 16.0);
                    }
                }
            }
        }

        let highlight = color_value(self.night_c(0xb3e0d9)) as f32;
        let feather = 0.8 + 0.5 * scale as f32;
        for ripple in &art.ripples {
            let age = water_tick.wrapping_add(ripple.phase) % RIPPLE_PERIOD;
            if !(1..RIPPLE_TICKS).contains(&age) {
                continue;
            }
            let progress = age as f32 / RIPPLE_TICKS as f32;
            let radius = 2.0 + (ripple.radius - 2.0) * progress;
            let fade = (age as f32 / 2.0).min(1.0) * (1.0 - progress * progress);
            let reach = (radius + feather * 1.6).ceil() as i32;
            let y_reach = (reach + 1) / 2;
            let left = first_sample(x0.max(ripple.x - reach), self.ox);
            let right = x1.min(ripple.x + reach + 1);
            let top = first_sample(y0.max(ripple.y - y_reach), self.oy);
            let bottom = y1.min(ripple.y + y_reach + 1);
            if left >= right || top >= bottom {
                continue;
            }
            for y in (top..bottom).step_by(scale as usize) {
                let dy = ((y - ripple.y) * 2) as f32;
                for x in (left..right).step_by(scale as usize) {
                    let dx = (x - ripple.x) as f32;
                    let distance = (dx * dx + dy * dy).sqrt();
                    // Compensate for the vertical compression of the ellipse
                    // so the near and far edges survive coarse pixel sampling.
                    let width = feather * (1.0 + 0.6 * dy.abs() / distance.max(1.0));
                    let front = (1.0 - (distance - radius).abs() / width).max(0.0);
                    let echo = if age >= 5 {
                        (1.0 - (distance - radius + 4.0).abs() / width).max(0.0)
                    } else {
                        0.0
                    };
                    // The sky catches one side of the widening ring more strongly.
                    let light = (0.72 - (dx + dy) * 0.22 / radius).clamp(0.3, 1.0);
                    let strength = (front * 0.55 + echo * 0.22) * fade * light;
                    let opacity = (strength * 12.0).round() / 12.0;
                    if opacity > 0.0 && art.is_water(x, y) {
                        blend_water(fb, x, y, highlight, opacity);
                    }
                }
            }
        }
        let paints_water = |x: i32, y: i32| {
            // Keep overlays inside the water both in world space and on the
            // base layer's sampling grid, including at odd camera offsets.
            let sample_x = x - (x + self.ox).rem_euclid(scale);
            let sample_y = y - (y + self.oy).rem_euclid(scale);
            art.is_water(x, y)
                && ((x, y) == (sample_x, sample_y) || art.is_water(sample_x, sample_y))
        };
        // Surface motion distorts the reflected silhouette. Pin its first two
        // rows to the bank and let the outer rows sway by one output pixel.
        let reflection_offset = |y: i32, depth: i32| {
            if depth <= 2 {
                return 0;
            }
            let phase = ((tick / 2) as i32)
                .wrapping_sub(y.wrapping_mul(3))
                .rem_euclid(32);
            match phase {
                3..=13 => scale,
                19..=29 => -scale,
                _ => 0,
            }
        };
        // One gentle loop in ten seconds, staggered by each pad's seed.
        const PAD_DRIFT: [(i32, i32); 8] = [
            (0, 0),
            (1, 0),
            (1, 0),
            (1, -1),
            (0, -1),
            (-1, -1),
            (-1, 0),
            (-1, 0),
        ];
        let pad_palette = PAD_COLORS.map(pond_color);
        for &(map_x, map_y, seed) in &art.pads {
            let texture = &LILY_PADS[seed as usize % LILY_PADS.len()];
            let phase = water_tick.wrapping_add(seed) / 10;
            let (drift_x, drift_y) = PAD_DRIFT[phase as usize % PAD_DRIFT.len()];
            let left = self.ox + map_x + drift_x - texture[0].len() as i32 / 2;
            let top = self.oy + map_y + drift_y - texture.len() as i32 / 2;
            for (dy, row) in texture.iter().enumerate() {
                for (dx, &swatch) in row.iter().enumerate() {
                    if swatch != b'.' {
                        let color = pad_palette[(swatch - b'1') as usize];
                        put(fb, left + dx as i32, top + dy as i32, color, clip);
                    }
                }
            }
        }

        // Scenery & structure reflections (trees, rocks, bushes, walls) on northern shore
        // 1. Walls directly north of the pond
        let wall_tone = color_value(self.night_c(0x8d7e66)) as f32;
        for &(wx, wy) in &art.walls {
            let wall_base_y = (wy + 1) * TILE;
            for dy in 1..=8 {
                let refl_y = wall_base_y + dy - 1;
                let wobble = reflection_offset(refl_y, dy);
                let opacity = (1.0 - dy as f32 / 9.0) * 0.32;
                for dx in 0..TILE {
                    let refl_x = wx * TILE + dx + wobble;
                    if paints_water(refl_x, refl_y) {
                        blend_water(fb, refl_x, refl_y, wall_tone, opacity);
                    }
                }
            }
        }

        // 2. Decor items (trees, rocks, bushes)
        if let Some(ref mut sm) = sprites {
            let tint = color_value(self.night_c(0x376064)) as f32;
            for &index in &art.decor {
                let d = &self.world.decor[index];
                if let Some(sp) = sm.get_mut(d.name) {
                    let (spw, sph) = (sp.w, sp.h);
                    let px = sp.get(0, false, self.night, false);
                    // Sprite pixels are stored in row order. Only the bottom
                    // ten rows contribute to the reflection.
                    let first = px.partition_point(|p| (p.y as i32) < sph - 10);
                    for row in px[first..].chunk_by(|a, b| a.y == b.y) {
                        let depth = 2 * (sph - row[0].y as i32) - 1;
                        let y = d.ybase + depth;
                        if !(y0..y1).contains(&y) {
                            continue;
                        }
                        let left = d.xcenter - spw + reflection_offset(y, depth);
                        let band = if depth % 8 == 5 { 0.48 } else { 1.0 };
                        let opacity = (1.0 - depth as f32 / 22.0).powi(2) * 0.69 * band;
                        for p in row {
                            let x = left + p.x as i32 * 2;
                            if paints_water(x, y) {
                                let tone = color_value(p.c) as f32 * 0.52 + tint * 0.48;
                                blend_water(fb, x, y, tone, opacity);
                            }
                        }
                    }
                }
            }
        }
    }

    fn tile_left_on_grid(&self, tx: i32, scale: i32) -> i32 {
        let x = self.ox + tx * TILE;
        // Terrain samples at multiples of the output scale. Use the first
        // sample inside the tile to anchor its tower and placement preview.
        x + (-x).rem_euclid(scale)
    }

    pub(in crate::game) fn draw_tower(
        &mut self,
        fb: &mut Screen,
        sprites: &mut SpriteMap,
        key: (i32, i32),
        lights: &mut Vec<Light>,
        tower_pixels: &mut HashSet<(i32, i32)>,
    ) {
        let tw = &self.world.towers[&key];
        let kind = tw.kind;
        let tx = tw.tx;
        let ty = tw.ty;
        let recoil = tw.recoil;
        let night = self.night;
        let oy = self.oy;
        let clip = self.clip;

        let sprite_name = kind.sprite_at_level(tw.level);
        let sp = sprites.get_mut(sprite_name).unwrap();
        let (spw, sph) = (sp.w, sp.h * 2);
        let scale = fb.coord_scale;
        let x0 = self.tile_left_on_grid(tx, scale);
        let yb = oy + ty * TILE + 15;
        let frame = match kind {
            TowerKind::Catapult if recoil > 0.06 => 1,
            _ => 0,
        };
        let y0 = yb - sph + 1;
        let px = sp.get(frame, false, night, false);
        let left = x0 + (TILE - spw * 2) / 2;
        tower_pixels.extend(px.iter().filter_map(|p| {
            let x = left + p.x as i32 * scale;
            let y = y0 + p.y as i32 * scale;
            clip.contains(x, y)
                .then_some((x.div_euclid(scale), y.div_euclid(scale)))
        }));
        blit_sprite_pixels(fb, px, left, y0, clip, false, |color| color);

        match kind {
            TowerKind::Barracks => {
                lights.push(Light {
                    x: x0 + 8,
                    y: y0 + 9,
                    r: 10,
                    gid: 0,
                    it: 5,
                });
            }
            TowerKind::Chapel => {
                lights.push(Light {
                    x: x0 + 8,
                    y: yb - 9,
                    r: 16,
                    gid: 2,
                    it: 4,
                });
            }
            TowerKind::Archer => {
                if recoil > 0.12 {
                    put(fb, x0 + 8, y0 + 8, 0xfff5de, clip);
                }
                lights.push(Light {
                    x: x0 + 8,
                    y: yb - 13,
                    r: 13,
                    gid: 0,
                    it: 6,
                });
            }
            TowerKind::Catapult => {
                lights.push(Light {
                    x: x0 + 8,
                    y: yb - 5,
                    r: 11,
                    gid: 0,
                    it: 2,
                });
            }
        }
    }

    fn draw_hub_sheep_at(&self, fb: &mut Screen, sprites: &mut SpriteMap, index: usize) {
        let sheep = &self.hub_sheep.sheep[index];
        let (sprite_name, frame) = sheep.sprite_and_frame();
        let sp = sprites.get_mut(sprite_name).unwrap();
        let scale = fb.coord_scale;
        let spw = sp.w * scale;
        let sph = sp.h * scale;
        let x = self.ox + sheep.x.round() as i32;
        let yb = self.oy + sheep.feet_y();
        let y0 = yb - sph + 1;
        let x0 = x - spw / 2;
        if x0 >= self.clip.x1
            || y0 >= self.clip.y1
            || x0 + spw <= self.clip.x0
            || y0 + sph <= self.clip.y0
        {
            return;
        }
        let shadow_left = x0.div_euclid(scale) + 1;
        let shadow_top = y0.div_euclid(scale) + sp.h - 1;
        let shadow_brightness = 1.0 - 0.30 * if self.night { 0.5 } else { 1.0 };
        shade_enemy_shadow(
            fb,
            shadow_left,
            shadow_top,
            sp.w - 2,
            shadow_brightness,
            self.clip,
        );
        let px = sp.get(frame, sheep.flip, self.night, false);
        blit_sprite_pixels(fb, px, x0, y0, self.clip, false, |color| color);
    }

    fn draw_hub_kikimora_at(&self, fb: &mut Screen, sprites: &mut SpriteMap, index: usize) {
        let kikimora = &self.hub_kikimora.kikimoras[index];
        self.draw_hub_wanderer_at(fb, sprites, "kikimora", kikimora.frame(2), kikimora);
    }

    fn draw_hub_wild_at(&self, fb: &mut Screen, sprites: &mut SpriteMap, index: usize) {
        let beast = &self.hub_wild.beasts[index];
        let kind = self.hub_wild.kind(index);
        self.draw_hub_wanderer_at(
            fb,
            sprites,
            kind.sprite_name(),
            beast.frame(kind.frames()),
            beast,
        );
    }

    fn draw_hub_villager_at(&self, fb: &mut Screen, sprites: &mut SpriteMap, index: usize) {
        let person = &self.hub_villagers.people[index];
        self.draw_hub_wanderer_at(
            fb,
            sprites,
            self.hub_villagers.sprite(index),
            person.frame(1),
            person,
        );
    }

    fn draw_hub_wanderer_at(
        &self,
        fb: &mut Screen,
        sprites: &mut SpriteMap,
        sprite_name: &'static str,
        frame: usize,
        wanderer: &Wanderer,
    ) {
        let sp = sprites.get_mut(sprite_name).unwrap();
        let scale = fb.coord_scale;
        let spw = sp.w * scale;
        let sph = sp.h * scale;
        let x = self.ox + wanderer.x.round() as i32;
        let yb = self.oy + wanderer.feet_y();
        let y0 = yb - sph + 1;
        let x0 = x - spw / 2;
        if x0 >= self.clip.x1
            || y0 >= self.clip.y1
            || x0 + spw <= self.clip.x0
            || y0 + sph <= self.clip.y0
        {
            return;
        }
        let shadow_left = x0.div_euclid(scale) + 1;
        let shadow_top = y0.div_euclid(scale) + sp.h - 1;
        let shadow_brightness = 1.0 - 0.30 * if self.night { 0.5 } else { 1.0 };
        shade_enemy_shadow(
            fb,
            shadow_left,
            shadow_top,
            sp.w - 2,
            shadow_brightness,
            self.clip,
        );
        let px = sp.get(frame, wanderer.flip, self.night, false);
        blit_sprite_pixels(fb, px, x0, y0, self.clip, false, |color| color);
    }

    pub(in crate::game) fn draw_defender_at(
        &self,
        fb: &mut Screen,
        sprites: &mut SpriteMap,
        i: usize,
    ) {
        let defender = &self.defenders[i];
        let sprite_name = match self.world.towers.get(&defender.barracks).map(|t| t.level) {
            Some(1) => "defender_tier_1",
            Some(2) => "defender_tier_2",
            _ => "defender_tier_3",
        };
        let sp = sprites.get_mut(sprite_name).unwrap();

        let mut vx = defender.x;
        let mut vy = defender.y;

        if defender.spawn_time > 0.0 {
            let run_bob = (defender.anim * 3.0).sin().abs() * 2.0;
            vy -= run_bob;
        } else if defender.cheer_timer > 0.0 {
            let hop = (defender.cheer_timer * 18.0).sin().abs() * 2.5;
            vy -= hop;
        } else if defender.attack_timer > 0.0 {
            let dir = if defender.flip { -1.0 } else { 1.0 };
            let lunge = (defender.attack_timer / 0.18 * std::f32::consts::PI).sin() * 3.0;
            vx += dir * lunge;
        } else if defender.block_timer > 0.0 {
            let dir = if defender.flip { 1.0 } else { -1.0 };
            let recoil = (defender.block_timer / 0.16 * std::f32::consts::PI).sin() * 1.5;
            vx += dir * recoil;
        } else {
            let has_approaching_enemy = self.enemies.iter().any(|e| {
                e.alive
                    && e.kind.data().fly == 0.0
                    && (e.x - defender.x).powi(2) + (e.y - defender.y).powi(2) <= 64.0 * 64.0
            });
            if has_approaching_enemy {
                let lean = if defender.flip { -1.0 } else { 1.0 };
                vx += lean;
                let combat_pulse = if (defender.anim * 6.0).sin() > 0.0 {
                    -1.0
                } else {
                    0.0
                };
                vy += combat_pulse;
            } else {
                let breath = if (defender.anim * 2.4).sin() > 0.65 {
                    -1.0
                } else {
                    0.0
                };
                vy += breath;
            }
        }

        let is_flashing = defender.block_timer > 0.08 || defender.attack_timer > 0.14;
        let (spw, sph) = (sp.w, sp.h * 2);
        let px = sp.get(0, defender.flip, self.night, is_flashing);
        let x = self.ox + vx.round() as i32;
        let yb = self.oy + vy.round() as i32 + 5;
        let y0 = yb - sph + 1;
        blit_sprite_pixels(fb, px, x - spw, y0, self.clip, false, |color| color);
    }

    pub(in crate::game) fn draw_enemy_at(
        &self,
        fb: &mut Screen,
        sprites: &mut SpriteMap,
        i: usize,
        lights: &mut Vec<Light>,
    ) {
        let e = &self.enemies[i];
        let night = self.night;
        let ox = self.ox;
        let oy = self.oy;
        let clip = self.clip;

        let sp = sprites.get_mut(e.kind.sprite_name()).unwrap();
        let spw = sp.w * 2;
        let sph = sp.h * 2;
        let lift = e.lift.round() as i32;
        let x = ox + e.x as i32;
        let is_grounded = e.kind.data().fly == 0.0;
        let ground_offset = 3 * i32::from(is_grounded);
        let yb = oy + e.y as i32 + 5 - ground_offset;
        let scale = fb.coord_scale;
        let emerge = e.emerge.clamp(0.0, 1.0);
        let rise = if e.kind.has_ritual_spawn() { 5.0 } else { 2.0 };
        let emerge_rise = ((1.0 - emerge) * rise).round() as i32;
        // Extra shadow width on each side, in output pixels. Add a match arm
        // here to widen another species (e.g. Wolf gets a broader silhouette).
        let shadow_grow = match e.kind {
            EnemyKind::Wolf => 1,
            _ => 0,
        };
        let shadow_left = (x - spw / 2).div_euclid(scale) + 1 - shadow_grow;
        let shadow_top = if is_grounded {
            let sprite_bottom = (yb - sph + 1 - lift).div_euclid(scale) + sp.h - 1;
            // Start on the sprite's last row: the body hides the leading edge
            // while the two lower rows read as a soft contact shadow.
            sprite_bottom
        } else {
            (yb - 2).div_euclid(scale) - 1
        };
        let shadow_opacity = (if lift > 0 { 0.3 } else { 0.38 }) * (0.2 + 0.8 * emerge);
        let shadow_brightness = 1.0 - shadow_opacity * if night { 0.5 } else { 1.0 };
        shade_enemy_shadow(
            fb,
            shadow_left,
            shadow_top,
            sp.w - 2 + shadow_grow * 2,
            shadow_brightness,
            clip,
        );

        let frame = e.anim as usize % sp.nframes;
        let is_flashing = e.flash > 0.0;
        let px = sp.get(frame, e.flip, night, false);
        let hp_fraction = e.hp / e.maxhp;
        let y0 = yb - sph + 1 - lift + emerge_rise;
        let emerge_shadow = 0x2b2038;
        let emerge_tint = |color: u32| mix_colors(color, emerge_shadow, (1.0 - emerge) * 0.78);
        let slow_tint = |color: u32| {
            if e.slow_timer > 0.0 {
                mix_colors(color, 0x94d7ea, 0.22)
            } else {
                color
            }
        };
        if emerge < 1.0 {
            let x = x - spw / 2;
            if is_flashing {
                blit_sprite_pixels_emerging(fb, px, x, y0, clip, e.id, emerge, |color| {
                    emerge_tint(slow_tint(enemy_damage_tint(color)))
                });
            } else if hp_fraction < 1.0 {
                blit_sprite_pixels_emerging(fb, px, x, y0, clip, e.id, emerge, |color| {
                    emerge_tint(slow_tint(enemy_health_tint(color, hp_fraction)))
                });
            } else {
                blit_sprite_pixels_emerging(fb, px, x, y0, clip, e.id, emerge, |color| {
                    emerge_tint(slow_tint(color))
                });
            }
        } else if is_flashing {
            blit_sprite_pixels(fb, px, x - spw / 2, y0, clip, false, |color| {
                slow_tint(enemy_damage_tint(color))
            });
        } else if hp_fraction < 1.0 {
            blit_sprite_pixels(fb, px, x - spw / 2, y0, clip, false, |color| {
                slow_tint(enemy_health_tint(color, hp_fraction))
            });
        } else {
            blit_sprite_pixels(fb, px, x - spw / 2, y0, clip, false, slow_tint);
        }

        match e.kind {
            EnemyKind::Drake => lights.push(Light {
                x,
                y: y0 + 7,
                r: 16,
                gid: 3,
                it: 6,
            }),
            EnemyKind::Banshee => lights.push(Light {
                x,
                y: y0 + 8,
                r: 13,
                gid: 5,
                it: 5,
            }),
            _ => {}
        }
    }

    pub(in crate::game) fn draw_health_bars(&self, fb: &mut Screen, sprites: &mut SpriteMap) {
        const BAR_WIDTH: i32 = 8;
        let clip = self.clip.sampled(2, 2);
        let cells = self.clip.sampled(2, 4);
        for e in &self.enemies {
            if e.hp >= e.maxhp {
                continue;
            }

            let sp = sprites.get_mut(e.kind.sprite_name()).unwrap();
            let lift = e.lift.round() as i32;
            let sprite_top = (self.oy + e.y as i32 + 7 - sp.h * 2 + 1 - lift).div_euclid(2);
            let center_x = (self.ox + e.x as i32).div_euclid(2);
            let bar_y = (sprite_top - 2).div_euclid(2) * 2;
            let bar_pixel_y = bar_y + 1;
            let bar_x = center_x - BAR_WIDTH / 2;
            let frac = (e.hp / e.maxhp).clamp(0.0, 1.0);
            let color = if frac > 0.5 {
                0xb0d16e
            } else if frac > 0.25 {
                0xefc75f
            } else {
                0xf07b63
            };

            rect_fill(
                fb,
                bar_x,
                bar_pixel_y,
                bar_x + BAR_WIDTH,
                bar_pixel_y + 1,
                UI_BG,
                clip,
            );
            rect_fill(
                fb,
                bar_x,
                bar_pixel_y,
                bar_x + (BAR_WIDTH as f32 * frac).max(1.0) as i32,
                bar_pixel_y + 1,
                color,
                clip,
            );
            if self.show_enemy_hp {
                let hp = (e.hp.ceil() as i32).to_string();
                let hp = &hp[..hp.len().min(BAR_WIDTH as usize)];
                let text_x = bar_x + (BAR_WIDTH - hp.len() as i32) / 2;
                fb.text_clipped(bar_y / 2, text_x, hp, color, UI_BG, cells);
            }
        }
        for defender in &self.defenders {
            let (barracks_x, barracks_y) = defender.barracks;
            let center_x = (self.ox + barracks_x * TILE + TILE / 2).div_euclid(2);
            let bar_y = (self.oy + barracks_y * TILE + TILE / 2)
                .div_euclid(2)
                .div_euclid(2)
                * 2;
            let bar_pixel_y = bar_y + 1;
            let bar_x = center_x - BAR_WIDTH / 2;
            let frac = (defender.hp / defender.max_hp).clamp(0.0, 1.0);
            rect_fill(
                fb,
                bar_x,
                bar_pixel_y,
                bar_x + BAR_WIDTH,
                bar_pixel_y + 1,
                UI_BG,
                clip,
            );
            rect_fill(
                fb,
                bar_x,
                bar_pixel_y,
                bar_x + (BAR_WIDTH as f32 * frac).max(1.0) as i32,
                bar_pixel_y + 1,
                0x7cb8dc,
                clip,
            );
            if self.show_enemy_hp {
                let hp = (defender.hp.ceil() as i32).to_string();
                let hp = &hp[..hp.len().min(BAR_WIDTH as usize)];
                let text_x = bar_x + (BAR_WIDTH - hp.len() as i32) / 2;
                fb.text_clipped(bar_y / 2, text_x, hp, 0x7cb8dc, UI_BG, cells);
            }
        }
    }

    pub(in crate::game) fn draw_float_labels(&self, fb: &mut Screen) {
        for f in &self.floats {
            let x = self.ox + f.x as i32;
            let y = self.oy + f.y as i32;
            let row = y.div_euclid(4);
            let col = x.div_euclid(2);
            if y < self.clip.y0 || y >= self.clip.y1 {
                continue;
            }

            let a = f.life / f.maxlife;
            let color = if a > 0.3 {
                f.color
            } else {
                mix_colors(f.color, 0x3b3e37, 0.5)
            };
            for (offset, ch) in f.text.chars().enumerate() {
                let char_col = col + offset as i32;
                let logical_x = char_col * 2;
                if self.clip.contains(logical_x, y) && (char_col as usize) < fb.pw {
                    let row = row as usize;
                    let col = char_col as usize;
                    let top = fb.cur[(row * 2) * fb.pw + col];
                    let bottom = fb.cur[(row * 2 + 1) * fb.pw + col];
                    let background =
                        mix_colors(mix_colors(top, bottom, 0.5), 0x000000, f.background_opacity);
                    fb.text_bold(row, col, ch.encode_utf8(&mut [0; 4]), color, background);
                }
            }
        }
    }

    pub(in crate::game) fn draw_proj_static(
        fb: &mut Screen,
        p: &Projectile,
        clip: Clip,
        ox: i32,
        oy: i32,
        night: bool,
    ) {
        match p {
            Projectile::Arrow { x, y, dx, dy, .. } => {
                let (px, py) = (ox + *x as i32, oy + *y as i32);
                for i in 0..5i32 {
                    let c = if i == 0 {
                        0xd5c8ae
                    } else if i < 4 {
                        0xbd8b57
                    } else {
                        0xf9ecd1
                    };
                    put(
                        fb,
                        (px as f32 - dx * i as f32).round() as i32,
                        (py as f32 - dy * i as f32).round() as i32,
                        c,
                        clip,
                    );
                }
            }
            Projectile::Boulder { x, y, h, .. } => {
                let (px, py) = (ox + *x as i32, oy + *y as i32);
                let hh = *h as i32;
                ellipse_shade(fb, px, py, 3, 1, 0.55, clip);
                let (bx, by) = (px, py - hh);
                for &(ddx, ddy, c) in &[
                    (-1i32, -2i32, 0xa09884u32),
                    (0, -2, 0xc2b49a),
                    (1, -2, 0xa09884),
                    (-2, -1, 0x867962),
                    (-1, -1, 0xd5c8ae),
                    (0, -1, 0xc2b49a),
                    (1, -1, 0xa09884),
                    (2, -1, 0x73746c),
                    (-2, 0, 0x867962),
                    (-1, 0, 0xa09884),
                    (0, 0, 0x867962),
                    (1, 0, 0x73746c),
                    (2, 0, 0x444b4b),
                    (-1, 1, 0x73746c),
                    (0, 1, 0x444b4b),
                    (1, 1, 0x444b4b),
                ] {
                    put(
                        fb,
                        bx + ddx,
                        by + ddy,
                        if night {
                            crate::sprites::night_tint(c)
                        } else {
                            c
                        },
                        clip,
                    );
                }
            }
        }
    }

    pub(in crate::game) fn draw_fx_static(
        fb: &mut Screen,
        f: &Fx,
        clip: Clip,
        ox: i32,
        oy: i32,
        game_oy: i32,
        night: bool,
        glow_cache: &mut GlowCache,
    ) {
        match f {
            Fx::Ring {
                x,
                y,
                r0,
                r1,
                ry_scale,
                cols,
                life,
                age,
            } => {
                let a = age / life;
                let r = r0 + (r1 - r0) * (1.0 - (1.0 - a).powi(2));
                let ci = (a * cols.len() as f32) as usize;
                let c = cols[ci.min(cols.len() - 1)];
                ellipse(
                    fb,
                    ox + *x as i32,
                    oy + *y as i32,
                    r,
                    r * ry_scale,
                    c,
                    clip,
                    a > 0.6,
                );
            }
            Fx::Pillar {
                x,
                y,
                cols,
                life,
                age,
            } => {
                let a = age / life;
                let wdt = (4.0 * (1.0 - a)) as i32 + 1;
                let xx = ox + *x as i32;
                let yy = oy + *y as i32;
                let top = game_oy.max(0);
                for ddx in -wdt..=wdt {
                    let c = if ddx.abs() == wdt {
                        cols[0]
                    } else if ddx.abs() >= wdt - 1 {
                        cols[1]
                    } else {
                        cols[2]
                    };
                    for yv in top..yy {
                        if (ddx + yv) & 1 != 0 && ddx.abs() == wdt {
                            continue;
                        }
                        put(fb, xx + ddx, yv, c, clip);
                    }
                }
                circle(fb, xx, yy, 2.0 + 8.0 * a, cols[0], clip, false);
                if night {
                    let mask = glow_cache
                        .entry((16, 8))
                        .or_insert_with(|| GlowMask::new(16, 8));
                    apply_light(fb, clip, xx, yy, mask, 2);
                }
            }
        }
    }

    pub(in crate::game) fn draw_cursor(&mut self, fb: &mut Screen, sprites: &mut SpriteMap) {
        let (tx, ty) = self.cursor;
        if tx < 0 || ty < 0 || tx >= self.world.tw || ty >= self.world.th {
            return;
        }
        let tile = (tx, ty);
        let ox = self.ox;
        let oy = self.oy;
        let clip = self.clip;
        let k = TORDER[self.sel];
        let d = k.data();
        let ok = self.buildable(tile, k);
        let affordable = self.gold >= d.cost;
        let observing = self.observing;
        let denied = !observing && ok && !affordable && self.placement_flash_active();
        let col = if observing {
            TOWER_HOVER_RANGE
        } else if denied {
            UI_RED
        } else {
            placement_color(ok, affordable)
        };
        let x0 = self.tile_left_on_grid(tx, fb.coord_scale);
        let y0 = oy + ty * TILE;
        let range_fade = self.range_opacity();

        // Observation overlay: the chosen tower keeps its range visible and
        // marks the enemy it would fire at.
        if observing {
            if let Some(key) = self.observed_tower {
                if let Some(tw) = self.world.towers.get(&key) {
                    let range = tw.range_px();
                    if range > 0.0 {
                        ellipse_blended(
                            fb,
                            ox + key.0 * TILE + 8,
                            oy + key.1 * TILE + 8,
                            range,
                            range * GROUND_VERTICAL_RATIO,
                            TOWER_HOVER_RANGE,
                            0.5,
                            clip,
                            true,
                        );
                    }
                }
                if let Some(enemy_idx) = self.tower_target(key) {
                    let (ax, ay) = self.enemies[enemy_idx].aim();
                    draw_spawn_marker(fb, ox + ax as i32, oy + ay as i32, TARGET_MARKER, 0.9, clip);
                }
            }
        }

        let observed_here = observing && self.observed_tower == Some(tile);
        if let Some(tw) = self.world.towers.get(&tile) {
            let range = tw.range_px();
            if !observed_here && range > 0.0 && range_fade > 0.0 {
                ellipse_blended(
                    fb,
                    x0 + 8,
                    y0 + 8,
                    range,
                    range * GROUND_VERTICAL_RATIO,
                    TOWER_HOVER_RANGE,
                    0.5 * range_fade,
                    clip,
                    true,
                );
            }
        } else if ok && !observing {
            let sp = sprites.get_mut(k.sprite_name()).unwrap();
            let (spw, sph) = (sp.w, sp.h * 2);
            let night = self.night;
            let px = sp.get(0, false, night, false);
            blit_sprite_pixels_blended(
                fb,
                px,
                x0 + (TILE - spw * 2) / 2,
                y0 + 15 - sph + 1,
                clip,
                GHOST_OPACITY,
                |color| {
                    if denied {
                        UI_RED
                    } else {
                        tower_ghost_tint(color, affordable)
                    }
                },
            );
            if d.rng > 0.0 && range_fade > 0.0 {
                let range = self.new_tower_for_tile(k, tile).range_px();
                ellipse_blended(
                    fb,
                    x0 + 8,
                    y0 + 8,
                    range,
                    range * GROUND_VERTICAL_RATIO,
                    col,
                    0.5 * range_fade,
                    clip,
                    true,
                );
            }
        }
        if k == TowerKind::Barracks && ok && !observing {
            if let Some((path_x, path_y)) = self.world.closest_path_tile(tile) {
                let blocked = self.barracks_spawn_tile_occupied((path_x, path_y));
                let marker_color = if blocked { PLACEMENT_BLOCKED } else { col };
                let marker_opacity = if blocked { 1.0 } else { 0.5 };
                draw_spawn_marker(
                    fb,
                    ox + path_x * TILE + TILE / 2,
                    oy + path_y * TILE + TILE / 2,
                    marker_color,
                    marker_opacity,
                    clip,
                );
            }
        }
    }

    pub(in crate::game) fn draw_cursor_frame(&self, fb: &mut Screen) {
        let (tx, ty) = self.cursor;
        if tx < 0 || ty < 0 || tx >= self.world.tw || ty >= self.world.th {
            return;
        }

        let tile = (tx, ty);
        let kind = TORDER[self.sel];
        let d = kind.data();
        let ok = self.buildable(tile, kind);
        let affordable = self.gold >= d.cost;
        let denied = !self.observing && ok && !affordable && self.placement_flash_active();
        let (col, opacity) = if self.observing {
            (TOWER_HOVER_RANGE, 0.75)
        } else if denied {
            (UI_RED, 1.0)
        } else {
            (placement_color(ok, affordable), 1.0)
        };
        let x0 = (self.ox + tx * TILE + 1).div_euclid(2);
        let y0 = (self.oy + ty * TILE + 1).div_euclid(2);
        let x1 = x0 + TILE / 2 - 1;
        let y1 = y0 + TILE / 2 - 1;
        let clip = self.clip;
        let screen_clip = Clip::full(fb.pw, fb.ph);
        for &(bx, by, sx, sy) in &[
            (x0, y0, 1, 1),
            (x1, y0, -1, 1),
            (x0, y1, 1, -1),
            (x1, y1, -1, -1),
        ] {
            for i in 0..2i32 {
                let top_x = bx + sx * i;
                let side_y = by + sy * i;
                if clip.contains(top_x * 2, by * 2) {
                    put_blended(fb, top_x, by, col, opacity, screen_clip);
                }
                if clip.contains(bx * 2, side_y * 2) && i > 0 {
                    put_blended(fb, bx, side_y, col, opacity, screen_clip);
                }
            }
        }
    }
}
