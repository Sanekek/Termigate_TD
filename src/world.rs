use crate::campaign::CampaignBuilding;
use crate::data::{GROUND_VERTICAL_RATIO, TILE};
use crate::game::Tower;
use std::collections::{HashMap, HashSet};

const FIRST_LEVEL_WIDTH: i32 = 40;
const FIRST_LEVEL_HEIGHT: i32 = 20;
const KINGDOM_CASTLE: (i32, i32) = (32, 26);
#[cfg(test)]
/// Extra tiles between the gate and the flanking courtyard wall.
const GATE_WALL_SETBACK: i32 = 2;
/// Upper bound on alternate routes enumerated for one spawn point.
const MAX_ROUTES_PER_SPAWN: usize = 24;
const MAX_ROUTE_SEARCH_STEPS: usize = 250_000;

/// Hand-editable level layout. One character per tile; see the file's legend.
const KINGDOM_LEVEL_SRC: &str = include_str!("../levels/kingdom1.txt");

// ASCII level layout

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum LevelTile {
    Grass,
    Road,
    Water,
    Tree,
    DeadTree,
    Rock,
    Bush,
    Wall,
    Gate,
    /// 1-based enemy spawn point.
    Spawn(u8),
    /// Ground behind the gate walls. Normal building rules block it, but the
    /// Gate Ward campaign upgrade turns up to two of these tiles into tower
    /// perches.
    Courtyard,
    Plaza,
    Chapel,
    ArcheryRange,
    TrainingCamp,
    Workshop,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum MapKind {
    Battle,
    Hub,
}

impl LevelTile {
    fn from_char(c: char, kind: MapKind) -> Option<Self> {
        if let Some(id) = c.to_digit(10) {
            return Some(match (kind, id) {
                (MapKind::Battle, 1..=6) => Self::Spawn(id as u8),
                (MapKind::Hub, 1) => Self::ArcheryRange,
                (MapKind::Hub, 2) => Self::Workshop,
                (MapKind::Hub, 3) => Self::TrainingCamp,
                (MapKind::Hub, 4) => Self::Chapel,
                _ => return None,
            });
        }
        Some(match c {
            '.' => Self::Grass,
            '=' => Self::Road,
            '~' => Self::Water,
            'T' => Self::Tree,
            'D' => Self::DeadTree,
            'R' => Self::Rock,
            'b' => Self::Bush,
            'W' => Self::Wall,
            'G' => Self::Gate,
            // Legacy alias for the first spawn point.
            'S' if kind == MapKind::Battle => Self::Spawn(1),
            'x' => Self::Courtyard,
            'p' => Self::Plaza,
            _ => return None,
        })
    }

    fn blocks_building(self) -> bool {
        !matches!(self, Self::Grass)
    }

    fn building(self) -> Option<CampaignBuilding> {
        Some(match self {
            Self::Chapel => CampaignBuilding::Chapel,
            Self::ArcheryRange => CampaignBuilding::ArcheryRange,
            Self::TrainingCamp => CampaignBuilding::TrainingCamp,
            Self::Workshop => CampaignBuilding::Workshop,
            _ => return None,
        })
    }

    fn is_road(self) -> bool {
        matches!(self, Self::Road | Self::Spawn(_) | Self::Gate)
    }

    fn spawn_id(self) -> Option<u8> {
        match self {
            Self::Spawn(id) => Some(id),
            _ => None,
        }
    }
}

/// Parsed tile grid from `levels/level1.txt`.
struct LevelLayout {
    tw: i32,
    th: i32,
    tiles: Vec<LevelTile>,
}

impl LevelLayout {
    fn parse_hub(src: &str) -> Result<Self, String> {
        Self::parse_with_route(src, MapKind::Hub, false, None)
    }

    fn parse_with_route(
        src: &str,
        kind: MapKind,
        require_route: bool,
        expected_size: Option<(i32, i32)>,
    ) -> Result<Self, String> {
        let rows: Vec<&str> = src
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .collect();
        if rows.is_empty() {
            return Err("no map rows found".to_string());
        }

        let tw = rows[0].chars().count() as i32;
        let th = rows.len() as i32;
        if let Some((expected_w, expected_h)) = expected_size {
            if tw != expected_w || th != expected_h {
                return Err(format!(
                    "level must be {expected_w}x{expected_h} tiles, got {tw}x{th}"
                ));
            }
        }

        let mut tiles = Vec::with_capacity((tw * th) as usize);
        for (y, row) in rows.iter().enumerate() {
            let columns = row.chars().count();
            if columns != tw as usize {
                return Err(format!("row {y} has {columns} columns, expected {tw}"));
            }
            for (x, c) in row.chars().enumerate() {
                let tile = LevelTile::from_char(c, kind)
                    .ok_or_else(|| format!("unknown tile '{c}' at column {x}, row {y}"))?;
                tiles.push(tile);
            }
        }

        let layout = Self { tw, th, tiles };
        layout.validate(require_route)?;
        Ok(layout)
    }

    fn validate(&self, require_route: bool) -> Result<(), String> {
        if !require_route {
            return Ok(());
        }
        let spawns = self.spawns();
        let gates = self.count(LevelTile::Gate);
        if spawns.is_empty() {
            return Err("expected at least one spawn point (1-6 or S), found none".to_string());
        }
        if gates != 1 {
            return Err(format!("expected exactly one G (gate), found {gates}"));
        }
        for (expected, (id, _)) in spawns.iter().enumerate() {
            if *id as usize != expected + 1 {
                return Err(format!(
                    "spawn points must be numbered 1..{} without gaps; found spawn {id}",
                    spawns.len()
                ));
            }
        }
        for (id, spawn) in &spawns {
            let routes = self.road_waypoint_variants(*spawn)?;
            if routes.is_empty() {
                return Err(format!("spawn {id} has no road route to the gate"));
            }
        }
        Ok(())
    }

    fn count(&self, wanted: LevelTile) -> usize {
        self.tiles.iter().filter(|&&tile| tile == wanted).count()
    }

    fn tile(&self, (x, y): (i32, i32)) -> LevelTile {
        self.tiles[(y * self.tw + x) as usize]
    }

    fn contains(&self, (x, y): (i32, i32)) -> bool {
        (0..self.tw).contains(&x) && (0..self.th).contains(&y)
    }

    fn find(&self, wanted: LevelTile) -> Option<(i32, i32)> {
        self.tiles
            .iter()
            .position(|&tile| tile == wanted)
            .map(|index| (index as i32 % self.tw, index as i32 / self.tw))
    }

    /// Spawn points sorted by their 1-based map id.
    fn spawns(&self) -> Vec<(u8, (i32, i32))> {
        let mut spawns: Vec<_> = self
            .tiles
            .iter()
            .enumerate()
            .filter_map(|(index, &tile)| {
                tile.spawn_id()
                    .map(|id| (id, (index as i32 % self.tw, index as i32 / self.tw)))
            })
            .collect();
        spawns.sort_by_key(|&(id, _)| id);
        spawns
    }

    fn gate(&self) -> Option<(i32, i32)> {
        self.find(LevelTile::Gate)
    }

    /// Every simple road route from `spawn` to the gate, simplified to corners
    /// and ordered shortest-first. Route 1 is the normal shortest path; route 2
    /// and later are predetermined alternatives a wave can select with `path=N`.
    fn road_waypoint_variants(&self, spawn: (i32, i32)) -> Result<Vec<Vec<(i32, i32)>>, String> {
        let gate = self.gate().ok_or_else(|| "missing gate".to_string())?;
        if !self.tile(spawn).is_road() {
            return Err(format!("spawn {spawn:?} is not on a road tile"));
        }

        let mut paths = Vec::new();
        let mut visited = HashSet::new();
        let mut current = Vec::new();
        let mut steps = 0usize;
        current.push(spawn);
        visited.insert(spawn);
        self.walk_routes(
            spawn,
            gate,
            &mut current,
            &mut visited,
            &mut paths,
            &mut steps,
        );
        if paths.is_empty() {
            return Err("spawn and gate are not connected by road".to_string());
        }

        paths.sort_by(|a, b| {
            path_tile_len(a)
                .cmp(&path_tile_len(b))
                .then_with(|| a.cmp(b))
        });
        paths.dedup();
        paths.truncate(MAX_ROUTES_PER_SPAWN);
        Ok(paths.into_iter().map(|path| corners(&path)).collect())
    }

    #[allow(clippy::too_many_arguments)]
    fn walk_routes(
        &self,
        current: (i32, i32),
        gate: (i32, i32),
        path: &mut Vec<(i32, i32)>,
        visited: &mut HashSet<(i32, i32)>,
        paths: &mut Vec<Vec<(i32, i32)>>,
        steps: &mut usize,
    ) {
        *steps += 1;
        if *steps > MAX_ROUTE_SEARCH_STEPS || paths.len() >= MAX_ROUTES_PER_SPAWN {
            return;
        }
        if current == gate {
            paths.push(path.clone());
            return;
        }
        for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            let next = (current.0 + dx, current.1 + dy);
            if !self.contains(next)
                || !self.tile(next).is_road()
                || visited.contains(&next)
                || *steps > MAX_ROUTE_SEARCH_STEPS
                || paths.len() >= MAX_ROUTES_PER_SPAWN
            {
                continue;
            }
            visited.insert(next);
            path.push(next);
            self.walk_routes(next, gate, path, visited, paths, steps);
            path.pop();
            visited.remove(&next);
        }
    }
}

