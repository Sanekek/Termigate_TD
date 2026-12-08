//! The courtyard's carved stone cascade, drawn over the paved plaza.

use crate::data::TILE;
use crate::game::Game;
use crate::gfx::*;
use crate::sprites::night_tint;

// The three-by-two paved fountain site in levels/kingdom1.txt.
const FOUNTAIN_TILE: (i32, i32) = (31, 18);

const CENTER: (i32, i32) = (
    (FOUNTAIN_TILE.0 * TILE) + 3 * TILE / 2,
    (FOUNTAIN_TILE.1 + 1) * TILE,
);

/// The paved site the fountain itself covers.
pub(super) fn fountain_covers((tx, ty): (i32, i32)) -> bool {
    (FOUNTAIN_TILE.0..FOUNTAIN_TILE.0 + 3).contains(&tx)
        && (FOUNTAIN_TILE.1..FOUNTAIN_TILE.1 + 2).contains(&ty)
}

/// Depth of the fountain's front coping in world pixels. It is y-sorted with
/// the sprites so villagers walking below it stay visible.
pub(in crate::game) fn fountain_sort_y() -> i32 {
    (FOUNTAIN_TILE.1 + 2) * TILE + 2
}

impl Game {
    pub fn frame_startup_fountain(&mut self, cols: usize, rows: usize) {
        self.camera = (CENTER.0 - cols as i32, CENTER.1 - (2 * rows as i32 - 6));
        self.layout(cols, rows);
    }

    pub fn fountain_position(&self) -> (i32, i32) {
        (self.ox + CENTER.0, self.oy + CENTER.1)
    }

    pub(in crate::game) fn draw_hub_fountain(&self, fb: &mut Screen, clip: Clip) {
        let left = self.ox + FOUNTAIN_TILE.0 * TILE - 2;
        let right = left + 3 * TILE + 4;
        let top = self.oy + FOUNTAIN_TILE.1 * TILE - 2;
        let bottom = top + 2 * TILE + 4;
        let clip = Clip {
            x0: clip.x0.max(left),
            x1: clip.x1.min(right),
            y0: clip.y0.max(top),
            y1: clip.y1.min(bottom),
        };
        if clip.x0 >= clip.x1 || clip.y0 >= clip.y1 {
            return;
        }

        let stone = |color| if self.night { night_tint(color) } else { color };
        let water = |day, night| if self.night { night } else { day };
        let (cx, cy) = self.fountain_position();
        let rx = (right - left) / 2 - 2;
        let ry = (bottom - top) / 2 - 5;
        let bevel = (ry / 2).clamp(2, 7);
        let edge = stone(0x786652);
        let face = stone(0xa38a6e);
        let cap = stone(0xd5c1a0);
        let light = stone(0xeddaba);

        // Offset the front masonry below the coping to show the basin's height.
        for (offset, color) in [(5, edge), (4, face), (1, edge), (-1, cap)] {
            for dy in -ry..=ry {
                let half = octagon_half_width(rx, ry, bevel, dy);
                rect_fill(
                    fb,
                    cx - half,
                    cy + dy + offset,
                    cx + half + 1,
                    cy + dy + offset + 1,
                    color,
                    clip,
                );
            }
        }

        let pool_rx = rx - 3;
        let pool_ry = ry - 2;
        let pool_bevel = (bevel - 1).max(1);
        let lip = water(0x286573, 0x243e52);
        let deep = water(0x317d89, 0x255368);
        for dy in -ry..=0 {
            let half = octagon_half_width(rx, ry, bevel, dy);
            let width = if dy == -ry { half } else { 1 };
            rect_fill(
                fb,
                cx - half,
                cy + dy - 1,
                cx - half + width,
                cy + dy,
                light,
                clip,
            );
        }
        for dy in -ry..=ry {
            let half = octagon_half_width(rx, ry, bevel, dy);
            put(fb, cx + half, cy + dy - 1, face, clip);
        }
        for dy in -pool_ry..=pool_ry {
            let half = octagon_half_width(pool_rx, pool_ry, pool_bevel, dy);
            let y = cy + dy;
            rect_fill(fb, cx - half, y, cx + half + 1, y + 1, lip, clip);
            if dy.abs() < pool_ry {
                let color = if dy <= -pool_ry + 2 {
                    water(0x296676, 0x25485e)
                } else {
                    deep
                };
                rect_fill(fb, cx - half + 1, y, cx + half, y + 1, color, clip);
            }
        }

        let crest = water(0x75c3bb, 0x538e9e);
        for (dx, dy, rate, phase_offset) in [
            (-17, -6, 1.15, 0.6),
            (-18, 0, 1.40, 2.2),
            (16, -3, 1.05, 4.1),
            (11, 9, 1.25, 5.4),
        ] {
            let phase = self.t * rate + phase_offset;
            let drift = (phase.cos() * 1.5).round() as i32;
            let pulse = (phase.sin() + 1.0) * 0.5;
            let opacity = if self.night {
                0.09 + 0.17 * pulse
            } else {
                0.12 + 0.20 * pulse
            };
            let y = cy + dy;
            let half = octagon_half_width(pool_rx, pool_ry, pool_bevel, dy);
            for offset in [0, 1, 3, 4] {
                let x = dx + drift + offset;
                if dy.abs() < pool_ry && x.abs() < half {
                    put_blended(fb, cx + x, y, crest, opacity, clip);
                    if !self.night && dx < 0 && offset == 1 && pulse > 0.85 {
                        let gleam = (pulse - 0.85) * 1.6;
                        put_blended(fb, cx + x, y, 0xe1e6b8, gleam, clip);
                    }
                }
            }
        }

        let cascade_y = cy - 2;
        let bowl_y = cascade_y - 5;
        let surface = water(0x4c9e9a, 0x386e83);
        let flow = water(0x82d0c4, 0x6ab5c5);
        let foam = water(0xd8f1db, 0xb6e0e5);
        let ripple_color = water(0x48908f, 0x356981);

        // Offset the submerged shadow toward the shaded side of the pedestal.
        ellipse_fill(fb, cx + 2, cascade_y + 6, 8, 2, lip, clip);
        ellipse_fill(fb, cx, cascade_y + 5, 5, 2, edge, clip);
        ellipse_fill(fb, cx, cascade_y + 4, 5, 1, cap, clip);
        rect_fill(fb, cx - 2, bowl_y + 3, cx + 3, cascade_y + 5, face, clip);
        rect_fill(fb, cx - 2, bowl_y + 3, cx, cascade_y + 5, cap, clip);

        // Stack the carved underside behind the projecting oval lip.
        ellipse_fill(fb, cx, bowl_y + 3, 4, 2, edge, clip);
        ellipse_fill(fb, cx, bowl_y + 2, 7, 2, face, clip);
        ellipse_fill(fb, cx, bowl_y + 1, 9, 2, cap, clip);
        ellipse_fill(fb, cx, bowl_y, 9, 2, light, clip);
        ellipse_fill(fb, cx, bowl_y - 1, 7, 1, surface, clip);
        rect_fill(fb, cx - 4, bowl_y - 1, cx, bowl_y, flow, clip);

        let landing_y = cascade_y + 6;
        for (side, offset) in [(-1, 0.0), (1, 0.45)] {
            let phase = (self.t * 1.6 + offset).rem_euclid(1.0);
            let landing_x = cx + side * 12;
            let radius = 3 + (phase * 3.0) as i32;
            // Leave gaps between the tips and the near arc of the ripple.
            for dir in [-1, 1] {
                put(fb, landing_x + dir * radius, landing_y, ripple_color, clip);
            }
            rect_fill(
                fb,
                landing_x - radius + 2,
                landing_y + 2,
                landing_x + radius - 1,
                landing_y + 3,
                ripple_color,
                clip,
            );

            let fall = landing_y - bowl_y;
            let streak = (phase * fall as f32) as i32;
            for dy in 0..=fall {
                // The spill travels outward fastest at the lip, then drops vertically.
                let remaining = fall - dy;
                let reach = 12 - (5 * remaining * remaining + fall * fall / 2) / (fall * fall);
                let x = cx + side * reach;
                put(fb, x - side, bowl_y + dy, surface, clip);
                let bright = dy == fall || (streak..streak + 2).contains(&dy);
                put(fb, x, bowl_y + dy, if bright { foam } else { flow }, clip);
            }
            put(fb, landing_x + side, landing_y, flow, clip);
        }
    }
}

