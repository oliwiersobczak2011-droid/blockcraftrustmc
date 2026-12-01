//! Game logic: blocks, terrain, physics and aiming.
//! This file does not use Bevy, so it is easy to test.

pub const SIZE_X: i32 = 128;
pub const SIZE_Y: i32 = 48;
pub const SIZE_Z: i32 = 128;
pub const CHUNK: i32 = 16;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Block {
    Air,
    Grass,
    Dirt,
    Stone,
    Wood,
    Leaves,
    Sand,
    Torch,
    Glowstone,
    /// A water source. It stays until a block is put in its place.
    Water,
    // Flowing water, further and further from its source.
    Water1,
    Water2,
    Water3,
    Water4,
    Water5,
    Water6,
    Water7,
    Planks,
    Sandstone,
    StoneBricks,
    CoalOre,
    CraftingTable,
}

/// Height of a water source's surface inside its block.
const WATER_TOP: f32 = 0.875;

/// How high the water stands for a level from 0 (source) to 7.
pub fn water_height(level: u8) -> f32 {
    WATER_TOP * f32::from(8 - level.min(7)) / 8.0
}

impl Block {
    /// All blocks, in the order of their numbers in save files.
    const ALL: [Block; 22] = [
        Block::Air,
        Block::Grass,
        Block::Dirt,
        Block::Stone,
        Block::Wood,
        Block::Leaves,
        Block::Sand,
        Block::Torch,
        Block::Glowstone,
        Block::Water,
        Block::Water1,
        Block::Water2,
        Block::Water3,
        Block::Water4,
        Block::Water5,
        Block::Water6,
        Block::Water7,
        Block::Planks,
        Block::Sandstone,
        Block::StoneBricks,
        Block::CoalOre,
        Block::CraftingTable,
    ];

    pub fn from_id(id: u8) -> Option<Block> {
        Self::ALL.get(usize::from(id)).copied()
    }

    pub const COUNT: usize = Self::ALL.len();

    /// 0 for a water source, 1 to 7 for flowing water.
    pub fn water_level(self) -> Option<u8> {
        (self as u8)
            .checked_sub(Block::Water as u8)
            .filter(|&level| level <= 7)
    }

    pub fn is_water(self) -> bool {
        self.water_level().is_some()
    }

    /// The water block for a level from 0 to 7.
    pub fn water(level: u8) -> Block {
        Self::ALL[Block::Water as usize + usize::from(level.min(7))]
    }

    /// Tile number (see `atlas::NAMES`) for the face looking up (1),
    /// down (-1) or sideways (0).
    pub fn tile(self, up: i32) -> usize {
        match (self, up) {
            (Block::Grass, 1) => 0,
            (Block::Grass, 0) => 1,
            (Block::Grass | Block::Dirt, _) => 2,
            (Block::Stone, _) => 3,
            (Block::Wood, 0) => 5,
            (Block::Wood, _) => 4,
            (Block::Leaves, _) => 6,
            (Block::Sand, _) => 7,
            (Block::Torch, _) => 8,
            (Block::Glowstone, _) => 9,
            (Block::Air, _) => 0,
            (Block::Planks, _) => 15,
            (Block::Sandstone, _) => 16,
            (Block::StoneBricks, _) => 17,
            (Block::CoalOre, _) => 18,
            (Block::CraftingTable, 1) => 19,
            (Block::CraftingTable, 0) => 20,
            // Underneath it is just planks.
            (Block::CraftingTable, _) => 15,
            // The water blocks.
            _ => 10,
        }
    }

    /// Given which textures have holes, says which blocks can be seen through.
    pub fn see_through(tiles: &[bool]) -> [bool; Block::COUNT] {
        Self::ALL
            .map(|block| block != Block::Air && [-1, 0, 1].iter().any(|&up| tiles[block.tile(up)]))
    }

    /// Can the player stand on it and bump into it?
    pub fn solid(self) -> bool {
        !matches!(self, Block::Air | Block::Torch) && !self.is_water()
    }

    /// Does light stop at this block?
    pub fn blocks_light(self) -> bool {
        !matches!(self, Block::Air | Block::Torch | Block::Leaves) && !self.is_water()
    }

