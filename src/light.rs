//! Light levels from 0 (dark) to 15 (bright), spread block by block.
//! No Bevy here.

use crate::world::{Block, CHUNK, SIZE_X, SIZE_Y, SIZE_Z, World};
use std::collections::VecDeque;

pub const FULL: u8 = 15;
const VOLUME: usize = (SIZE_X * SIZE_Y * SIZE_Z) as usize;
const NEIGHBOURS: [[i32; 3]; 6] = [
    [1, 0, 0],
    [-1, 0, 0],
    [0, 1, 0],
    [0, -1, 0],
    [0, 0, 1],
    [0, 0, -1],
];

/// Two kinds of light are kept apart: from the sky (changes at night) and
/// from torches and glowstone.
pub struct Light {
    sky: Vec<u8>,
    block: Vec<u8>,
}

fn index(x: i32, y: i32, z: i32) -> usize {
    (x + SIZE_X * (z + SIZE_Z * y)) as usize
}

/// How much light is lost on entering a block, or `None` if it stops light.
fn cost(block: Block) -> Option<u8> {
    match block {
        Block::Leaves => Some(2),
        // Deep water gets dark.
        _ if block.is_water() => Some(2),
        _ if block.blocks_light() => None,
        _ => Some(1),
    }
}

/// Lets light flow from the cells in `queue` into their neighbours.
fn spread(world: &World, levels: &mut [u8], mut queue: VecDeque<[i32; 3]>) {
    while let Some([x, y, z]) = queue.pop_front() {
        let level = levels[index(x, y, z)];
        for [dx, dy, dz] in NEIGHBOURS {
            let (nx, ny, nz) = (x + dx, y + dy, z + dz);
            if !World::in_bounds(nx, ny, nz) {
                continue;
            }
            let Some(lost) = cost(world.get(nx, ny, nz)) else {
                continue;
            };
            let next = level.saturating_sub(lost);
            if next > levels[index(nx, ny, nz)] {
                levels[index(nx, ny, nz)] = next;
                queue.push_back([nx, ny, nz]);
            }
        }
    }
}

impl Light {
    pub fn compute(world: &World) -> Self {
        let mut sky = vec![0u8; VOLUME];
        let mut block = vec![0u8; VOLUME];
        // Sunlight falls straight down without getting weaker.
        for x in 0..SIZE_X {
            for z in 0..SIZE_Z {
                for y in (0..SIZE_Y).rev() {
                    if cost(world.get(x, y, z)) != Some(1) {
                        break;
                    }
                    sky[index(x, y, z)] = FULL;
                }
            }
        }
        // Then it spreads sideways and through leaves. Only sunlit cells next
        // to a darker cell need to be visited.
        let mut from_sky = VecDeque::new();
        let mut from_blocks = VecDeque::new();
        for x in 0..SIZE_X {
            for y in 0..SIZE_Y {
                for z in 0..SIZE_Z {
                    let emitted = world.get(x, y, z).emitted_light();
                    if emitted > 0 {
                        block[index(x, y, z)] = emitted;
                        from_blocks.push_back([x, y, z]);
                    }
                    if sky[index(x, y, z)] == FULL
                        && NEIGHBOURS.iter().any(|d| {
                            let (nx, ny, nz) = (x + d[0], y + d[1], z + d[2]);
                            World::in_bounds(nx, ny, nz) && sky[index(nx, ny, nz)] < FULL
                        })
                    {
                        from_sky.push_back([x, y, z]);
                    }
                }
            }
        }
        spread(world, &mut sky, from_sky);
        spread(world, &mut block, from_blocks);
        Light { sky, block }
    }

    /// Light from the sky. Above and beside the world is open sky.
    pub fn sky(&self, x: i32, y: i32, z: i32) -> u8 {
        if World::in_bounds(x, y, z) {
            self.sky[index(x, y, z)]
        } else if y < 0 {
            0
        } else {
            FULL
        }
    }

    pub fn block(&self, x: i32, y: i32, z: i32) -> u8 {
        if World::in_bounds(x, y, z) {
            self.block[index(x, y, z)]
        } else {
            0
        }
    }

    /// The chunks whose drawing differs between two versions of the light.
    pub fn changed_chunks(&self, other: &Light) -> Vec<(i32, i32)> {
        let mut chunks = Vec::new();
        for y in 0..SIZE_Y {
            for z in 0..SIZE_Z {
                for x in 0..SIZE_X {
                    let i = index(x, y, z);
                    if self.sky[i] == other.sky[i] && self.block[i] == other.block[i] {
                        continue;
                    }
                    // Faces use the light of cells up to one block away.
                    for nx in [x - 1, x + 1] {
                        for nz in [z - 1, z + 1] {
                            let key = (
                                nx.clamp(0, SIZE_X - 1) / CHUNK,
                                nz.clamp(0, SIZE_Z - 1) / CHUNK,
                            );
                            if !chunks.contains(&key) {
                                chunks.push(key);
                            }
                        }
                    }
                }
            }
        }
        chunks
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Stone ground with a stone roof over the area 20..41.
    fn roofed() -> World {
        let mut w = World::empty();
        for x in 0..SIZE_X {
            for z in 0..SIZE_Z {
                w.set(x, 0, z, Block::Stone);
                if (20..41).contains(&x) && (20..41).contains(&z) {
                    w.set(x, 4, z, Block::Stone);
                }
            }
        }
        w
    }

    #[test]
    fn sunlight_fades_under_a_roof() {
        let light = Light::compute(&roofed());
        assert_eq!(light.sky(5, 1, 5), 15);
        assert_eq!(light.sky(20, 1, 30), 14);
        assert_eq!(light.sky(24, 1, 30), 10);
        assert_eq!(light.sky(30, 1, 30), 4);
        assert_eq!(light.sky(30, 0, 30), 0);
        assert_eq!(light.sky(30, 5, 30), 15);
    }

    #[test]
    fn torches_and_glowstone_light_their_surroundings() {
        let mut w = roofed();
        w.set(30, 1, 30, Block::Torch);
        let light = Light::compute(&w);
        assert_eq!(light.block(30, 1, 30), 14);
        assert_eq!(light.block(33, 1, 30), 11);
        assert_eq!(light.block(32, 2, 31), 10);
        assert_eq!(light.block(50, 1, 30), 0);
        w.set(30, 1, 30, Block::Glowstone);
        assert_eq!(Light::compute(&w).block(31, 1, 30), 14);
    }

    #[test]
    fn walls_stop_light() {
        let mut w = roofed();
        // A closed stone box around a torch.
        for [dx, dy, dz] in NEIGHBOURS {
            w.set(30 + dx, 2 + dy, 30 + dz, Block::Stone);
        }
        w.set(30, 2, 30, Block::Torch);
        let light = Light::compute(&w);
        assert_eq!(light.block(32, 2, 30), 0);
    }

    #[test]
    fn only_nearby_chunks_change() {
        let mut w = roofed();
        let before = Light::compute(&w);
        assert!(before.changed_chunks(&Light::compute(&w)).is_empty());
        w.set(30, 1, 30, Block::Torch);
        let changed = before.changed_chunks(&Light::compute(&w));
        assert!(changed.contains(&(1, 1)) && !changed.contains(&(5, 5)));
    }
}
