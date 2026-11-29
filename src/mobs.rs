//! Pigs and cows: wandering, getting hurt and the shapes they are drawn with.
//! No Bevy here.

use crate::{
    inventory::Food,
    world::{Block, GRAVITY, SIZE_X, SIZE_Z, World, collides, has_floor, move_box, ray_box},
};

pub const MAX_HEALTH: u8 = 10;
/// Most animals one save file may hold.
const LIMIT: usize = 500;
/// Animals of each kind placed in a new world.
const START: usize = 10;
/// Below this many of a kind, new ones arrive now and then.
const FEW: usize = 6;
const RESPAWN_SECONDS: f32 = 30.0;
/// New animals do not appear closer to the player than this.
const AWAY: f32 = 24.0;
const WALK: f32 = 1.3;
const FLEE: f32 = 3.8;
const FLEE_SECONDS: f32 = 4.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Species {
    Pig,
    Cow,
}

/// One box of an animal's body. Animals face -Z before they are turned.
#[derive(Clone, Copy)]
pub struct Part {
    pub size: [f32; 3],
    /// Where the part is fixed, measured from between the feet.
    pub pivot: [f32; 3],
    /// Middle of the box, measured from the pivot.
    pub center: [f32; 3],
    /// How the part swings while walking: 1, -1 or not at all.
    pub swing: f32,
    /// The front of this part shows the face texture.
    pub face: bool,
}

const fn body(size: [f32; 3], pivot: [f32; 3]) -> Part {
    Part {
        size,
        pivot,
        center: [0.0; 3],
        swing: 0.0,
        face: false,
    }
}

const fn head(size: [f32; 3], pivot: [f32; 3]) -> Part {
    Part {
        face: true,
        ..body(size, pivot)
    }
}

/// A leg hangs from its pivot.
const fn leg(width: f32, length: f32, x: f32, z: f32, swing: f32) -> Part {
    Part {
        size: [width, length, width],
        pivot: [x, length, z],
        center: [0.0, -length / 2.0, 0.0],
        swing,
        face: false,
    }
}

const PIG: [Part; 6] = [
    body([0.62, 0.5, 0.9], [0.0, 0.55, 0.08]),
    head([0.5, 0.5, 0.4], [0.0, 0.7, -0.55]),
    leg(0.22, 0.32, -0.18, -0.24, 1.0),
    leg(0.22, 0.32, 0.18, -0.24, -1.0),
    leg(0.22, 0.32, -0.18, 0.40, -1.0),
    leg(0.22, 0.32, 0.18, 0.40, 1.0),
];

const COW: [Part; 6] = [
    body([0.8, 0.65, 1.2], [0.0, 0.95, 0.1]),
    head([0.52, 0.52, 0.42], [0.0, 1.22, -0.68]),
    leg(0.26, 0.65, -0.25, -0.35, 1.0),
    leg(0.26, 0.65, 0.25, -0.35, -1.0),
    leg(0.26, 0.65, -0.25, 0.55, -1.0),
    leg(0.26, 0.65, 0.25, 0.55, 1.0),
];

impl Species {
    pub const ALL: [Species; 2] = [Species::Pig, Species::Cow];

    /// Half the width and the height of the box used for bumping into walls.
    pub fn size(self) -> (f32, f32) {
        match self {
            Species::Pig => (0.4, 0.9),
            Species::Cow => (0.45, 1.4),
        }
    }

    pub fn meat(self) -> Food {
        match self {
            Species::Pig => Food::Porkchop,
            Species::Cow => Food::Beef,
        }
    }

    pub fn parts(self) -> &'static [Part; 6] {
        match self {
            Species::Pig => &PIG,
            Species::Cow => &COW,
        }
    }

    /// Tile numbers (see `atlas::NAMES`) of the skin and the face.
    pub fn tiles(self) -> (usize, usize) {
        match self {
            Species::Pig => (11, 12),
            Species::Cow => (13, 14),
        }
    }
}

