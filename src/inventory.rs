//! The hotbar and inventory rules, and where the slots are on screen.
//! No Bevy here.

use crate::world::Block;

pub const HOTBAR: usize = 9;
/// Slots 0..9 are the hotbar, the rest is the main inventory.
pub const SLOTS: usize = 36;
pub const STACK: u8 = 64;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Food {
    Porkchop,
    Beef,
}

/// Item numbers from here up are food, below are blocks.
const FIRST_FOOD: u8 = 128;

impl Food {
    pub const ALL: [Food; 2] = [Food::Porkchop, Food::Beef];

    /// Health points given back by eating one.
    pub fn heals(self) -> u8 {
        4
    }
}

/// Anything that fits in an inventory slot.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Item {
    Block(Block),
    Food(Food),
}

impl From<Block> for Item {
    fn from(block: Block) -> Item {
        Item::Block(block)
    }
}

impl From<Food> for Item {
    fn from(food: Food) -> Item {
        Item::Food(food)
    }
}

impl Item {
    /// The number used in save files.
    pub fn id(self) -> u8 {
        match self {
            Item::Block(block) => block as u8,
            Item::Food(food) => FIRST_FOOD + food as u8,
        }
    }

    /// Air and flowing water are not items.
    pub fn from_id(id: u8) -> Option<Item> {
        if id >= FIRST_FOOD {
            let food = Food::ALL.get(usize::from(id - FIRST_FOOD))?;
            return Some(Item::Food(*food));
        }
        let block = Block::from_id(id)?;
        let flowing = block.water_level().is_some_and(|level| level > 0);
        (block != Block::Air && !flowing).then_some(Item::Block(block))
    }

