//! One open world and everything that happens in it. No Bevy here.

use crate::{
    inventory::{Inventory, Item},
    mobs::Herd,
    survival::{self, MAX_HEALTH, Vitals},
    water::{self, Flow},
    world::{Block, Mode, Player, World, WorldOptions, ray_box},
};

/// How far away blocks and animals can be reached.
pub const REACH: f32 = 6.0;
const ATTACK_REACH: f32 = 4.0;
const ATTACK_DAMAGE: u8 = 2;
const ATTACK_PAUSE: f32 = 0.4;
pub const EAT_SECONDS: f32 = 1.2;

/// What the mouse buttons are doing this frame.
#[derive(Clone, Copy, Default)]
pub struct Input {
    /// The left button went down in this frame.
    pub break_pressed: bool,
    pub break_held: bool,
    pub use_pressed: bool,
    pub use_held: bool,
    /// The "Infinite blocks" setting. Only creative worlds use it.
    pub infinite_blocks: bool,
}

/// Actions that take time.
#[derive(Default)]
struct Hands {
    /// The block being broken and how much of it is done (0 to 1).
    mining: Option<([i32; 3], f32)>,
    eating: f32,
    attack_pause: f32,
}

/// Everything about one world. All but the last two fields are saved.
pub struct Game {
    pub seed: u32,
    pub mode: Mode,
    pub world: World,
    pub player: Player,
    pub yaw: f32,
    pub pitch: f32,
    pub inventory: Inventory,
    pub vitals: Vitals,
    pub herd: Herd,
    hands: Hands,
    flow: Flow,
    water_time: f32,
}

impl Game {
    pub fn new(seed: u32, options: WorldOptions) -> Self {
        let world = World::generate(seed, options);
        let herd = Herd::populate(&world, seed);
        let mut game = Game::from_world(seed, options.mode, world);
        game.herd = herd;
        game
    }

    /// A game at its start point, with no animals.
    pub fn from_world(seed: u32, mode: Mode, world: World) -> Self {
        Game {
            seed,
            mode,
            player: Player::spawn(&world),
            yaw: 0.0,
            pitch: 0.0,
            inventory: match mode {
                Mode::Survival => Inventory::empty(),
                Mode::Creative => Inventory::starter(),
            },
            vitals: Vitals::default(),
            herd: Herd::empty(seed),
            hands: Hands::default(),
            flow: Flow::new(&world),
            water_time: 0.0,
            world,
        }
    }

    pub fn survival(&self) -> bool {
        self.mode == Mode::Survival
    }

    pub fn dead(&self) -> bool {
        self.survival() && self.vitals.health == 0
    }

    /// Back to the start point with full health. Items are kept.
    pub fn respawn(&mut self) {
        self.player = Player::spawn(&self.world);
        self.vitals = Vitals::default();
        self.hands = Hands::default();
    }

    /// Moves time forward. `walk` is the wanted horizontal velocity. Returns
    /// the cells where water moved.
    pub fn step(&mut self, walk: [f32; 2], jump: bool, dt: f32) -> Vec<[i32; 3]> {
        self.player.update(&self.world, walk, jump, dt);
        if self.survival() {
            self.vitals.update(&self.world, &self.player, dt);
        }
        self.herd.update(&self.world, self.player.pos, dt);
        self.water_time += dt;
        if self.water_time < water::STEP_SECONDS {
            return Vec::new();
        }
        self.water_time = 0.0;
        self.flow.step(&mut self.world)
    }

    /// How far along breaking or eating is, from 0 to 1.
    pub fn progress(&self) -> Option<f32> {
        match self.hands.mining {
            Some((_, done)) => Some(done),
            None => (self.hands.eating > 0.0).then(|| self.hands.eating / EAT_SECONDS),
        }
    }

    /// Forgets half-done actions, for example when a menu opens.
    pub fn let_go(&mut self) {
        self.hands.mining = None;
        self.hands.eating = 0.0;
    }

