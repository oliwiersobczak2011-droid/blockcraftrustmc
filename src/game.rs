//! One open world and everything that happens in it. No Bevy here.

use crate::{
    drops::Drops,
    inventory::{Inventory, Item, Stack},
    mobs::{Herd, Species},
    sounds::Sound,
    survival::{self, MAX_HEALTH, Vitals},
    tools::{Kind, Tool},
    water::{self, Flow},
    world::{Block, EYE_HEIGHT, Mode, Player, World, WorldOptions, ray_box},
};

/// How far away blocks and animals can be reached.
pub const REACH: f32 = 6.0;
const ATTACK_REACH: f32 = 4.0;
const ATTACK_DAMAGE: u8 = 2;
const ATTACK_PAUSE: f32 = 0.4;
pub const EAT_SECONDS: f32 = 1.2;
/// Time between the noises of breaking and of eating.
const MINING_NOISE: f32 = 0.25;
const EATING_NOISE: f32 = 0.3;
/// Blocks walked between two footsteps.
const STRIDE: f32 = 2.2;
/// Animal noises are not heard from further than this.
const HEARING: f32 = 20.0;

/// What the mouse buttons are doing this frame.
#[derive(Clone, Copy, Default)]
pub struct Input {
    /// The left button went down in this frame.
    pub break_pressed: bool,
    pub break_held: bool,
    pub use_pressed: bool,
    pub use_held: bool,
    /// Shift is down: use the held item on a crafting table, don't open it.
    pub sneak: bool,
    /// The "Infinite blocks" setting. Only creative worlds use it.
    pub infinite_blocks: bool,
}

/// Actions that take time.
#[derive(Default)]
struct Hands {
    /// The block being broken, the number of the item used on it and how much
    /// is done (0 to 1).
    mining: Option<([i32; 3], Option<u8>, f32)>,
    eating: f32,
    attack_pause: f32,
    /// Time until breaking or eating makes the next noise.
    noise: f32,
    /// The arm should swing.
    swing: bool,
}

