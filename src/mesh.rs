//! Turns blocks into triangles, with shading baked into the corner colours.
//! No Bevy here.

use crate::{
    atlas,
    light::Light,
    mobs::Part,
    world::{Block, CHUNK, SIZE_X, SIZE_Y, SIZE_Z, World, water_height},
};

/// Nothing is darker than this.
const DARKEST: f32 = 0.04;
/// Colours of the light from the night sky and from torches.
const NIGHT_SKY: [f32; 3] = [0.20, 0.23, 0.32];
const LAMP: [f32; 3] = [1.0, 0.88, 0.66];
/// How solid water looks, from 0 (invisible) to 1.
const WATER_ALPHA: f32 = 0.72;
/// Darkening of corners, from "boxed in" to "open".
const CORNERS: [f32; 4] = [0.5, 0.68, 0.84, 1.0];

/// Choices that change how the world looks.
#[derive(Clone, Copy)]
pub struct Style {
    /// Blocks whose textures have holes, indexed by block number.
    pub see_through: [bool; Block::COUNT],
    /// Dark corners and sides, and shade under roofs and trees. When off, all
    /// blocks are evenly lit by day.
    pub shadows: bool,
    pub night: bool,
}

#[derive(Default)]
pub struct MeshData {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub colors: Vec<[f32; 4]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

/// Neighbour direction, brightness, and four corners (counter-clockwise).
const FACES: [([i32; 3], f32, [[f32; 3]; 4]); 6] = [
    (
        [1, 0, 0],
        0.80,
        [[1., 0., 0.], [1., 1., 0.], [1., 1., 1.], [1., 0., 1.]],
    ),
    (
        [-1, 0, 0],
        0.80,
        [[0., 0., 1.], [0., 1., 1.], [0., 1., 0.], [0., 0., 0.]],
    ),
    (
        [0, 1, 0],
        1.00,
        [[0., 1., 1.], [1., 1., 1.], [1., 1., 0.], [0., 1., 0.]],
    ),
    (
        [0, -1, 0],
        0.55,
        [[0., 0., 0.], [1., 0., 0.], [1., 0., 1.], [0., 0., 1.]],
    ),
    (
        [0, 0, 1],
        0.68,
        [[0., 0., 1.], [1., 0., 1.], [1., 1., 1.], [0., 1., 1.]],
    ),
    (
        [0, 0, -1],
        0.68,
        [[1., 0., 0.], [0., 0., 0.], [0., 1., 0.], [1., 1., 0.]],
    ),
];

/// Where a corner of a face lies on its texture (0,0 is the top left).
/// Side textures stay upright and are never mirrored.
fn face_uv(dir: [i32; 3], [x, y, z]: [f32; 3]) -> [f32; 2] {
    match dir {
        [1, 0, 0] => [1.0 - z, 1.0 - y],
        [-1, 0, 0] => [z, 1.0 - y],
        [0, 0, 1] => [x, 1.0 - y],
        [0, 0, -1] => [1.0 - x, 1.0 - y],
        [0, 1, 0] => [x, z],
        _ => [x, 1.0 - z],
    }
}

fn to_linear(c: f32) -> f32 {
    c.powf(2.2)
}

/// The colour of light, from the sky and lamp levels (0 to 15) at a place.
pub fn light_color(sky: f32, lamp: f32, style: &Style) -> [f32; 3] {
    let curve = |level: f32| (level / f32::from(crate::light::FULL)).powf(1.5);
    let sky = if style.shadows { curve(sky) } else { 1.0 };
    let lamp = curve(lamp);
    std::array::from_fn(|c| {
        let tint = if style.night { NIGHT_SKY[c] } else { 1.0 };
        (sky * tint).max(lamp * LAMP[c]).max(DARKEST)
    })
}

/// Colour of one corner of a face: the average light of the open cells that
/// touch it, darkened where blocks box the corner in.
fn corner_color(
    world: &World,
    light: &Light,
    style: &Style,
    block: [i32; 3],
    dir: [i32; 3],
    corner: [f32; 3],
) -> [f32; 3] {
    let front: [i32; 3] = std::array::from_fn(|a| block[a] + dir[a]);
    // The two directions along the face that lead towards this corner.
    let mut sides = [[0i32; 3]; 2];
    let mut found = 0;
    for a in 0..3 {
        if dir[a] == 0 {
            sides[found][a] = if corner[a] > 0.5 { 1 } else { -1 };
            found += 1;
        }
    }
    let at = |u: i32, v: i32| -> [i32; 3] {
        std::array::from_fn(|a| front[a] + sides[0][a] * u + sides[1][a] * v)
    };
    let blocked = |[x, y, z]: [i32; 3]| y < 0 || world.get(x, y, z).blocks_light();
    let (first, second, diagonal) = (at(1, 0), at(0, 1), at(1, 1));
    let (a, b) = (blocked(first), blocked(second));
    let open = if a && b {
        0
    } else {
        3 - usize::from(a) - usize::from(b) - usize::from(blocked(diagonal))
    };

    let mut sky = 0.0;
    let mut lamp = 0.0;
    let mut count = 0.0;
    for (cell, usable) in [
        (front, true),
        (first, !a),
        (second, !b),
        // Light cannot squeeze diagonally between two blocks.
        (diagonal, !(a && b) && !blocked(diagonal)),
    ] {
        if usable {
            let [x, y, z] = cell;
            sky += f32::from(light.sky(x, y, z));
            lamp += f32::from(light.block(x, y, z));
            count += 1.0;
        }
    }
    let corner_shade = if style.shadows { CORNERS[open] } else { 1.0 };
    light_color(sky / count, lamp / count, style).map(|v| v * corner_shade)
}

impl MeshData {
    /// Adds a square made of two triangles.
    /// Adds another shape to this one.
    fn append(&mut self, other: MeshData) {
        let start = self.positions.len() as u32;
        self.positions.extend(other.positions);
        self.normals.extend(other.normals);
        self.colors.extend(other.colors);
        self.uvs.extend(other.uvs);
        self.indices
            .extend(other.indices.into_iter().map(|i| start + i));
    }

