//! The keeper's field book. Ink is sampled from the current combat sprite frame.
use super::draw::blit_scaled_sprite_pixels;
use super::Game;
use crate::data::EnemyKind;
use crate::gfx::{mix_colors, Clip, Screen};
use crate::sprites::SpriteMap;

const INK: u32 = 0x40291c;
const RED: u32 = 0x86392b;
const HEADING_BG: u32 = 0xd3a653;
const HEADING_FG: u32 = 0x000000;
const FADED: u32 = 0x70533a;
const PAPER: u32 = 0xe6d2a4;
const ENTRY_INSET: usize = 5;
const ENTRY_GAP: usize = 2;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Family {
    WildAnimals,
    FairFolk,
    LegendaryBeasts,
    Undead,
}

impl Family {
    fn of(kind: EnemyKind) -> Self {
        use EnemyKind::*;
        match kind {
            Rat | Wolf | Boar | BrownBear => Self::WildAnimals,
            Kikimora | Troll => Self::FairFolk,
            ErymanthianBoar | Werewolf | Harpy | Drake | Minotaur | Hydra => Self::LegendaryBeasts,
            Banshee | Draugr | Lich => Self::Undead,
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::WildAnimals => "Wild Animals",
            Self::FairFolk => "Fair Folk",
            Self::LegendaryBeasts => "Legendary Beasts",
            Self::Undead => "Undead",
        }
    }
}

fn lettering(fb: &mut Screen, row: usize, col: usize, text: &str, ink: u32, bold: bool) {
    // Preserve the parchment grain beneath each letter.
    for (i, ch) in text.chars().take(fb.cols.saturating_sub(col)).enumerate() {
        if row >= fb.rows {
            break;
        }
        let bg = fb.cur[row * 2 * fb.pw + col + i];
        let mut buf = [0; 4];
        let glyph = ch.encode_utf8(&mut buf);
        if bold {
            fb.text_bold(row, col + i, glyph, ink, bg);
        } else {
            fb.text(row, col + i, glyph, ink, bg);
        }
    }
}

fn parchment(fb: &mut Screen) {
    let height = fb.ph.saturating_sub(2);
    for y in 0..height {
        for x in 0..fb.pw {
            let edge = x.min(fb.pw - 1 - x).min(y.min(height - 1 - y));
            let seed = (x as u32).wrapping_mul(73856093) ^ (y as u32).wrapping_mul(19349663);
            let grain = (seed ^ (seed >> 13)) % 5;
            let shade = grain + 4usize.saturating_sub(edge) as u32 * 6;
            fb.cur[y * fb.pw + x] = if edge == 0 || (edge == 1 && seed % 17 < 2) {
                0x634732
            } else {
                PAPER - 0x010101 * shade
            };
        }
    }
}

