//! Items lying on the ground. No Bevy here.

use crate::{
    inventory::{Inventory, Item, STACK, Stack},
    world::{World, collides, has_floor, move_box},
};

/// Half the width and the height of an item's box.
const HALF: f32 = 0.125;
const TALL: f32 = 0.25;
/// Items disappear after five minutes.
const LIFETIME: f32 = 300.0;
/// Most items lying around at once. The oldest go first.
const LIMIT: usize = 400;
const GRAVITY: f32 = 18.0;
/// How close the player must be to pick something up.
const REACH: f32 = 1.5;
/// Seconds before a broken block's item, and a thrown one, can be picked up.
const POP_DELAY: f32 = 0.5;
const THROW_DELAY: f32 = 1.5;
const MERGE_SECONDS: f32 = 0.5;
const MERGE_DISTANCE: f32 = 0.9;
/// Bytes of one item in a save file.
const EACH: usize = 18;

pub struct Loose {
    /// Different for every item while the world is open.
    pub id: u32,
    pub stack: Stack,
    /// Middle of the bottom of its box.
    pub pos: [f32; 3],
    pub age: f32,
    velocity: [f32; 3],
    /// Time until it can be picked up.
    delay: f32,
}

#[derive(Default)]
pub struct Drops {
    pub list: Vec<Loose>,
    next_id: u32,
    random: u32,
    merge_time: f32,
}

impl Drops {
    pub fn add(&mut self, stack: Stack, pos: [f32; 3], velocity: [f32; 3], delay: f32) {
        if self.list.len() >= LIMIT {
            self.list.remove(0);
        }
        self.next_id += 1;
        self.list.push(Loose {
            id: self.next_id,
            stack,
            pos,
            age: 0.0,
            velocity,
            delay,
        });
    }

    /// A repeatable number from -1 to 1, to scatter items.
    fn scatter(&mut self) -> f32 {
        self.random = self
            .random
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        (self.random >> 16) as f32 / 32_768.0 - 1.0
    }

    /// An item that hops out of a broken block or a fallen animal.
    pub fn pop(&mut self, item: Item, [x, y, z]: [f32; 3]) {
        let velocity = [self.scatter() * 1.2, 2.5, self.scatter() * 1.2];
        let stack = Stack { item, count: 1 };
        self.add(stack, [x, y, z], velocity, POP_DELAY);
    }

    /// A stack thrown away by the player, in the direction of `dir`.
    pub fn throw(&mut self, stack: Stack, from: [f32; 3], dir: [f32; 3]) {
        let velocity = [dir[0] * 6.0, dir[1] * 6.0 + 1.0, dir[2] * 6.0];
        self.add(stack, from, velocity, THROW_DELAY);
    }

    /// Moves the items. With a `collector` (the feet of the player and their
    /// inventory) nearby items are picked up. Returns true if any were.
    pub fn update(
        &mut self,
        world: &World,
        mut collector: Option<([f32; 3], &mut Inventory)>,
        dt: f32,
    ) -> bool {
        let mut collected = false;
        self.list.retain_mut(|loose| {
            loose.age += dt;
            loose.delay -= dt;
            fall(loose, world, dt);
            if let Some((player, inventory)) = &mut collector {
                let [x, y, z] = loose.pos;
                let near = (x - player[0]).hypot(z - player[2]) < REACH
                    && y > player[1] - 0.9
                    && y < player[1] + 2.0;
                if near && loose.delay <= 0.0 {
                    let before = loose.stack.count;
                    match inventory.add_stack(loose.stack) {
                        None => {
                            collected = true;
                            return false;
                        }
                        Some(rest) => {
                            collected |= rest.count < before;
                            loose.stack = rest;
                        }
                    }
                }
            }
            loose.age < LIFETIME
        });
        self.merge_time += dt;
        if self.merge_time >= MERGE_SECONDS {
            self.merge_time = 0.0;
            self.merge();
        }
        collected
    }