fn path_tile_len(path: &[(i32, i32)]) -> usize {
    path.len()
}

/// Distance in world pixels from every pixel to the nearest road tile.
///
/// A two-pass chamfer transform (3-4 weights) approximates Euclidean distance
/// and runs once per world load, so the battlefield darkness only has to look
/// up one value per rendered pixel.
fn path_distance_field(tw: i32, th: i32, pathset: &HashSet<(i32, i32)>) -> Vec<u16> {
    let pw = tw * TILE;
    let ph = th * TILE;
    if pathset.is_empty() || pw <= 0 || ph <= 0 {
        return Vec::new();
    }

    let len = (pw * ph) as usize;
    let mut distance = vec![u32::MAX / 4; len];
    for &(tx, ty) in pathset {
        if !(0..tw).contains(&tx) || !(0..th).contains(&ty) {
            continue;
        }
        let x0 = tx * TILE;
        let y0 = ty * TILE;
        for y in y0..y0 + TILE {
            let row = (y * pw) as usize;
            for x in x0..x0 + TILE {
                distance[row + x as usize] = 0;
            }
        }
    }

    let at = |x: i32, y: i32| (y * pw + x) as usize;

    // Forward pass: top-left neighbourhood.
    for y in 0..ph {
        for x in 0..pw {
            let index = at(x, y);
            let mut best = distance[index];
            if x > 0 {
                best = best.min(distance[at(x - 1, y)] + 3);
            }
            if y > 0 {
                best = best.min(distance[at(x, y - 1)] + 3);
                if x > 0 {
                    best = best.min(distance[at(x - 1, y - 1)] + 4);
                }
                if x + 1 < pw {
                    best = best.min(distance[at(x + 1, y - 1)] + 4);
                }
            }
            distance[index] = best;
        }
    }

    // Backward pass: bottom-right neighbourhood.
    for y in (0..ph).rev() {
        for x in (0..pw).rev() {
            let index = at(x, y);
            let mut best = distance[index];
            if x + 1 < pw {
                best = best.min(distance[at(x + 1, y)] + 3);
            }
            if y + 1 < ph {
                best = best.min(distance[at(x, y + 1)] + 3);
                if x + 1 < pw {
                    best = best.min(distance[at(x + 1, y + 1)] + 4);
                }
                if x > 0 {
                    best = best.min(distance[at(x - 1, y + 1)] + 4);
                }
            }
            distance[index] = best;
        }
    }

    distance
        .into_iter()
        .map(|value| (value / 3).min(u16::MAX as u32) as u16)
        .collect()
}

/// Convert corner waypoints into rounded segments and their travel length.
fn route_segs(waypoints: &[(i32, i32)]) -> (Vec<Seg>, f32) {
    if waypoints.is_empty() {
        return (Vec::new(), 0.0);
    }
    let pts: Vec<(f32, f32)> = waypoints
        .iter()
        .map(|&(x, y)| (x as f32 * TILE as f32 + 8.0, y as f32 * TILE as f32 + 8.0))
        .collect();
    let pts = rounded_path(&pts);

    let mut segs = Vec::new();
    let mut cum = 0.0f32;
    for w in pts.windows(2) {
        let (x0, y0) = w[0];
        let (x1, y1) = w[1];
        let len = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
        segs.push(Seg {
            x0,
            y0,
            x1,
            y1,
            len,
            cum,
        });
        cum += len;
    }
    let total = if segs.is_empty() {
        0.0
    } else {
        (cum - 1.0).max(0.0)
    };
    (segs, total)
}

/// Keep only the endpoints and the tiles where the route turns.
fn corners(route: &[(i32, i32)]) -> Vec<(i32, i32)> {
    let mut waypoints = Vec::new();
    for (index, &point) in route.iter().enumerate() {
        if index == 0 || index + 1 == route.len() {
            waypoints.push(point);
            continue;
        }
        let before = route[index - 1];
        let after = route[index + 1];
        let incoming = (point.0 - before.0, point.1 - before.1);
        let outgoing = (after.0 - point.0, after.1 - point.1);
        if incoming != outgoing {
            waypoints.push(point);
        }
    }
    waypoints
}

// Deterministic hash

pub fn h2(x: i32, y: i32) -> u32 {
    let n = ((x as u32).wrapping_mul(374761393)).wrapping_add((y as u32).wrapping_mul(668265263));
    let n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    (n ^ (n >> 16)) & 0xFFFF
}

// Terrain pixel colours

pub fn grass_px(x: i32, y: i32) -> u32 {
    // Domain-warped value noise keeps the broad tonal variation continuous
    // without the repeating horizontal and diagonal bands produced by sine
    // waves.
    let xi = x;
    let yi = y;
    let x = xi as f32;
    let y = yi as f32;
    let warp_x = smooth_noise(x * 0.022 + 17.0, y * 0.022 - 11.0) * 3.0;
    let warp_y = smooth_noise(x * 0.022 - 23.0, y * 0.022 + 29.0) * 3.0;
    let wx = x + warp_x;
    let wy = y + warp_y;
    let v = 3.0
        * (0.70 * smooth_noise(wx * 0.035, wy * 0.035)
            + 0.30 * smooth_noise(wx * 0.075 + 41.0, wy * 0.075 - 37.0));
    let c = if v > 1.2 {
        0x4d9549
    } else if v > 0.2 {
        0x468a45
    } else if v > -0.8 {
        0x3f7f3f
    } else {
        0x397438
    };
    let h = h2(xi, yi);
    if h % 97 < 4 {
        0x569e50
    } else if h % 53 == 0 {
        0x366c36
    } else {
        c
    }
}

pub fn dirt_px(x: i32, y: i32) -> u32 {
    let h = h2(x, y);
    let m = h % 64;
    if m < 5 {
        0x756346
    } else if m < 9 {
        0x988563
    } else if ((x / 3 + y / 3) & 1) != 0 {
        0x8b7455
    } else {
        0x836d4d
    }
}

pub fn path_px(x: i32, y: i32) -> u32 {
    dirt_px(x, y)
}

pub(crate) const SPAWN_BONE_COLS: [u32; 3] = [0x927755, 0xc3a77e, 0xe4cba3];
pub(crate) const SPAWN_BLOOD_COLS: [u32; 2] = [0x6d3c31, 0x914b3b];

// Two world pixels per cell keep the gaps and eye sockets open at terminal scale.
const SPAWN_RELICS: [[[u8; 7]; 5]; 5] = [
    // Exposed ribs, hollow skull, claw, broken ribs, horned skull.
    [
        *b".h.....",
        *b"hi..h..",
        *b"i..hi.h",
        *b"s..i..i",
        *b".iissis",
    ],
    [
        *b"..hhhi.",
        *b".hiiiis",
        *b".iddidd",
        *b"..sidis",
        *b"..i.si.",
    ],
    [
        *b"h...h..",
        *b".i..i.h",
        *b"..i.s.i",
        *b"...isi.",
        *b"...ss..",
    ],
    [
        *b"...hh..",
        *b".h.i..h",
        *b"hi.i..i",
        *b"i..s.is",
        *b".isiis.",
    ],
    [
        *b"h.....h",
        *b"ih...hi",
        *b".sihis.",
        *b"..did..",
        *b"...is..",
    ],
];

pub(crate) const SPAWN_REACH: i32 = TILE;
pub(crate) struct SpawnRemains {
    center: (i32, i32),
    forward: (i32, i32),
    seed: u32,
}

impl SpawnRemains {
    pub(crate) fn new(center: (i32, i32), first: &Seg) -> Self {
        Self {
            center,
            forward: (
                ((first.x1 - first.x0) as i32).signum(),
                ((first.y1 - first.y0) as i32).signum(),
            ),
            seed: h2(center.0, center.1),
        }
    }

