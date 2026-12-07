# Campaign hub

| Area | Files |
| --- | --- |
| Building textures and palettes | `art/*.txt`, `art.rs` |
| Keyboard focus and camera framing | `focus.rs` |
| Hover, selection, and ground highlights | `selection.rs` |
| Upgrade tree layout and hit testing | `menu_layout.rs` |
| Upgrade selection, scrolling, and purchases | `menu_state.rs` |
| Upgrade panel rendering | `menu_draw.rs` |
| Buildings, shadows, and gatehouse | `scene.rs` |
| Fountain | `fountain.rs` |
| Sheep flock | `sheep.rs` |
| Courtyard bounds and wall geometry | `geometry.rs` |
| Nameplates, gate label, and HUD hit areas | `hud.rs` |
| Darkness outside the walls | `../darkness.rs` |

Each building has a tower tree and a kingdom tree. Both share one selection
and scroll position. Use `node_slot` to convert a tree and node index into
a selection slot. Drawing and navigation share the row order and parent-child
relationships from `tree_cache(building)`.

After editing a texture or palette, run `cargo test art_is_well_formed`
to check dimensions and palette characters.