    /// Joins equal items that lie together.
    fn merge(&mut self) {
        let mut i = 0;
        while i < self.list.len() {
            let mut j = i + 1;
            while j < self.list.len() {
                let (a, b) = (&self.list[i], &self.list[j]);
                let apart: f32 = (0..3).map(|k| (a.pos[k] - b.pos[k]).powi(2)).sum();
                if a.stack.item == b.stack.item
                    && a.stack.count + b.stack.count <= STACK
                    && apart < MERGE_DISTANCE * MERGE_DISTANCE
                {
                    let other = self.list.remove(j);
                    let first = &mut self.list[i];
                    first.stack.count += other.stack.count;
                    first.delay = first.delay.max(other.delay);
                    first.age = first.age.min(other.age);
                } else {
                    j += 1;
                }
            }
            i += 1;
        }
    }

    /// A count, then item, number, position and age of each.
    pub fn write(&self, out: &mut Vec<u8>) {
        let count = self.list.len().min(LIMIT);
        out.extend((count as u16).to_le_bytes());
        for loose in &self.list[..count] {
            out.extend([loose.stack.item.id(), loose.stack.count]);
            let [x, y, z] = loose.pos;
            for value in [x, y, z, loose.age] {
                out.extend(value.to_le_bytes());
            }
        }
    }

    /// Reads what `write` wrote from the front of `bytes`.
    pub fn read(bytes: &mut &[u8]) -> Option<Self> {
        let (count, rest) = bytes.split_first_chunk::<2>()?;
        let count = usize::from(u16::from_le_bytes(*count));
        if count > LIMIT || rest.len() < count * EACH {
            return None;
        }
        let (data, rest) = rest.split_at(count * EACH);
        let mut drops = Drops::default();
        for entry in data.chunks_exact(EACH) {
            let item = Item::from_id(entry[0])?;
            let count = entry[1];
            if count == 0 || count > STACK {
                return None;
            }
            let number = |at: usize| {
                let value =
                    f32::from_le_bytes([entry[at], entry[at + 1], entry[at + 2], entry[at + 3]]);
                value.is_finite().then_some(value)
            };
            let pos = [number(2)?, number(6)?, number(10)?];
            drops.add(Stack { item, count }, pos, [0.0; 3], POP_DELAY);
            if let Some(last) = drops.list.last_mut() {
                last.age = number(14)?;
            }
        }
        *bytes = rest;
        Some(drops)
    }
}