    /// Mouse buttons: attacking, breaking, eating and placing. `eye` and `dir`
    /// are the camera. Returns the highest cell of a block change.
    pub fn act(&mut self, input: Input, eye: [f32; 3], dir: [f32; 3], dt: f32) -> Option<[i32; 3]> {
        if self.dead() {
            self.let_go();
            return None;
        }
        self.hands.attack_pause = (self.hands.attack_pause - dt).max(0.0);
        let block = self.world.raycast(eye, dir, REACH);
        // An animal counts only if no block is in front of it.
        let wall = block.and_then(|(cell, _)| {
            let min = cell.map(|v| v as f32);
            ray_box(eye, dir, min, min.map(|v| v + 1.0))
        });
        let animal = self
            .herd
            .raycast(eye, dir, ATTACK_REACH)
            .filter(|&(_, distance)| wall.is_none_or(|wall| distance < wall));

        let mut changed = None;
        if let Some((index, _)) = animal {
            self.hands.mining = None;
            if input.break_pressed && self.hands.attack_pause == 0.0 {
                self.attack(index);
            }
        } else if let Some((cell, _)) = block {
            if !self.survival() {
                self.hands.mining = None;
                if input.break_pressed {
                    changed = self.break_block(cell);
                }
            } else if input.break_held {
                let done = match self.hands.mining {
                    Some((target, done)) if target == cell => done,
                    _ => 0.0,
                };
                let [x, y, z] = cell;
                let done = done + dt / survival::break_seconds(self.world.get(x, y, z));
                if done >= 1.0 {
                    self.hands.mining = None;
                    changed = self.break_block(cell);
                } else {
                    self.hands.mining = Some((cell, done));
                }
            } else {
                self.hands.mining = None;
            }
        } else {
            self.hands.mining = None;
        }

        match self.inventory.selected_item() {
            Some(Item::Food(food)) => {
                let hungry = self.survival() && self.vitals.health < MAX_HEALTH;
                if input.use_held && hungry {
                    self.hands.eating += dt;
                    if self.hands.eating >= EAT_SECONDS {
                        self.hands.eating = 0.0;
                        self.vitals.heal(food.heals());
                        self.inventory.use_selected();
                    }
                } else {
                    self.hands.eating = 0.0;
                }
            }
            _ => {
                self.hands.eating = 0.0;
                if input.use_pressed && changed.is_none() && animal.is_none() {
                    if let Some((_, Some(before))) = block {
                        if self.place_block(before, input.infinite_blocks) {
                            changed = Some(before);
                        }
                    }
                }
            }
        }
        changed
    }

    fn attack(&mut self, index: usize) {
        self.hands.attack_pause = ATTACK_PAUSE;
        let from = self.player.pos;
        if let Some(species) = self.herd.hit(index, from, ATTACK_DAMAGE) {
            for _ in 0..self.herd.meat_count() {
                self.inventory.add(species.meat());
            }
        }
    }

    /// Breaks a block and collects it, along with a torch standing on it.
    /// Returns the highest cell that changed.
    pub fn break_block(&mut self, [x, y, z]: [i32; 3]) -> Option<[i32; 3]> {
        let block = self.world.get(x, y, z);
        if block == Block::Air || block.is_water() {
            return None;
        }
        self.world.set(x, y, z, Block::Air);
        self.flow.touch([x, y, z]);
        self.inventory.add(survival::dropped(block, self.mode));
        if block.solid() && self.world.get(x, y + 1, z) == Block::Torch {
            self.world.set(x, y + 1, z, Block::Air);
            self.flow.touch([x, y + 1, z]);
            self.inventory.add(Block::Torch);
            return Some([x, y + 1, z]);
        }
        Some([x, y, z])
    }

    /// Places the selected block in an empty or watery cell, if the rules allow
    /// it. With `infinite` a creative stack does not get smaller.
    pub fn place_block(&mut self, cell: [i32; 3], infinite: bool) -> bool {
        let [x, y, z] = cell;
        let Some(block) = self.inventory.selected_block() else {
            return false;
        };
        if !World::in_bounds(x, y, z) {
            return false;
        }
        let there = self.world.get(x, y, z);
        let free = there == Block::Air || there.is_water();
        let allowed = match block {
            // A torch needs a dry cell and a block to stand on.
            Block::Torch => there == Block::Air && y > 0 && self.world.get(x, y - 1, z).solid(),
            Block::Water => free && there != Block::Water,
            _ => free && !self.player.overlaps(cell) && !self.herd.occupies(cell),
        };
        if allowed {
            self.world.set(x, y, z, block);
            self.flow.touch(cell);
            if !(infinite && self.mode == Mode::Creative) {
                self.inventory.use_selected();
            }
        }
        allowed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        inventory::Food,
        mobs::Species,
        world::{SIZE_X, SIZE_Z},
    };