    pub fn name(self) -> &'static str {
        match self {
            Item::Block(block) => block.name(),
            Item::Food(Food::Porkchop) => "Raw porkchop",
            Item::Food(Food::Beef) => "Raw beef",
        }
    }

    /// Where its picture is in the list made by `textures::load`.
    pub fn icon(self) -> usize {
        match self {
            Item::Block(block) => block as usize,
            Item::Food(food) => Block::COUNT + food as usize,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Stack {
    pub item: Item,
    pub count: u8,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Inventory {
    pub slots: [Option<Stack>; SLOTS],
    /// The stack carried by the mouse in the inventory screen.
    pub held: Option<Stack>,
    /// Selected hotbar slot, 0..9.
    pub selected: usize,
}

impl Inventory {
    pub fn empty() -> Self {
        Inventory {
            slots: [None; SLOTS],
            held: None,
            selected: 0,
        }
    }

    /// What a new creative world begins with: a full stack of every block.
    pub fn starter() -> Self {
        let mut inventory = Inventory::empty();
        let blocks = [
            Block::Grass,
            Block::Dirt,
            Block::Stone,
            Block::Wood,
            Block::Leaves,
            Block::Sand,
            Block::Torch,
            Block::Glowstone,
            Block::Water,
        ];
        for (slot, block) in blocks.into_iter().enumerate() {
            inventory.slots[slot] = Some(Stack {
                item: block.into(),
                count: STACK,
            });
        }
        inventory
    }

    pub fn selected_item(&self) -> Option<Item> {
        self.slots[self.selected].map(|stack| stack.item)
    }

    /// The selected item, if it is a block.
    pub fn selected_block(&self) -> Option<Block> {
        match self.selected_item() {
            Some(Item::Block(block)) => Some(block),
            _ => None,
        }
    }

    /// Takes one item from the selected slot.
    pub fn use_selected(&mut self) {
        if let Some(stack) = &mut self.slots[self.selected] {
            stack.count -= 1;
            if stack.count == 0 {
                self.slots[self.selected] = None;
            }
        }
    }

    /// Moves the hotbar selection, wrapping around at the ends.
    pub fn scroll(&mut self, steps: i32) {
        let next = self.selected as i32 + steps;
        self.selected = next.rem_euclid(HOTBAR as i32) as usize;
    }

    /// Puts as much of `stack` as fits into the given slots: first onto equal
    /// stacks, then into empty slots. Returns what did not fit.
    fn insert(&mut self, mut stack: Stack, range: std::ops::Range<usize>) -> Option<Stack> {
        for slot in &mut self.slots[range.clone()] {
            if let Some(there) = slot {
                if there.item == stack.item {
                    let moved = stack.count.min(STACK - there.count);
                    there.count += moved;
                    stack.count -= moved;
                    if stack.count == 0 {
                        return None;
                    }
                }
            }
        }
        for slot in &mut self.slots[range] {
            if slot.is_none() {
                *slot = Some(stack);
                return None;
            }
        }
        Some(stack)
    }

    /// Collects one item. If everything is full it is lost.
    pub fn add(&mut self, item: impl Into<Item>) {
        let item = item.into();
        if item != Item::Block(Block::Air) {
            self.insert(Stack { item, count: 1 }, 0..SLOTS);
        }
    }

    /// Adds a full stack of an item that is missing, if a slot is free.
    pub fn offer_stack(&mut self, item: impl Into<Item>) {
        let item = item.into();
        let owned = self
            .slots
            .iter()
            .chain([&self.held])
            .flatten()
            .any(|stack| stack.item == item);
        if !owned {
            if let Some(slot) = self.slots.iter_mut().find(|slot| slot.is_none()) {
                *slot = Some(Stack { item, count: STACK });
            }
        }
    }

    /// Pick up, put down, merge or swap a whole stack.
    pub fn left_click(&mut self, slot: usize) {
        match (self.held, self.slots[slot]) {
            (Some(held), Some(there)) if held.item == there.item => {
                let moved = held.count.min(STACK - there.count);
                self.slots[slot] = Some(Stack {
                    count: there.count + moved,
                    ..there
                });
                self.held = (held.count > moved).then_some(Stack {
                    count: held.count - moved,
                    ..held
                });
            }
            (held, there) => {
                self.slots[slot] = held;
                self.held = there;
            }
        }
    }

    /// Pick up half a stack, or put down a single block.
    pub fn right_click(&mut self, slot: usize) {
        match (self.held, self.slots[slot]) {
            (None, Some(there)) => {
                let taken = there.count.div_ceil(2);
                self.held = Some(Stack {
                    count: taken,
                    ..there
                });
                self.slots[slot] = (there.count > taken).then_some(Stack {
                    count: there.count - taken,
                    ..there
                });
            }
            (Some(held), there) => {
                let count = match there {
                    None => 0,
                    Some(there) if there.item == held.item && there.count < STACK => there.count,
                    // A different item: swap, like a left click.
                    Some(there) if there.item != held.item => return self.left_click(slot),
                    Some(_) => return,
                };
                self.slots[slot] = Some(Stack {
                    item: held.item,
                    count: count + 1,
                });
                self.held = (held.count > 1).then_some(Stack {
                    count: held.count - 1,
                    ..held
                });
            }
            (None, None) => {}
        }
    }

    /// Shift + click: move a stack between the hotbar and the main inventory.
    pub fn shift_click(&mut self, slot: usize) {
        if let Some(stack) = self.slots[slot].take() {
            let target = if slot < HOTBAR {
                HOTBAR..SLOTS
            } else {
                0..HOTBAR
            };
            self.slots[slot] = self.insert(stack, target);
        }
    }

    /// Puts the carried stack away when the inventory closes. Anything that
    /// does not fit stays on the mouse for next time.
    pub fn stow(&mut self) {
        if let Some(held) = self.held.take() {
            self.held = self.insert(held, 0..SLOTS);
        }
    }

    /// Two bytes (item number and count) for each slot and the carried stack,
    /// after one byte for the selected slot.
    pub fn write(&self, out: &mut Vec<u8>) {
        out.push(self.selected as u8);
        for stack in self.slots.iter().chain([&self.held]) {
            match stack {
                Some(stack) => out.extend([stack.item.id(), stack.count]),
                None => out.extend([0, 0]),
            }
        }
    }

    /// Number of bytes made by `write`.
    pub const BYTES: usize = 1 + (SLOTS + 1) * 2;

    pub fn read(data: &[u8; Self::BYTES]) -> Option<Self> {
        let mut inventory = Inventory::empty();
        inventory.selected = usize::from(data[0]);
        if inventory.selected >= HOTBAR {
            return None;
        }
        for (i, pair) in data[1..].chunks_exact(2).enumerate() {
            let [id, count] = [pair[0], pair[1]];
            let stack = match (id, count) {
                (0, 0) => None,
                (_, 0) => return None,
                _ if count > STACK => return None,
                _ => Some(Stack {
                    item: Item::from_id(id)?,
                    count,
                }),
            };
            if i < SLOTS {
                inventory.slots[i] = stack;
            } else {
                inventory.held = stack;
            }
        }
        Some(inventory)
    }
}

// Screen layout in pixels.
pub const SLOT: f32 = 52.0;
const MARGIN: f32 = 16.0;
const TITLE: f32 = 34.0;
const GAP: f32 = 12.0;
pub const PANEL_WIDTH: f32 = MARGIN * 2.0 + SLOT * HOTBAR as f32;
pub const PANEL_HEIGHT: f32 = TITLE + SLOT * 4.0 + GAP + MARGIN;

/// Top left corner of a slot inside the inventory panel. The three main rows
/// are on top and the hotbar is at the bottom.
pub fn slot_position(slot: usize) -> [f32; 2] {
    let x = MARGIN + (slot % HOTBAR) as f32 * SLOT;
    let y = if slot < HOTBAR {
        TITLE + SLOT * 3.0 + GAP
    } else {
        TITLE + (slot / HOTBAR - 1) as f32 * SLOT
    };
    [x, y]
}

/// The slot under a point given relative to the panel's top left corner.
pub fn slot_at([x, y]: [f32; 2]) -> Option<usize> {
    (0..SLOTS).find(|&slot| {
        let [left, top] = slot_position(slot);
        (left..left + SLOT).contains(&x) && (top..top + SLOT).contains(&y)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stack(block: Block, count: u8) -> Option<Stack> {
        Some(Stack {
            item: block.into(),
            count,
        })
    }

    /// How many blocks exist in the inventory, including the carried stack.
    fn total(inventory: &Inventory) -> u32 {
        inventory
            .slots
            .iter()
            .chain([&inventory.held])
            .flatten()
            .map(|s| u32::from(s.count))
            .sum()
    }

    #[test]
    fn collecting_stacks_up_to_64() {
        let mut inv = Inventory::empty();
        for _ in 0..70 {
            inv.add(Block::Dirt);
        }
        assert_eq!(inv.slots[0], stack(Block::Dirt, 64));
        assert_eq!(inv.slots[1], stack(Block::Dirt, 6));
        inv.use_selected();
        assert_eq!(inv.slots[0], stack(Block::Dirt, 63));
    }

    #[test]
    fn clicks_move_split_and_swap() {
        let mut inv = Inventory::empty();
        inv.slots[0] = stack(Block::Stone, 9);
        inv.right_click(0);
        assert_eq!(
            (inv.held, inv.slots[0]),
            (stack(Block::Stone, 5), stack(Block::Stone, 4))
        );
        inv.right_click(10);
        assert_eq!(inv.slots[10], stack(Block::Stone, 1));
        inv.left_click(0);
        assert_eq!((inv.held, inv.slots[0]), (None, stack(Block::Stone, 8)));
        inv.slots[1] = stack(Block::Sand, 3);
        inv.left_click(0);
        inv.left_click(1);
        assert_eq!(
            (inv.held, inv.slots[1]),
            (stack(Block::Sand, 3), stack(Block::Stone, 8))
        );
        inv.stow();
        assert_eq!(inv.held, None);
        assert_eq!(total(&inv), 12);
    }

    #[test]
    fn no_blocks_are_created_or_destroyed_by_clicking() {
        let mut inv = Inventory::starter();
        let before = total(&inv);
        let mut random = 12345u32;
        for _ in 0..20_000 {
            random = random.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let slot = (random >> 16) as usize % 14;
            match (random >> 8) % 4 {
                0 => inv.left_click(slot),
                1 => inv.right_click(slot),
                2 => inv.shift_click(slot),
                _ => inv.stow(),
            }
            assert_eq!(total(&inv), before);
            assert!(
                inv.slots
                    .iter()
                    .flatten()
                    .all(|s| (1..=STACK).contains(&s.count))
            );
        }
    }

    #[test]
    fn shift_click_changes_area_and_scroll_wraps() {
        let mut inv = Inventory::starter();
        inv.shift_click(2);
        assert_eq!(inv.slots[2], None);
        assert_eq!(inv.slots[9], stack(Block::Stone, 64));
        inv.shift_click(9);
        assert_eq!(inv.slots[2], stack(Block::Stone, 64));
        inv.scroll(-1);
        assert_eq!(inv.selected, 8);
        inv.scroll(2);
        assert_eq!(inv.selected, 1);
    }

    #[test]
    fn saving_keeps_everything_and_rejects_nonsense() {
        let mut inv = Inventory::starter();
        inv.selected = 6;
        inv.right_click(0);
        let mut bytes = Vec::new();
        inv.write(&mut bytes);
        let mut data: [u8; Inventory::BYTES] = bytes.try_into().unwrap();
        assert!(Inventory::read(&data).unwrap() == inv);
        data[2] = 200; // more than a full stack
        assert!(Inventory::read(&data).is_none());
        data[2] = 1;
        data[0] = 9; // no such hotbar slot
        assert!(Inventory::read(&data).is_none());
    }

    #[test]
    fn food_stacks_apart_from_blocks_and_keeps_its_number() {
        let mut inv = Inventory::empty();
        inv.add(Block::Dirt);
        inv.add(Food::Beef);
        inv.add(Food::Beef);
        inv.add(Food::Porkchop);
        assert_eq!(inv.slots[1].unwrap().count, 2);
        assert_eq!(inv.slots[2].unwrap().item.name(), "Raw porkchop");
        inv.selected = 1;
        assert_eq!(inv.selected_block(), None);
        let mut bytes = Vec::new();
        inv.write(&mut bytes);
        assert!(Inventory::read(&bytes.try_into().unwrap()).unwrap() == inv);
        for id in 0..=255 {
            if let Some(item) = Item::from_id(id) {
                assert_eq!(item.id(), id);
            }
        }
        assert_eq!(Item::from_id(Block::Water1 as u8), None);
    }

    #[test]
    fn every_slot_can_be_found_on_screen() {
        for slot in 0..SLOTS {
            let [x, y] = slot_position(slot);
            assert_eq!(slot_at([x + 1.0, y + 1.0]), Some(slot));
            assert_eq!(slot_at([x + SLOT - 1.0, y + SLOT - 1.0]), Some(slot));
            assert!(x + SLOT <= PANEL_WIDTH && y + SLOT <= PANEL_HEIGHT);
        }
        assert_eq!(slot_at([2.0, 2.0]), None);
    }
}