fn octagon_half_width(rx: i32, ry: i32, bevel: i32, dy: i32) -> i32 {
    rx - (dy.abs() - (ry - bevel)).max(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cascade_animates_and_keeps_its_world_position_when_clipped() {
        let mut game = Game::new(180, 60);
        game.open_kingdom();
        for y in FOUNTAIN_TILE.1..FOUNTAIN_TILE.1 + 2 {
            for x in FOUNTAIN_TILE.0..FOUNTAIN_TILE.0 + 3 {
                assert!(game.world.plaza.contains(&(x, y)));
                assert!(!game.world.ponds.iter().any(|p| p.tiles.contains(&(x, y))));
            }
        }
        game.ox = 8 - FOUNTAIN_TILE.0 * TILE;
        game.oy = 8 - FOUNTAIN_TILE.1 * TILE;
        let mut screen = Screen::new(80, 30);
        let full = Clip::full(screen.pw, screen.ph);
        let sentinel = 0x123456;
        screen.cur.fill(sentinel);
        game.t = 0.0;
        game.draw_hub_fountain(&mut screen, full);
        let first = screen.cur.clone();
        let width = screen.pw;
        let pixel = |x, y| y * width + x;
        assert_ne!(first[pixel(32, 10)], sentinel);
        assert_eq!(first[pixel(5, 6)], sentinel);

        game.t = 0.25;
        game.draw_hub_fountain(&mut screen, full);
        assert_ne!(screen.cur, first);
        assert_eq!(screen.cur[pixel(32, 10)], first[pixel(32, 10)]);
        let animated = screen.cur.clone();

        game.ox -= 20;
        game.oy -= 8;
        let clip = Clip {
            x0: 3,
            y0: 2,
            ..full
        };
        screen.cur.fill(sentinel);
        game.draw_hub_fountain(&mut screen, clip);
        for y in 0..screen.ph {
            for x in 0..screen.pw {
                let expected = if x >= 3 && y >= 2 && x + 20 < screen.pw && y + 8 < screen.ph {
                    animated[pixel(x + 20, y + 8)]
                } else {
                    sentinel
                };
                assert_eq!(screen.cur[pixel(x, y)], expected, "at ({x}, {y})");
            }
        }
    }
}