    /// Light level the block gives off.
    pub fn emitted_light(self) -> u8 {
        match self {
            Block::Torch => 14,
            Block::Glowstone => 15,
            _ => 0,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Block::Air => "Air",
            Block::Grass => "Grass",
            Block::Dirt => "Dirt",
            Block::Stone => "Stone",
            Block::Wood => "Wood",
            Block::Leaves => "Leaves",
            Block::Sand => "Sand",
            Block::Torch => "Torch",
            Block::Glowstone => "Glowstone",
            Block::Planks => "Planks",
            Block::Sandstone => "Sandstone",
            Block::StoneBricks => "Stone bricks",
            Block::CoalOre => "Coal ore",
            Block::CraftingTable => "Crafting table",
            _ => "Water",
        }
    }
}

#[derive(PartialEq)]
pub struct World {
    blocks: Vec<Block>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Terrain {
    #[default]
    Normal,
    Mountains,
    Flat,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Surface {
    /// Grass, with sand in low places.
    #[default]
    Natural,
    Grass,
    Sand,
    Stone,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Trees {
    None,
    Few,
    #[default]
    Normal,
    Many,
}

/// How a world is played.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mode {
    /// Health, timed block breaking and only what you collect.
    #[default]
    Survival,
    /// Starting blocks, instant breaking and no harm.
    Creative,
}

impl Mode {
    pub fn next(self) -> Self {
        match self {
            Mode::Survival => Mode::Creative,
            Mode::Creative => Mode::Survival,
        }
    }
}

/// Ground height of a flat world.
pub const FLAT_HEIGHTS: (i32, i32) = (1, 30);

/// How a new world is generated.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WorldOptions {
    pub terrain: Terrain,
    pub surface: Surface,
    pub trees: Trees,
    /// Only used by flat worlds.
    pub flat_height: i32,
    /// Seas and lakes, or ponds in a flat world.
    pub water: bool,
    pub mode: Mode,
}

impl Default for WorldOptions {
    fn default() -> Self {
        WorldOptions {
            terrain: Terrain::default(),
            surface: Surface::default(),
            trees: Trees::default(),
            flat_height: 8,
            water: true,
            mode: Mode::default(),
        }
    }
}

impl Terrain {
    /// The choice after this one, for a button that cycles through them.
    pub fn next(self) -> Self {
        match self {
            Terrain::Normal => Terrain::Mountains,
            Terrain::Mountains => Terrain::Flat,
            Terrain::Flat => Terrain::Normal,
        }
    }
}

impl Surface {
    pub fn next(self) -> Self {
        match self {
            Surface::Natural => Surface::Grass,
            Surface::Grass => Surface::Sand,
            Surface::Sand => Surface::Stone,
            Surface::Stone => Surface::Natural,
        }
    }
}

impl Trees {
    pub fn next(self) -> Self {
        match self {
            Trees::None => Trees::Few,
            Trees::Few => Trees::Normal,
            Trees::Normal => Trees::Many,
            Trees::Many => Trees::None,
        }
    }

    /// Share of ground columns where a tree is tried.
    fn chance(self) -> f32 {
        match self {
            Trees::None => 0.0,
            Trees::Few => 0.003,
            Trees::Normal => 0.012,
            Trees::Many => 0.04,
        }
    }
}

/// Repeatable pseudo-random number in 0..1 for a grid point.
fn hash(x: i32, y: i32, z: i32, seed: u32) -> f32 {
    let mut h = seed
        ^ (x as u32).wrapping_mul(0x27d4_eb2d)
        ^ (y as u32).wrapping_mul(0x1656_67b1)
        ^ (z as u32).wrapping_mul(0x9e37_79b9);
    h = (h ^ (h >> 15)).wrapping_mul(0x85eb_ca6b);
    h = (h ^ (h >> 13)).wrapping_mul(0xc2b2_ae35);
    h ^= h >> 16;
    (h & 0xffff) as f32 / 65535.0
}

/// Smooth 2D value noise in 0..1.
fn noise(x: f32, z: f32, seed: u32) -> f32 {
    let (ix, iz) = (x.floor() as i32, z.floor() as i32);
    let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
    let (fx, fz) = (smooth(x - x.floor()), smooth(z - z.floor()));
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let near = lerp(hash(ix, 0, iz, seed), hash(ix + 1, 0, iz, seed), fx);
    let far = lerp(hash(ix, 0, iz + 1, seed), hash(ix + 1, 0, iz + 1, seed), fx);
    lerp(near, far, fz)
}

impl World {
    pub fn empty() -> Self {
        World {
            blocks: vec![Block::Air; (SIZE_X * SIZE_Y * SIZE_Z) as usize],
        }
    }

