//! Health, air and the rules of survival mode. No Bevy here.

use crate::{
    inventory::Item,
    tools::{Kind, Tool},
    world::{Block, EYE_HEIGHT, Mode, Player, World},
};

/// Two points make one heart.
pub const MAX_HEALTH: u8 = 20;
/// Seconds the player can stay under water.
pub const MAX_AIR: f32 = 15.0;
/// Falls up to this many blocks do no harm.
const SAFE_FALL: f32 = 3.0;
const DROWN_DAMAGE: u8 = 2;
/// How long the screen flashes after damage.
const FLASH_SECONDS: f32 = 0.35;

pub struct Vitals {
    pub health: u8,
    pub air: f32,
    /// Time left of the red flash.
    pub flash: f32,
    drowning: f32,
    /// Highest point since the player last stood or swam.
    peak: f32,
}

impl Default for Vitals {
    fn default() -> Self {
        Vitals {
            health: MAX_HEALTH,
            air: MAX_AIR,
            flash: 0.0,
            drowning: 0.0,
            peak: f32::MIN,
        }
    }
}

impl Vitals {
    pub fn damage(&mut self, amount: u8) {
        if amount > 0 {
            self.health = self.health.saturating_sub(amount);
            self.flash = FLASH_SECONDS;
        }
    }

    pub fn heal(&mut self, amount: u8) {
        self.health = self.health.saturating_add(amount).min(MAX_HEALTH);
    }

    /// Call after the player has moved.
    pub fn update(&mut self, world: &World, player: &Player, dt: f32) {
        self.flash = (self.flash - dt).max(0.0);
        let [x, y, z] = player.pos;
        if player.swimming(world) {
            // Water breaks a fall.
            self.peak = y;
        } else if player.on_ground {
            let hurt = (self.peak - y - SAFE_FALL).round();
            if hurt > 0.0 {
                self.damage(hurt.min(255.0) as u8);
            }
            self.peak = y;
        } else {
            self.peak = self.peak.max(y);
        }

        if world.water_at([x, y + EYE_HEIGHT, z]) {
            self.air = (self.air - dt).max(0.0);
            if self.air == 0.0 {
                self.drowning += dt;
                if self.drowning >= 1.0 {
                    self.drowning -= 1.0;
                    self.damage(DROWN_DAMAGE);
                }
            }
        } else {
            self.air = (self.air + dt * 5.0).min(MAX_AIR);
            self.drowning = 0.0;
        }
    }
}

/// How long a block resists breaking.
pub fn hardness(block: Block) -> f32 {
    match block {
        Block::Torch => 0.0,
        Block::Leaves => 0.2,
        Block::Glowstone => 0.3,
        Block::Sand | Block::Dirt => 0.5,
        Block::Grass => 0.6,
        Block::Sandstone => 0.8,
        Block::Stone | Block::StoneBricks => 1.5,
        Block::Wood | Block::Planks => 2.0,
        Block::CraftingTable => 2.5,
        Block::CoalOre => 3.0,
        _ => 0.5,
    }
}

/// The kind of tool that breaks a block faster.
fn best_tool(block: Block) -> Option<Kind> {
    match block {
        Block::Stone | Block::Sandstone | Block::StoneBricks | Block::CoalOre => {
            Some(Kind::Pickaxe)
        }
        Block::Wood | Block::Planks | Block::CraftingTable => Some(Kind::Axe),
        Block::Grass | Block::Dirt | Block::Sand => Some(Kind::Shovel),
        _ => None,
    }
}

/// The tool, if it is the right one for the block.
fn helping(block: Block, tool: Option<Tool>) -> Option<Tool> {
    tool.filter(|tool| Some(tool.kind) == best_tool(block))
}

/// Stone blocks give nothing unless a pickaxe breaks them.
fn gives_item(block: Block, tool: Option<Tool>) -> bool {
    best_tool(block) != Some(Kind::Pickaxe) || helping(block, tool).is_some()
}

/// Seconds of holding the mouse button needed to break a block.
pub fn break_seconds(block: Block, tool: Option<Tool>) -> f32 {
    let work = if gives_item(block, tool) { 1.5 } else { 5.0 };
    let speed = helping(block, tool).map_or(1.0, Tool::speed);
    (hardness(block) * work / speed).max(0.05)
}

/// The item that falls out of a broken block, if any. In survival some blocks
/// give something else, or need a tool.
pub fn dropped(block: Block, mode: Mode, tool: Option<Tool>) -> Option<Item> {
    if mode == Mode::Creative {
        return Some(Item::Block(block));
    }
    gives_item(block, tool).then_some(match block {
        Block::Grass => Item::Block(Block::Dirt),
        Block::CoalOre => Item::Coal,
        _ => Item::Block(block),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{SIZE_X, SIZE_Z};

    fn floor() -> World {
        let mut w = World::empty();
        for x in 0..SIZE_X {
            for z in 0..SIZE_Z {
                w.set(x, 0, z, Block::Stone);
            }
        }
        w
    }

    /// Drops the player from a height and returns the health left.
    fn drop_from(world: &World, height: f32, dt: f32) -> u8 {
        let mut player = Player {
            pos: [10.5, 1.001 + height, 10.5],
            velocity_y: 0.0,
            on_ground: false,
        };
        let mut vitals = Vitals::default();
        for _ in 0..(5.0 / dt) as i32 {
            player.update(world, [0.0, 0.0], false, dt);
            vitals.update(world, &player, dt);
        }
        vitals.health
    }

    #[test]
    fn long_falls_hurt_and_short_ones_do_not() {
        let world = floor();
        for dt in [0.001, 0.016, 0.05] {
            assert_eq!(drop_from(&world, 1.2, dt), 20);
            assert_eq!(drop_from(&world, 3.0, dt), 20);
            assert_eq!(drop_from(&world, 8.0, dt), 15);
            assert_eq!(drop_from(&world, 40.0, dt), 0);
        }
    }

    #[test]
    fn water_breaks_a_fall() {
        let mut world = floor();
        world.set(10, 1, 10, Block::Water);
        for dt in [0.001, 0.016, 0.05] {
            assert_eq!(drop_from(&world, 30.0, dt), 20);
        }
    }

    #[test]
    fn staying_under_water_drowns() {
        let mut world = floor();
        for y in 1..6 {
            world.set(10, y, 10, Block::Water);
        }
        let mut player = Player {
            pos: [10.5, 1.001, 10.5],
            velocity_y: 0.0,
            on_ground: true,
        };
        let mut vitals = Vitals::default();
        let run = |vitals: &mut Vitals, player: &Player, seconds: f32| {
            for _ in 0..(seconds / 0.01) as i32 {
                vitals.update(&world, player, 0.01);
            }
        };
        run(&mut vitals, &player, 14.0);
        assert_eq!(vitals.health, 20);
        run(&mut vitals, &player, 4.5);
        assert_eq!((vitals.health, vitals.air), (14, 0.0));
        player.pos[1] = 20.0;
        run(&mut vitals, &player, 4.0);
        assert_eq!((vitals.health, vitals.air), (14, MAX_AIR));
        vitals.heal(100);
        assert_eq!(vitals.health, MAX_HEALTH);
    }
}