    pub(crate) fn pixel(&self, x: i32, y: i32, ground: u32) -> Option<u32> {
        let (dx, dy) = (x - self.center.0, y - self.center.1);
        let (fx, fy) = self.forward;
        let side = if self.seed & 1 == 0 { 1 } else { -1 };
        let along = dx * fx + dy * fy;
        let across = (dy * fx - dx * fy) * side;
        let u = along + 7 - ((self.seed >> 2) % 3) as i32;
        let v = across - 2 - ((self.seed >> 4) & 1) as i32;
        let variant = self.seed as usize % SPAWN_RELICS.len();
        // Keep skulls upright even where the road bends north or south.
        let (art_x, art_y) = if matches!(variant, 1 | 4) {
            let (du, dv) = (u - 7, (v - 5) * side);
            (du * fx - dv * fy + 7, du * fy + dv * fx + 5)
        } else {
            (u, v)
        };
        if (0..14).contains(&art_x) && (0..10).contains(&art_y) {
            match SPAWN_RELICS[variant][art_y as usize / 2][art_x as usize / 2] {
                b'h' => return Some(SPAWN_BONE_COLS[2]),
                b'i' => return Some(SPAWN_BONE_COLS[1]),
                b's' => return Some(SPAWN_BONE_COLS[0]),
                b'd' => return Some(0x4e3b2e),
                _ => {}
            }
        }
        let fragment = across - 13 - ((self.seed >> 5) & 1) as i32;
        let tip = along + ((self.seed >> 6) % 6) as i32;
        if matches!((tip, fragment), (0..=2, 0..=1) | (2..=3, 2)) {
            return Some(SPAWN_BONE_COLS[if fragment == 0 { 1 } else { 0 }]);
        }

        // A chipped sliver lies apart from the larger fragment.
        let chip_x = 9 + ((self.seed >> 8) % 3) as i32;
        if matches!((along - chip_x, across - 7), (0..=1, 0..=1) | (2, 0)) {
            return Some(SPAWN_BONE_COLS[1]);
        }

        let grain = h2(x, y);
        // Two thin blood channels fork out from the stain like a ritual mark.
        let branch = v - 8;
        if (0..=5).contains(&branch) && ((u - 7).abs() - branch).abs() <= 1 {
            return Some(SPAWN_BLOOD_COLS[0]);
        }
        if (2..13).contains(&u) && (7..11).contains(&v) && grain % 5 != 0 {
            return Some(SPAWN_BLOOD_COLS[(grain % 2) as usize]);
        }
        let distance = (along + 1).pow(2) + (across - 6).pow(2) * 2;
        let fade = 1.0 - distance as f32 / 150.0;
        let cinder = (1.0 - ((along - 7).pow(2) + (across - 10).pow(2)) as f32 / 36.0).max(0.0);
        let opacity = (fade * 0.60).max(cinder * 0.72) * (0.72 + (grain % 9) as f32 * 0.035);
        (opacity > 0.03).then(|| crate::gfx::mix_colors(ground, 0x3d312a, opacity))
    }
}

pub fn smooth_noise(x: f32, y: f32) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sy = fy * fy * (3.0 - 2.0 * fy);
    let value = |gx: i32, gy: i32| h2(gx, gy) as f32 / 32767.5 - 1.0;
    let top = value(ix, iy) * (1.0 - sx) + value(ix + 1, iy) * sx;
    let bottom = value(ix, iy + 1) * (1.0 - sx) + value(ix + 1, iy + 1) * sx;
    top * (1.0 - sy) + bottom * sy
}

pub fn distance_sq_to_segment(x: f32, y: f32, seg: &Seg) -> f32 {
    let dx = seg.x1 - seg.x0;
    let dy = seg.y1 - seg.y0;
    let len_sq = dx * dx + dy * dy;
    let t = if len_sq > 0.0 {
        (((x - seg.x0) * dx + (y - seg.y0) * dy) / len_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let nearest_x = seg.x0 + t * dx;
    let nearest_y = seg.y0 + t * dy;
    (x - nearest_x).powi(2) + (y - nearest_y).powi(2)
}

pub fn road_edge_variation(x: i32, y: i32) -> f32 {
    smooth_noise(x as f32 / 8.0, y as f32 / 8.0) * 2.0
}

#[cfg(test)]
pub fn road_contains(segs: &[Seg], x: i32, y: i32) -> bool {
    let radius = TILE as f32 / 2.0 + road_edge_variation(x, y);
    let radius_sq = radius * radius;
    segs.iter()
        .any(|seg| distance_sq_to_segment(x as f32, y as f32, seg) <= radius_sq)
}

/// Rasterize each road segment only within reach of its widest possible edge.
pub fn rasterize_roads(mask: &mut [bool], width: usize, height: usize, segments: &[Seg]) {
    let padding = TILE as f32 / 2.0 + 2.0; // Maximum road_edge_variation.
    for seg in segments {
        let x0 = (seg.x0.min(seg.x1) - padding).floor() as usize;
        let y0 = (seg.y0.min(seg.y1) - padding).floor() as usize;
        let x1 = ((seg.x0.max(seg.x1) + padding).ceil() as usize + 1).min(width);
        let y1 = ((seg.y0.max(seg.y1) + padding).ceil() as usize + 1).min(height);
        for y in y0..y1 {
            for x in x0..x1 {
                let pixel = &mut mask[y * width + x];
                if !*pixel {
                    let radius = TILE as f32 / 2.0 + road_edge_variation(x as i32, y as i32);
                    *pixel = distance_sq_to_segment(x as f32, y as f32, seg) <= radius * radius;
                }
            }
        }
    }
}

fn rounded_path(points: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let mut result = vec![points[0]];
    let radius = TILE as f32 * 0.3;
    for i in 1..points.len() - 1 {
        let prev = points[i - 1];
        let corner = points[i];
        let next = points[i + 1];
        let in_dx = corner.0 - prev.0;
        let in_dy = corner.1 - prev.1;
        let out_dx = next.0 - corner.0;
        let out_dy = next.1 - corner.1;
        let in_len = (in_dx * in_dx + in_dy * in_dy).sqrt();
        let out_len = (out_dx * out_dx + out_dy * out_dy).sqrt();
        let r = radius.min(in_len * 0.45).min(out_len * 0.45);
        let entry = (corner.0 - in_dx / in_len * r, corner.1 - in_dy / in_len * r);
        let exit = (
            corner.0 + out_dx / out_len * r,
            corner.1 + out_dy / out_len * r,
        );
        result.push(entry);
        for step in 1..=4 {
            let t = step as f32 / 4.0;
            let one_minus_t = 1.0 - t;
            result.push((
                one_minus_t * one_minus_t * entry.0
                    + 2.0 * one_minus_t * t * corner.0
                    + t * t * exit.0,
                one_minus_t * one_minus_t * entry.1
                    + 2.0 * one_minus_t * t * corner.1
                    + t * t * exit.1,
            ));
        }
    }
    result.push(*points.last().unwrap());
    result
}

#[cfg(test)]
/// Wall tiles that seal the courtyard behind the gate.
///
/// Enemies reach the gate along the final path segment. The courtyard lies on
/// the side of the gate closest to a map edge, so a wall runs from the gate to
/// that side edge while a second wall runs past the other side of the gate to
/// the edge behind the approach. Together they close the corner the gate sits
/// in. Gates that sit directly on an edge have no courtyard to seal and get no
/// walls.
fn castle_walls(castle: (i32, i32), approach: (i32, i32), tw: i32, th: i32) -> Vec<(i32, i32)> {
    let dir = (approach.0.signum(), approach.1.signum());
    if dir == (0, 0) {
        return Vec::new();
    }

    let mut front = Vec::new();
    let mut flank = Vec::new();
    let mut behind = Vec::new();
    if dir.0 != 0 {
        // Horizontal approach: the courtyard corner is towards the nearest
        // top or bottom edge.
        let side_dir = if castle.1 <= th - 1 - castle.1 { -1 } else { 1 };
        let mut y = castle.1 + side_dir;
        while (0..th).contains(&y) {
            front.push((castle.0, y));
            y += side_dir;
        }
        let flank_y = castle.1 - (1 + GATE_WALL_SETBACK) * side_dir;
        let mut y = flank_y + side_dir;
        while (0..th).contains(&y) && y != castle.1 {
            front.push((castle.0, y));
            y += side_dir;
        }
        let mut x = castle.0 + dir.0;
        while (0..tw).contains(&x) {
            behind.push((x, flank_y));
            x += dir.0;
        }
        flank.push((castle.0, flank_y));
    } else {
        // Vertical approach: the courtyard corner is towards the nearest
        // left or right edge.
        let side_dir = if castle.0 <= tw - 1 - castle.0 { -1 } else { 1 };
        let mut x = castle.0 + side_dir;
        while (0..tw).contains(&x) {
            front.push((x, castle.1));
            x += side_dir;
        }
        let flank_x = castle.0 - (1 + GATE_WALL_SETBACK) * side_dir;
        let mut x = flank_x + side_dir;
        while (0..tw).contains(&x) && x != castle.0 {
            front.push((x, castle.1));
            x += side_dir;
        }
        let mut y = castle.1 + dir.1;
        while (0..th).contains(&y) {
            behind.push((flank_x, y));
            y += dir.1;
        }
        flank.push((flank_x, castle.1));
    }

    if front.is_empty() || behind.is_empty() {
        return Vec::new();
    }
    front.extend(flank);
    front.extend(behind);
    front
}

// Simple LCG for reproducible random

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }
    pub(crate) fn from_clock() -> Self {
        #[cfg(target_arch = "wasm32")]
        let seed = js_sys::Date::now() as u64;
        #[cfg(not(target_arch = "wasm32"))]
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |time| time.as_nanos() as u64);
        Self::new(seed)
    }

    pub fn next_u32(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) ^ self.0) as u32
    }
    pub fn next_f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / (1 << 24) as f32
    }
    pub fn next_range(&mut self, lo: i32, hi: i32) -> i32 {
        lo + (self.next_u32() % (hi - lo) as u32) as i32
    }
    pub fn shuffle<T>(&mut self, v: &mut Vec<T>) {
        let n = v.len();
        for i in (1..n).rev() {
            let j = (self.next_u32() as usize) % (i + 1);
            v.swap(i, j);
        }
    }
}