    pub fn generate(seed: u32, options: WorldOptions) -> Self {
        let mut world = World::empty();
        for x in 0..SIZE_X {
            for z in 0..SIZE_Z {
                let (fx, fz) = (x as f32, z as f32);
                let hills = noise(fx / 32.0, fz / 32.0, seed);
                let bumps = noise(fx / 10.0, fz / 10.0, seed ^ 1);
                let height = match options.terrain {
                    Terrain::Normal => (8.0 + hills * 16.0 + bumps * 4.0) as i32,
                    Terrain::Mountains => (6.0 + hills.powf(1.7) * 28.0 + bumps * 4.0) as i32,
                    Terrain::Flat => options.flat_height.clamp(FLAT_HEIGHTS.0, FLAT_HEIGHTS.1),
                };
                // Everything up to this height that is not ground is water.
                let (height, water_top) = if !options.water {
                    (height, 0)
                } else {
                    match options.terrain {
                        Terrain::Normal => (height, 14),
                        Terrain::Mountains => (height, 13),
                        Terrain::Flat => {
                            // Ponds: hollows up to three blocks deep.
                            let pond = noise(fx / 14.0, fz / 14.0, seed ^ 2);
                            let depth = (((0.3 - pond) * 20.0).ceil() as i32).clamp(0, 3);
                            let depth = depth.min(height);
                            (height - depth, if depth > 0 { height } else { 0 })
                        }
                    }
                };
                let surface = match options.surface {
                    // A flat world is not "low", whatever its height.
                    Surface::Natural if options.terrain != Terrain::Flat && height < 15 => {
                        Surface::Sand
                    }
                    Surface::Natural => Surface::Grass,
                    chosen => chosen,
                };
                for y in 0..=height {
                    let block = match surface {
                        _ if y < height - 3 => Block::Stone,
                        Surface::Sand => Block::Sand,
                        Surface::Stone => Block::Stone,
                        _ if y < height => Block::Dirt,
                        // Grass does not grow under water.
                        _ if height < water_top => Block::Dirt,
                        _ => Block::Grass,
                    };
                    // Small clumps of coal in the stone.
                    let coal = block == Block::Stone
                        && y > 0
                        && hash(x / 2, y / 2, z / 2, seed ^ 3) < 0.07
                        && hash(x, y, z, seed ^ 4) < 0.55;
                    world.set(x, y, z, if coal { Block::CoalOre } else { block });
                }
                for y in height + 1..=water_top {
                    world.set(x, y, z, Block::Water);
                }
            }
        }
        // Trees go in after the ground so leaves are not overwritten.
        for x in 3..SIZE_X - 3 {
            for z in 3..SIZE_Z - 3 {
                if hash(x, 1, z, seed) >= options.trees.chance() {
                    continue;
                }
                // The highest block that is not part of another tree.
                let ground = (0..SIZE_Y)
                    .rev()
                    .find(|&y| {
                        !matches!(world.get(x, y, z), Block::Air | Block::Leaves | Block::Wood)
                    })
                    .unwrap_or(0);
                // Natural worlds grow trees on grass only. A chosen surface
                // gets them wherever it is.
                let soil = world.get(x, ground, z);
                let fertile = !soil.is_water()
                    && (options.surface != Surface::Natural || soil == Block::Grass);
                if fertile && world.get(x, ground + 1, z) != Block::Wood {
                    world.plant_tree(x, ground + 1, z);
                }
            }
        }
        world
    }

    fn plant_tree(&mut self, x: i32, y: i32, z: i32) {
        for dy in 2..=5 {
            let r: i32 = if dy < 4 { 2 } else { 1 };
            for dx in -r..=r {
                for dz in -r..=r {
                    if self.get(x + dx, y + dy, z + dz) == Block::Air {
                        self.set(x + dx, y + dy, z + dz, Block::Leaves);
                    }
                }
            }
        }
        for dy in 0..4 {
            self.set(x, y + dy, z, Block::Wood);
        }
    }

    /// Stores the blocks as runs: how many in a row (2 bytes), then which one.
    pub fn write_runs(&self, out: &mut Vec<u8>) {
        for same in self.blocks.chunk_by(|a, b| a == b) {
            for run in same.chunks(usize::from(u16::MAX)) {
                out.extend((run.len() as u16).to_le_bytes());
                out.push(run[0] as u8);
            }
        }
    }

    /// Reads what `write_runs` wrote. Returns `None` if the data is wrong.
    pub fn from_runs(data: &[u8]) -> Option<Self> {
        let volume = (SIZE_X * SIZE_Y * SIZE_Z) as usize;
        if data.len() % 3 != 0 {
            return None;
        }
        let mut blocks = Vec::with_capacity(volume);
        for run in data.chunks_exact(3) {
            let length = usize::from(u16::from_le_bytes([run[0], run[1]]));
            let block = Block::from_id(run[2])?;
            if length == 0 || blocks.len() + length > volume {
                return None;
            }
            blocks.resize(blocks.len() + length, block);
        }
        (blocks.len() == volume).then_some(World { blocks })
    }