pub struct Mob {
    /// Different for every animal while the world is open.
    pub id: u32,
    pub species: Species,
    /// Between the feet.
    pub pos: [f32; 3],
    /// 0 faces -Z and a growing yaw turns left, like the camera.
    pub yaw: f32,
    pub health: u8,
    /// Time left of the red flash after a hit.
    pub hurt: f32,
    /// Position in the step cycle, and how far the legs swing (0 to 1).
    pub stride: f32,
    pub swing: f32,
    velocity_y: f32,
    knock: [f32; 2],
    /// Time until it next decides to walk or stand.
    timer: f32,
    walking: bool,
    flee: f32,
    on_ground: bool,
    /// Time until it next makes its noise.
    call: f32,
}

impl Mob {
    /// The corners of the box that can be hit.
    fn hit_box(&self) -> ([f32; 3], [f32; 3]) {
        let (half, height) = self.species.size();
        // A little wider than the body, to include the head.
        let wide = half + 0.15;
        let [x, y, z] = self.pos;
        (
            [x - wide, y, z - wide],
            [x + wide, y + height + 0.1, z + wide],
        )
    }

    /// The way it faces, along x and z.
    fn forward(&self) -> [f32; 2] {
        [-self.yaw.sin(), -self.yaw.cos()]
    }
}

/// All animals of a world.
pub struct Herd {
    pub mobs: Vec<Mob>,
    random: u32,
    next_id: u32,
    respawn: f32,
}

/// Is there dry ground within three blocks below this point?
fn safe_ground(world: &World, [x, y, z]: [f32; 3]) -> bool {
    let (x, y, z) = (x.floor() as i32, (y + 0.1).floor() as i32, z.floor() as i32);
    for below in 0..=3 {
        let block = world.get(x, y - below, z);
        if block.is_water() {
            return false;
        }
        if block.solid() {
            return true;
        }
    }
    false
}

/// A place to stand on top of a column: open ground, not water or a tree.
fn spawn_spot(world: &World, x: i32, z: i32, grass_only: bool) -> Option<[f32; 3]> {
    if !World::in_bounds(x, 0, z) {
        return None;
    }
    let top = world.surface(x, z);
    let block = world.get(x, top, z);
    let suitable = if grass_only {
        block == Block::Grass
    } else {
        block.solid() && !matches!(block, Block::Leaves | Block::Wood)
    };
    let pos = [x as f32 + 0.5, top as f32 + 1.001, z as f32 + 0.5];
    // Room for the widest and tallest animal.
    (suitable && !collides(world, pos, 0.45, 1.4)).then_some(pos)
}

impl Herd {
    pub fn empty(seed: u32) -> Self {
        Herd {
            mobs: Vec::new(),
            random: seed.wrapping_mul(0x9e37_79b9) | 1,
            next_id: 0,
            respawn: RESPAWN_SECONDS,
        }
    }

    /// The animals a new world starts with, in pairs.
    pub fn populate(world: &World, seed: u32) -> Self {
        let mut herd = Herd::empty(seed);
        for species in Species::ALL {
            let mut placed = 0;
            for attempt in 0..600 {
                if placed >= START {
                    break;
                }
                let x = herd.below(SIZE_X);
                let z = herd.below(SIZE_Z);
                // Look for grass first, then take any open ground.
                let grass_only = attempt < 400;
                let Some(pos) = spawn_spot(world, x, z, grass_only) else {
                    continue;
                };
                herd.add(species, pos);
                placed += 1;
                if let Some(friend) = spawn_spot(world, x + 2, z + 1, grass_only) {
                    herd.add(species, friend);
                    placed += 1;
                }
            }
        }
        herd
    }

