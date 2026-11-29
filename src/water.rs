//! Flowing water. No Bevy here.
//!
//! Sources never move. Other water is worked out from its neighbours: it falls
//! straight down, and spreads up to seven blocks sideways where it cannot fall.

use crate::world::{Block, SIZE_X, SIZE_Y, SIZE_Z, World};
use std::collections::HashSet;

/// Seconds between two steps of the flow.
pub const STEP_SECONDS: f32 = 0.25;
const SIDES: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

/// The cells that may change at the next step.
#[derive(Default)]
pub struct Flow {
    waiting: HashSet<[i32; 3]>,
}

/// Does water rest on what is below this cell, so that it spreads sideways?
fn held_up(world: &World, x: i32, y: i32, z: i32) -> bool {
    if y == 0 {
        return true;
    }
    let below = world.get(x, y - 1, z);
    below.solid() || below == Block::Water
}

/// What a cell should hold, judging by its neighbours.
fn wanted(world: &World, [x, y, z]: [i32; 3]) -> Block {
    let current = world.get(x, y, z);
    let flowing = current.water_level().is_some_and(|level| level > 0);
    if current != Block::Air && !flowing {
        return current;
    }
    let mut sources = 0;
    let mut level = 8;
    for (dx, dz) in SIDES {
        let (nx, nz) = (x + dx, z + dz);
        let Some(there) = world.get(nx, y, nz).water_level() else {
            continue;
        };
        sources += i32::from(there == 0);
        if there == 0 || held_up(world, nx, y, nz) {
            level = level.min(there + 1);
        }
    }
    // Two sources side by side fill the gap with a new source.
    if sources >= 2 && held_up(world, x, y, z) {
        Block::Water
    } else if world.get(x, y + 1, z).is_water() {
        Block::Water1
    } else if level <= 7 {
        Block::water(level)
    } else {
        Block::Air
    }
}

impl Flow {
    /// Finds water that was still moving when the world was saved.
    pub fn new(world: &World) -> Self {
        let mut flow = Flow::default();
        for x in 0..SIZE_X {
            for y in 0..SIZE_Y {
                for z in 0..SIZE_Z {
                    let block = world.get(x, y, z);
                    let unsettled = match block.water_level() {
                        Some(level) => level > 0,
                        None => {
                            block == Block::Air
                                && (world.get(x, y + 1, z).is_water()
                                    || SIDES
                                        .iter()
                                        .any(|&(dx, dz)| world.get(x + dx, y, z + dz).is_water()))
                        }
                    };
                    if unsettled {
                        flow.waiting.insert([x, y, z]);
                    }
                }
            }
        }
        flow
    }

    /// Call after a block changes: it and its neighbours are looked at again.
    pub fn touch(&mut self, [x, y, z]: [i32; 3]) {
        for (dx, dy, dz) in [
            (0, 0, 0),
            (1, 0, 0),
            (-1, 0, 0),
            (0, 1, 0),
            (0, -1, 0),
            (0, 0, 1),
            (0, 0, -1),
        ] {
            let cell = [x + dx, y + dy, z + dz];
            if World::in_bounds(cell[0], cell[1], cell[2]) {
                self.waiting.insert(cell);
            }
        }
    }