    pub fn in_bounds(x: i32, y: i32, z: i32) -> bool {
        (0..SIZE_X).contains(&x) && (0..SIZE_Y).contains(&y) && (0..SIZE_Z).contains(&z)
    }

    fn index(x: i32, y: i32, z: i32) -> usize {
        (x + SIZE_X * (z + SIZE_Z * y)) as usize
    }

    pub fn get(&self, x: i32, y: i32, z: i32) -> Block {
        if Self::in_bounds(x, y, z) {
            self.blocks[Self::index(x, y, z)]
        } else {
            Block::Air
        }
    }

    pub fn set(&mut self, x: i32, y: i32, z: i32, block: Block) {
        if Self::in_bounds(x, y, z) {
            self.blocks[Self::index(x, y, z)] = block;
        }
    }

    /// Height of the highest non-air block in a column.
    pub fn surface(&self, x: i32, z: i32) -> i32 {
        (0..SIZE_Y)
            .rev()
            .find(|&y| self.get(x, y, z) != Block::Air)
            .unwrap_or(0)
    }

    /// Like `get`, but the world's sides and floor act as invisible walls.
    fn blocks_movement(&self, x: i32, y: i32, z: i32) -> bool {
        if x < 0 || x >= SIZE_X || z < 0 || z >= SIZE_Z || y < 0 {
            return true;
        }
        self.get(x, y, z).solid()
    }

    /// Is this exact point under water?
    pub fn water_at(&self, point: [f32; 3]) -> bool {
        let [x, y, z] = point.map(|v| v.floor() as i32);
        let Some(level) = self.get(x, y, z).water_level() else {
            return false;
        };
        let height = if self.get(x, y + 1, z).is_water() {
            1.0
        } else {
            water_height(level)
        };
        point[1] - y as f32 <= height
    }

    /// The first block hit by a ray and the empty cell just before it (where a
    /// new block would be placed). Water does not stop the ray.
    pub fn raycast(
        &self,
        origin: [f32; 3],
        dir: [f32; 3],
        reach: f32,
    ) -> Option<([i32; 3], Option<[i32; 3]>)> {
        self.trace(origin, dir, reach, |block| {
            block != Block::Air && !block.is_water()
        })
    }

