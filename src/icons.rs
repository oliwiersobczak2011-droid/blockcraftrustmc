//! Draws the little pictures of blocks used in the hotbar and inventory.
//! No Bevy here.

use crate::{atlas::Picture, world::Block};

/// Width and height of an icon in pixels.
pub const ICON: usize = 64;

/// A block seen from a corner, showing its top and two sides. A torch is shown
/// flat. `pictures` are in the order of `atlas::NAMES`.
pub fn draw(block: Block, pictures: &[Picture]) -> Vec<u8> {
    let mut icon = vec![0u8; ICON * ICON * 4];
    if block == Block::Air {
        return icon;
    }
    // Each face: where its texture starts, the screen steps along its width and
    // height, which texture it uses, and its brightness.
    let faces = [
        ([32.0, 2.0], [28.0, 14.0], [-28.0, 14.0], 1, 1.0),
        ([4.0, 16.0], [28.0, 14.0], [0.0, 32.0], 0, 0.8),
        ([32.0, 30.0], [28.0, -14.0], [0.0, 32.0], 0, 0.6),
    ];
    for py in 0..ICON {
        for px in 0..ICON {
            let point = [px as f32 + 0.5, py as f32 + 0.5];
            let found = if block == Block::Torch {
                let [u, v] = point.map(|p| p / ICON as f32);
                Some((u, v, 0, 1.0))
            } else {
                faces.iter().find_map(|&(start, a, b, up, light)| {
                    let (dx, dy) = (point[0] - start[0], point[1] - start[1]);
                    let area = a[0] * b[1] - a[1] * b[0];
                    let u = (dx * b[1] - dy * b[0]) / area;
                    let v = (a[0] * dy - a[1] * dx) / area;
                    let inside = (0.0..1.0).contains(&u) && (0.0..1.0).contains(&v);
                    inside.then_some((u, v, up, light))
                })
            };
            let Some((u, v, up, light)) = found else {
                continue;
            };
            let picture = &pictures[block.tile(up)];
            let x = (u * picture.width as f32) as usize;
            let y = (v * picture.height as f32) as usize;
            let from = (y * picture.width + x) * 4;
            let source = &picture.rgba[from..from + 4];
            if source[3] < 128 {
                continue;
            }
            let to = (py * ICON + px) * 4;
            for c in 0..3 {
                icon[to + c] = (f32::from(source[c]) * light) as u8;
            }
            icon[to + 3] = 255;
        }
    }
    icon
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::atlas::NAMES;

    #[test]
    fn cube_icons_show_three_shaded_faces() {
        // Each texture gets its own red value.
        let pictures: Vec<Picture> = (0..NAMES.len())
            .map(|i| Picture {
                width: 4,
                height: 4,
                rgba: [100 + i as u8 * 10, 0, 0, 255].repeat(16),
            })
            .collect();
        let icon = draw(Block::Grass, &pictures);
        let red = |x: usize, y: usize| icon[(y * ICON + x) * 4];
        assert_eq!(red(32, 16), 100); // top uses grass_top
        assert_eq!(red(16, 40), 88); // left uses grass_side at 80%
        assert_eq!(red(48, 40), 66); // right uses grass_side at 60%
        assert_eq!(icon[3], 0); // the corner is empty
        assert!(draw(Block::Air, &pictures).iter().all(|&b| b == 0));
    }
}
