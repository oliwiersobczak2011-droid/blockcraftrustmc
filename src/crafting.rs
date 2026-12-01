//! Crafting recipes. No Bevy here.

use crate::{
    inventory::{Item, Stack},
    tools::{Kind, Tier, Tool},
    world::Block,
};

/// A shape of items that turns into something else. It can be placed anywhere
/// in the crafting grid, also mirrored.
pub struct Recipe {
    pub width: usize,
    /// Row by row.
    pub shape: &'static [Option<Item>],
    pub makes: Item,
    pub count: u8,
}

const WOOD: Option<Item> = Some(Item::Block(Block::Wood));
const PLANK: Option<Item> = Some(Item::Block(Block::Planks));
const SAND: Option<Item> = Some(Item::Block(Block::Sand));
const STONE: Option<Item> = Some(Item::Block(Block::Stone));
const COAL: Option<Item> = Some(Item::Coal);
const STICK: Option<Item> = Some(Item::Stick);
const NONE: Option<Item> = None;

const fn recipe(width: usize, shape: &'static [Option<Item>], makes: Item, count: u8) -> Recipe {
    Recipe {
        width,
        shape,
        makes,
        count,
    }
}

const fn block(block: Block) -> Item {
    Item::Block(block)
}

const fn tool(kind: Kind, tier: Tier) -> Item {
    Item::Tool(Tool::new(kind, tier))
}

/// Add new recipes here.
#[rustfmt::skip]
pub const RECIPES: &[Recipe] = &[
    recipe(1, &[WOOD], block(Block::Planks), 4),
    // Two planks, one above the other.
    recipe(1, &[PLANK, PLANK], Item::Stick, 4),
    // Coal above a stick.
    recipe(1, &[COAL, STICK], block(Block::Torch), 4),
    recipe(2, &[PLANK, PLANK, PLANK, PLANK], block(Block::CraftingTable), 1),
    recipe(2, &[SAND, SAND, SAND, SAND], block(Block::Sandstone), 1),
    recipe(2, &[STONE, STONE, STONE, STONE], block(Block::StoneBricks), 4),
    // Wooden tools.
    recipe(3, &[PLANK, PLANK, PLANK, NONE, STICK, NONE, NONE, STICK, NONE],
        tool(Kind::Pickaxe, Tier::Wood), 1),
    recipe(2, &[PLANK, PLANK, PLANK, STICK, NONE, STICK], tool(Kind::Axe, Tier::Wood), 1),
    recipe(1, &[PLANK, STICK, STICK], tool(Kind::Shovel, Tier::Wood), 1),
    recipe(1, &[PLANK, PLANK, STICK], tool(Kind::Sword, Tier::Wood), 1),
    // Stone tools.
    recipe(3, &[STONE, STONE, STONE, NONE, STICK, NONE, NONE, STICK, NONE],
        tool(Kind::Pickaxe, Tier::Stone), 1),
    recipe(2, &[STONE, STONE, STONE, STICK, NONE, STICK], tool(Kind::Axe, Tier::Stone), 1),
    recipe(1, &[STONE, STICK, STICK], tool(Kind::Shovel, Tier::Stone), 1),
    recipe(1, &[STONE, STONE, STICK], tool(Kind::Sword, Tier::Stone), 1),
];

/// What a grid makes. `grid` holds rows of `width` slots.
pub fn craft(grid: &[Option<Item>], width: usize) -> Option<Stack> {
    // The smallest rectangle around the filled slots.
    let filled = || (0..grid.len()).filter(|&i| grid[i].is_some());
    let left = filled().map(|i| i % width).min()?;
    let right = filled().map(|i| i % width).max()?;
    let top = filled().map(|i| i / width).min()?;
    let bottom = filled().map(|i| i / width).max()?;
    let used: Vec<Option<Item>> = (top..=bottom)
        .flat_map(|y| (left..=right).map(move |x| grid[y * width + x]))
        .collect();
    let used_width = right - left + 1;
    let mirrored: Vec<Option<Item>> = used
        .chunks(used_width)
        .flat_map(|row| row.iter().rev().copied())
        .collect();
    RECIPES
        .iter()
        .find(|r| r.width == used_width && (r.shape == used || r.shape == mirrored))
        .map(|r| Stack {
            item: r.makes,
            count: r.count,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_work_anywhere_in_the_grid() {
        let made = |grid: [Option<Item>; 4]| craft(&grid, 2).map(|s| (s.item, s.count));
        let planks = Some((block(Block::Planks), 4));
        for slot in 0..4 {
            let mut grid = [None; 4];
            grid[slot] = WOOD;
            assert_eq!(made(grid), planks);
        }
        let sticks = Some((Item::Stick, 4));
        assert_eq!(made([PLANK, None, PLANK, None]), sticks);
        assert_eq!(made([None, PLANK, None, PLANK]), sticks);
        // Side by side or diagonal is not the shape.
        assert_eq!(made([PLANK, PLANK, None, None]), None);
        assert_eq!(made([PLANK, None, None, PLANK]), None);
        let torches = Some((block(Block::Torch), 4));
        assert_eq!(made([None, COAL, None, STICK]), torches);
        assert_eq!(made([STICK, None, COAL, None]), None);
        assert_eq!(made([None; 4]), None);
        assert_eq!(made([WOOD, WOOD, None, None]), None);
    }

    #[test]
    fn every_recipe_fits_the_crafting_table() {
        for r in RECIPES {
            let height = r.shape.len() / r.width;
            assert!(r.width <= 3 && height <= 3 && r.shape.len() % r.width == 0);
            assert!(r.count >= 1 && r.count <= r.makes.max_stack());
            // Pushed into the bottom right corner it still works.
            let mut grid = [None; 9];
            for (i, &item) in r.shape.iter().enumerate() {
                grid[(i / r.width + 3 - height) * 3 + i % r.width + 3 - r.width] = item;
            }
            assert_eq!(craft(&grid, 3).map(|s| s.item), Some(r.makes));
        }
    }

    #[test]
    fn axes_work_in_both_directions() {
        let axe = Some(tool(Kind::Axe, Tier::Wood));
        let made = |grid: [Option<Item>; 9]| craft(&grid, 3).map(|s| s.item);
        let mut grid = [PLANK, PLANK, NONE, PLANK, STICK, NONE, NONE, STICK, NONE];
        assert_eq!(made(grid), axe);
        grid = [NONE, PLANK, PLANK, NONE, STICK, PLANK, NONE, STICK, NONE];
        assert_eq!(made(grid), axe);
        grid[8] = STICK;
        assert_eq!(made(grid), None);
    }
}