const DECOR_TREES: [&str; 2] = ["pine", "oak"];
const DECOR_ROCKS: [&str; 5] = ["rock", "rock2", "rock3", "rock4", "rock5"];

fn other_tree(name: &'static str) -> &'static str {
    if name == "pine" {
        "oak"
    } else {
        "pine"
    }
}

/// True when the tile directly above `(x, y)` is road. A tree rooted here has
/// its canopy drawn over the path, which makes the route hard to follow, so
/// those tiles get a low bush instead.
fn path_above(pathset: &HashSet<(i32, i32)>, x: i32, y: i32) -> bool {
    pathset.contains(&(x, y - 1))
}

#[cfg(test)]
/// Primary sprite names already placed around a tile, so the same decoration
/// is not stamped directly beside itself.
fn decor_neighbor_names(
    names: &[Option<&'static str>],
    tw: i32,
    th: i32,
    x: i32,
    y: i32,
) -> [Option<&'static str>; 8] {
    let mut used = [None; 8];
    let offsets = [
        (-1, -1),
        (0, -1),
        (1, -1),
        (-1, 0),
        (1, 0),
        (-1, 1),
        (0, 1),
        (1, 1),
    ];
    for (slot, (dx, dy)) in used.iter_mut().zip(offsets) {
        let nx = x + dx;
        let ny = y + dy;
        if nx >= 0 && nx < tw && ny >= 0 && ny < th {
            *slot = names[(ny * tw + nx) as usize];
        }
    }
    used
}

#[cfg(test)]
/// Weighted pick from the tree, rock and bush pools, skipping any name that
/// already sits in a neighbouring tile.
fn pick_decor_name(
    rnd: &mut Rng,
    used: [Option<&'static str>; 8],
    tree_weight: f32,
    rock_weight: f32,
    bush_weight: f32,
) -> &'static str {
    let tree_each = tree_weight / DECOR_TREES.len() as f32;
    let rock_each = rock_weight / DECOR_ROCKS.len() as f32;
    let mut candidates: Vec<(&'static str, f32)> = Vec::with_capacity(8);
    for name in DECOR_TREES {
        candidates.push((name, tree_each));
    }
    for name in DECOR_ROCKS {
        candidates.push((name, rock_each));
    }
    candidates.push(("bush", bush_weight));

    // Mostly avoid repeating a neighbour, but leave some repeats so the
    // scenery keeps a hand-scattered feel instead of a strict checkerboard.
    let enforce = rnd.next_f32() < 0.78;
    let blocked = |name: &str| enforce && used.iter().copied().flatten().any(|n| n == name);
    let mut pool: Vec<(&'static str, f32)> = candidates
        .iter()
        .copied()
        .filter(|(name, _)| !blocked(name))
        .collect();
    if pool.is_empty() {
        pool = candidates;
    }

    let total: f32 = pool.iter().map(|(_, weight)| *weight).sum();
    if total <= 0.0 {
        return "bush";
    }
    let mut r = rnd.next_f32() * total;
    for (name, weight) in pool {
        if r < weight {
            return name;
        }
        r -= weight;
    }
    "bush"
}

// Path segment

#[derive(Clone, Copy)]
pub struct Seg {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub len: f32,
    pub cum: f32, // cumulative length at start of this segment
}

// Decor item

pub struct Decor {
    pub ybase: i32,
    pub name: &'static str,
    pub xcenter: i32,
}

impl Decor {
    pub fn is_tree(&self) -> bool {
        DECOR_TREES.contains(&self.name)
            || crate::sprites::DEAD_TREES
                .iter()
                .any(|&(name, _)| name == self.name)
    }
}

/// One predetermined enemy route from a numbered spawn point to the gate.
///
/// A spawn may have several routes. `path_index` is the 1-based number a wave
/// file selects with `path=N`; index 1 is always the shortest route.
pub struct Route {
    /// 1-based map spawn point this route leaves from.
    pub spawn_id: u8,
    pub path_index: u16,
    pub spawn: (i32, i32),
    pub segs: Vec<Seg>,
    pub total: f32,
}

// World

/// One connected lake with immutable world-space shoreline geometry.
pub struct Pond {
    pub tiles: HashSet<(i32, i32)>,
    pub bounds: (i32, i32, i32, i32),
    pub shore_edges: Vec<(f32, f32, f32, f32)>,
    pub north_edges: Vec<(i32, i32, i32)>,
}

impl Pond {
    fn groups(ponds: &[(i32, i32)]) -> Vec<Self> {
        let mut groups = Vec::new();
        let mut unvisited: HashSet<_> = ponds.iter().copied().collect();
        for &(px, py) in ponds {
            if !unvisited.remove(&(px, py)) {
                continue;
            }
            let mut lake = vec![(px, py)];
            let mut pending = vec![(px, py)];
            while let Some((x, y)) = pending.pop() {
                for neighbor in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
                    if unvisited.remove(&neighbor) {
                        lake.push(neighbor);
                        pending.push(neighbor);
                    }
                }
            }
            groups.push(Self::new(&lake));
        }
        groups
    }

    pub(crate) fn new(tiles: &[(i32, i32)]) -> Self {
        let tile_set: HashSet<_> = tiles.iter().copied().collect();
        let min_x = tiles.iter().map(|(x, _)| *x).min().unwrap() * TILE;
        let max_x = (tiles.iter().map(|(x, _)| *x).max().unwrap() + 1) * TILE - 1;
        let min_y = tiles.iter().map(|(_, y)| *y).min().unwrap() * TILE;
        let max_y = (tiles.iter().map(|(_, y)| *y).max().unwrap() + 1) * TILE - 1;
        let mut shore_edges = Vec::new();
        let mut north_edges = Vec::new();
        for &(tile_x, tile_y) in tiles {
            let left = tile_x * TILE;
            let top = tile_y * TILE;
            let right = left + TILE - 1;
            let bottom = top + TILE - 1;
            if !tile_set.contains(&(tile_x - 1, tile_y)) {
                shore_edges.push((left as f32 - 0.5, top as f32 - 0.5, 0.0, TILE as f32));
            }
            if !tile_set.contains(&(tile_x + 1, tile_y)) {
                shore_edges.push((right as f32 + 0.5, top as f32 - 0.5, 0.0, TILE as f32));
            }
            if !tile_set.contains(&(tile_x, tile_y - 1)) {
                shore_edges.push((left as f32 - 0.5, top as f32 - 0.5, TILE as f32, 0.0));
                north_edges.push((left, right, top));
            }
            if !tile_set.contains(&(tile_x, tile_y + 1)) {
                shore_edges.push((left as f32 - 0.5, bottom as f32 + 0.5, TILE as f32, 0.0));
            }
        }

        Self {
            tiles: tile_set,
            bounds: (min_x, min_y, max_x, max_y),
            shore_edges,
            north_edges,
        }
    }
}

pub struct World {
    pub tw: i32,
    pub th: i32,
    pub pw: i32,
    pub ph: i32,
    pub castle: (i32, i32),
    pub pathset: HashSet<(i32, i32)>,
    /// Every route's segments concatenated, used for road rendering and for
    /// picking the closest road tile to a tower. Movement uses `routes`.
    pub segs: Vec<Seg>,
    /// Length of the first route, kept for compatibility with single-route
    /// helpers. Movement always uses `route_total`.
    pub total: f32,
    pub routes: Vec<Route>,
    /// Numbered spawn points from the authored map, one entry per id.
    pub spawn_points: Vec<(u8, (i32, i32))>,
    pub decor: Vec<Decor>,
    pub ponds: Vec<Pond>,
    pub walls: Vec<(i32, i32)>,
    /// Distance in world pixels from every pixel to the nearest road tile.
    /// Battle darkness keeps roads lit, so it samples this field instead of
    /// measuring distance to each road tile every frame. Empty when the world
    /// has no route (the peaceful hub).
    pub path_distance: Vec<u16>,
    pub plaza: HashSet<(i32, i32)>,
    /// Tiles behind the gate walls. They stay `blocked` for normal building;
    /// `Game::buildable` relaxes that for the Gate Ward upgrade.
    pub courtyard: HashSet<(i32, i32)>,
    pub blocked: HashSet<(i32, i32)>,
    pub kingdom_buildings: Vec<(CampaignBuilding, (i32, i32))>,
    pub towers: std::collections::HashMap<(i32, i32), Tower>,
}

/// Turn the ASCII tree/rock/bush tiles into scenery sprites. Every lettered
/// tile gets at least one item anchored inside that tile, so the blocked-tile
/// layout and the visible scenery stay in sync.
fn first_level_decor(layout: &LevelLayout, pathset: &HashSet<(i32, i32)>) -> Vec<Decor> {
    let mut rnd = Rng::new(0x5eed_1eaf);
    let mut decor = Vec::new();
    let mut rock_index = 0usize;

    for y in 0..layout.th {
        for x in 0..layout.tw {
            match layout.tile((x, y)) {
                LevelTile::Tree => {
                    if path_above(pathset, x, y) {
                        // A tree canopy here would hide the road.
                        decor.push(Decor {
                            ybase: y * TILE + 13 + rnd.next_range(-1, 2),
                            name: "bush",
                            xcenter: x * TILE + 8 + rnd.next_range(-3, 4),
                        });
                        continue;
                    }
                    let base = if rnd.next_f32() < 0.5 { "pine" } else { "oak" };
                    let count = 1 + (rnd.next_u32() % 4) as usize;
                    let mut spots = vec![(4i32, 15i32), (12, 14), (8, 9), (2, 8), (13, 7)];
                    rnd.shuffle(&mut spots);
                    for (index, &(ox, oy)) in spots.iter().take(count).enumerate() {
                        let name = if index % 2 == 0 {
                            base
                        } else {
                            other_tree(base)
                        };
                        decor.push(Decor {
                            ybase: (y * TILE + oy + rnd.next_range(-1, 2)).min(y * TILE + TILE - 1),
                            name,
                            xcenter: x * TILE + ox + rnd.next_range(-1, 2),
                        });
                    }
                }
                LevelTile::DeadTree => {
                    let trees = &crate::sprites::DEAD_TREES;
                    let (name, _) = trees[h2(x, y) as usize % trees.len()];
                    decor.push(Decor {
                        ybase: (y + 1) * TILE - 1,
                        name,
                        xcenter: x * TILE + TILE / 2,
                    });
                }
                LevelTile::Rock => {
                    let name = DECOR_ROCKS[rock_index % DECOR_ROCKS.len()];
                    rock_index += 1;
                    decor.push(Decor {
                        ybase: y * TILE + 13 + rnd.next_range(-1, 2),
                        name,
                        xcenter: x * TILE + 8 + rnd.next_range(-3, 4),
                    });
                }
                LevelTile::Bush => {
                    decor.push(Decor {
                        ybase: y * TILE + 13 + rnd.next_range(-1, 2),
                        name: "bush",
                        xcenter: x * TILE + 8 + rnd.next_range(-3, 4),
                    });
                }
                _ => {}
            }
        }
    }

    decor
}

impl World {
    /// Build a battle level from embedded map source. `label` appears in parse
    /// errors so authors know which file needs fixing.
    pub fn from_source(src: &str, label: &str) -> Result<Self, String> {
        let layout = LevelLayout::parse_with_route(
            src,
            MapKind::Battle,
            true,
            Some((FIRST_LEVEL_WIDTH, FIRST_LEVEL_HEIGHT)),
        )
        .map_err(|error| format!("{label}: {error}"))?;
        Ok(Self::from_layout(layout))
    }

    #[cfg(test)]
    /// Build the hand-designed first level from the campaign registry.
    fn first_level() -> Self {
        let src = crate::levels::LEVELS[0].map_src;
        Self::from_source(src, "levels/level1.txt").unwrap_or_else(|error| panic!("{error}"))
    }

    /// Build the peaceful campaign hub with the same terrain pipeline as a
    /// battle level, but without an enemy route. Road tiles stay in `pathset`
    /// so the courtyard plaza and approach can still be rendered.
    pub fn kingdom() -> Self {
        let layout = LevelLayout::parse_hub(KINGDOM_LEVEL_SRC)
            .unwrap_or_else(|error| panic!("levels/kingdom1.txt is invalid: {error}"));
        let castle = layout.find(LevelTile::Gate).unwrap_or(KINGDOM_CASTLE);
        let mut world = Self::from_layout_without_route(layout, castle);
        world.segs.clear();
        world.total = 0.0;
        world
    }

    fn from_layout(layout: LevelLayout) -> Self {
        let castle = layout
            .find(LevelTile::Gate)
            .expect("level layout validation guarantees a gate");
        let mut routes = Vec::new();
        for (spawn_id, spawn) in layout.spawns() {
            let variants = layout
                .road_waypoint_variants(spawn)
                .expect("level layout validation guarantees a route");
            for (index, waypoints) in variants.into_iter().enumerate() {
                let (segs, total) = route_segs(&waypoints);
                routes.push(Route {
                    spawn_id,
                    path_index: index as u16 + 1,
                    spawn,
                    segs,
                    total,
                });
            }
        }
        Self::build_layout(layout, routes, castle)
    }

    fn from_layout_without_route(layout: LevelLayout, castle: (i32, i32)) -> Self {
        Self::build_layout(layout, Vec::new(), castle)
    }

    fn build_layout(layout: LevelLayout, routes: Vec<Route>, castle: (i32, i32)) -> Self {
        let tw = layout.tw;
        let th = layout.th;
        let pw = tw * TILE;
        let ph = th * TILE;

        let mut pathset = HashSet::new();
        let mut ponds = Vec::new();
        let mut walls = Vec::new();
        let mut plaza = HashSet::new();
        let mut courtyard = HashSet::new();
        let mut blocked = HashSet::new();
        let mut kingdom_buildings = Vec::new();
        for y in 0..th {
            for x in 0..tw {
                let tile = (x, y);
                let kind = layout.tile(tile);
                if kind.is_road() {
                    pathset.insert(tile);
                }
                if kind == LevelTile::Water {
                    ponds.push(tile);
                }
                if kind == LevelTile::Wall {
                    walls.push(tile);
                }
                if kind == LevelTile::Plaza {
                    plaza.insert(tile);
                }
                if kind == LevelTile::Courtyard {
                    courtyard.insert(tile);
                }
                if kind.blocks_building() {
                    blocked.insert(tile);
                }
                if let Some(building) = kind.building() {
                    if !kingdom_buildings
                        .iter()
                        .any(|&(known, _)| known == building)
                    {
                        kingdom_buildings.push((building, (x, y)));
                    }
                }
            }
        }

        // Enemy movement and the rendered road share the rounded centerlines.
        let mut segs = Vec::new();
        let mut cum = 0.0f32;
        for route in &routes {
            for seg in &route.segs {
                segs.push(Seg { cum, ..*seg });
                cum += seg.len;
            }
        }
        let total = routes.first().map_or(0.0, |route| route.total);
        let spawn_points = layout.spawns();

        let decor = first_level_decor(&layout, &pathset);
        blocked.insert(castle);
        let path_distance = if routes.is_empty() {
            Vec::new()
        } else {
            path_distance_field(tw, th, &pathset)
        };

        Self {
            tw,
            th,
            pw,
            ph,
            castle,
            pathset,
            segs,
            total,
            routes,
            spawn_points,
            decor,
            ponds: Pond::groups(&ponds),
            walls,
            path_distance,
            plaza,
            courtyard,
            blocked,
            kingdom_buildings,
            towers: HashMap::new(),
        }
    }

    #[cfg(test)]
    pub fn new(tw: i32, th: i32) -> Self {
        // The 40x20 campaign map is authored in levels/level1.txt. Other sizes
        // keep the procedural route so tests and small worlds still work.
        if tw == FIRST_LEVEL_WIDTH && th == FIRST_LEVEL_HEIGHT {
            return Self::first_level();
        }

        let pw = tw * TILE;
        let ph = th * TILE;
        let mut rnd = Rng::new(
            11u64
                .wrapping_mul(6364136223846793005u64)
                .wrapping_add(1442695040888963407),
        );

        // Generic route for test worlds and map sizes other than the campaign
        // map, which is authored in levels/level1.txt.
        let mut lanes = vec![1i32];
        while *lanes.last().unwrap() + 3 <= th - 1 {
            lanes.push(lanes.last().unwrap() + 3);
        }
        let mut points = vec![(-1, lanes[0])];
        let mut right = true;
        for i in 0..lanes.len() {
            let y = lanes[i];
            let last = i == lanes.len() - 1;
            let xe = if right {
                if last {
                    tw - 1
                } else {
                    tw - 2
                }
            } else if last {
                0
            } else {
                1
            };
            points.push((xe, y));
            if !last {
                points.push((xe, lanes[i + 1]));
            }
            right = !right;
        }
        let wp = points;
        let castle = *wp.last().unwrap();
        let castle_approach = (castle.0 - wp[wp.len() - 2].0, castle.1 - wp[wp.len() - 2].1);
        let walls = castle_walls(castle, castle_approach, tw, th);

        let pts: Vec<(f32, f32)> = wp
            .iter()
            .map(|&(x, y)| (x as f32 * TILE as f32 + 8.0, y as f32 * TILE as f32 + 8.0))
            .collect();
        let pts = rounded_path(&pts);

        // Enemy movement and the rendered road share this rounded centerline.
        let mut segs = Vec::new();
        let mut cum = 0.0f32;
        for w in pts.windows(2) {
            let (x0, y0) = w[0];
            let (x1, y1) = w[1];
            let len = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
            segs.push(Seg {
                x0,
                y0,
                x1,
                y1,
                len,
                cum,
            });
            cum += len;
        }
        let total = cum - 1.0;

        let mut pathset = HashSet::new();
        let path_radius_sq = (TILE as f32 * 0.75).powi(2);
        for tx in 0..tw {
            for ty in 0..th {
                let cx = (tx * TILE + TILE / 2) as f32;
                let cy = (ty * TILE + TILE / 2) as f32;
                if segs
                    .iter()
                    .any(|seg| distance_sq_to_segment(cx, cy, seg) <= path_radius_sq)
                {
                    pathset.insert((tx, ty));
                }
            }
        }

        // Scenery
        let mut blocked: HashSet<(i32, i32)> = pathset.clone();
        blocked.extend(walls.iter().copied());
        let ptiles: Vec<(i32, i32)> = pathset
            .iter()
            .filter(|&&(x, _)| x >= 0 && x < tw)
            .copied()
            .collect();

        let pdist = |tx: i32, ty: i32| -> i32 {
            ptiles
                .iter()
                .map(|&(px, py)| (tx - px).abs() + (ty - py).abs())
                .min()
                .unwrap_or(99)
        };

        let mut ponds = Vec::new();
        if tw >= 8 && th >= 8 {
            // Generic worlds have no decorative margins, so build the side
            // ponds from the real map edges. The old code placed the right
            // lake at `tw` (one tile outside the map).
            let lake_y_min = 1;
            let lake_y_max_exclusive = th - 5;
            if lake_y_max_exclusive > lake_y_min {
                for x0 in [0, tw - 3] {
                    let lake_y = rnd.next_range(lake_y_min, lake_y_max_exclusive);
                    let lake_tiles = [
                        (x0 + 1, lake_y),
                        (x0, lake_y + 1),
                        (x0 + 1, lake_y + 1),
                        (x0 + 2, lake_y + 1),
                        (x0, lake_y + 2),
                        (x0 + 1, lake_y + 2),
                        (x0 + 2, lake_y + 2),
                        (x0, lake_y + 3),
                        (x0 + 1, lake_y + 3),
                        (x0 + 2, lake_y + 3),
                        (x0 + 1, lake_y + 4),
                    ];
                    ponds.extend(lake_tiles.iter().copied());
                }
                blocked.extend(ponds.iter().copied());
            }
        }

        let mut cands: Vec<(i32, i32)> = (0..tw)
            .flat_map(|x| (0..th).map(move |y| (x, y)))
            .filter(|t| !blocked.contains(t))
            .collect();
        rnd.shuffle(&mut cands);

        let mut decor = Vec::new();
        let mut decor_names: Vec<Option<&'static str>> = vec![None; (tw * th) as usize];

        let edge_dist = |tx: i32, ty: i32| -> i32 { tx.min(ty).min(tw - 1 - tx).min(th - 1 - ty) };

        for &(x, y) in &cands {
            let d = pdist(x, y);
            let edge = edge_dist(x, y);

            // Keep the tiles beside the road mostly open so there is room to
            // build, then thicken the woods towards the map edges. A low
            // frequency noise field splits the fill into organic clumps and
            // clearings so it does not read as an even scatter.
            let base = match d {
                0 | 1 => 0.16,
                2 => 0.24,
                3 => 0.33,
                _ => 0.42,
            };
            let edge_factor = (1.0 - edge as f32 / 6.0).clamp(0.0, 1.0);
            let noise = smooth_noise(x as f32 * 0.19, y as f32 * 0.19);
            let density = (0.90 + 0.40 * noise).clamp(0.45, 1.35);
            let prob = ((base + 0.20 * edge_factor) * density).clamp(0.0, 0.85);
            if rnd.next_f32() > prob {
                continue;
            }

            let rock_weight = 0.07 + 0.09 * edge_factor;
            let used = decor_neighbor_names(&decor_names, tw, th, x, y);
            let mut name =
                pick_decor_name(&mut rnd, used, 0.72, rock_weight, 1.0 - 0.72 - rock_weight);
            if DECOR_TREES.contains(&name) && path_above(&pathset, x, y) {
                name = "bush";
            }
            decor_names[(y * tw + x) as usize] = Some(name);

            let bx = x * TILE;
            let by = y * TILE;
            if DECOR_TREES.contains(&name) {
                // Vary both the size of a grove and where its trunks land.
                let count = 1 + (rnd.next_u32() % 4) as usize;
                let mut spots = vec![(4i32, 15i32), (12, 14), (8, 9), (2, 8), (13, 7)];
                rnd.shuffle(&mut spots);
                for (i, &(ox, oy)) in spots.iter().take(count).enumerate() {
                    let tree = if i % 2 == 0 { name } else { other_tree(name) };
                    decor.push(Decor {
                        ybase: by + oy + rnd.next_range(-1, 2),
                        name: tree,
                        xcenter: bx + ox + rnd.next_range(-1, 2),
                    });
                }
            } else {
                decor.push(Decor {
                    ybase: by + 13 + rnd.next_range(-1, 2),
                    name,
                    xcenter: bx + 8 + rnd.next_range(-3, 4),
                });
            }
            blocked.insert((x, y));
        }
        blocked.insert(castle);

        // The level starts with an empty battlefield: every tower is the
        // player's own build, not a demo leftover.
        let towers = std::collections::HashMap::new();

        let routes = vec![Route {
            spawn_id: 1,
            path_index: 1,
            spawn: (wp[0].0.max(0), wp[0].1),
            segs: segs.clone(),
            total,
        }];
        let spawn_points = routes
            .iter()
            .map(|route| (route.spawn_id, route.spawn))
            .collect();
        let path_distance = path_distance_field(tw, th, &pathset);

        Self {
            tw,
            th,
            pw,
            ph,
            castle,
            pathset,
            segs,
            total,
            routes,
            spawn_points,
            decor,
            ponds: Pond::groups(&ponds),
            walls,
            path_distance,
            plaza: HashSet::new(),
            courtyard: HashSet::new(),
            blocked,
            kingdom_buildings: Vec::new(),
            towers,
        }
    }

    /// Route selected by a 1-based spawn id and 1-based path variant.
    pub fn route_index(&self, spawn: u8, path: u16) -> Option<usize> {
        self.routes
            .iter()
            .position(|route| route.spawn_id == spawn && route.path_index == path)
    }

    #[cfg(test)]
    /// Number of predetermined route variants a spawn point offers.
    pub fn route_count(&self, spawn: u8) -> usize {
        self.routes
            .iter()
            .filter(|route| route.spawn_id == spawn)
            .count()
    }

    /// Highest 1-based spawn id present in the map.
    pub fn spawn_count(&self) -> usize {
        self.routes
            .iter()
            .map(|route| route.spawn_id as usize)
            .max()
            .unwrap_or(0)
    }

    /// First route belonging to a spawn point, used as a fallback when a wave
    /// asks for a path variant the map does not provide.
    pub fn first_route_for(&self, spawn: u8) -> Option<usize> {
        self.routes.iter().position(|route| route.spawn_id == spawn)
    }

    pub fn route_total(&self, route: usize) -> f32 {
        self.routes.get(route).map_or(0.0, |route| route.total)
    }

    #[cfg(test)]
    /// Return (x, y, dx_sign) for a position `s` along route 0.
    pub fn pos_at(&self, s: f32) -> (f32, f32, i32) {
        self.pos_at_offset(s, 0.0)
    }

    #[cfg(test)]
    /// Return (x, y, dx_sign) for a position `s` along route 0, shifted
    /// `lateral` pixels perpendicular to the direction of travel.
    pub fn pos_at_offset(&self, s: f32, lateral: f32) -> (f32, f32, i32) {
        self.pos_at_offset_route(0, s, lateral)
    }

    /// Route-aware movement position with a perpendicular offset.
    ///
    /// Perpendicular offsets keep a group spread across the full width of the
    /// road even where it bends, instead of squeezing everyone onto a single
    /// vertical line.
    pub fn pos_at_offset_route(&self, route: usize, s: f32, lateral: f32) -> (f32, f32, i32) {
        let Some(route) = self.routes.get(route) else {
            return (
                self.castle.0 as f32 * TILE as f32 + 8.0,
                self.castle.1 as f32 * TILE as f32 + 8.0,
                0,
            );
        };
        if route.segs.is_empty() {
            let (x, y) = route.spawn;
            return (
                x as f32 * TILE as f32 + 8.0,
                y as f32 * TILE as f32 + 8.0,
                0,
            );
        }
        let s = s.clamp(0.0, route.total);
        let last = route.segs.last().unwrap();
        for seg in &route.segs {
            if s <= seg.cum + seg.len || std::ptr::eq(seg, last) {
                let f = if seg.len > 0.0 {
                    ((s - seg.cum) / seg.len).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let dir_x = seg.x1 - seg.x0;
                let dir_y = seg.y1 - seg.y0;
                let dx = if dir_x > 0.0 {
                    1
                } else if dir_x < 0.0 {
                    -1
                } else {
                    0
                };
                let (nx, ny) = if seg.len > 0.0 {
                    (-dir_y / seg.len, dir_x / seg.len)
                } else {
                    (0.0, 0.0)
                };
                return (
                    seg.x0 + dir_x * f + nx * lateral,
                    seg.y0 + dir_y * f + ny * lateral,
                    dx,
                );
            }
        }
        (last.x1, last.y1, 0)
    }

    pub fn closest_path_tile(&self, tile: (i32, i32)) -> Option<(i32, i32)> {
        self.pathset.iter().copied().min_by(|a, b| {
            let distance_sq = |(x, y): (i32, i32)| (tile.0 - x).pow(2) + (tile.1 - y).pow(2);
            distance_sq(*a)
                .cmp(&distance_sq(*b))
                .then_with(|| {
                    self.path_progress_at_tile(*a)
                        .total_cmp(&self.path_progress_at_tile(*b))
                })
                .then_with(|| a.cmp(b))
        })
    }

    fn path_progress_at_tile(&self, (tx, ty): (i32, i32)) -> f32 {
        let x = (tx * TILE + TILE / 2) as f32;
        let y = (ty * TILE + TILE / 2) as f32;
        self.segs
            .iter()
            .map(|seg| {
                let dx = seg.x1 - seg.x0;
                let dy = seg.y1 - seg.y0;
                let fraction = if seg.len > 0.0 {
                    (((x - seg.x0) * dx + (y - seg.y0) * dy) / (seg.len * seg.len)).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let nearest_x = seg.x0 + fraction * dx;
                let nearest_y = seg.y0 + fraction * dy;
                (
                    (x - nearest_x).powi(2) + (y - nearest_y).powi(2),
                    seg.cum + fraction * seg.len,
                )
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)))
            .map(|(_, progress)| progress)
            .unwrap_or(0.0)
    }

    #[cfg(test)]
    pub fn speed_scale_at(&self, s: f32) -> f32 {
        self.speed_scale_at_route(0, s)
    }

    pub fn speed_scale_at_route(&self, route: usize, s: f32) -> f32 {
        let Some(route) = self.routes.get(route) else {
            return 1.0;
        };
        if route.segs.is_empty() {
            return 1.0;
        }
        let s = s.clamp(0.0, route.total);
        let last = route.segs.last().unwrap();
        for seg in &route.segs {
            if s <= seg.cum + seg.len || std::ptr::eq(seg, last) {
                return if (seg.y1 - seg.y0).abs() > (seg.x1 - seg.x0).abs() {
                    GROUND_VERTICAL_RATIO
                } else {
                    1.0
                };
            }
        }
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::{distance_sq_to_segment, road_contains, rounded_path, Seg, World};
    use crate::data::GROUND_VERTICAL_RATIO;
    use std::collections::{HashSet, VecDeque};

    #[test]
    fn rounded_path_replaces_right_angle_with_a_smooth_curve() {
        let points = rounded_path(&[(0.0, 0.0), (32.0, 0.0), (32.0, 32.0)]);
        assert_eq!(points.first(), Some(&(0.0, 0.0)));
        assert_eq!(points.last(), Some(&(32.0, 32.0)));
        assert!(points
            .windows(2)
            .any(|pair| pair[0].0 != pair[1].0 && pair[0].1 != pair[1].1));
    }

    #[test]
    fn segment_distance_uses_nearest_point_on_segment() {
        let seg = Seg {
            x0: 0.0,
            y0: 0.0,
            x1: 10.0,
            y1: 0.0,
            len: 10.0,
            cum: 0.0,
        };
        assert_eq!(distance_sq_to_segment(5.0, 3.0, &seg), 9.0);
    }

    #[test]
    fn courtyard_tiles_stay_blocked_but_are_tracked() {
        let first =
            World::from_source(crate::levels::LEVELS[0].map_src, "level1").expect("level 1 parses");
        assert!(first.courtyard.len() >= 4, "level 1 has a gate courtyard");
        for tile in &first.courtyard {
            assert!(
                first.blocked.contains(tile),
                "{tile:?} must stay blocked for normal building"
            );
        }

        let second =
            World::from_source(crate::levels::LEVELS[1].map_src, "level2").expect("level 2 parses");
        assert!(!second.courtyard.is_empty(), "level 2 has a gate courtyard");

        for level in crate::levels::LEVELS {
            let world = World::from_source(level.map_src, level.name).unwrap();
            let authored = level
                .map_src
                .lines()
                .filter(|line| !line.starts_with('#'))
                .flat_map(str::bytes)
                .filter(|&tile| tile == b'x')
                .count();
            assert_eq!(world.courtyard.len(), authored, "{}", level.name);
            assert!(world.courtyard.is_subset(&world.blocked), "{}", level.name);
        }
    }

    #[test]
    fn world_path_tiles_cover_the_enemy_route() {
        let world = World::new(16, 10);
        for seg in &world.segs {
            let mid_x = ((seg.x0 + seg.x1) * 0.5 / 16.0).floor() as i32;
            let mid_y = ((seg.y0 + seg.y1) * 0.5 / 16.0).floor() as i32;
            assert!(world.pathset.contains(&(mid_x, mid_y)));
        }
    }

    #[test]
    fn path_distance_is_zero_on_roads_and_grows_into_the_wilds() {
        let world = World::new(40, 20);
        let tile = crate::data::TILE;
        assert_eq!(
            world.path_distance.len(),
            (world.pw * world.ph) as usize,
            "battle worlds carry a per-pixel road distance field"
        );
        for &(tx, ty) in &world.pathset {
            let x = tx * tile + tile / 2;
            let y = ty * tile + tile / 2;
            let index = (y * world.pw + x) as usize;
            assert_eq!(
                world.path_distance[index], 0,
                "road tile ({tx},{ty}) must stay lit"
            );
        }
        assert!(
            world
                .path_distance
                .iter()
                .any(|&distance| distance >= 8 * tile as u16),
            "the wilds should reach the full darkness falloff"
        );
    }

    #[test]
    fn first_level_route_fits_play_area_and_layout_is_consistent() {
        let world = World::new(40, 20);

        assert!(world.blocked.contains(&world.castle));
        assert!(world.pathset.contains(&world.castle));
        assert!(world.total > 0.0);
        let x_bounds = world.segs.iter().fold((f32::MAX, f32::MIN), |bounds, seg| {
            (
                bounds.0.min(seg.x0).min(seg.x1),
                bounds.1.max(seg.x0).max(seg.x1),
            )
        });
        let y_bounds = world.segs.iter().fold((f32::MAX, f32::MIN), |bounds, seg| {
            (
                bounds.0.min(seg.y0).min(seg.y1),
                bounds.1.max(seg.y0).max(seg.y1),
            )
        });
        assert!(x_bounds.1 - x_bounds.0 <= 32.0 * crate::data::TILE as f32);
        assert!(y_bounds.1 - y_bounds.0 <= 12.0 * crate::data::TILE as f32);
        let left_lake: HashSet<_> = world
            .ponds
            .iter()
            .flat_map(|p| &p.tiles)
            .copied()
            .filter(|(x, _)| *x < 3)
            .collect();
        let left_lake_min_y = left_lake.iter().map(|(_, y)| *y).min().unwrap();
        let left_lake_max_y = left_lake.iter().map(|(_, y)| *y).max().unwrap();
        assert!((left_lake_min_y..=left_lake_max_y).all(|y| left_lake.contains(&(0, y))));

        let bottom_middle_lake: HashSet<_> = world
            .ponds
            .iter()
            .flat_map(|p| &p.tiles)
            .copied()
            .filter(|(x, y)| (14..=22).contains(x) && (14..=18).contains(y))
            .collect();
        assert!(bottom_middle_lake.iter().all(|&(x, y)| {
            world.blocked.contains(&(x, y))
                && !world.pathset.contains(&(x, y))
                && world.segs.iter().all(|seg| {
                    distance_sq_to_segment(
                        (x * crate::data::TILE + crate::data::TILE / 2) as f32,
                        (y * crate::data::TILE + crate::data::TILE / 2) as f32,
                        seg,
                    ) > (32.0 * 32.0)
                })
        }));
        assert!(world.ponds.iter().flat_map(|p| &p.tiles).all(|&(x, y)| {
            [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]
                .iter()
                .any(|tile| world.ponds.iter().any(|p| p.tiles.contains(tile)))
        }));
        assert!(
            world.towers.is_empty(),
            "the first level must not start with demo towers"
        );
        assert!(world
            .decor
            .iter()
            .any(|item| item.xcenter < 3 * crate::data::TILE));
        assert!(world
            .decor
            .iter()
            .any(|item| item.ybase < 3 * crate::data::TILE));
        assert!(world
            .decor
            .iter()
            .any(|item| item.xcenter >= (world.tw - 3) * crate::data::TILE));
    }

    #[test]
    fn authored_dead_trees_place_one_blocking_sprite_per_marker() {
        use super::{LevelLayout, MapKind};
        use crate::data::TILE;

        let source = "1======G\nDDDDDDDD\nDDDDDDDD\nDDDDDDDD";
        let layout = LevelLayout::parse_with_route(source, MapKind::Battle, true, None).unwrap();
        let world = World::from_layout(layout);
        let sprites = crate::sprites::load_all();
        let mut tiles = HashSet::new();
        let mut variants = HashSet::new();
        for item in &world.decor {
            let tile = (item.xcenter / TILE, item.ybase / TILE);
            assert!(tile.1 > 0 && tiles.insert(tile));
            assert!(world.blocked.contains(&tile) && item.is_tree());
            assert!(sprites.contains_key(item.name));
            variants.insert(item.name);
        }
        assert_eq!(tiles.len(), 24);
        assert_eq!(variants.len(), crate::sprites::DEAD_TREES.len());
    }

    #[test]
    fn first_level_uses_multiple_rock_textures() {
        let world = World::new(40, 20);
        let rocks: HashSet<_> = world
            .decor
            .iter()
            .filter(|item| item.name.starts_with("rock"))
            .map(|item| item.name)
            .collect();
        assert!(
            rocks.len() >= 3,
            "expected several rock textures, got {rocks:?}"
        );
    }

    #[test]
    fn no_trees_are_rooted_directly_below_the_road() {
        let world = World::new(40, 20);
        let mut trees = 0;
        for item in &world.decor {
            if !matches!(item.name, "pine" | "oak") {
                continue;
            }
            let tx = (item.xcenter - 1).div_euclid(crate::data::TILE);
            let ty = (item.ybase - 6).div_euclid(crate::data::TILE);
            assert!(
                !world.pathset.contains(&(tx, ty - 1)),
                "tree at ({tx}, {ty}) is rooted directly below the road"
            );
            trees += 1;
        }
        assert!(trees > 0, "expected some trees on the first level");
    }

    #[test]
    fn every_decor_name_has_a_sprite() {
        let sprites = crate::sprites::load_all();
        for world in [World::new(40, 20), World::new(16, 10)] {
            for item in &world.decor {
                assert!(
                    sprites.contains_key(item.name),
                    "decor sprite '{}' is missing",
                    item.name
                );
            }
        }
    }

    #[test]
    fn first_level_gate_walls_seal_the_courtyard_to_the_map_edges() {
        let world = World::new(40, 20);
        assert_eq!(world.castle, (34, 15));
        let walls: HashSet<_> = world.walls.iter().copied().collect();

        // A flanking wall sits two tiles further left than the gate and runs
        // down to the bottom edge. The gate row connects it to the right edge.
        for y in 15..world.th {
            assert!(walls.contains(&(31, y)), "missing left wall tile {y}");
        }
        for x in 31..world.tw {
            if x != 34 {
                assert!(walls.contains(&(x, 15)), "missing gate-row wall tile {x}");
            }
        }
        assert!(walls
            .iter()
            .all(|&tile| { (0..world.tw).contains(&tile.0) && (0..world.th).contains(&tile.1) }));
        assert!(walls.iter().all(|&tile| world.blocked.contains(&tile)));
        assert!(walls.iter().all(|&tile| !world.pathset.contains(&tile)));
    }

    #[test]
    fn gates_on_the_map_edge_have_no_courtyard_walls() {
        assert!(World::new(16, 10).walls.is_empty());
    }

    #[test]
    fn closest_path_tile_uses_distance_then_spawn_order() {
        let world = World::new(16, 10);
        let mut found_tie = false;
        for tile in (0..world.tw).flat_map(|x| (0..world.th).map(move |y| (x, y))) {
            let closest_distance = world
                .pathset
                .iter()
                .map(|&(x, y)| (tile.0 - x).pow(2) + (tile.1 - y).pow(2))
                .min()
                .unwrap();
            let tied: Vec<_> = world
                .pathset
                .iter()
                .copied()
                .filter(|&(x, y)| (tile.0 - x).pow(2) + (tile.1 - y).pow(2) == closest_distance)
                .collect();
            if tied.len() > 1 {
                found_tie = true;
                let expected = tied
                    .into_iter()
                    .min_by(|a, b| {
                        world
                            .path_progress_at_tile(*a)
                            .total_cmp(&world.path_progress_at_tile(*b))
                            .then_with(|| a.cmp(b))
                    })
                    .unwrap();
                assert_eq!(world.closest_path_tile(tile), Some(expected));
            }
        }
        assert!(found_tie);
    }

    #[test]
    fn path_offsets_are_perpendicular_to_the_direction_of_travel() {
        let world = World::new(40, 20);
        let horizontal = world
            .segs
            .iter()
            .find(|seg| seg.len > 20.0 && (seg.x1 - seg.x0).abs() > (seg.y1 - seg.y0).abs())
            .unwrap();
        let horizontal_s = horizontal.cum + horizontal.len / 2.0;
        let (x0, y0, _) = world.pos_at(horizontal_s);
        let (x1, y1, _) = world.pos_at_offset(horizontal_s, 6.0);
        assert!((x1 - x0).abs() < 1e-3);
        assert!((y1 - y0).abs() > 5.9);

        let vertical = world
            .segs
            .iter()
            .find(|seg| seg.len > 20.0 && (seg.y1 - seg.y0).abs() > (seg.x1 - seg.x0).abs())
            .unwrap();
        let vertical_s = vertical.cum + vertical.len / 2.0;
        let (x0, y0, _) = world.pos_at(vertical_s);
        let (x1, y1, _) = world.pos_at_offset(vertical_s, 6.0);
        assert!((x1 - x0).abs() > 5.9);
        assert!((y1 - y0).abs() < 1e-3);
    }

    #[test]
    fn movement_speed_is_reduced_on_vertical_path_segments() {
        let world = World::new(16, 10);
        let horizontal_s = world
            .segs
            .iter()
            .find(|seg| (seg.x1 - seg.x0).abs() > (seg.y1 - seg.y0).abs())
            .map(|seg| seg.cum + seg.len / 2.0)
            .unwrap();
        let vertical_s = world
            .segs
            .iter()
            .find(|seg| (seg.y1 - seg.y0).abs() > (seg.x1 - seg.x0).abs())
            .map(|seg| seg.cum + seg.len / 2.0)
            .unwrap();

        assert_eq!(world.speed_scale_at(horizontal_s), 1.0);
        assert_eq!(world.speed_scale_at(vertical_s), GROUND_VERTICAL_RATIO);
    }

    #[test]
    fn rasterized_road_mask_matches_point_sampling() {
        let (segments, _) = super::route_segs(&[(0, 0), (1, 0), (1, 2), (4, 2)]);
        let (w, h) = (70, 48);
        let mut mask = vec![false; w * h];
        super::rasterize_roads(&mut mask, w, h, &segments);
        for y in 0..h {
            for x in 0..w {
                assert_eq!(
                    mask[y * w + x],
                    road_contains(&segments, x as i32, y as i32)
                );
            }
        }
    }

    #[test]
    fn varied_road_edges_stay_connected_through_a_turn() {
        let points = rounded_path(&[(8.0, 24.0), (88.0, 24.0), (88.0, 104.0)]);
        let segs: Vec<Seg> = points
            .windows(2)
            .scan(0.0, |cum, pair| {
                let len =
                    ((pair[1].0 - pair[0].0).powi(2) + (pair[1].1 - pair[0].1).powi(2)).sqrt();
                let seg = Seg {
                    x0: pair[0].0,
                    y0: pair[0].1,
                    x1: pair[1].0,
                    y1: pair[1].1,
                    len,
                    cum: *cum,
                };
                *cum += len;
                Some(seg)
            })
            .collect();
        let road: HashSet<(i32, i32)> = (0..120)
            .flat_map(|y| (0..120).map(move |x| (x, y)))
            .filter(|&(x, y)| road_contains(&segs, x, y))
            .collect();
        let start = (8, 24);
        let mut visited = HashSet::from([start]);
        let mut queue = VecDeque::from([start]);
        while let Some((x, y)) = queue.pop_front() {
            for next in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
                if road.contains(&next) && visited.insert(next) {
                    queue.push_back(next);
                }
            }
        }
        assert!(visited.contains(&(88, 104)));
        assert!(visited.len() == road.len());
    }

    #[test]
    fn road_width_varies_while_retaining_the_same_dirt_texture() {
        let seg = Seg {
            x0: 8.0,
            y0: 24.0,
            x1: 104.0,
            y1: 24.0,
            len: 96.0,
            cum: 0.0,
        };
        let widths: HashSet<usize> = (16..96)
            .map(|x| (0..48).filter(|&y| road_contains(&[seg], x, y)).count())
            .collect();
        assert!(widths.len() > 1);
        assert_eq!(super::path_px(23, 18), super::dirt_px(23, 18));
    }

    #[test]
    fn generic_world_ponds_stay_inside_the_map_and_block_building() {
        for (tw, th) in [(16, 10), (24, 16), (8, 8), (8, 12), (12, 8)] {
            let world = World::new(tw, th);
            assert!(!world.ponds.is_empty(), "{tw}x{th} should have side ponds");
            for &(x, y) in world.ponds.iter().flat_map(|p| &p.tiles) {
                assert!(
                    (0..tw).contains(&x) && (0..th).contains(&y),
                    "pond tile ({x},{y}) outside {tw}x{th} map"
                );
                assert!(
                    world.blocked.contains(&(x, y)),
                    "pond tile ({x},{y}) must be blocked"
                );
            }
        }

        let tiny = World::new(7, 7);
        assert!(
            tiny.ponds.is_empty(),
            "maps smaller than 8x8 should not carve side ponds"
        );
    }
}