    /// Follows a ray cell by cell until `stop` accepts a block.
    pub fn trace(
        &self,
        origin: [f32; 3],
        dir: [f32; 3],
        reach: f32,
        stop: impl Fn(Block) -> bool,
    ) -> Option<([i32; 3], Option<[i32; 3]>)> {
        let mut cell = origin.map(|v| v.floor() as i32);
        let mut step = [0i32; 3];
        let mut next = [f32::INFINITY; 3];
        let mut delta = [f32::INFINITY; 3];
        for a in 0..3 {
            if dir[a] != 0.0 {
                step[a] = if dir[a] > 0.0 { 1 } else { -1 };
                let edge = cell[a] + i32::from(dir[a] > 0.0);
                next[a] = (edge as f32 - origin[a]) / dir[a];
                delta[a] = (1.0 / dir[a]).abs();
            }
        }
        let mut previous = None;
        let mut travelled = 0.0;
        while travelled <= reach {
            if stop(self.get(cell[0], cell[1], cell[2])) {
                return Some((cell, previous));
            }
            previous = Some(cell);
            let a = if next[0] < next[1] && next[0] < next[2] {
                0
            } else if next[1] < next[2] {
                1
            } else {
                2
            };
            travelled = next[a];
            next[a] += delta[a];
            cell[a] += step[a];
        }
        None
    }
}

pub const HALF_WIDTH: f32 = 0.3;
pub const HEIGHT: f32 = 1.8;
pub const EYE_HEIGHT: f32 = 1.62;
pub const GRAVITY: f32 = 28.0;
const JUMP_SPEED: f32 = 8.5;
/// Swimming: upward and sinking speed, and the push over a bank.
const SWIM_UP: f32 = 3.5;
const SINK: f32 = -2.5;
const CLIMB_OUT: f32 = 6.5;
const WATER_WALK: f32 = 0.55;
pub const SKIN: f32 = 0.001;

/// Does a box standing at `pos` (the middle of its bottom) touch a wall?
pub fn collides(world: &World, [px, py, pz]: [f32; 3], half: f32, height: f32) -> bool {
    let range = |lo: f32, hi: f32| lo.floor() as i32..=hi.floor() as i32;
    range(px - half, px + half).any(|x| {
        range(py, py + height)
            .any(|y| range(pz - half, pz + half).any(|z| world.blocks_movement(x, y, z)))
    })
}

/// Moves a box along one axis and stops flush against any block in the way.
/// Returns true if something was in the way.
pub fn move_box(
    world: &World,
    pos: &mut [f32; 3],
    half: f32,
    height: f32,
    axis: usize,
    distance: f32,
) -> bool {
    pos[axis] += distance;
    if !collides(world, *pos, half, height) {
        return false;
    }
    let (low, high) = if axis == 1 {
        (0.0, height)
    } else {
        (-half, half)
    };
    pos[axis] = if distance > 0.0 {
        (pos[axis] + high).floor() - high - SKIN
    } else {
        (pos[axis] + low).floor() + 1.0 - low + SKIN
    };
    true
}

/// Is there something to stand on just below the box? At very high FPS one
/// frame of gravity is too small to reach the floor, so a collision alone is
/// not reliable.
pub fn has_floor(world: &World, pos: [f32; 3], half: f32, height: f32) -> bool {
    collides(world, [pos[0], pos[1] - SKIN * 2.0, pos[2]], half, height)
}

/// How far along a ray it enters a box, if it does.
pub fn ray_box(origin: [f32; 3], dir: [f32; 3], min: [f32; 3], max: [f32; 3]) -> Option<f32> {
    let (mut near, mut far) = (0.0f32, f32::INFINITY);
    for a in 0..3 {
        if dir[a] == 0.0 {
            if origin[a] < min[a] || origin[a] > max[a] {
                return None;
            }
            continue;
        }
        let first = (min[a] - origin[a]) / dir[a];
        let second = (max[a] - origin[a]) / dir[a];
        near = near.max(first.min(second));
        far = far.min(first.max(second));
    }
    (near <= far).then_some(near)
}

/// `pos` is the point between the player's feet.
pub struct Player {
    pub pos: [f32; 3],
    pub velocity_y: f32,
    pub on_ground: bool,
}

impl Player {
    /// Stands on the dry column nearest the middle of the world.
    pub fn spawn(world: &World) -> Self {
        let (middle_x, middle_z) = (SIZE_X / 2, SIZE_Z / 2);
        let dry = |&(x, z): &(i32, i32)| {
            World::in_bounds(x, 0, z) && !world.get(x, world.surface(x, z), z).is_water()
        };
        let (x, z) = (0..SIZE_X / 2)
            .flat_map(|ring| {
                (-ring..=ring).flat_map(move |dx| {
                    (-ring..=ring)
                        .filter(move |dz| dx.abs().max(dz.abs()) == ring)
                        .map(move |dz| (middle_x + dx, middle_z + dz))
                })
            })
            .find(dry)
            .unwrap_or((middle_x, middle_z));
        Player {
            pos: [
                x as f32 + 0.5,
                world.surface(x, z) as f32 + 1.0 + SKIN,
                z as f32 + 0.5,
            ],
            velocity_y: 0.0,
            on_ground: false,
        }
    }

    /// Would a block at this cell overlap the player?
    pub fn overlaps(&self, cell: [i32; 3]) -> bool {
        let min = [
            self.pos[0] - HALF_WIDTH,
            self.pos[1],
            self.pos[2] - HALF_WIDTH,
        ];
        let max = [
            self.pos[0] + HALF_WIDTH,
            self.pos[1] + HEIGHT,
            self.pos[2] + HALF_WIDTH,
        ];
        (0..3).all(|a| max[a] > cell[a] as f32 && min[a] < cell[a] as f32 + 1.0)
    }

    /// Is the player deep enough in water to swim?
    pub fn swimming(&self, world: &World) -> bool {
        let [x, y, z] = self.pos;
        world.water_at([x, y + 0.4, z])
    }