fn paragraph(lines: &mut Vec<(String, u32)>, text: &str, width: usize, color: u32) {
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && line.len() + 1 + word.len() > width {
            lines.push((std::mem::take(&mut line), color));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    lines.push((line, color));
}

fn ink_tint(c: u32) -> u32 {
    let light =
        0.2126 * (c >> 16) as f32 + 0.7152 * ((c >> 8) & 255) as f32 + 0.0722 * (c & 255) as f32;
    mix_colors(0x11100e, 0xeee0af, light / 255.0)
}

impl Game {
    pub(super) fn draw_bestiary(&mut self, fb: &mut Screen, sprites: &mut SpriteMap) {
        let (cols, rows) = (fb.cols, fb.rows);
        let columns = if cols >= 112 { 2 } else { 1 };
        parchment(fb);
        if cols < 24 || rows < 7 {
            return;
        }
        lettering(fb, 1, 3, "BESTIARY", RED, false);
        for x in 3..cols - 3 {
            fb.cur[4 * fb.pw + x] = 0xb59668;
        }
        let top = 3;
        let bottom = rows - 2;
        let height = bottom - top;
        let clip = Clip {
            x0: 0,
            y0: (top * 2) as i32,
            x1: cols as i32,
            y1: (bottom * 2) as i32,
        };
        if self.discoveries.is_empty() {
            self.bestiary_scroll = 0;
            let mut lines = Vec::new();
            paragraph(
                &mut lines,
                "I'll set them down as we bring them down. Easier to remember in daylight.",
                cols - 6,
                INK,
            );
            for (i, (line, color)) in lines.iter().take(height).enumerate() {
                lettering(fb, top + i, 3, line, *color, false);
            }
        } else {
            let width = cols / columns;
            let art_width = self
                .discoveries
                .iter()
                .map(|k| sprites[k.sprite_name()].w as usize)
                .max()
                .unwrap();
            let text_offset = ENTRY_INSET + art_width + 2;
            let mut entries = Vec::with_capacity(self.discoveries.len());
            let mut offset = 0;
            let mut headings = Vec::new();
            for family in [
                Family::WildAnimals,
                Family::FairFolk,
                Family::LegendaryBeasts,
                Family::Undead,
            ] {
                let members: Vec<_> = self
                    .discoveries
                    .iter()
                    .copied()
                    .filter(|&kind| Family::of(kind) == family)
                    .collect();
                if members.is_empty() {
                    continue;
                }
                headings.push((family, offset + 1));
                offset += 3;
                for group in members.chunks(columns) {
                    let mut band_height = 0;
                    for (column, &kind) in group.iter().enumerate() {
                        let d = kind.data();
                        let mut lines = vec![(d.name.to_owned(), RED)];
                        let wrap = width.saturating_sub(text_offset + 2).max(1);
                        paragraph(&mut lines, d.lore, wrap, INK);
                        let stats = [
                            format!("HP {}", d.hp),
                            format!("Armour {:.0}%", d.armor * 100.0),
                            format!(
                                "Speed {}{}",
                                d.spd,
                                if d.fly > 0.0 { " (flying)" } else { "" }
                            ),
                            format!("{}g", d.bounty),
                            format!("Gate {}", d.gate_damage),
                        ];
                        let mut line = String::new();
                        for stat in stats {
                            if !line.is_empty() && line.chars().count() + 3 + stat.len() > wrap {
                                lines.push((std::mem::take(&mut line), FADED));
                            }
                            if !line.is_empty() {
                                line.push_str(" · ");
                            }
                            line.push_str(&stat);
                        }
                        lines.push((line, FADED));
                        let sprite_rows = (sprites[kind.sprite_name()].h as usize).div_ceil(2);
                        band_height = band_height.max(lines.len()).max(sprite_rows + 1);
                        entries.push((kind, column * width, offset, lines));
                    }
                    offset += band_height;
                    offset += ENTRY_GAP;
                }
            }
            self.bestiary_scroll = self
                .bestiary_scroll
                .clamp(0, offset.saturating_sub(ENTRY_GAP + height) as i32);
            for (family, offset) in headings {
                let row = (top + offset) as i32 - self.bestiary_scroll;
                if (top as i32..bottom as i32).contains(&row) {
                    let row = row as usize;
                    let label = format!("  {}  ", family.title());
                    let left = (cols - label.len()) / 2;
                    let right = left + label.len();
                    let divider = "-".repeat(left.saturating_sub(4));
                    lettering(fb, row, 3, &divider, FADED, false);
                    lettering(fb, row, right + 1, &divider, FADED, false);
                    fb.text_bold(row, left, &label, HEADING_FG, HEADING_BG);
                }
            }
            for (i, (kind, x, offset, lines)) in entries.into_iter().enumerate() {
                let y = (top + offset) as i32 - self.bestiary_scroll;
                let sp = sprites.get_mut(kind.sprite_name()).unwrap();
                let sx = (x + ENTRY_INSET + (art_width - sp.w as usize) / 2) as i32;
                let bob = i32::from(kind.data().fly > 0.0 && (self.t * 3.0 + i as f32).sin() > 0.0);
                let frame = (self.t * 3.0) as usize + i;
                let pixels = sp.get(frame, false, false, false);
                blit_scaled_sprite_pixels(fb, pixels, sx, y * 2 + bob, 1, clip, ink_tint);
                for (j, (line, color)) in lines.iter().enumerate() {
                    let row = y + j as i32;
                    if (top as i32..bottom as i32).contains(&row) {
                        lettering(fb, row as usize, x + text_offset, line, *color, j == 0);
                    }
                }
            }
        }
        self.draw_nav_bar(fb, Some("↑/↓ or wheel to scroll"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::EnemyKind;
    use crate::sprites::load_all;

    #[test]
    fn only_discovered_families_receive_centered_headings() {
        let mut sprites = load_all();
        let mut game = Game::new(128, 43);
        game.discoveries = vec![EnemyKind::Lich, EnemyKind::Wolf];
        for cols in [80, 128] {
            let mut screen = Screen::new(cols, 43);
            game.draw_bestiary(&mut screen, &mut sprites);
            let headings: Vec<String> = (4..39)
                .filter_map(|row| {
                    ["Wild Animals", "Fair Folk", "Legendary Beasts", "Undead"]
                        .into_iter()
                        .find(|title| {
                            let left = (cols - title.len()) / 2;
                            title.chars().enumerate().all(|(i, ch)| {
                                screen.tx.get(&(row, left + i)).is_some_and(|cell| {
                                    cell.ch == ch
                                        && cell.bold
                                        && cell.fg == HEADING_FG
                                        && cell.bg == HEADING_BG
                                })
                            })
                        })
                        .map(str::to_owned)
                })
                .collect();
            assert_eq!(headings, ["Wild Animals", "Undead"]);
        }
    }

    #[test]
    fn bestiary_preserves_every_pixel_of_each_rat_frame() {
        let mut sprites = load_all();
        let mut game = Game::new(80, 24);
        game.open_bestiary();
        let mut paper = Screen::new(80, 24);
        game.draw_bestiary(&mut paper, &mut sprites);
        game.discoveries.push(EnemyKind::Rat);
        for frame in 0..sprites["rat"].nframes {
            game.t = (frame as f32 + 0.25) / 3.0;
            let mut screen = Screen::new(80, 24);
            game.draw_bestiary(&mut screen, &mut sprites);
            let mut expected = paper.cur.clone();
            for pixel in sprites
                .get_mut("rat")
                .unwrap()
                .get(frame, false, false, false)
            {
                expected[(12 + pixel.y as usize) * screen.pw + ENTRY_INSET + pixel.x as usize] =
                    ink_tint(pixel.c);
            }
            assert_eq!(screen.cur, expected);
            let name_col = ENTRY_INSET + sprites["rat"].w as usize + 2;
            assert!(screen.tx[&(6, name_col)].bold);
            assert!(!screen.tx[&(7, name_col)].bold);
        }
    }
}