    /// Moves the water one step. Returns the cells that changed.
    pub fn step(&mut self, world: &mut World) -> Vec<[i32; 3]> {
        // Decide everything first, so the order of the cells does not matter.
        let changes: Vec<([i32; 3], Block)> = std::mem::take(&mut self.waiting)
            .into_iter()
            .filter_map(|cell| {
                let block = wanted(world, cell);
                (block != world.get(cell[0], cell[1], cell[2])).then_some((cell, block))
            })
            .collect();
        for &([x, y, z], block) in &changes {
            world.set(x, y, z, block);
        }
        changes
            .into_iter()
            .map(|(cell, _)| {
                self.touch(cell);
                cell
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn floor() -> World {
        let mut w = World::empty();
        for x in 0..SIZE_X {
            for z in 0..SIZE_Z {
                w.set(x, 0, z, Block::Stone);
            }
        }
        w
    }

    /// Runs the flow until nothing moves. Panics if it never stops.
    fn settle(flow: &mut Flow, world: &mut World) {
        for _ in 0..200 {
            if flow.step(world).is_empty() {
                return;
            }
        }
        panic!("water never settled");
    }

    fn water_cells(w: &World) -> usize {
        let mut found = 0;
        for x in 0..SIZE_X {
            for y in 0..SIZE_Y {
                for z in 0..SIZE_Z {
                    found += usize::from(w.get(x, y, z).is_water());
                }
            }
        }
        found
    }

    #[test]
    fn a_source_spreads_seven_blocks_and_dries_up_again() {
        let mut w = floor();
        let mut flow = Flow::default();
        w.set(40, 1, 40, Block::Water);
        flow.touch([40, 1, 40]);
        settle(&mut flow, &mut w);
        assert_eq!(w.get(41, 1, 40), Block::Water1);
        assert_eq!(w.get(47, 1, 40), Block::Water7);
        assert_eq!(w.get(48, 1, 40), Block::Air);
        assert_eq!(w.get(43, 1, 44), Block::Water7);
        // A diamond of radius seven.
        assert_eq!(water_cells(&w), 113);
        w.set(40, 1, 40, Block::Stone);
        flow.touch([40, 1, 40]);
        settle(&mut flow, &mut w);
        assert_eq!(water_cells(&w), 0);
    }

    #[test]
    fn water_falls_before_it_spreads() {
        let mut w = floor();
        let mut flow = Flow::default();
        // A source in the air.
        w.set(40, 8, 40, Block::Water);
        flow.touch([40, 8, 40]);
        settle(&mut flow, &mut w);
        for y in 1..8 {
            assert_eq!(w.get(40, y, 40), Block::Water1);
        }
        // The source also spreads one block, and those streams fall too. They
        // spread again only on the floor.
        assert_eq!(w.get(41, 4, 40), Block::Water1);
        assert_eq!(w.get(42, 4, 40), Block::Air);
        assert_eq!(w.get(42, 1, 40), Block::Water2);
        w.set(40, 8, 40, Block::Air);
        flow.touch([40, 8, 40]);
        settle(&mut flow, &mut w);
        assert_eq!(water_cells(&w), 0);
    }

    #[test]
    fn broken_walls_let_water_in_and_two_sources_make_a_third() {
        let mut w = floor();
        for x in 10..15 {
            for z in 10..13 {
                w.set(x, 1, z, Block::Stone);
            }
        }
        w.set(11, 1, 11, Block::Water);
        w.set(12, 1, 11, Block::Stone);
        w.set(13, 1, 11, Block::Water);
        let mut flow = Flow::new(&w);
        settle(&mut flow, &mut w);
        assert_eq!(w.get(12, 1, 11), Block::Stone);
        w.set(12, 1, 11, Block::Air);
        flow.touch([12, 1, 11]);
        settle(&mut flow, &mut w);
        assert_eq!(w.get(12, 1, 11), Block::Water);
    }

    #[test]
    fn unfinished_flow_continues_after_loading() {
        let mut w = floor();
        w.set(40, 1, 40, Block::Water);
        let mut flow = Flow::new(&w);
        flow.step(&mut w);
        flow.step(&mut w);
        // As if the world was saved and loaded here.
        let mut again = Flow::new(&w);
        settle(&mut again, &mut w);
        assert_eq!(water_cells(&w), 113);
    }

    #[test]
    fn torches_stay_dry() {
        let mut w = floor();
        w.set(41, 1, 40, Block::Torch);
        w.set(40, 1, 40, Block::Water);
        let mut flow = Flow::new(&w);
        settle(&mut flow, &mut w);
        assert_eq!(w.get(41, 1, 40), Block::Torch);
    }
}
