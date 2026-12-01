//! The hotbar and inventory rules, and where the slots are on screen.
//! No Bevy here.

use crate::{crafting, tools::Tool, world::Block};

pub const HOTBAR: usize = 9;
/// Slots 0..9 are the hotbar, the rest up to here is the main inventory.
pub const SLOTS: usize = 36;
/// The crafting grid comes after the inventory, row by row. A crafting table
/// shows all 3 x 3 of it, the inventory only the 2 x 2 in its top left corner.
pub const CRAFT_WIDTH: usize = 3;
const POCKET_WIDTH: usize = 2;
/// All slots that hold items.
pub const ALL_SLOTS: usize = SLOTS + CRAFT_WIDTH * CRAFT_WIDTH;
/// The number used for the crafting result, which holds nothing itself.
pub const RESULT: usize = ALL_SLOTS;
pub const STACK: u8 = 64;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Food {
    Porkchop,
    Beef,
}

/// Item numbers from here up are food, below are blocks.
const FIRST_FOOD: u8 = 128;
/// Item numbers of crafting materials.
const STICK: u8 = 160;
const COAL: u8 = 161;
/// Item numbers from here up are tools.
const FIRST_TOOL: u8 = 192;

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
    Stick,
    Coal,
    Tool(Tool),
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
            Item::Stick => STICK,
            Item::Coal => COAL,
            Item::Tool(tool) => FIRST_TOOL + tool.index() as u8,
        }
    }

    /// Air and flowing water are not items.
    pub fn from_id(id: u8) -> Option<Item> {
        match id {
            STICK => return Some(Item::Stick),
            COAL => return Some(Item::Coal),
            _ => {}
        }
        if id >= FIRST_TOOL {
            return Tool::from_index(usize::from(id - FIRST_TOOL)).map(Item::Tool);
        }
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
            Item::Stick => "Stick",
            Item::Coal => "Coal",
            Item::Tool(tool) => tool.name(),
        }
    }

    /// Where its picture is in the list made by `textures::load`.
    pub fn icon(self) -> usize {
        match self {
            Item::Block(block) => block as usize,
            Item::Food(food) => Block::COUNT + food as usize,
            Item::Stick => Block::COUNT + Food::ALL.len(),
            Item::Coal => Block::COUNT + Food::ALL.len() + 1,
            Item::Tool(tool) => Block::COUNT + Food::ALL.len() + 2 + tool.index(),
        }
    }

    /// How many fit in one slot.
    pub fn max_stack(self) -> u8 {
        match self {
            Item::Tool(_) => 1,
            _ => STACK,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Stack {
    pub item: Item,
    pub count: u8,
}

impl Stack {
    /// As much of an item as one slot holds.
    pub fn full(item: Item) -> Stack {
        Stack {
            item,
            count: item.max_stack(),
        }
    }

    /// Two bytes for save files: the item number, then the count. There is only
    /// ever one tool in a stack, so a tool stores its wear plus one instead.
    pub fn to_bytes(stack: Option<Stack>) -> [u8; 2] {
        match stack {
            None => [0, 0],
            Some(Stack {
                item: item @ Item::Tool(tool),
                ..
            }) => [item.id(), tool.wear + 1],
            Some(stack) => [stack.item.id(), stack.count],
        }
    }

    /// The outer `None` means the bytes make no sense.
    pub fn from_bytes([id, number]: [u8; 2]) -> Option<Option<Stack>> {
        if (id, number) == (0, 0) {
            return Some(None);
        }
        if number == 0 {
            return None;
        }
        let (item, count) = match Item::from_id(id)? {
            Item::Tool(tool) => (Item::Tool(tool.used(number - 1)?), 1),
            item if number <= item.max_stack() => (item, number),
            _ => return None,
        };
        Some(Some(Stack { item, count }))
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Inventory {
    pub slots: [Option<Stack>; ALL_SLOTS],
    /// The stack carried by the mouse in the inventory screen.
    pub held: Option<Stack>,
    /// Selected hotbar slot, 0..9.
    pub selected: usize,
    /// A crafting table is open, so the grid is 3 x 3. Not saved.
    pub bench: bool,
}

impl Inventory {
    pub fn empty() -> Self {
        Inventory {
            slots: [None; ALL_SLOTS],
            held: None,
            selected: 0,
            bench: false,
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
            inventory.slots[slot] = Some(Stack::full(block.into()));
        }
        // One of each tool in the middle row of the main inventory.
        for index in 0..Tool::COUNT {
            if let Some(tool) = Tool::from_index(index) {
                inventory.slots[HOTBAR * 2 + index] = Some(Stack::full(Item::Tool(tool)));
            }
        }
        // The rest sits in the lowest row of the main inventory.
        let more = [
            Item::Block(Block::Planks),
            Item::Block(Block::Sandstone),
            Item::Block(Block::StoneBricks),
            Item::Block(Block::CoalOre),
            Item::Coal,
            Item::Stick,
            Item::Block(Block::CraftingTable),
        ];
        for (slot, item) in (SLOTS - HOTBAR..).zip(more) {
            inventory.slots[slot] = Some(Stack::full(item));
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
                    let free = there.item.max_stack().saturating_sub(there.count);
                    let moved = stack.count.min(free);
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

    /// Collects items into the inventory. Returns what did not fit.
    pub fn add_stack(&mut self, stack: Stack) -> Option<Stack> {
        self.insert(stack, 0..SLOTS)
    }

    /// Collects one item. If everything is full it is lost.
    #[cfg(test)]
    pub fn add(&mut self, item: impl Into<Item>) {
        let item = item.into();
        if item != Item::Block(Block::Air) {
            self.add_stack(Stack { item, count: 1 });
        }
    }

    /// How many more of an item the inventory can take.
    fn room(&self, item: Item) -> usize {
        self.slots[..SLOTS]
            .iter()
            .map(|slot| match slot {
                None => usize::from(item.max_stack()),
                Some(there) if there.item == item => {
                    usize::from(item.max_stack().saturating_sub(there.count))
                }
                Some(_) => 0,
            })
            .sum()
    }

    /// Takes one item, or all of them, out of a stack.
    fn split(stack: &mut Option<Stack>, all: bool) -> Option<Stack> {
        let there = (*stack)?;
        let count = if all { there.count } else { 1 };
        *stack = (there.count > count).then_some(Stack {
            count: there.count - count,
            ..there
        });
        Some(Stack { count, ..there })
    }

    /// Removes items from a slot, for dropping them.
    pub fn take_from(&mut self, slot: usize, all: bool) -> Option<Stack> {
        Self::split(self.slots.get_mut(slot)?, all)
    }

    /// Removes items carried by the mouse, for dropping them.
    pub fn take_held(&mut self, all: bool) -> Option<Stack> {
        Self::split(&mut self.held, all)
    }

    /// What the crafting grid makes right now.
    pub fn result(&self) -> Option<Stack> {
        let grid: Vec<Option<Item>> = self.slots[SLOTS..]
            .iter()
            .map(|slot| slot.map(|stack| stack.item))
            .collect();
        crafting::craft(&grid, CRAFT_WIDTH)
    }

    /// Crafts once: uses one item from each filled grid slot.
    pub fn take_result(&mut self) -> Option<Stack> {
        let made = self.result()?;
        for slot in SLOTS..ALL_SLOTS {
            self.take_from(slot, false);
        }
        Some(made)
    }

    /// A click on the result: it goes to the mouse, if it fits there.
    pub fn click_result(&mut self) {
        let Some(made) = self.result() else {
            return;
        };
        let held = match self.held {
            None => made,
            Some(held)
                if held.item == made.item && held.count + made.count <= made.item.max_stack() =>
            {
                Stack {
                    count: held.count + made.count,
                    ..held
                }
            }
            Some(_) => return,
        };
        self.take_result();
        self.held = Some(held);
    }

    /// Shift + click on the result: crafts as often as possible, straight into
    /// the inventory.
    pub fn shift_result(&mut self) {
        let Some(first) = self.result() else {
            return;
        };
        while let Some(made) = self.result() {
            if made.item != first.item || self.room(made.item) < usize::from(made.count) {
                break;
            }
            self.take_result();
            self.add_stack(made);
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
            if let Some(slot) = self.slots[..SLOTS].iter_mut().find(|slot| slot.is_none()) {
                *slot = Some(Stack::full(item));
            }
        }
    }

    /// Pick up, put down, merge or swap a whole stack.
    pub fn left_click(&mut self, slot: usize) {
        match (self.held, self.slots[slot]) {
            (Some(held), Some(there)) if held.item == there.item => {
                let free = there.item.max_stack().saturating_sub(there.count);
                let moved = held.count.min(free);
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
                    Some(there)
                        if there.item == held.item && there.count < held.item.max_stack() =>
                    {
                        there.count
                    }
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

    /// Shift + click: move a stack between the hotbar and the main inventory,
    /// or out of the crafting grid.
    pub fn shift_click(&mut self, slot: usize) {
        let Some(stack) = self.slots[slot].take() else {
            return;
        };
        self.slots[slot] = if slot < HOTBAR {
            self.insert(stack, HOTBAR..SLOTS)
        } else if slot < SLOTS {
            self.insert(stack, 0..HOTBAR)
        } else {
            let rest = self.insert(stack, HOTBAR..SLOTS);
            rest.and_then(|rest| self.insert(rest, 0..HOTBAR))
        };
    }

    /// Closing the inventory: puts away the crafting grid and the carried
    /// stack. Returns what did not fit.
    pub fn close(&mut self) -> Vec<Stack> {
        let mut loose: Vec<Stack> = self.slots[SLOTS..]
            .iter_mut()
            .filter_map(Option::take)
            .collect();
        loose.extend(self.held.take());
        self.bench = false;
        loose
            .into_iter()
            .filter_map(|stack| self.add_stack(stack))
            .collect()
    }

    /// The selected slot, then two bytes (see `Stack::to_bytes`) for each slot
    /// and for the carried stack.
    pub fn write(&self, out: &mut Vec<u8>) {
        out.push(self.selected as u8);
        for &stack in self.slots.iter().chain([&self.held]) {
            out.extend(Stack::to_bytes(stack));
        }
    }

    /// Number of bytes made by `write`.
    pub const BYTES: usize = 1 + (ALL_SLOTS + 1) * 2;
    /// The size when the crafting grid was 2 x 2 (version 0.9).
    pub const POCKET_BYTES: usize = 1 + (SLOTS + 4 + 1) * 2;
    /// The size before there was a crafting grid.
    pub const OLD_BYTES: usize = 1 + (SLOTS + 1) * 2;

    /// Reads any of the three sizes.
    pub fn read(data: &[u8]) -> Option<Self> {
        let stored = match data.len() {
            Self::BYTES => ALL_SLOTS,
            Self::POCKET_BYTES => SLOTS + 4,
            Self::OLD_BYTES => SLOTS,
            _ => return None,
        };
        let mut inventory = Inventory::empty();
        inventory.selected = usize::from(data[0]);
        if inventory.selected >= HOTBAR {
            return None;
        }
        for (i, pair) in data[1..].chunks_exact(2).enumerate() {
            let stack = Stack::from_bytes([pair[0], pair[1]])?;
            if i < stored {
                inventory.slots[i] = stack;
            } else {
                inventory.held = stack;
            }
        }
        Some(inventory)
    }
}

// Screen layout in pixels. `bench` says whether a crafting table is open.
pub const SLOT: f32 = 52.0;
const MARGIN: f32 = 16.0;
const TITLE: f32 = 34.0;
const GAP: f32 = 12.0;
pub const PANEL_WIDTH: f32 = MARGIN * 2.0 + SLOT * HOTBAR as f32;

fn grid_width(bench: bool) -> usize {
    if bench { CRAFT_WIDTH } else { POCKET_WIDTH }
}

/// Top of the main inventory rows, below the crafting grid.
fn rows_top(bench: bool) -> f32 {
    TITLE + SLOT * grid_width(bench) as f32 + GAP
}

pub fn panel_height(bench: bool) -> f32 {
    rows_top(bench) + SLOT * 4.0 + GAP + MARGIN
}

/// Column where the crafting grid starts.
pub fn grid_left(bench: bool) -> f32 {
    MARGIN + SLOT * if bench { 2.0 } else { 4.0 }
}

/// Where the arrow between the grid and the result is.
pub fn arrow_position(bench: bool) -> [f32; 2] {
    let width = grid_width(bench) as f32;
    [
        grid_left(bench) + SLOT * width + 6.0,
        TITLE + SLOT * width / 2.0 - 15.0,
    ]
}

/// Top left corner of a slot inside the panel, if the slot is shown. The
/// crafting grid is at the top, then three main rows, and the hotbar at the
/// bottom.
pub fn slot_position(slot: usize, bench: bool) -> Option<[f32; 2]> {
    let width = grid_width(bench);
    if slot == RESULT {
        let [x, y] = arrow_position(bench);
        // One slot to the right of the arrow's start, level with it.
        return Some([x - 6.0 + SLOT, y + 15.0 - SLOT / 2.0]);
    }
    if slot >= SLOTS {
        let cell = slot - SLOTS;
        let (column, row) = (cell % CRAFT_WIDTH, cell / CRAFT_WIDTH);
        return (column < width && row < width).then(|| {
            [
                grid_left(bench) + SLOT * column as f32,
                TITLE + SLOT * row as f32,
            ]
        });
    }
    let x = MARGIN + (slot % HOTBAR) as f32 * SLOT;
    let y = if slot < HOTBAR {
        rows_top(bench) + SLOT * 3.0 + GAP
    } else {
        rows_top(bench) + (slot / HOTBAR - 1) as f32 * SLOT
    };
    Some([x, y])
}

/// The slot under a point given relative to the panel's top left corner.
pub fn slot_at([x, y]: [f32; 2], bench: bool) -> Option<usize> {
    (0..=RESULT).find(|&slot| {
        slot_position(slot, bench).is_some_and(|[left, top]| {
            (left..left + SLOT).contains(&x) && (top..top + SLOT).contains(&y)
        })
    })
}

/// Is a point, relative to the panel's top left corner, on the panel?
pub fn on_panel([x, y]: [f32; 2], bench: bool) -> bool {
    (0.0..PANEL_WIDTH).contains(&x) && (0.0..panel_height(bench)).contains(&y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::{Kind, Tier};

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
        assert!(inv.close().is_empty());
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
            // Inventory slots and the crafting grid.
            let slot = (random >> 16) as usize % 18;
            let slot = if slot < 14 { slot } else { SLOTS + slot - 14 };
            match (random >> 8) % 4 {
                0 => inv.left_click(slot),
                1 => inv.right_click(slot),
                2 => inv.shift_click(slot),
                _ => assert!(inv.close().is_empty()),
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
        let mut data = bytes;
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
        assert!(Inventory::read(&bytes).unwrap() == inv);
        for id in 0..=255 {
            if let Some(item) = Item::from_id(id) {
                assert_eq!(item.id(), id);
            }
        }
        assert_eq!(Item::from_id(Block::Water1 as u8), None);
    }

    #[test]
    fn crafting_uses_ingredients_and_never_overfills() {
        let mut inv = Inventory::empty();
        inv.slots[SLOTS] = stack(Block::Wood, 3);
        assert_eq!(inv.result(), stack(Block::Planks, 4));
        inv.click_result();
        inv.click_result();
        assert_eq!(inv.held, stack(Block::Planks, 8));
        assert_eq!(inv.slots[SLOTS], stack(Block::Wood, 1));
        // The mouse carries something else: nothing happens.
        inv.held = stack(Block::Sand, 1);
        inv.click_result();
        assert_eq!(inv.slots[SLOTS], stack(Block::Wood, 1));
        inv.held = stack(Block::Planks, 62);
        inv.click_result();
        assert_eq!(inv.slots[SLOTS], stack(Block::Wood, 1));
        inv.held = None;
        inv.slots[SLOTS] = stack(Block::Wood, 20);
        inv.shift_result();
        assert_eq!(inv.slots[0], stack(Block::Planks, 64));
        assert_eq!(inv.slots[1], stack(Block::Planks, 16));
        assert_eq!((inv.slots[SLOTS], inv.result()), (None, None));
        // With a full inventory nothing is crafted or lost.
        for slot in 0..SLOTS {
            inv.slots[slot] = stack(Block::Stone, 64);
        }
        inv.slots[SLOTS] = stack(Block::Wood, 5);
        inv.shift_result();
        assert_eq!(inv.slots[SLOTS], stack(Block::Wood, 5));
        assert_eq!(inv.close(), vec![stack(Block::Wood, 5).unwrap()]);
        assert_eq!(inv.slots[SLOTS], None);
    }

    #[test]
    fn items_can_be_taken_out_to_drop_and_old_data_still_reads() {
        let mut inv = Inventory::starter();
        assert_eq!(inv.take_from(0, false), stack(Block::Grass, 1));
        assert_eq!(inv.take_from(0, true), stack(Block::Grass, 63));
        assert_eq!(inv.take_from(0, true), None);
        assert_eq!(inv.take_from(RESULT, true), None);
        let mut bytes = Vec::new();
        inv.write(&mut bytes);
        // The old layout lacks the four crafting slots.
        let grid = 1 + SLOTS * 2..1 + ALL_SLOTS * 2;
        bytes.drain(grid);
        assert_eq!(bytes.len(), Inventory::OLD_BYTES);
        assert!(Inventory::read(&bytes).unwrap() == inv);
    }

    #[test]
    fn every_slot_can_be_found_on_screen() {
        for bench in [false, true] {
            let mut shown = Vec::new();
            for slot in 0..=RESULT {
                let Some([x, y]) = slot_position(slot, bench) else {
                    continue;
                };
                shown.push(slot);
                assert_eq!(slot_at([x + 1.0, y + 1.0], bench), Some(slot));
                assert_eq!(slot_at([x + SLOT - 1.0, y + SLOT - 1.0], bench), Some(slot));
                assert!(x + SLOT <= PANEL_WIDTH && y + SLOT <= panel_height(bench));
                // The arrow does not cover a slot.
                let [left, top] = arrow_position(bench);
                let apart = left + 39.0 <= x || left >= x + SLOT;
                assert!(
                    apart || top + 30.0 <= y || top >= y + SLOT,
                    "{slot} {bench}"
                );
            }
            // Slots, grid cells and the result.
            assert_eq!(shown.len(), SLOTS + if bench { 9 } else { 4 } + 1);
            assert_eq!(slot_at([2.0, 2.0], bench), None);
        }
    }

    #[test]
    fn the_inventory_grid_is_the_corner_of_the_tables_grid() {
        let mut inv = Inventory::empty();
        // Cells 0, 1, 3 and 4 are the 2 x 2 grid.
        for cell in [0, 1, 3, 4] {
            assert!(slot_position(SLOTS + cell, false).is_some());
            inv.slots[SLOTS + cell] = stack(Block::Planks, 1);
        }
        assert_eq!(inv.result(), stack(Block::CraftingTable, 1));
        assert_eq!(slot_position(SLOTS + 2, false), None);
        inv.bench = true;
        assert!(inv.close().is_empty());
        assert!(!inv.bench);
        assert_eq!(inv.slots[0], stack(Block::Planks, 4));
    }

    #[test]
    fn tools_do_not_stack_and_keep_their_wear() {
        let fresh = Item::Tool(Tool::new(Kind::Pickaxe, Tier::Stone));
        let used = Item::Tool(Tool::new(Kind::Pickaxe, Tier::Stone).used(30).unwrap());
        let one = |item| Some(Stack { item, count: 1 });
        let mut inv = Inventory::empty();
        inv.add(fresh);
        inv.add(fresh);
        inv.add(used);
        assert_eq!(inv.slots[..3], [one(fresh), one(fresh), one(used)]);
        inv.left_click(0);
        inv.left_click(1);
        assert_eq!((inv.slots[1], inv.held), (one(fresh), one(fresh)));
        inv.right_click(1);
        assert_eq!((inv.slots[1], inv.held), (one(fresh), one(fresh)));
        // A different amount of wear swaps.
        inv.left_click(2);
        assert_eq!((inv.slots[2], inv.held), (one(fresh), one(used)));
        inv.held = one(used);
        let mut bytes = Vec::new();
        inv.write(&mut bytes);
        assert!(Inventory::read(&bytes).unwrap() == inv);
        assert_eq!(Stack::from_bytes([fresh.id(), 132]), None);
        assert_eq!(Stack::from_bytes([fresh.id(), 0]), None);
    }

    #[test]
    fn crafted_tools_come_one_at_a_time() {
        let mut inv = Inventory::empty();
        for (cell, item) in [
            (0, Item::Block(Block::Planks)),
            (3, Item::Stick),
            (6, Item::Stick),
        ] {
            inv.slots[SLOTS + cell] = Some(Stack { item, count: 3 });
        }
        let shovel = Item::Tool(Tool::new(Kind::Shovel, Tier::Wood));
        inv.click_result();
        inv.click_result();
        assert_eq!(inv.held, Some(Stack::full(shovel)));
        assert_eq!(inv.slots[SLOTS].map(|s| s.count), Some(2));
        inv.shift_result();
        assert_eq!(inv.slots[..2], [Some(Stack::full(shovel)); 2]);
        assert_eq!(inv.slots[SLOTS], None);
    }
}