    const DOWN: [f32; 3] = [0.0, -1.0, 0.0];
    const NORTH: [f32; 3] = [0.0, 0.0, -1.0];

    fn game(mode: Mode) -> Game {
        let mut world = World::empty();
        for x in 0..SIZE_X {
            for z in 0..SIZE_Z {
                world.set(x, 0, z, Block::Stone);
            }
        }
        let mut game = Game::from_world(1, mode, world);
        game.player.pos = [50.5, 1.001, 50.5];
        game
    }

    fn hold_left() -> Input {
        Input {
            break_held: true,
            ..Input::default()
        }
    }

    fn click_left() -> Input {
        Input {
            break_pressed: true,
            break_held: true,
            ..Input::default()
        }
    }

    fn hold_right() -> Input {
        Input {
            use_held: true,
            ..Input::default()
        }
    }

    fn click_right() -> Input {
        Input {
            use_pressed: true,
            use_held: true,
            ..Input::default()
        }
    }

    #[test]
    fn modes_start_with_different_things() {
        let survival = Game::new(4, WorldOptions::default());
        assert!(survival.survival() && survival.inventory == Inventory::empty());
        assert!(!survival.herd.mobs.is_empty());
        let options = WorldOptions {
            mode: Mode::Creative,
            ..WorldOptions::default()
        };
        assert!(Game::new(4, options).inventory == Inventory::starter());
    }

    #[test]
    fn breaking_collects_and_placing_uses_up() {
        let mut game = game(Mode::Creative);
        game.inventory = Inventory::empty();
        game.world.set(5, 5, 5, Block::Stone);
        game.world.set(5, 6, 5, Block::Torch);
        assert_eq!(game.break_block([5, 5, 5]), Some([5, 6, 5]));
        assert_eq!(game.world.get(5, 6, 5), Block::Air);
        assert_eq!(game.inventory.selected_block(), Some(Block::Stone));
        assert!(game.place_block([8, 8, 8], true));
        assert!(game.inventory.selected_block().is_some());
        assert!(game.place_block([9, 8, 8], false));
        assert_eq!(game.inventory.selected_block(), None);
        assert!(!game.place_block([10, 8, 8], false));
        // The torch is in the second slot and needs ground below it.
        game.inventory.selected = 1;
        assert!(!game.place_block([20, 8, 8], false));
        assert!(game.place_block([8, 9, 8], false));
        assert_eq!(game.world.get(8, 9, 8), Block::Torch);
    }

    #[test]
    fn creative_breaks_on_a_click_and_survival_takes_time() {
        let eye = [50.5, 2.6, 50.5];
        let mut creative = game(Mode::Creative);
        assert_eq!(
            creative.act(click_left(), eye, DOWN, 0.01),
            Some([50, 0, 50])
        );

        let mut survival = game(Mode::Survival);
        survival.world.set(50, 0, 50, Block::Grass);
        let mut frames = 0;
        while survival.act(hold_left(), eye, DOWN, 0.01).is_none() {
            frames += 1;
            assert!(survival.progress().is_some() && frames < 200);
        }
        assert!((75..=85).contains(&frames), "{frames}");
        // Grass drops dirt in survival.
        assert_eq!(survival.inventory.selected_block(), Some(Block::Dirt));
        assert_eq!(survival.progress(), None);
        // Letting go starts again.
        survival.world.set(50, 0, 50, Block::Stone);
        survival.act(hold_left(), eye, DOWN, 2.0);
        survival.act(Input::default(), eye, DOWN, 0.01);
        assert_eq!(survival.act(hold_left(), eye, DOWN, 2.0), None);
        // Infinite blocks does nothing in survival.
        assert!(survival.place_block([60, 5, 60], true));
        assert_eq!(survival.inventory.selected_block(), None);
    }

