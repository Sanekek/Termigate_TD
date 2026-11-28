//! Cached courtyard bounds, derived from the wall ring.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use crate::data::TILE;
use crate::game::Game;

pub(in crate::game) struct HubGeometry {
    pub wall_sprites: Vec<&'static str>,
    /// Courtyard in world pixels: `(x0, y0, x1, y1)`.
    pub bounds: Option<(i32, i32, i32, i32)>,
}

impl HubGeometry {
    pub(super) fn build(walls: &[(i32, i32)]) -> Self {
        let bounds = walls.split_first().map(|(&(first_x, first_y), rest)| {
            let (mut min_x, mut min_y, mut max_x, mut max_y) = (first_x, first_y, first_x, first_y);
            for &(x, y) in rest {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
            (
                min_x * TILE,
                min_y * TILE,
                (max_x + 1) * TILE,
                (max_y + 1) * TILE,
            )
        });

        let occupied: HashSet<_> = walls.iter().copied().collect();
        let wall_sprites = walls
            .iter()
            .map(|&(x, y)| {
                let horizontal = occupied.contains(&(x - 1, y)) || occupied.contains(&(x + 1, y));
                let vertical = occupied.contains(&(x, y - 1)) || occupied.contains(&(x, y + 1));
                match (horizontal, vertical) {
                    (true, true) => "wall_tower",
                    (false, true) => "wall_v",
                    _ => "wall_h",
                }
            })
            .collect();
        Self {
            bounds,
            wall_sprites,
        }
    }
}

fn mix(hash: u64, value: i32) -> u64 {
    (hash ^ u64::from(value as u32)).wrapping_mul(0x0000_0100_0000_01b3)
}

/// Order-sensitive FNV-style fingerprint of everything the geometry is
/// derived from. Allocation-free and linear in the wall count.
pub(super) fn fingerprint(walls: &[(i32, i32)]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    hash = mix(hash, walls.len() as i32);
    for &(x, y) in walls {
        hash = mix(mix(hash, x), y);
    }
    hash
}

thread_local! {
    static CACHE: RefCell<Option<(u64, Rc<HubGeometry>)>> = const { RefCell::new(None) };
}

impl Game {
    /// The cached hub geometry for the current world.
    pub(in crate::game) fn hub_geometry(&self) -> Rc<HubGeometry> {
        let walls: &[(i32, i32)] = &self.world.walls;
        let key = fingerprint(walls);
        CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            if let Some((cached_key, geometry)) = cache.as_ref() {
                if *cached_key == key {
                    return Rc::clone(geometry);
                }
            }
            let geometry = Rc::new(HubGeometry::build(walls));
            *cache = Some((key, Rc::clone(&geometry)));
            geometry
        })
    }

    /// The courtyard rectangle in world pixels, derived from the wall ring.
    pub(in crate::game) fn hub_courtyard_bounds(&self) -> Option<(i32, i32, i32, i32)> {
        self.hub_geometry().bounds
    }
}