/// Everything about one world. The private fields are not saved.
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
    /// Items lying on the ground.
    pub drops: Drops,
    hands: Hands,
    flow: Flow,
    water_time: f32,
    /// Sounds waiting to be played, with their loudness (0 to 1).
    sounds: Vec<(Sound, f32)>,
    /// Distance walked since the last footstep.
    walked: f32,
    /// How fast the player walks on the ground right now.
    pace: f32,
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
            drops: Drops::default(),
            hands: Hands::default(),
            flow: Flow::new(&world),
            water_time: 0.0,
            sounds: Vec::new(),
            walked: 0.0,
            pace: 0.0,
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

    fn play(&mut self, sound: Sound, loudness: f32) {
        self.sounds.push((sound, loudness));
    }

    /// Plays a sound that comes from a place: quieter further away.
    fn play_at(&mut self, sound: Sound, [x, y, z]: [f32; 3]) {
        let [px, py, pz] = self.player.pos;
        let away = ((x - px).powi(2) + (y - py).powi(2) + (z - pz).powi(2)).sqrt();
        if away < HEARING {
            self.play(sound, 1.0 - away / HEARING);
        }
    }

    /// The sounds made since the last call.
    pub fn take_sounds(&mut self) -> Vec<(Sound, f32)> {
        std::mem::take(&mut self.sounds)
    }

    /// Moves time forward. `walk` is the wanted horizontal velocity. Returns
    /// the cells where water moved.
    pub fn step(&mut self, walk: [f32; 2], jump: bool, dt: f32) -> Vec<[i32; 3]> {
        let before = self.player.pos;
        let (was_swimming, speed_down) =
            (self.player.swimming(&self.world), self.player.velocity_y);
        self.player.update(&self.world, walk, jump, dt);
        if !was_swimming && speed_down < -4.0 && self.player.swimming(&self.world) {
            self.play(Sound::Splash, 0.8);
        }
        let [x, _, z] = self.player.pos;
        let moved = (x - before[0]).hypot(z - before[2]);
        self.pace = if self.player.on_ground && dt > 0.0 {
            moved / dt
        } else {
            0.0
        };
        self.footsteps(moved);
        if self.survival() {
            let health = self.vitals.health;
            self.vitals.update(&self.world, &self.player, dt);
            if self.vitals.health < health {
                self.play(Sound::Hurt, 1.0);
            }
        }
        for (species, place) in self.herd.update(&self.world, self.player.pos, dt) {
            let call = match species {
                Species::Pig => Sound::Pig,
                Species::Cow => Sound::Cow,
            };
            self.play_at(call, place);
        }
        // The dead pick nothing up.
        let collector = if self.dead() {
            None
        } else {
            Some((self.player.pos, &mut self.inventory))
        };
        if self.drops.update(&self.world, collector, dt) {
            self.play(Sound::Pickup, 0.5);
        }
        self.water_time += dt;
        if self.water_time < water::STEP_SECONDS {
            return Vec::new();
        }
        self.water_time = 0.0;
        self.flow.step(&mut self.world)
    }

    fn footsteps(&mut self, moved: f32) {
        if !self.player.on_ground {
            return;
        }
        let [x, y, z] = self.player.pos;
        self.walked += moved;
        if self.walked >= STRIDE {
            self.walked = 0.0;
            let under =
                self.world
                    .get(x.floor() as i32, (y - 0.5).floor() as i32, z.floor() as i32);
            if under != Block::Air {
                self.play(Sound::of_block(under), 0.25);
            }
        }
    }

    /// Where the player looks from, and in which direction.
    fn view(&self) -> ([f32; 3], [f32; 3]) {
        let [x, y, z] = self.player.pos;
        let (sin, cos) = self.yaw.sin_cos();
        let (up, level) = self.pitch.sin_cos();
        // Items leave a little below the eyes.
        (
            [x, y + EYE_HEIGHT - 0.4, z],
            [-sin * level, up, -cos * level],
        )
    }

    fn throw(&mut self, stack: Option<Stack>) {
        if let Some(stack) = stack {
            let (from, dir) = self.view();
            self.drops.throw(stack, from, dir);
        }
    }

    /// The Q key: drops one item from the hand, or the whole stack.
    pub fn throw_selected(&mut self, all: bool) {
        let stack = self.inventory.take_from(self.inventory.selected, all);
        self.hands.swing |= stack.is_some();
        self.throw(stack);
    }

    /// The Q key in the inventory, over a slot.
    pub fn throw_slot(&mut self, slot: usize, all: bool) {
        let stack = self.inventory.take_from(slot, all);
        self.throw(stack);
    }

    /// A click outside the inventory drops what the mouse carries.
    pub fn throw_held(&mut self, all: bool) {
        let stack = self.inventory.take_held(all);
        self.throw(stack);
    }

    /// The Q key over the crafting result: crafts once and drops it.
    pub fn throw_result(&mut self) {
        let stack = self.inventory.take_result();
        self.throw(stack);
    }

    /// Puts the crafting grid and the carried stack away. What does not fit is
    /// dropped.
    pub fn close_inventory(&mut self) {
        for stack in self.inventory.close() {
            self.throw(Some(stack));
        }
    }

    /// How far along breaking or eating is, from 0 to 1.
    pub fn progress(&self) -> Option<f32> {
        match self.hands.mining {
            Some((_, _, done)) => Some(done),
            None => self.eating(),
        }
    }

    /// How far along eating is, from 0 to 1.
    pub fn eating(&self) -> Option<f32> {
        (self.hands.eating > 0.0).then(|| self.hands.eating / EAT_SECONDS)
    }

    /// Did the arm start or keep swinging since the last call?
    pub fn take_swing(&mut self) -> bool {
        std::mem::take(&mut self.hands.swing)
    }

    /// How fast the player walks on the ground, in blocks per second.
    pub fn pace(&self) -> f32 {
        self.pace
    }

    fn tool(&self) -> Option<Tool> {
        match self.inventory.selected_item() {
            Some(Item::Tool(tool)) => Some(tool),
            _ => None,
        }
    }

    /// Uses up a part of the held tool. Creative tools last forever.
    fn wear(&mut self, times: u8) {
        let Some(tool) = self.tool().filter(|_| self.survival()) else {
            return;
        };
        let rest = tool.used(times);
        self.inventory.slots[self.inventory.selected] =
            rest.map(|tool| Stack::full(Item::Tool(tool)));
        if rest.is_none() {
            self.play(Sound::ToolBreak, 1.0);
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
        self.hands.noise = (self.hands.noise - dt).max(0.0);
        self.hands.swing |= input.break_pressed;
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
                let with = self.inventory.selected_item().map(Item::id);
                let done = match self.hands.mining {
                    Some((target, item, done)) if target == cell && item == with => done,
                    _ => 0.0,
                };
                let [x, y, z] = cell;
                let target = self.world.get(x, y, z);
                let done = done + dt / survival::break_seconds(target, self.tool());
                self.hands.swing = true;
                if done >= 1.0 {
                    self.hands.mining = None;
                    changed = self.break_block(cell);
                } else {
                    self.hands.mining = Some((cell, with, done));
                    if self.hands.noise == 0.0 {
                        self.hands.noise = MINING_NOISE;
                        self.play(Sound::of_block(target), 0.35);
                    }
                }
            } else {
                self.hands.mining = None;
            }
        } else {
            self.hands.mining = None;
        }

        // Using a crafting table opens it.
        if input.use_pressed && !input.sneak && changed.is_none() && animal.is_none() {
            if let Some(([x, y, z], _)) = block {
                if self.world.get(x, y, z) == Block::CraftingTable {
                    self.let_go();
                    self.hands.swing = true;
                    self.inventory.bench = true;
                    return None;
                }
            }
        }

        match self.inventory.selected_item() {
            Some(Item::Food(food)) => {
                let hungry = self.survival() && self.vitals.health < MAX_HEALTH;
                if input.use_held && hungry {
                    self.hands.eating += dt;
                    if self.hands.noise == 0.0 {
                        self.hands.noise = EATING_NOISE;
                        self.play(Sound::Eat, 0.8);
                    }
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
        let Some(mob) = self.herd.mobs.get(index) else {
            return;
        };
        let (species, [x, y, z]) = (mob.species, mob.pos);
        let cry = match species {
            Species::Pig => Sound::PigHurt,
            Species::Cow => Sound::CowHurt,
        };
        self.play_at(cry, [x, y, z]);
        let tool = self.tool();
        let damage = tool.map_or(ATTACK_DAMAGE, Tool::damage);
        if self.herd.hit(index, from, damage).is_some() {
            for _ in 0..self.herd.meat_count() {
                self.drops.pop(species.meat().into(), [x, y + 0.4, z]);
            }
        }
        // Swords are made for this; other tools suffer more.
        self.wear(if tool.is_some_and(|t| t.kind == Kind::Sword) {
            1
        } else {
            2
        });
    }

    /// Breaks a block, which drops as an item, along with a torch standing on
    /// it. Returns the highest cell that changed.
    pub fn break_block(&mut self, [x, y, z]: [i32; 3]) -> Option<[i32; 3]> {
        let block = self.world.get(x, y, z);
        if block == Block::Air || block.is_water() {
            return None;
        }
        self.remove(block, [x, y, z]);
        self.play(Sound::of_block(block), 0.9);
        let mut highest = [x, y, z];
        if block.solid() && self.world.get(x, y + 1, z) == Block::Torch {
            self.remove(Block::Torch, [x, y + 1, z]);
            highest = [x, y + 1, z];
        }
        // Blocks that break at once do not wear a tool.
        if survival::hardness(block) > 0.0 {
            let sword = self.tool().is_some_and(|t| t.kind == Kind::Sword);
            self.wear(if sword { 2 } else { 1 });
        }
        Some(highest)
    }

    fn remove(&mut self, block: Block, cell: [i32; 3]) {
        let [x, y, z] = cell;
        self.world.set(x, y, z, Block::Air);
        self.flow.touch(cell);
        if let Some(item) = survival::dropped(block, self.mode, self.tool()) {
            let place = [x as f32 + 0.5, y as f32 + 0.3, z as f32 + 0.5];
            self.drops.pop(item, place);
        }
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
            self.play(Sound::of_block(block), 0.9);
            self.hands.swing = true;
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
        tools::Tier,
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

    /// Lets the player stand around and pick things up.
    fn wait(game: &mut Game, seconds: f32) {
        for _ in 0..(seconds / 0.02) as i32 {
            game.step([0.0; 2], false, 0.02);
        }
    }

    #[test]
    fn breaking_drops_items_and_placing_uses_up() {
        let mut game = game(Mode::Creative);
        game.inventory = Inventory::empty();
        game.world.set(51, 1, 50, Block::Stone);
        game.world.set(51, 2, 50, Block::Torch);
        assert_eq!(game.break_block([51, 1, 50]), Some([51, 2, 50]));
        assert_eq!(game.world.get(51, 2, 50), Block::Air);
        // Both lie on the ground until the player picks them up.
        assert_eq!(game.drops.list.len(), 2);
        assert_eq!(game.inventory, Inventory::empty());
        wait(&mut game, 0.2);
        assert_eq!(game.inventory, Inventory::empty());
        wait(&mut game, 0.8);
        let left: Vec<[f32; 3]> = game.drops.list.iter().map(|loose| loose.pos).collect();
        assert!(left.is_empty(), "{left:?} {:?}", game.player.pos);
        if game.inventory.selected_block() != Some(Block::Stone) {
            game.inventory.slots.swap(0, 1);
        }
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
        assert!((85..=95).contains(&frames), "{frames}");
        assert!(survival.take_sounds().len() >= 3);
        // Grass drops dirt in survival.
        assert_eq!(survival.drops.list[0].stack.item, Block::Dirt.into());
        wait(&mut survival, 2.0);
        survival.player.pos = [50.5, 1.001, 50.5];
        survival.inventory = Inventory::empty();
        survival.inventory.add(Block::Dirt);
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
        let meat = game.drops.list.len();
        assert!((1..=3).contains(&meat));
        assert!(
            game.drops
                .list
                .iter()
                .all(|loose| loose.stack.item == Item::Food(Food::Beef))
        );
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
    fn q_throws_items_where_the_player_looks() {
        let mut game = game(Mode::Survival);
        for _ in 0..10 {
            game.inventory.add(Block::Sand);
        }
        // Looking east and level.
        game.yaw = -std::f32::consts::FRAC_PI_2;
        game.throw_selected(false);
        assert_eq!(game.inventory.slots[0].unwrap().count, 9);
        wait(&mut game, 1.0);
        let thrown = game.drops.list[0].pos;
        assert!(
            thrown[0] > 53.0 && (thrown[2] - 50.5).abs() < 0.1,
            "{thrown:?}"
        );
        // Too far away to come straight back.
        wait(&mut game, 2.0);
        assert_eq!(game.drops.list.len(), 1);
        game.throw_selected(true);
        assert_eq!(game.inventory.selected_item(), None);
        game.throw_selected(true);
        game.player.pos = thrown;
        wait(&mut game, 3.0);
        assert!(game.inventory.slots[0].unwrap().count >= 1);
    }

    #[test]
    fn crafting_and_closing_never_lose_items() {
        let mut game = game(Mode::Survival);
        let wood = Stack {
            item: Block::Wood.into(),
            count: 2,
        };
        game.inventory.slots[crate::inventory::SLOTS] = Some(wood);
        game.throw_result();
        assert_eq!(game.drops.list[0].stack.count, 4);
        game.inventory.held = game.inventory.result();
        game.close_inventory();
        // The mouse stack and the log left in the grid are put away.
        assert_eq!(game.inventory.held, None);
        assert_eq!(game.inventory.slots[crate::inventory::SLOTS], None);
        assert_eq!(game.inventory.slots[..2].iter().flatten().count(), 2);
    }

    #[test]
    fn walking_and_falling_make_sounds() {
        let mut game = game(Mode::Survival);
        for _ in 0..100 {
            game.step([4.5, 0.0], false, 0.02);
        }
        let steps = game.take_sounds();
        assert!((3..=5).contains(&steps.len()), "{steps:?}");
        assert!(steps.iter().all(|&(sound, _)| sound == Sound::Stone));
        game.player.pos[1] = 8.0;
        game.player.on_ground = false;
        wait(&mut game, 2.0);
        assert!(game.take_sounds().contains(&(Sound::Hurt, 1.0)));
    }

    fn hold(game: &mut Game, tool: Tool) {
        game.inventory.slots[0] = Some(Stack::full(Item::Tool(tool)));
    }

    /// Frames of 0.01 seconds needed to mine the block under the player.
    fn mine(game: &mut Game, block: Block) -> u32 {
        game.world.set(50, 0, 50, block);
        game.drops = Drops::default();
        let eye = [50.5, 2.6, 50.5];
        let mut frames = 1;
        while game.act(hold_left(), eye, DOWN, 0.01).is_none() {
            frames += 1;
            assert!(frames < 2000);
        }
        frames
    }

    #[test]
    fn the_right_tool_is_faster_and_stone_needs_a_pickaxe() {
        let mut game = game(Mode::Survival);
        let by_hand = mine(&mut game, Block::Stone);
        assert!((745..=755).contains(&by_hand), "{by_hand}");
        assert!(game.drops.list.is_empty());
        hold(&mut game, Tool::new(Kind::Pickaxe, Tier::Wood));
        let wooden = mine(&mut game, Block::Stone);
        assert!((110..=116).contains(&wooden), "{wooden}");
        assert_eq!(game.drops.list[0].stack.item, Block::Stone.into());
        hold(&mut game, Tool::new(Kind::Pickaxe, Tier::Stone));
        assert!(mine(&mut game, Block::Stone) < 60);
        assert!(mine(&mut game, Block::CoalOre) < 120);
        assert_eq!(game.drops.list[0].stack.item, Item::Coal);
        // The wrong tool is no faster, and still wears out.
        hold(&mut game, Tool::new(Kind::Shovel, Tier::Stone));
        assert!(mine(&mut game, Block::Wood) > 290);
        assert_eq!(game.drops.list.len(), 1);
        assert_eq!(game.tool().map(|t| t.wear), Some(1));
        assert!(mine(&mut game, Block::Dirt) < 25);
    }

    #[test]
    fn tools_wear_out_and_break() {
        let mut game = game(Mode::Survival);
        let tool = Tool::new(Kind::Axe, Tier::Wood);
        hold(&mut game, tool.used(57).unwrap());
        mine(&mut game, Block::Planks);
        assert_eq!(game.tool().map(|t| t.wear), Some(58));
        game.take_sounds();
        // A torch breaks at once and costs nothing.
        game.world.set(50, 1, 52, Block::Torch);
        game.break_block([50, 1, 52]);
        assert!(game.tool().is_some());
        mine(&mut game, Block::Planks);
        assert_eq!(game.inventory.selected_item(), None);
        assert!(game.take_sounds().contains(&(Sound::ToolBreak, 1.0)));
        // The last use still gave the block.
        assert_eq!(game.drops.list[0].stack.item, Block::Planks.into());
        // Creative tools do not wear.
        game.mode = Mode::Creative;
        hold(&mut game, tool);
        mine_creative(&mut game);
        assert_eq!(game.tool(), Some(tool));
    }

    fn mine_creative(game: &mut Game) {
        game.world.set(50, 0, 50, Block::Wood);
        let eye = [50.5, 2.6, 50.5];
        assert!(game.act(click_left(), eye, DOWN, 0.01).is_some());
    }

    #[test]
    fn swords_hit_harder() {
        let mut game = game(Mode::Survival);
        game.herd.add(Species::Pig, [50.5, 1.001, 48.0]);
        hold(&mut game, Tool::new(Kind::Sword, Tier::Stone));
        let eye = [50.5, 1.6, 50.5];
        game.act(click_left(), eye, NORTH, 0.5);
        assert_eq!(game.herd.mobs[0].health, 5);
        assert_eq!(game.tool().map(|t| t.wear), Some(1));
    }

    #[test]
    fn a_crafting_table_opens_unless_sneaking() {
        let mut game = game(Mode::Creative);
        game.world.set(50, 1, 40, Block::CraftingTable);
        let eye = [50.5, 3.6, 40.5];
        assert_eq!(game.act(click_right(), eye, DOWN, 0.01), None);
        assert!(game.inventory.bench && game.take_swing());
        assert_eq!(game.world.get(50, 2, 40), Block::Air);
        game.close_inventory();
        assert!(!game.inventory.bench);
        let sneaking = Input {
            sneak: true,
            ..click_right()
        };
        assert_eq!(game.act(sneaking, eye, DOWN, 0.01), Some([50, 2, 40]));
        assert!(!game.inventory.bench);
    }

    #[test]
    fn the_arm_swings_for_actions_and_pace_follows_walking() {
        let mut game = game(Mode::Survival);
        let eye = [50.5, 2.6, 50.5];
        let up = [0.0, 1.0, 0.0];
        game.act(Input::default(), eye, up, 0.01);
        assert!(!game.take_swing());
        game.act(click_left(), eye, up, 0.01);
        assert!(game.take_swing() && !game.take_swing());
        game.act(hold_left(), eye, DOWN, 0.01);
        assert!(game.take_swing());
        game.throw_selected(false);
        assert!(!game.take_swing());
        game.step([0.0; 2], false, 0.02);
        game.step([4.5, 0.0], false, 0.02);
        assert!((game.pace() - 4.5).abs() < 0.1, "{}", game.pace());
        game.step([0.0; 2], false, 0.02);
        assert_eq!(game.pace(), 0.0);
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
        game.drops.pop(Block::Dirt.into(), game.player.pos);
        wait(&mut game, 1.0);
        assert_eq!(game.drops.list.len(), 1);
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