    #[test]
    fn animals_can_be_hunted_for_meat_but_not_through_walls() {
        let mut game = game(Mode::Survival);
        game.herd.add(Species::Cow, [50.5, 1.001, 48.0]);
        let eye = [50.5, 2.0, 50.5];
        game.world.set(50, 2, 49, Block::Stone);
        game.world.set(50, 1, 49, Block::Stone);
        game.act(click_left(), eye, NORTH, 0.5);
        assert_eq!(game.herd.mobs[0].health, 10);
        game.world.set(50, 2, 49, Block::Air);
        game.world.set(50, 1, 49, Block::Air);
        game.act(click_left(), eye, NORTH, 0.5);
        assert_eq!(game.herd.mobs[0].health, 8);
        // Clicking again at once does nothing.
        game.act(click_left(), eye, NORTH, 0.01);
        assert_eq!(game.herd.mobs[0].health, 8);
        for _ in 0..4 {
            game.act(click_left(), eye, NORTH, 0.5);
        }
        assert!(game.herd.mobs.is_empty());
        let meat = game.inventory.slots[0].unwrap();
        assert_eq!(meat.item, Item::Food(Food::Beef));
        assert!((1..=3).contains(&meat.count));
    }

    #[test]
    fn eating_heals_only_when_hurt() {
        let mut game = game(Mode::Survival);
        game.inventory.add(Food::Porkchop);
        game.inventory.add(Food::Porkchop);
        let eye = [50.5, 2.6, 50.5];
        for _ in 0..200 {
            game.act(hold_right(), eye, DOWN, 0.01);
        }
        assert_eq!(game.inventory.slots[0].unwrap().count, 2);
        game.vitals.damage(7);
        for _ in 0..100 {
            game.act(hold_right(), eye, DOWN, 0.01);
        }
        assert_eq!(game.vitals.health, 13);
        for _ in 0..30 {
            game.act(hold_right(), eye, DOWN, 0.01);
        }
        assert_eq!(game.vitals.health, 17);
        assert_eq!(game.inventory.slots[0].unwrap().count, 1);
    }

    #[test]
    fn blocks_and_water_replace_each_other() {
        let mut game = game(Mode::Creative);
        let eye = [50.5, 3.6, 40.5];
        // Water is the ninth starting item.
        game.inventory.selected = 8;
        assert_eq!(game.act(click_right(), eye, DOWN, 0.01), Some([50, 1, 40]));
        assert_eq!(game.world.get(50, 1, 40), Block::Water);
        let mut moved = 0;
        for _ in 0..200 {
            moved += game.step([0.0; 2], false, 0.05).len();
        }
        assert!(moved > 50);
        assert_eq!(game.world.get(53, 1, 40), Block::Water3);
        game.inventory.selected = 2;
        assert_eq!(game.act(click_right(), eye, DOWN, 0.01), Some([50, 1, 40]));
        assert_eq!(game.world.get(50, 1, 40), Block::Stone);
        for _ in 0..200 {
            game.step([0.0; 2], false, 0.05);
        }
        assert_eq!(game.world.get(53, 1, 40), Block::Air);
    }

    #[test]
    fn no_block_inside_an_animal() {
        let mut game = game(Mode::Creative);
        game.herd.add(Species::Pig, [10.5, 1.001, 10.5]);
        assert!(!game.place_block([10, 1, 10], false));
        assert!(game.place_block([14, 1, 10], false));
    }

    #[test]
    fn dying_stops_actions_and_respawning_keeps_items() {
        let mut game = game(Mode::Survival);
        game.inventory.add(Block::Sand);
        game.player.pos = [50.5, 30.0, 50.5];
        for _ in 0..200 {
            game.step([0.0; 2], false, 0.02);
        }
        assert!(game.dead());
        assert_eq!(game.act(click_left(), [50.5, 2.6, 50.5], DOWN, 3.0), None);
        game.respawn();
        assert!(!game.dead());
        assert_eq!(game.inventory.selected_block(), Some(Block::Sand));
        game.step([0.0; 2], false, 0.02);
        assert_eq!(game.vitals.health, MAX_HEALTH);
        // The same fall is harmless in creative.
        game.mode = Mode::Creative;
        game.player.pos = [50.5, 30.0, 50.5];
        for _ in 0..200 {
            game.step([0.0; 2], false, 0.02);
        }
        assert_eq!(game.vitals.health, MAX_HEALTH);
    }
}
