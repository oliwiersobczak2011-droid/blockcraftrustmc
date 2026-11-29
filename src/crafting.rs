//! Crafting recipes. No Bevy here.

use crate::{
    inventory::{Item, Stack},
    world::Block,
};

/// A shape of items that turns into something else. It can be placed anywhere
/// in the crafting grid.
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

const fn recipe(width: usize, shape: &'static [Option<Item>], makes: Item, count: u8) -> Recipe {
    Recipe {
        width,
        shape,
        makes,
        count,
    }
}

/// Add new recipes here.
pub const RECIPES: &[Recipe] = &[
    recipe(1, &[WOOD], Item::Block(Block::Planks), 4),
    // Two planks, one above the other.
    recipe(1, &[PLANK, PLANK], Item::Stick, 4),
    // Coal above a stick.
    recipe(1, &[COAL, STICK], Item::Block(Block::Torch), 4),
    recipe(
        2,
        &[SAND, SAND, SAND, SAND],
        Item::Block(Block::Sandstone),
        1,
    ),
    recipe(
        2,
        &[STONE, STONE, STONE, STONE],
        Item::Block(Block::StoneBricks),
        4,
    ),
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
    RECIPES
        .iter()
        .find(|r| r.width == right - left + 1 && r.shape == used.as_slice())
        .map(|r| Stack {
            item: r.makes,
            count: r.count,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::STACK;

    #[test]
    fn shapes_work_anywhere_in_the_grid() {
        let made = |grid: [Option<Item>; 4]| craft(&grid, 2).map(|s| (s.item, s.count));
        let planks = Some((Item::Block(Block::Planks), 4));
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
        let torches = Some((Item::Block(Block::Torch), 4));
        assert_eq!(made([None, COAL, None, STICK]), torches);
        assert_eq!(made([STICK, None, COAL, None]), None);
        assert_eq!(made([None; 4]), None);
        assert_eq!(made([WOOD, WOOD, None, None]), None);
    }

    #[test]
    fn every_recipe_fits_the_inventory_grid() {
        for r in RECIPES {
            assert!(r.width <= 2 && r.shape.len() <= 4 && r.shape.len() % r.width == 0);
            assert!(r.count >= 1 && r.count <= STACK);
            let mut grid = [None; 4];
            for (i, &item) in r.shape.iter().enumerate() {
                grid[i / r.width * 2 + i % r.width] = item;
            }
            assert_eq!(craft(&grid, 2).map(|s| s.item), Some(r.makes));
        }
    }
}