    /// A repeatable random number from 0 up to 1.
    fn random(&mut self) -> f32 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 17;
        self.random ^= self.random << 5;
        (self.random >> 8) as f32 / (1u32 << 24) as f32
    }

    fn below(&mut self, limit: i32) -> i32 {
        ((self.random() * limit as f32) as i32).min(limit - 1)
    }

    pub fn add(&mut self, species: Species, pos: [f32; 3]) -> &mut Mob {
        let yaw = self.random() * std::f32::consts::TAU;
        let timer = self.random() * 3.0;
        self.next_id += 1;
        self.mobs.push(Mob {
            id: self.next_id,
            species,
            pos,
            yaw,
            health: MAX_HEALTH,
            hurt: 0.0,
            stride: 0.0,
            swing: 0.0,
            velocity_y: 0.0,
            knock: [0.0; 2],
            timer,
            walking: false,
            flee: 0.0,
            on_ground: false,
            call: 3.0 + timer * 5.0,
        });
        let last = self.mobs.len() - 1;
        &mut self.mobs[last]
    }

    /// Moves every animal. Returns who made a noise, and where.
    pub fn update(&mut self, world: &World, player: [f32; 3], dt: f32) -> Vec<(Species, [f32; 3])> {
        let mut calls = Vec::new();
        for index in 0..self.mobs.len() {
            let (turn, chance, wait) = (self.random(), self.random(), self.random());
            let mob = &mut self.mobs[index];
            update_mob(mob, world, [turn, chance, wait], dt);
            mob.call -= dt;
            if mob.call <= 0.0 {
                mob.call = 8.0 + wait * 20.0;
                calls.push((mob.species, mob.pos));
            }
        }
        self.respawn -= dt;
        if self.respawn <= 0.0 {
            self.respawn = RESPAWN_SECONDS;
            for species in Species::ALL {
                self.arrive(world, player, species);
            }
        }
        calls
    }

    /// Adds one animal far from the player if there are few of its kind.
    fn arrive(&mut self, world: &World, player: [f32; 3], species: Species) {
        if self.mobs.iter().filter(|m| m.species == species).count() >= FEW {
            return;
        }
        for _ in 0..40 {
            let x = self.below(SIZE_X);
            let z = self.below(SIZE_Z);
            let Some(pos) = spawn_spot(world, x, z, false) else {
                continue;
            };
            if (pos[0] - player[0]).hypot(pos[2] - player[2]) >= AWAY {
                self.add(species, pos);
                return;
            }
        }
    }

    /// The nearest animal along a ray, and how far away it is.
    pub fn raycast(&self, origin: [f32; 3], dir: [f32; 3], reach: f32) -> Option<(usize, f32)> {
        self.mobs
            .iter()
            .enumerate()
            .filter_map(|(index, mob)| {
                let (min, max) = mob.hit_box();
                let distance = ray_box(origin, dir, min, max)?;
                (distance <= reach).then_some((index, distance))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// Hurts an animal. If it dies it is removed and its kind is returned.
    pub fn hit(&mut self, index: usize, from: [f32; 3], damage: u8) -> Option<Species> {
        let mob = self.mobs.get_mut(index)?;
        mob.health = mob.health.saturating_sub(damage);
        if mob.health == 0 {
            return Some(self.mobs.remove(index).species);
        }
        let (dx, dz) = (mob.pos[0] - from[0], mob.pos[2] - from[2]);
        let length = dx.hypot(dz).max(0.01);
        let away = [dx / length, dz / length];
        mob.yaw = (-away[0]).atan2(-away[1]);
        mob.knock = away.map(|v| v * 6.0);
        mob.velocity_y = 4.5;
        mob.on_ground = false;
        mob.hurt = 0.4;
        mob.flee = FLEE_SECONDS;
        None
    }

    /// A random number of pieces of meat, 1 to 3.
    pub fn meat_count(&mut self) -> u8 {
        1 + self.below(3) as u8
    }

    /// Is any animal inside this block?
    pub fn occupies(&self, cell: [i32; 3]) -> bool {
        self.mobs.iter().any(|mob| {
            let (half, height) = mob.species.size();
            let [x, y, z] = mob.pos;
            let (min, max) = ([x - half, y, z - half], [x + half, y + height, z + half]);
            (0..3).all(|a| max[a] > cell[a] as f32 && min[a] < cell[a] as f32 + 1.0)
        })
    }

    /// A count, then kind, position, direction and health of each animal.
    pub fn write(&self, out: &mut Vec<u8>) {
        let count = self.mobs.len().min(LIMIT);
        out.extend((count as u16).to_le_bytes());
        for mob in &self.mobs[..count] {
            out.push(mob.species as u8);
            let [x, y, z] = mob.pos;
            for value in [x, y, z, mob.yaw] {
                out.extend(value.to_le_bytes());
            }
            out.push(mob.health);
        }
    }

    /// Reads what `write` wrote from the front of `bytes`.
    pub fn read(bytes: &mut &[u8], seed: u32) -> Option<Self> {
        const EACH: usize = 18;
        let (count, rest) = bytes.split_first_chunk::<2>()?;
        let count = usize::from(u16::from_le_bytes(*count));
        if count > LIMIT || rest.len() < count * EACH {
            return None;
        }
        let (data, rest) = rest.split_at(count * EACH);
        let mut herd = Herd::empty(seed);
        for entry in data.chunks_exact(EACH) {
            let species = *Species::ALL.get(usize::from(entry[0]))?;
            let number = |at: usize| {
                let value =
                    f32::from_le_bytes([entry[at], entry[at + 1], entry[at + 2], entry[at + 3]]);
                value.is_finite().then_some(value)
            };
            let pos = [number(1)?, number(5)?, number(9)?];
            let yaw = number(13)?;
            let health = entry[17];
            if health == 0 || health > MAX_HEALTH {
                return None;
            }
            let mob = herd.add(species, pos);
            mob.yaw = yaw;
            mob.health = health;
        }
        *bytes = rest;
        Some(herd)
    }
}

/// One animal's thinking and moving. `random` holds three numbers from 0 to 1.
fn update_mob(mob: &mut Mob, world: &World, [turn, chance, wait]: [f32; 3], dt: f32) {
    let (half, height) = mob.species.size();
    mob.hurt = (mob.hurt - dt).max(0.0);
    mob.flee = (mob.flee - dt).max(0.0);
    mob.timer -= dt;
    if mob.flee > 0.0 {
        mob.walking = true;
    } else if mob.timer <= 0.0 {
        mob.walking = chance < 0.55;
        if mob.walking {
            mob.yaw = turn * std::f32::consts::TAU;
        }
        mob.timer = 2.0 + wait * 4.0;
    }

    let [x, y, z] = mob.pos;
    let swimming = world.water_at([x, y + height * 0.5, z]);
    let [fx, fz] = mob.forward();
    let ahead = |distance: f32| [x + fx * distance, y, z + fz * distance];
    // A calm animal turns away from drops and water.
    let mut moving = mob.walking;
    if moving && mob.flee == 0.0 && mob.on_ground && !safe_ground(world, ahead(half + 0.4)) {
        mob.yaw += std::f32::consts::PI * (0.6 + turn * 0.8);
        moving = false;
    }

    if swimming {
        // Float with the head out of the water.
        mob.velocity_y = 1.5 + (mob.velocity_y - 1.5) * (-6.0 * dt).exp();
    } else {
        mob.velocity_y = (mob.velocity_y - GRAVITY * dt).max(-40.0);
    }

    let speed = match (moving, mob.flee > 0.0) {
        (false, _) => 0.0,
        (true, false) => WALK,
        (true, true) => FLEE,
    };
    let [fx, fz] = mob.forward();
    let mut wall = false;
    for (axis, own, knock) in [(0, fx * speed, mob.knock[0]), (2, fz * speed, mob.knock[1])] {
        let distance = (own + knock) * dt;
        let bumped = move_box(world, &mut mob.pos, half, height, axis, distance);
        // Only walking into a wall counts, not being knocked into it.
        wall |= bumped && own != 0.0;
    }
    mob.knock = mob.knock.map(|v| v * (-6.0 * dt).exp());

    if wall {
        let step = [
            mob.pos[0] + fx * 0.3,
            mob.pos[1] + 1.05,
            mob.pos[2] + fz * 0.3,
        ];
        if collides(world, step, half, height) {
            // Too high to jump: go another way.
            mob.yaw += std::f32::consts::FRAC_PI_2 + turn * std::f32::consts::PI;
        } else if mob.on_ground {
            mob.velocity_y = 8.2;
        } else if swimming {
            mob.velocity_y = 6.5;
        }
    }

    let fall = mob.velocity_y * dt;
    if move_box(world, &mut mob.pos, half, height, 1, fall) {
        mob.velocity_y = 0.0;
    }
    mob.on_ground = mob.velocity_y <= 0.0 && has_floor(world, mob.pos, half, height);

    let target = if speed > 0.0 { 1.0 } else { 0.0 };
    mob.swing += (target - mob.swing) * (1.0 - (-8.0 * dt).exp());
    mob.stride = (mob.stride + speed * dt * 5.0) % std::f32::consts::TAU;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{SIZE_Y, Terrain, WorldOptions};

    fn floor() -> World {
        let mut w = World::empty();
        for x in 0..SIZE_X {
            for z in 0..SIZE_Z {
                w.set(x, 0, z, Block::Grass);
            }
        }
        w
    }

    fn standing(species: Species, pos: [f32; 3]) -> Herd {
        let mut herd = Herd::empty(7);
        herd.add(species, pos);
        herd
    }

    #[test]
    fn new_worlds_get_both_kinds_on_open_ground() {
        for terrain in [Terrain::Normal, Terrain::Mountains, Terrain::Flat] {
            let options = WorldOptions {
                terrain,
                ..WorldOptions::default()
            };
            let world = World::generate(11, options);
            let herd = Herd::populate(&world, 11);
            for species in Species::ALL {
                let count = herd.mobs.iter().filter(|m| m.species == species).count();
                assert!(count >= START, "{terrain:?} {species:?} {count}");
            }
            for mob in &herd.mobs {
                let (half, height) = mob.species.size();
                assert!(!collides(&world, mob.pos, half, height));
                assert!(!world.water_at(mob.pos));
            }
        }
    }

    #[test]
    fn animals_wander_without_leaving_the_world_or_entering_walls() {
        let world = World::generate(5, WorldOptions::default());
        let mut herd = Herd::populate(&world, 5);
        let start: Vec<[f32; 3]> = herd.mobs.iter().map(|m| m.pos).collect();
        for _ in 0..3000 {
            herd.update(&world, [64.0, 30.0, 64.0], 0.02);
        }
        for mob in &herd.mobs {
            let (half, height) = mob.species.size();
            assert!(!collides(&world, mob.pos, half, height), "{:?}", mob.pos);
            assert!(mob.pos[1] > 0.0 && mob.pos[1] < SIZE_Y as f32);
        }
        let moved = herd
            .mobs
            .iter()
            .zip(&start)
            .filter(|(mob, from)| (mob.pos[0] - from[0]).hypot(mob.pos[2] - from[2]) > 2.0)
            .count();
        assert!(moved > start.len() / 2, "{moved}");
    }

    #[test]
    fn calm_animals_stay_on_their_platform() {
        let mut world = World::empty();
        for x in 20..30 {
            for z in 20..30 {
                world.set(x, 10, z, Block::Grass);
            }
        }
        let mut herd = standing(Species::Cow, [25.0, 11.001, 25.0]);
        for _ in 0..6000 {
            herd.update(&world, [0.0; 3], 0.02);
            if herd.mobs.len() > 1 {
                herd.mobs.truncate(1);
            }
            assert!(herd.mobs[0].pos[1] > 10.9, "{:?}", herd.mobs[0].pos);
        }
    }

    #[test]
    fn hits_hurt_push_away_and_finally_kill() {
        let world = floor();
        let mut herd = standing(Species::Pig, [20.0, 1.001, 20.0]);
        let eye = [20.0, 2.0, 23.0];
        let (index, distance) = herd.raycast(eye, [0.0, -0.2, -0.98], 4.0).unwrap();
        assert!(index == 0 && distance > 1.0 && distance < 3.0);
        assert!(herd.raycast(eye, [0.0, 0.0, 1.0], 4.0).is_none());
        assert!(herd.raycast(eye, [0.0, -0.2, -0.98], 1.0).is_none());
        assert_eq!(herd.hit(0, eye, 2), None);
        for _ in 0..100 {
            herd.update(&world, eye, 0.02);
        }
        assert!(
            herd.mobs[0].pos[2] < 17.0,
            "it runs: {:?}",
            herd.mobs[0].pos
        );
        for _ in 0..3 {
            assert_eq!(herd.hit(0, eye, 2), None);
        }
        assert_eq!(herd.hit(0, eye, 2), Some(Species::Pig));
        assert!(herd.mobs.is_empty());
        for _ in 0..100 {
            assert!((1..=3).contains(&herd.meat_count()));
        }
    }

    #[test]
    fn animals_jump_up_a_step() {
        let mut world = floor();
        for x in 0..SIZE_X {
            for z in 0..18 {
                world.set(x, 1, z, Block::Grass);
            }
        }
        let mut herd = standing(Species::Pig, [20.0, 1.001, 20.0]);
        // Chased from behind, towards the step.
        herd.hit(0, [20.0, 1.0, 22.0], 1);
        for _ in 0..150 {
            herd.update(&world, [0.0; 3], 0.02);
        }
        assert!(herd.mobs[0].pos[1] > 1.9, "{:?}", herd.mobs[0].pos);
    }

    #[test]
    fn missing_animals_return_far_away() {
        let world = floor();
        let mut herd = Herd::empty(3);
        let player = [64.0, 1.0, 64.0];
        herd.update(&world, player, RESPAWN_SECONDS);
        assert_eq!(herd.mobs.len(), 2);
        for mob in &herd.mobs {
            assert!((mob.pos[0] - 64.0).hypot(mob.pos[2] - 64.0) >= AWAY);
        }
        for _ in 0..40 {
            herd.update(&world, player, RESPAWN_SECONDS);
        }
        assert!(herd.mobs.len() <= FEW * 2);
    }

    #[test]
    fn saving_keeps_the_herd_and_rejects_nonsense() {
        let mut herd = standing(Species::Cow, [3.0, 4.0, 5.0]);
        herd.mobs[0].health = 3;
        let mut bytes = Vec::new();
        herd.write(&mut bytes);
        bytes.push(99);
        let mut rest = bytes.as_slice();
        let read = Herd::read(&mut rest, 1).unwrap();
        assert_eq!(rest, [99]);
        assert_eq!(read.mobs.len(), 1);
        assert_eq!(read.mobs[0].species, Species::Cow);
        assert_eq!(
            (read.mobs[0].pos, read.mobs[0].health),
            ([3.0, 4.0, 5.0], 3)
        );
        bytes[2] = 9; // no such animal
        assert!(Herd::read(&mut bytes.as_slice(), 1).is_none());
        assert!(Herd::read(&mut [5, 0, 1].as_slice(), 1).is_none());
    }

    #[test]
    fn body_parts_stand_on_the_ground() {
        for species in Species::ALL {
            let lowest = species
                .parts()
                .iter()
                .map(|p| p.pivot[1] + p.center[1] - p.size[1] / 2.0)
                .fold(f32::MAX, f32::min);
            assert!(lowest.abs() < 0.001);
        }
    }
}