    /// `walk` is the wanted horizontal velocity (x, z) in blocks per second.
    pub fn update(&mut self, world: &World, walk: [f32; 2], jump: bool, dt: f32) {
        let swimming = self.swimming(world);
        if swimming {
            // Water quickly slows any fall down to a gentle sink or rise.
            let wanted = if jump { SWIM_UP } else { SINK };
            self.velocity_y = wanted + (self.velocity_y - wanted) * (-10.0 * dt).exp();
        } else {
            if jump && self.on_ground {
                self.velocity_y = JUMP_SPEED;
            }
            self.velocity_y = (self.velocity_y - GRAVITY * dt).max(-40.0);
        }

        let slow = if swimming { WATER_WALK } else { 1.0 };
        let mut wall = false;
        for (axis, speed) in [(0, walk[0]), (2, walk[1])] {
            let distance = speed * slow * dt;
            wall |= move_box(world, &mut self.pos, HALF_WIDTH, HEIGHT, axis, distance);
        }
        // Swimming up against a bank lifts the player onto it.
        if swimming && jump && wall {
            self.velocity_y = CLIMB_OUT;
        }

        let fall = self.velocity_y * dt;
        if move_box(world, &mut self.pos, HALF_WIDTH, HEIGHT, 1, fall) {
            self.velocity_y = 0.0;
        }
        self.on_ground = self.velocity_y <= 0.0 && has_floor(world, self.pos, HALF_WIDTH, HEIGHT);
    }
}

/// Compass direction for a camera yaw in radians. Yaw 0 looks north (-Z)
/// and a growing yaw turns left.
pub fn heading(yaw: f32) -> &'static str {
    let clockwise = (-yaw.to_degrees() + 45.0).rem_euclid(360.0);
    match (clockwise / 90.0) as u32 {
        1 => "East (+X)",
        2 => "South (+Z)",
        3 => "West (-X)",
        _ => "North (-Z)",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat() -> World {
        let mut w = World::empty();
        for x in 0..SIZE_X {
            for z in 0..SIZE_Z {
                w.set(x, 0, z, Block::Stone);
            }
        }
        w
    }

    fn stuck(player: &Player, world: &World) -> bool {
        collides(world, player.pos, HALF_WIDTH, HEIGHT)
    }

    fn count(w: &World, wanted: impl Fn(Block) -> bool) -> usize {
        w.blocks.iter().filter(|&&block| wanted(block)).count()
    }

    #[test]
    fn worlds_have_contained_water_only_when_asked() {
        for terrain in [Terrain::Normal, Terrain::Mountains, Terrain::Flat] {
            for seed in [1, 2, 3, 1234] {
                let mut options = WorldOptions {
                    terrain,
                    ..WorldOptions::default()
                };
                let wet = World::generate(seed, options);
                let water = count(&wet, Block::is_water);
                assert!(water > 100, "{terrain:?} {seed}: {water}");
                // Most of the world stays dry land.
                let dry = (0..SIZE_X)
                    .flat_map(|x| (0..SIZE_Z).map(move |z| (x, z)))
                    .filter(|&(x, z)| !wet.get(x, wet.surface(x, z), z).is_water())
                    .count();
                assert!(dry > (SIZE_X * SIZE_Z) as usize / 3);
                assert!(!wet.water_at(Player::spawn(&wet).pos));
                // Nothing is ready to flow in a new world.
                for x in 1..SIZE_X - 1 {
                    for z in 1..SIZE_Z - 1 {
                        for y in 1..SIZE_Y {
                            if wet.get(x, y, z).is_water() {
                                for (dx, dy, dz) in
                                    [(1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1), (0, -1, 0)]
                                {
                                    let next = wet.get(x + dx, y + dy, z + dz);
                                    assert!(next.is_water() || next.solid());
                                }
                            }
                        }
                    }
                }
                options.water = false;
                assert_eq!(count(&World::generate(seed, options), Block::is_water), 0);
            }
        }
    }

    #[test]
    fn swimming_slows_falls_and_climbs_banks() {
        // A pool from x 8 to 13, three deep, with its banks level with the top.
        let mut w = flat();
        for x in 0..SIZE_X {
            for z in 0..SIZE_Z {
                for y in 1..4 {
                    let pool = (8..14).contains(&x);
                    w.set(x, y, z, if pool { Block::Water } else { Block::Stone });
                }
            }
        }
        let mut p = Player {
            pos: [10.5, 12.0, 10.5],
            velocity_y: 0.0,
            on_ground: false,
        };
        let mut fastest_in_deep: f32 = 0.0;
        for _ in 0..600 {
            p.update(&w, [0.0, 0.0], false, 0.016);
            if p.pos[1] < 2.0 {
                fastest_in_deep = fastest_in_deep.min(p.velocity_y);
            }
        }
        assert!(p.on_ground && fastest_in_deep > -12.0, "{fastest_in_deep}");
        for _ in 0..300 {
            p.update(&w, [0.0, 0.0], true, 0.016);
        }
        assert!(p.pos[1] > 2.8, "floats near the top: {}", p.pos[1]);
        for dt in [0.016, 0.001, 0.05] {
            let mut swimmer = Player {
                pos: [10.5, 2.5, 10.5],
                velocity_y: 0.0,
                on_ground: false,
            };
            for _ in 0..(6.0 / dt) as i32 {
                swimmer.update(&w, [4.5, 0.0], true, dt);
            }
            assert!(
                swimmer.pos[0] > 15.0 && swimmer.pos[1] >= 4.0,
                "{:?}",
                swimmer.pos
            );
        }
    }

    #[test]
    fn new_worlds_have_coal_in_the_stone() {
        for terrain in [Terrain::Normal, Terrain::Mountains, Terrain::Flat] {
            let options = WorldOptions {
                terrain,
                ..WorldOptions::default()
            };
            let w = World::generate(21, options);
            let coal = count(&w, |b| b == Block::CoalOre);
            let stone = count(&w, |b| b == Block::Stone);
            assert!(
                coal > 200 && coal < stone / 10,
                "{terrain:?}: {coal} {stone}"
            );
        }
        assert!(!Block::Planks.is_water() && Block::CoalOre.solid());
    }

    #[test]
    fn aiming_goes_through_water() {
        let mut w = flat();
        w.set(5, 1, 5, Block::Water);
        let hit = w.raycast([5.5, 3.5, 5.5], [0.0, -1.0, 0.0], 6.0);
        assert_eq!(hit, Some(([5, 0, 5], Some([5, 1, 5]))));
        assert!(w.water_at([5.5, 1.5, 5.5]) && !w.water_at([5.5, 1.95, 5.5]));
        assert_eq!(Block::water(3).water_level(), Some(3));
        assert_eq!(Block::Glowstone.water_level(), None);
    }

    #[test]
    fn rays_find_boxes() {
        let box_at = |origin, dir| ray_box(origin, dir, [1.0; 3], [2.0; 3]);
        assert_eq!(box_at([0.0, 1.5, 1.5], [1.0, 0.0, 0.0]), Some(1.0));
        assert_eq!(box_at([1.5, 1.5, 1.5], [0.0, 1.0, 0.0]), Some(0.0));
        assert_eq!(box_at([0.0, 1.5, 1.5], [-1.0, 0.0, 0.0]), None);
        assert_eq!(box_at([0.0, 3.0, 1.5], [1.0, 0.0, 0.0]), None);
    }

    #[test]
    fn player_lands_and_stays_on_ground() {
        let w = flat();
        let mut p = Player {
            pos: [10.5, 5.0, 10.5],
            velocity_y: 0.0,
            on_ground: false,
        };
        for _ in 0..200 {
            p.update(&w, [0.0, 0.0], false, 0.016);
        }
        assert!(p.on_ground);
        assert!((p.pos[1] - 1.0).abs() < 0.01);
    }

    #[test]
    fn walls_stop_the_player_and_jumping_clears_one_block() {
        let mut w = flat();
        for z in 0..SIZE_Z {
            w.set(14, 1, z, Block::Stone);
        }
        let mut p = Player {
            pos: [10.5, 1.001, 10.5],
            velocity_y: 0.0,
            on_ground: false,
        };
        for _ in 0..200 {
            p.update(&w, [5.0, 0.0], false, 0.016);
        }
        assert!(p.pos[0] < 14.0 - HALF_WIDTH);
        for _ in 0..60 {
            p.update(&w, [5.0, 0.0], true, 0.016);
        }
        assert!(p.pos[0] > 15.0);
    }

    #[test]
    fn world_edge_is_a_wall() {
        let w = flat();
        let mut p = Player {
            pos: [1.5, 1.001, 1.5],
            velocity_y: 0.0,
            on_ground: false,
        };
        for _ in 0..200 {
            p.update(&w, [-8.0, -8.0], false, 0.05);
        }
        assert!(p.pos[0] >= HALF_WIDTH && p.pos[2] >= HALF_WIDTH);
        assert!(p.pos[1] >= 1.0);
    }

    #[test]
    fn aiming_down_hits_floor_and_gives_placement_cell() {
        let w = flat();
        let hit = w.raycast([5.5, 3.5, 5.5], [0.0, -1.0, 0.0], 6.0);
        assert_eq!(hit, Some(([5, 0, 5], Some([5, 1, 5]))));
        assert_eq!(w.raycast([5.5, 3.5, 5.5], [0.0, 1.0, 0.0], 6.0), None);
    }

    #[test]
    fn cannot_place_inside_player() {
        let p = Player {
            pos: [5.5, 1.001, 5.5],
            velocity_y: 0.0,
            on_ground: true,
        };
        assert!(p.overlaps([5, 1, 5]) && p.overlaps([5, 2, 5]));
        assert!(!p.overlaps([5, 0, 5]) && !p.overlaps([6, 1, 5]));
    }

    #[test]
    fn works_at_very_high_fps() {
        let w = flat();
        let mut p = Player {
            pos: [10.5, 1.001, 10.5],
            velocity_y: 0.0,
            on_ground: false,
        };
        for _ in 0..10_000 {
            p.update(&w, [4.5, 0.0], false, 0.0001);
            assert!(p.on_ground);
        }
        assert!((p.pos[0] - 15.0).abs() < 0.1);
        let mut highest: f32 = 0.0;
        for frame in 0..10_000 {
            p.update(&w, [0.0, 0.0], frame == 0, 0.0001);
            highest = highest.max(p.pos[1]);
        }
        assert!(highest > 2.1 && p.on_ground);
    }

    #[test]
    fn heading_names_match_view_direction() {
        use std::f32::consts::{FRAC_PI_2, PI};
        assert_eq!(heading(0.0), "North (-Z)");
        assert_eq!(heading(-FRAC_PI_2), "East (+X)");
        assert_eq!(heading(PI), "South (+Z)");
        assert_eq!(heading(FRAC_PI_2), "West (-X)");
        assert_eq!(heading(-4.0 * PI), "North (-Z)");
    }

    #[test]
    fn flat_worlds_are_flat_and_can_have_trees() {
        let mut options = WorldOptions {
            terrain: Terrain::Flat,
            trees: Trees::None,
            flat_height: 5,
            water: false,
            ..WorldOptions::default()
        };
        let bare = World::generate(5, options);
        for x in 0..SIZE_X {
            for z in 0..SIZE_Z {
                assert_eq!(bare.surface(x, z), 5);
                assert_eq!(bare.get(x, 5, z), Block::Grass);
            }
        }
        let count = |w: &World, block| {
            let mut found = 0;
            for x in 0..SIZE_X {
                for y in 0..SIZE_Y {
                    for z in 0..SIZE_Z {
                        found += usize::from(w.get(x, y, z) == block);
                    }
                }
            }
            found
        };
        let mut trunks = Vec::new();
        for trees in [Trees::Few, Trees::Normal, Trees::Many] {
            options.trees = trees;
            trunks.push(count(&World::generate(5, options), Block::Wood));
        }
        assert!(trunks[0] > 0 && trunks[0] < trunks[1] && trunks[1] < trunks[2]);
        // Trees also grow on a chosen sand surface, standing on the ground.
        options.surface = Surface::Sand;
        let sandy = World::generate(5, options);
        assert_eq!(count(&sandy, Block::Grass), 0);
        assert!(count(&sandy, Block::Wood) > 0);
        for x in 0..SIZE_X {
            for z in 0..SIZE_Z {
                assert_eq!(sandy.get(x, 5, z), Block::Sand);
            }
        }
    }

    #[test]
    fn every_combination_makes_a_playable_world() {
        for terrain in [Terrain::Normal, Terrain::Mountains, Terrain::Flat] {
            for surface in [Surface::Natural, Surface::Stone] {
                for flat_height in [FLAT_HEIGHTS.0, FLAT_HEIGHTS.1] {
                    let options = WorldOptions {
                        terrain,
                        surface,
                        trees: Trees::Many,
                        flat_height,
                        ..WorldOptions::default()
                    };
                    let w = World::generate(77, options);
                    assert!(!stuck(&Player::spawn(&w), &w));
                    for x in 0..SIZE_X {
                        for z in 0..SIZE_Z {
                            assert_ne!(w.get(x, 0, z), Block::Air);
                            // Room is left to build above everything.
                            assert!(w.surface(x, z) < SIZE_Y - 1);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn generated_world_is_playable() {
        let w = World::generate(1234, WorldOptions::default());
        let p = Player::spawn(&w);
        assert!(!stuck(&p, &w));
        let mut trees = 0;
        for x in 0..SIZE_X {
            for z in 0..SIZE_Z {
                assert_ne!(w.get(x, 0, z), Block::Air);
                assert!(w.surface(x, z) < SIZE_Y - 1);
                trees += (0..SIZE_Y).any(|y| w.get(x, y, z) == Block::Wood) as i32;
            }
        }
        assert!(trees > 20);
    }
}