/// Gravity, floating, bumping into blocks and sliding to a stop.
fn fall(loose: &mut Loose, world: &World, dt: f32) {
    // A block was put where the item lies: it moves on top.
    if collides(world, loose.pos, HALF, TALL) {
        loose.pos[1] = loose.pos[1].floor() + 1.001;
        loose.velocity = [0.0; 3];
        return;
    }
    let [x, y, z] = loose.pos;
    let floating = world.water_at([x, y + 0.1, z]);
    if floating {
        let settle = (-5.0 * dt).exp();
        loose.velocity[0] *= settle;
        loose.velocity[2] *= settle;
        loose.velocity[1] = 1.0 + (loose.velocity[1] - 1.0) * settle;
    } else {
        loose.velocity[1] = (loose.velocity[1] - GRAVITY * dt).max(-20.0);
    }
    for axis in [0, 2, 1] {
        let distance = loose.velocity[axis] * dt;
        if move_box(world, &mut loose.pos, HALF, TALL, axis, distance) {
            loose.velocity[axis] = 0.0;
        }
    }
    let resting = loose.velocity[1] <= 0.0 && has_floor(world, loose.pos, HALF, TALL);
    let drag = (if resting { -9.0 } else { -0.8 } * dt).exp();
    loose.velocity[0] *= drag;
    loose.velocity[2] *= drag;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        inventory::SLOTS,
        world::{Block, SIZE_X, SIZE_Z},
    };

    fn floor() -> World {
        let mut w = World::empty();
        for x in 0..SIZE_X {
            for z in 0..SIZE_Z {
                w.set(x, 0, z, Block::Stone);
            }
        }
        w
    }

    fn dirt(count: u8) -> Stack {
        Stack {
            item: Block::Dirt.into(),
            count,
        }
    }

    fn run(drops: &mut Drops, world: &World, seconds: f32) {
        for _ in 0..(seconds / 0.02) as i32 {
            drops.update(world, None, 0.02);
        }
    }

    #[test]
    fn thrown_items_land_and_stay() {
        let world = floor();
        let mut drops = Drops::default();
        drops.throw(dirt(5), [10.5, 2.5, 10.5], [1.0, 0.0, 0.0]);
        run(&mut drops, &world, 5.0);
        let at = drops.list[0].pos;
        assert!(
            (at[1] - 1.0).abs() < 0.01 && at[0] > 12.0 && at[0] < 20.0,
            "{at:?}"
        );
        run(&mut drops, &world, 1.0);
        assert!((drops.list[0].pos[0] - at[0]).abs() < 0.01);
    }

    #[test]
    fn items_are_picked_up_after_a_moment_and_only_when_near() {
        let world = floor();
        let mut drops = Drops::default();
        let mut inventory = Inventory::empty();
        drops.add(dirt(3), [10.5, 1.001, 10.5], [0.0; 3], 0.5);
        let far = [20.0, 1.0, 10.5];
        let near = [11.0, 1.001, 10.5];
        for _ in 0..50 {
            assert!(!drops.update(&world, Some((far, &mut inventory)), 0.02));
        }
        drops.list[0].delay = 0.5;
        assert!(!drops.update(&world, Some((near, &mut inventory)), 0.1));
        let picked = (0..30).any(|_| drops.update(&world, Some((near, &mut inventory)), 0.02));
        assert!(picked);
        assert!(drops.list.is_empty());
        assert_eq!(inventory.slots[0], Some(dirt(3)));
    }

    #[test]
    fn a_full_inventory_leaves_the_rest_on_the_ground() {
        let world = floor();
        let mut drops = Drops::default();
        let mut inventory = Inventory::empty();
        for slot in 0..SLOTS {
            inventory.slots[slot] = Some(dirt(64));
        }
        inventory.slots[3] = Some(dirt(60));
        drops.add(dirt(10), [10.5, 1.001, 10.5], [0.0; 3], 0.0);
        let near = [10.5, 1.001, 10.5];
        assert!(drops.update(&world, Some((near, &mut inventory)), 0.01));
        assert_eq!(drops.list[0].stack, dirt(6));
        assert!(!drops.update(&world, Some((near, &mut inventory)), 0.01));
    }

    #[test]
    fn equal_items_join_old_ones_vanish_and_blocks_push_them_up() {
        let mut world = floor();
        let mut drops = Drops::default();
        drops.add(dirt(40), [10.5, 1.001, 10.5], [0.0; 3], 0.0);
        drops.add(dirt(20), [10.8, 1.001, 10.5], [0.0; 3], 0.0);
        drops.add(dirt(20), [10.6, 1.001, 10.5], [0.0; 3], 0.0);
        run(&mut drops, &world, 1.0);
        let mut counts: Vec<u8> = drops.list.iter().map(|d| d.stack.count).collect();
        counts.sort_unstable();
        assert_eq!(counts, [20, 60]);
        world.set(10, 1, 10, Block::Stone);
        run(&mut drops, &world, 1.0);
        assert!(drops.list.iter().all(|d| d.pos[1] >= 2.0));
        drops.update(&world, None, LIFETIME);
        assert!(drops.list.is_empty());
    }

    #[test]
    fn items_float_in_water() {
        let mut world = floor();
        for y in 1..5 {
            world.set(10, y, 10, Block::Water);
        }
        let mut drops = Drops::default();
        drops.add(dirt(1), [10.5, 1.001, 10.5], [0.0; 3], 0.0);
        run(&mut drops, &world, 8.0);
        assert!(drops.list[0].pos[1] > 4.0, "{:?}", drops.list[0].pos);
    }

    #[test]
    fn saving_keeps_items_and_rejects_nonsense() {
        let mut drops = Drops::default();
        drops.add(dirt(7), [1.0, 2.0, 3.0], [0.0; 3], 0.0);
        drops.list[0].age = 12.0;
        let mut bytes = Vec::new();
        drops.write(&mut bytes);
        bytes.push(5);
        let mut rest = bytes.as_slice();
        let read = Drops::read(&mut rest).unwrap();
        assert_eq!(rest, [5]);
        let loose = &read.list[0];
        assert_eq!(
            (loose.stack, loose.pos, loose.age),
            (dirt(7), [1.0, 2.0, 3.0], 12.0)
        );
        bytes[3] = 65;
        assert!(Drops::read(&mut bytes.as_slice()).is_none());
        assert!(Drops::read(&mut [9, 0].as_slice()).is_none());
    }
}