    fn square(
        &mut self,
        corners: [[f32; 3]; 4],
        normal: [i32; 3],
        colors: [[f32; 3]; 4],
        uvs: [[f32; 2]; 4],
    ) {
        let start = self.positions.len() as u32;
        for i in 0..4 {
            self.positions.push(corners[i]);
            self.normals.push(normal.map(|v| v as f32));
            let [r, g, b] = colors[i].map(to_linear);
            self.colors.push([r, g, b, 1.0]);
            self.uvs.push(uvs[i]);
        }
        // Split along the brighter diagonal so shading looks even.
        let order = if colors[1][1] + colors[3][1] > colors[0][1] + colors[2][1] {
            [1, 2, 3, 1, 3, 0]
        } else {
            [0, 1, 2, 0, 2, 3]
        };
        self.indices.extend(order.map(|i| start + i));
    }
}

/// A torch is a thin stick. It uses the middle two sixteenths of its texture.
fn add_torch(mesh: &mut MeshData, [x, y, z]: [i32; 3]) {
    const LOW: f32 = 7.0 / 16.0;
    const HIGH: f32 = 9.0 / 16.0;
    const TALL: f32 = 10.0 / 16.0;
    let tile = Block::Torch.tile(0);
    for (dir, _, corners) in FACES {
        let points = corners.map(|[cx, cy, cz]| {
            let narrow = |c: f32| if c > 0.5 { HIGH } else { LOW };
            [
                x as f32 + narrow(cx),
                y as f32 + cy * TALL,
                z as f32 + narrow(cz),
            ]
        });
        let uvs = corners.map(|c| {
            let [u, v] = face_uv(dir, c);
            // Part of the texture shown on this face: top, bottom or side.
            let (top, bottom) = match dir[1] {
                1 => (6.0 / 16.0, 8.0 / 16.0),
                -1 => (14.0 / 16.0, 1.0),
                _ => (6.0 / 16.0, 1.0),
            };
            atlas::tile_uv(tile, LOW + u * (HIGH - LOW), top + v * (bottom - top))
        });
        mesh.square(points, dir, [[1.0; 3]; 4], uvs);
    }
}

/// Builds the visible faces of one chunk (a 16 x 16 column of blocks).
/// Faces hidden between two solid blocks are skipped.
pub fn chunk_mesh(world: &World, light: &Light, cx: i32, cz: i32, style: &Style) -> MeshData {
    let mut mesh = MeshData::default();
    for x in cx * CHUNK..(cx + 1) * CHUNK {
        for z in cz * CHUNK..(cz + 1) * CHUNK {
            for y in 0..SIZE_Y {
                let block = world.get(x, y, z);
                // Water is see-through and drawn separately.
                if block == Block::Air || block.is_water() {
                    continue;
                }
                if block == Block::Torch {
                    add_torch(&mut mesh, [x, y, z]);
                    continue;
                }
                for (dir, side_shade, corners) in FACES {
                    let shade = if style.shadows { side_shade } else { 1.0 };
                    let n = [x + dir[0], y + dir[1], z + dir[2]];
                    let next = world.get(n[0], n[1], n[2]);
                    // Between two equal blocks nothing is drawn, holes or not.
                    let visible = matches!(next, Block::Air | Block::Torch)
                        || next.is_water()
                        || (next != block && style.see_through[next as usize]);
                    if n[1] < 0 || !visible {
                        continue;
                    }
                    let colors = corners.map(|c| {
                        if block.emitted_light() > 0 {
                            [1.0; 3]
                        } else {
                            corner_color(world, light, style, [x, y, z], dir, c).map(|v| v * shade)
                        }
                    });
                    let tile = block.tile(dir[1]);
                    let points =
                        corners.map(|c| [x as f32 + c[0], y as f32 + c[1], z as f32 + c[2]]);
                    let uvs = corners.map(|c| {
                        let [u, v] = face_uv(dir, c);
                        atlas::tile_uv(tile, u, v)
                    });
                    mesh.square(points, dir, colors, uvs);
                }
            }
        }
    }
    mesh
}

/// The point a chunk's water mesh is measured from. Drawing see-through
/// things from far to near needs each to have its own position.
pub fn water_center(cx: i32, cz: i32) -> [f32; 3] {
    let half = CHUNK as f32 / 2.0;
    [
        (cx * CHUNK) as f32 + half,
        SIZE_Y as f32 / 2.0,
        (cz * CHUNK) as f32 + half,
    ]
}

/// Height of one corner of a water block's surface. Blocks sharing the corner
/// get the same answer, so the surface has no gaps.
fn corner_height(world: &World, [x, y, z]: [i32; 3], cx: i32, cz: i32) -> f32 {
    let (mut total, mut count) = (0.0, 0.0);
    for nx in [x + cx - 1, x + cx] {
        for nz in [z + cz - 1, z + cz] {
            if world.get(nx, y + 1, nz).is_water() {
                return 1.0;
            }
            if let Some(level) = world.get(nx, y, nz).water_level() {
                total += water_height(level);
                count += 1.0;
            }
        }
    }
    total / count
}

/// The water of one chunk, with positions measured from `water_center`.
pub fn water_mesh(world: &World, light: &Light, cx: i32, cz: i32, style: &Style) -> MeshData {
    let mut mesh = MeshData::default();
    let center = water_center(cx, cz);
    let tile = Block::Water.tile(0);
    for x in cx * CHUNK..(cx + 1) * CHUNK {
        for z in cz * CHUNK..(cz + 1) * CHUNK {
            for y in 0..SIZE_Y {
                if !world.get(x, y, z).is_water() {
                    continue;
                }
                for (dir, side_shade, corners) in FACES {
                    let n = [x + dir[0], y + dir[1], z + dir[2]];
                    let next = world.get(n[0], n[1], n[2]);
                    let open = dir[1] == 1
                        || matches!(next, Block::Air | Block::Torch)
                        || style.see_through[next as usize];
                    if n[1] < 0 || next.is_water() || !open {
                        continue;
                    }
                    // Corners within the block, with the top ones lowered.
                    let shaped = corners.map(|[px, py, pz]| {
                        let height = if py > 0.5 {
                            corner_height(world, [x, y, z], px as i32, pz as i32)
                        } else {
                            0.0
                        };
                        [px, height, pz]
                    });
                    let shade = if style.shadows { side_shade } else { 1.0 };
                    let colors = corners.map(|c| {
                        corner_color(world, light, style, [x, y, z], dir, c).map(|v| v * shade)
                    });
                    let points = shaped.map(|c| {
                        [
                            x as f32 + c[0] - center[0],
                            y as f32 + c[1] - center[1],
                            z as f32 + c[2] - center[2],
                        ]
                    });
                    let uvs = shaped.map(|c| {
                        let [u, v] = face_uv(dir, c);
                        atlas::tile_uv(tile, u, v)
                    });
                    mesh.square(points, dir, colors, uvs);
                }
            }
        }
    }
    for color in &mut mesh.colors {
        color[3] = WATER_ALPHA;
    }
    mesh
}

/// A box with shaded sides. `tile` picks the texture for each direction.
fn cuboid(center: [f32; 3], size: [f32; 3], tile: impl Fn([i32; 3]) -> usize) -> MeshData {
    let mut mesh = MeshData::default();
    for (dir, shade, corners) in FACES {
        let points = corners.map(|c| std::array::from_fn(|a| center[a] + (c[a] - 0.5) * size[a]));
        let uvs = corners.map(|c| {
            let [u, v] = face_uv(dir, c);
            atlas::tile_uv(tile(dir), u, v)
        });
        mesh.square(points, dir, [[shade; 3]; 4], uvs);
    }
    mesh
}

/// One box of an animal, measured from the part's pivot. `skin` and `face`
/// are tile numbers.
pub fn part_mesh(part: &Part, skin: usize, face: usize) -> MeshData {
    cuboid(part.center, part.size, |dir| {
        if part.face && dir == [0, 0, -1] {
            face
        } else {
            skin
        }
    })
}

/// A small copy of a block, for one lying on the ground.
pub fn block_mesh(block: Block, size: f32) -> MeshData {
    cuboid([0.0; 3], [size; 3], |dir| block.tile(dir[1]))
}

/// An upright square showing a whole picture, for flat items on the ground.
pub fn flat_mesh(size: f32) -> MeshData {
    let mut mesh = MeshData::default();
    let (dir, _, corners) = FACES[4];
    let points = corners.map(|c| [(c[0] - 0.5) * size, (c[1] - 0.5) * size, 0.0]);
    let uvs = corners.map(|c| face_uv(dir, c));
    mesh.square(points, dir, [[1.0; 3]; 4], uvs);
    mesh
}

/// The player's arm, standing upright around its middle: a sleeve below, the
/// bare arm and hand above.
pub fn arm_mesh() -> MeshData {
    let mut mesh = cuboid([0.0, 0.17, 0.0], [0.22, 0.56, 0.22], |_| atlas::ARM_TILE);
    mesh.append(cuboid([0.0, -0.43, 0.0], [0.25, 0.64, 0.25], |_| {
        atlas::SLEEVE_TILE
    }));
    mesh
}

/// A picture of `width` x `width` pixels as a flat solid, for the item in the
/// player's hand. It is one unit wide and high, and a sixteenth thick. Its UVs
/// point into the picture itself.
pub fn sprite_mesh(rgba: &[u8], width: usize) -> MeshData {
    const HALF: f32 = 1.0 / 32.0;
    const SIDE: f32 = 0.7;
    let mut mesh = MeshData::default();
    let solid = |x: i32, y: i32| {
        let inside = (0..width as i32).contains(&x) && (0..width as i32).contains(&y);
        inside && rgba[(y as usize * width + x as usize) * 4 + 3] >= 128
    };
    // The front and the back show the whole picture; its holes stay holes.
    for (dir, _, corners) in [FACES[4], FACES[5]] {
        let z = HALF * dir[2] as f32;
        let points = corners.map(|c| [c[0] - 0.5, c[1] - 0.5, z]);
        let uvs = corners.map(|c| [c[0], 1.0 - c[1]]);
        mesh.square(points, dir, [[1.0; 3]; 4], uvs);
    }
    // Thin walls around the outline.
    let step = 1.0 / width as f32;
    for y in 0..width as i32 {
        for x in 0..width as i32 {
            if !solid(x, y) {
                continue;
            }
            let low = [x as f32 * step - 0.5, 0.5 - (y + 1) as f32 * step, -HALF];
            let size = [step, step, HALF * 2.0];
            let uv = [(x as f32 + 0.5) * step, (y as f32 + 0.5) * step];
            for (dir, _, corners) in &FACES[..4] {
                // Rows of the picture count downwards.
                if solid(x + dir[0], y - dir[1]) {
                    continue;
                }
                let points = corners.map(|c| std::array::from_fn(|a| low[a] + c[a] * size[a]));
                mesh.square(points, *dir, [[SIDE; 3]; 4], [uv; 4]);
            }
        }
    }
    mesh
}

/// The chunks that look different after the block at (x, z) changes, not
/// counting changes of light (see `Light::changed_chunks`).
pub fn chunks_to_rebuild(x: i32, z: i32) -> Vec<(i32, i32)> {
    let range = |middle: i32, size: i32| {
        (middle - 1).max(0).div_euclid(CHUNK)..=(middle + 1).min(size - 1).div_euclid(CHUNK)
    };
    let mut chunks = Vec::new();
    for cx in range(x, SIZE_X) {
        for cz in range(z, SIZE_Z) {
            chunks.push((cx, cz));
        }
    }
    chunks
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: Style = Style {
        see_through: [false; Block::COUNT],
        shadows: true,
        night: false,
    };

    fn flat() -> World {
        let mut w = World::empty();
        for x in 0..SIZE_X {
            for z in 0..SIZE_Z {
                w.set(x, 0, z, Block::Stone);
            }
        }
        w
    }

    fn mesh_of(w: &World, style: &Style) -> MeshData {
        chunk_mesh(w, &Light::compute(w), 0, 0, style)
    }

    /// Every triangle must turn the same way as its normal.
    fn assert_outwards(m: &MeshData) {
        for t in m.indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|i| m.positions[t[i] as usize]);
            let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let cross = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let n = m.normals[t[0] as usize];
            assert!(cross[0] * n[0] + cross[1] * n[1] + cross[2] * n[2] > 0.0);
        }
    }

    #[test]
    fn water_is_drawn_apart_from_solid_blocks() {
        let mut w = World::empty();
        w.set(3, 3, 3, Block::Water);
        let water = |w: &World| water_mesh(w, &Light::compute(w), 0, 0, &PLAIN);
        let m = water(&w);
        assert_eq!(m.indices.len(), 36);
        assert!(mesh_of(&w, &PLAIN).indices.is_empty());
        assert_outwards(&m);
        assert!(m.colors.iter().all(|c| c[3] == WATER_ALPHA));
        let center = water_center(0, 0);
        let top = m
            .positions
            .iter()
            .map(|p| p[1] + center[1])
            .fold(0.0, f32::max);
        assert_eq!(top, 3.875);
        // A neighbouring stream: no face between them, and a shared edge.
        w.set(4, 3, 3, Block::Water4);
        let m = water(&w);
        assert_eq!(m.indices.len(), 60);
        assert_outwards(&m);
        let edge: Vec<f32> = (0..m.positions.len())
            .filter(|&i| m.normals[i][1] == 1.0 && m.positions[i][0] + center[0] == 4.0)
            .map(|i| m.positions[i][1])
            .collect();
        assert_eq!(edge.len(), 4);
        assert!(edge.iter().all(|&y| y == edge[0]));
        // The stone face under the water is still there, seen through it.
        w.set(3, 2, 3, Block::Stone);
        assert_eq!(mesh_of(&w, &PLAIN).indices.len(), 36);
    }

    #[test]
    fn animal_parts_point_outwards_and_have_one_face() {
        for species in crate::mobs::Species::ALL {
            let (skin, face) = species.tiles();
            assert_eq!(atlas::NAMES[face], format!("{}_face", atlas::NAMES[skin]));
            for part in species.parts() {
                let m = part_mesh(part, skin, face);
                assert_eq!(m.indices.len(), 36);
                assert_outwards(&m);
            }
        }
    }

    #[test]
    fn dropped_items_have_shapes() {
        let cube = block_mesh(Block::Grass, 0.25);
        assert_eq!(cube.indices.len(), 36);
        assert_outwards(&cube);
        assert!(
            cube.positions
                .iter()
                .all(|p| p.iter().all(|v| v.abs() == 0.125))
        );
        let flat = flat_mesh(0.4);
        assert_eq!(flat.indices.len(), 6);
        assert_outwards(&flat);
        assert!(flat.uvs.contains(&[0.0, 0.0]) && flat.uvs.contains(&[1.0, 1.0]));
    }

    #[test]
    fn the_arm_is_two_boxes() {
        let arm = arm_mesh();
        assert_eq!(arm.indices.len(), 72);
        assert_outwards(&arm);
        assert_eq!(arm.positions.len(), 48);
    }

    #[test]
    fn held_pictures_get_walls_around_their_outline() {
        // Two pixels side by side in the middle of a 4 x 4 picture.
        let mut rgba = vec![0u8; 64];
        for x in [1, 2] {
            rgba[(4 + x) * 4 + 3] = 255;
        }
        let sprite = sprite_mesh(&rgba, 4);
        // Front, back, and six walls.
        assert_eq!(sprite.indices.len(), 8 * 6);
        assert_outwards(&sprite);
        for p in &sprite.positions[8..] {
            assert!(p[0].abs() <= 0.25 && (0.0..=0.25).contains(&p[1]), "{p:?}");
        }
        assert!(sprite.uvs[8..].iter().all(|uv| uv[1] == 0.375));
        assert_eq!(sprite_mesh(&[0; 64], 4).indices.len(), 12);
    }

    #[test]
    fn faces_point_outwards() {
        for block in [Block::Dirt, Block::Torch] {
            let mut w = World::empty();
            w.set(3, 3, 3, block);
            let m = mesh_of(&w, &PLAIN);
            assert_eq!(
                (m.positions.len(), m.uvs.len(), m.indices.len()),
                (24, 24, 36)
            );
            assert_outwards(&m);
        }
    }

    #[test]
    fn textures_are_upright_and_not_mirrored() {
        for (dir, _, corners) in FACES {
            // World directions in which the texture's u and v grow.
            let mut right = [0.0f32; 3];
            let mut down = [0.0f32; 3];
            for c in corners {
                let [u, v] = face_uv(dir, c);
                for a in 0..3 {
                    right[a] += c[a] * (u - 0.5);
                    down[a] += c[a] * (v - 0.5);
                }
            }
            let up = down.map(|d| -d);
            let facing = [
                right[1] * up[2] - right[2] * up[1],
                right[2] * up[0] - right[0] * up[2],
                right[0] * up[1] - right[1] * up[0],
            ];
            for a in 0..3 {
                assert_eq!(facing[a], dir[a] as f32);
            }
            if dir[1] == 0 {
                assert!(up[1] > 0.0);
            }
        }
    }

    #[test]
    fn faces_behind_holes_are_kept() {
        let mut w = World::empty();
        w.set(3, 3, 3, Block::Stone);
        w.set(4, 3, 3, Block::Leaves);
        w.set(5, 3, 3, Block::Leaves);
        let faces = |style: &Style| mesh_of(&w, style).indices.len() / 6;
        assert_eq!(faces(&PLAIN), 14);
        let mut tiles = [false; atlas::NAMES.len()];
        tiles[6] = true;
        let see_through = Block::see_through(&tiles);
        assert!(see_through[Block::Leaves as usize] && !see_through[Block::Stone as usize]);
        // Only the stone face behind the leaves comes back.
        assert_eq!(
            faces(&Style {
                see_through,
                ..PLAIN
            }),
            15
        );
    }

    #[test]
    fn open_ground_is_full_bright_and_night_and_torches_change_it() {
        let mut w = flat();
        let top = |w: &World, style: &Style, x: f32| {
            let m = mesh_of(w, style);
            let i = (0..m.positions.len())
                .find(|&i| m.normals[i][1] == 1.0 && m.positions[i] == [x, 1.0, 5.0])
                .unwrap();
            m.colors[i]
        };
        assert_eq!(top(&w, &PLAIN, 5.0), [1.0, 1.0, 1.0, 1.0]);
        let night = Style {
            night: true,
            ..PLAIN
        };
        let dark = top(&w, &night, 5.0);
        assert!(dark[0] < 0.1 && dark[2] > dark[0]);
        w.set(6, 1, 5, Block::Torch);
        let lit = top(&w, &night, 5.0);
        // Torch light is much brighter than the night and warm in colour.
        assert!(lit[0] > 0.4 && lit[0] > lit[2]);
    }

    #[test]
    fn corners_next_to_blocks_are_darker() {
        let mut w = flat();
        w.set(6, 1, 5, Block::Stone);
        let m = mesh_of(&w, &PLAIN);
        let color = |x: f32| {
            let i = (0..m.positions.len())
                .find(|&i| m.normals[i][1] == 1.0 && m.positions[i] == [x, 1.0, 5.0])
                .unwrap();
            m.colors[i][0]
        };
        assert!(color(6.0) < color(3.0));
    }

    #[test]
    fn turning_shadows_off_lights_everything_evenly() {
        let mut w = flat();
        // A roof and a wall, which both cause shade.
        for x in 3..10 {
            for z in 3..10 {
                w.set(x, 4, z, Block::Stone);
            }
        }
        w.set(12, 1, 5, Block::Stone);
        let darkest = |shadows| {
            mesh_of(&w, &Style { shadows, ..PLAIN })
                .colors
                .iter()
                .map(|color| color[0])
                .fold(1.0, f32::min)
        };
        assert!(darkest(true) < 0.5);
        assert_eq!(darkest(false), 1.0);
    }

    #[test]
    fn every_chunk_changed_by_an_edit_is_rebuilt() {
        let original = World::generate(99, Default::default());
        let meshes = |w: &World, light: &Light, style: &Style| {
            let mut all = Vec::new();
            for cx in 0..SIZE_X / CHUNK {
                for cz in 0..SIZE_Z / CHUNK {
                    all.push(((cx, cz), chunk_mesh(w, light, cx, cz, style)));
                    all.push(((cx, cz), water_mesh(w, light, cx, cz, style)));
                }
            }
            all
        };
        let old_light = Light::compute(&original);
        for shadows in [false, true] {
            let style = Style { shadows, ..PLAIN };
            let before = meshes(&original, &old_light, &style);
            for (x, y, z, placed) in [
                (0, 47, 0, Block::Stone),
                (64, 40, 64, Block::Glowstone),
                (31, 30, 48, Block::Torch),
                (127, 46, 127, Block::Stone),
                (16, 10, 15, Block::Glowstone),
                (47, 20, 32, Block::Water),
            ] {
                let mut edited = World::generate(99, Default::default());
                let block = if edited.get(x, y, z) == Block::Air {
                    placed
                } else {
                    Block::Air
                };
                edited.set(x, y, z, block);
                let new_light = Light::compute(&edited);
                let mut dirty = chunks_to_rebuild(x, z);
                dirty.extend(old_light.changed_chunks(&new_light));
                for ((key, old), (_, new)) in before.iter().zip(meshes(&edited, &new_light, &style))
                {
                    if !dirty.contains(key) {
                        assert!(old.colors == new.colors && old.indices == new.indices);
                        assert!(old.positions == new.positions);
                    }
                }
            }
        }
    }
}
