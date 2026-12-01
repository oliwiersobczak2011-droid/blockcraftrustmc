//! Saved worlds: the file format and the saves folder. No Bevy here.

use crate::{
    drops::Drops,
    game::Game,
    inventory::{HOTBAR, Inventory, STACK, Stack},
    mobs::Herd,
    survival::{MAX_AIR, MAX_HEALTH},
    world::{Block, Mode, Player, World, WorldOptions},
};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

/// First bytes of every save file. Change it if the format changes.
const MAGIC: &[u8; 4] = b"BCW5";
/// Version 0.9: a 2 x 2 crafting grid in the save.
const FOURTH_MAGIC: &[u8; 4] = b"BCW4";
/// Version 0.8: no crafting grid and no items on the ground.
const THIRD_MAGIC: &[u8; 4] = b"BCW3";
/// Version 0.5 to 0.7: no mode, health or animals.
const SECOND_MAGIC: &[u8; 4] = b"BCW2";
/// Version 0.4 and older: no inventory, only the selected block.
const FIRST_MAGIC: &[u8; 4] = b"BCW1";
const EXTENSION: &str = "bcw";
pub const MAX_NAME: usize = 24;

/// Takes the next `N` bytes off the front of `bytes`.
fn take<const N: usize>(bytes: &mut &[u8]) -> Option<[u8; N]> {
    let all: &[u8] = bytes;
    let (head, tail) = all.split_first_chunk::<N>()?;
    let head = *head;
    let skip = all.len() - tail.len();
    *bytes = &bytes[skip..];
    Some(head)
}

impl Game {
    fn encode(&self) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        out.extend(self.seed.to_le_bytes());
        let [x, y, z] = self.player.pos;
        for value in [x, y, z, self.player.velocity_y, self.yaw, self.pitch] {
            out.extend(value.to_le_bytes());
        }
        self.inventory.write(&mut out);
        out.push(match self.mode {
            Mode::Survival => 0,
            Mode::Creative => 1,
        });
        out.push(self.vitals.health);
        out.extend(self.vitals.air.to_le_bytes());
        self.herd.write(&mut out);
        self.drops.write(&mut out);
        self.world.write_runs(&mut out);
        out
    }

    /// Returns `None` if the data is damaged or is not a save file.
    fn decode(bytes: &[u8]) -> Option<Self> {
        let (magic, mut rest) = bytes.split_first_chunk::<4>()?;
        let version = match magic {
            MAGIC => 5,
            FOURTH_MAGIC => 4,
            THIRD_MAGIC => 3,
            SECOND_MAGIC => 2,
            FIRST_MAGIC => 1,
            _ => return None,
        };
        let seed = u32::from_le_bytes(take(&mut rest)?);
        let mut values = [0.0f32; 6];
        for value in &mut values {
            *value = f32::from_le_bytes(take(&mut rest)?);
            if !value.is_finite() {
                return None;
            }
        }
        let [x, y, z, velocity_y, yaw, pitch] = values;
        let mut inventory = if version == 1 {
            // Give old worlds the starting blocks and keep the selected one.
            let [id] = take(&mut rest)?;
            let block = Block::from_id(id).filter(|&b| b != Block::Air)?;
            let mut inventory = Inventory::starter();
            let found = inventory.slots.iter().position(|&slot| {
                slot == Some(Stack {
                    item: block.into(),
                    count: STACK,
                })
            });
            inventory.selected = found.filter(|&slot| slot < HOTBAR)?;
            inventory
        } else if version < 4 {
            Inventory::read(&take::<{ Inventory::OLD_BYTES }>(&mut rest)?)?
        } else if version == 4 {
            Inventory::read(&take::<{ Inventory::POCKET_BYTES }>(&mut rest)?)?
        } else {
            Inventory::read(&take::<{ Inventory::BYTES }>(&mut rest)?)?
        };
        // Worlds from before survival mode are creative worlds.
        let mut mode = Mode::Creative;
        let (mut health, mut air) = (MAX_HEALTH, MAX_AIR);
        let mut herd = None;
        let mut drops = Drops::default();
        if version >= 3 {
            mode = match take::<1>(&mut rest)? {
                [0] => Mode::Survival,
                [1] => Mode::Creative,
                _ => return None,
            };
            [health] = take(&mut rest)?;
            air = f32::from_le_bytes(take(&mut rest)?);
            if health > MAX_HEALTH || !air.is_finite() {
                return None;
            }
            herd = Some(Herd::read(&mut rest, seed)?);
            if version >= 4 {
                drops = Drops::read(&mut rest)?;
            }
        } else {
            inventory.offer_stack(Block::Water);
        }
        // Creative worlds from before crafting tables get one.
        if version < 5 && mode == Mode::Creative {
            inventory.offer_stack(Block::CraftingTable);
        }
        let world = World::from_runs(rest)?;
        // Old worlds get their first animals now.
        let herd = herd.unwrap_or_else(|| Herd::populate(&world, seed));
        let mut game = Game::from_world(seed, mode, world);
        game.player = Player {
            pos: [x, y, z],
            velocity_y,
            on_ground: false,
        };
        game.yaw = yaw;
        game.pitch = pitch;
        game.inventory = inventory;
        game.vitals.health = health;
        game.vitals.air = air.clamp(0.0, MAX_AIR);
        game.herd = herd;
        game.drops = drops;
        // Saved while the inventory was open.
        game.close_inventory();
        // Saved on the death screen: start again.
        if game.dead() {
            game.respawn();
        }
        Some(game)
    }
}

/// The `data` folder next to the .exe. With `cargo run` the project's own
/// `data` folder is used instead.
pub fn data_dir() -> PathBuf {
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join("data")));
    match beside {
        Some(path) if path.is_dir() => path,
        _ if Path::new("data/textures").is_dir() => PathBuf::from("data"),
        Some(path) => path,
        None => PathBuf::from("data"),
    }
}

/// Where worlds are kept.
pub fn saves_dir() -> PathBuf {
    data_dir().join("saves")
}

/// Where version 0.3 and older kept worlds.
pub fn old_saves_dir() -> Option<PathBuf> {
    if let Some(data) = std::env::var_os("APPDATA") {
        Some(PathBuf::from(data).join("Blockcraft").join("saves"))
    } else {
        let home = std::env::var_os("HOME")?;
        Some(PathBuf::from(home).join(".blockcraft").join("saves"))
    }
}

/// Copies old worlds into the new folder. This happens only while the new
/// folder does not exist, so a deleted world never comes back. The old files
/// are left where they are. Returns how many worlds were copied.
pub fn import_saves(old: &Path, new: &Path) -> io::Result<usize> {
    let names = list(old);
    if new.exists() || names.is_empty() {
        return Ok(0);
    }
    // Copy into a temporary folder first, so a failure can be retried.
    let temporary = new.with_extension("importing");
    fs::create_dir_all(&temporary)?;
    for name in &names {
        fs::copy(path_for(old, name), path_for(&temporary, name))?;
    }
    fs::rename(&temporary, new)?;
    Ok(names.len())
}

/// Characters allowed in a world name (they are safe in file names and the
/// built-in font can draw them).
pub fn allowed_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_')
}

fn clean_name(name: &str) -> Result<&str, String> {
    let name = name.trim();
    let upper = name.to_ascii_uppercase();
    // Windows does not allow files with these names.
    let reserved = matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (upper.len() == 4
            && (upper.starts_with("COM") || upper.starts_with("LPT"))
            && upper.ends_with(|c: char| c.is_ascii_digit()));
    if name.is_empty() || name.len() > MAX_NAME || !name.chars().all(allowed_char) || reserved {
        return Err("That world name cannot be used".into());
    }
    Ok(name)
}

pub fn path_for(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}.{EXTENSION}"))
}

/// Writes to a temporary file first, so a crash cannot ruin the old save.
pub fn save(path: &Path, game: &Game) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    // Keep a copy of a world from an older version before replacing it.
    for (magic, extension) in [
        (FIRST_MAGIC, "old"),
        (SECOND_MAGIC, "v2.old"),
        (THIRD_MAGIC, "v3.old"),
        (FOURTH_MAGIC, "v4.old"),
    ] {
        let backup = path.with_extension(extension);
        if !backup.exists() && fs::read(path).is_ok_and(|bytes| bytes.starts_with(magic)) {
            fs::copy(path, backup)?;
        }
    }
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, game.encode())?;
    fs::rename(&temporary, path)
}

pub fn load(path: &Path) -> Result<Game, String> {
    let bytes = fs::read(path).map_err(|e| format!("Could not open the world: {e}"))?;
    Game::decode(&bytes).ok_or_else(|| "This save file is damaged".into())
}

/// Names of the saved worlds, most recently played first.
pub fn list(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut worlds: Vec<(SystemTime, String)> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if path.extension()? != EXTENSION {
                return None;
            }
            let name = path.file_stem()?.to_str()?.to_string();
            let changed = entry.metadata().ok()?.modified().unwrap_or(UNIX_EPOCH);
            Some((changed, name))
        })
        .collect();
    worlds.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    worlds.into_iter().map(|(_, name)| name).collect()
}

/// Empty text gives a random seed, a number is used as it is, and any other
/// text is turned into a number.
pub fn parse_seed(text: &str) -> u32 {
    let text = text.trim();
    if text.is_empty() {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        return (now.as_nanos() as u64 ^ now.as_secs().rotate_left(17)) as u32;
    }
    text.parse().unwrap_or_else(|_| {
        text.bytes().fold(0x811c_9dc5, |h, b| {
            (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
        })
    })
}

/// Generates and saves a new world. Returns the name it was saved under.
/// An empty name picks the next free "World N".
pub fn create(dir: &Path, name: &str, seed: &str, options: WorldOptions) -> Result<String, String> {
    let name = if name.trim().is_empty() {
        (1..)
            .map(|n| format!("World {n}"))
            .find(|n| !path_for(dir, n).exists())
            .unwrap_or_default()
    } else {
        clean_name(name)?.to_string()
    };
    let path = path_for(dir, &name);
    if path.exists() {
        return Err("A world with that name already exists".into());
    }
    save(&path, &Game::new(parse_seed(seed), options))
        .map_err(|e| format!("Could not create the world: {e}"))?;
    Ok(name)
}

pub fn delete(dir: &Path, name: &str) -> io::Result<()> {
    fs::remove_file(path_for(dir, name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::SLOTS;

    /// A fresh empty folder for one test.
    fn folder(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("blockcraft-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn creative() -> WorldOptions {
        WorldOptions {
            mode: Mode::Creative,
            ..WorldOptions::default()
        }
    }

    #[test]
    fn changes_survive_saving_and_loading() {
        let dir = folder("roundtrip");
        let path = path_for(&dir, "Home");
        let mut game = Game::new(42, creative());
        game.world.set(5, 40, 7, Block::Wood);
        game.player.pos = [12.5, 30.0, 99.25];
        game.yaw = 1.5;
        game.inventory.selected = 5;
        game.inventory.use_selected();
        save(&path, &game).unwrap();
        // Saving a second time must replace the existing file.
        save(&path, &game).unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!(loaded.seed, 42);
        assert_eq!(loaded.player.pos, game.player.pos);
        assert_eq!(loaded.yaw, 1.5);
        assert!(loaded.inventory == game.inventory);
        assert_eq!(loaded.world.get(5, 40, 7), Block::Wood);
        assert!(loaded.world == game.world);
        assert_eq!(loaded.mode, Mode::Creative);
        assert_eq!(loaded.herd.mobs.len(), game.herd.mobs.len());
        fs::remove_dir_all(dir).unwrap();
    }

    /// The inventory as versions before 0.9 stored it.
    fn old_inventory(inventory: &Inventory) -> Vec<u8> {
        let mut bytes = Vec::new();
        inventory.write(&mut bytes);
        bytes.drain(Inventory::OLD_BYTES - 2..Inventory::BYTES - 2);
        bytes
    }

    #[test]
    fn items_on_the_ground_are_kept_and_the_grid_is_put_away() {
        let mut game = Game::new(9, WorldOptions::default());
        game.drops.pop(Block::Sand.into(), [10.0, 40.0, 10.0]);
        game.inventory.held = Some(Stack {
            item: Block::Wood.into(),
            count: 5,
        });
        let loaded = Game::decode(&game.encode()).unwrap();
        assert_eq!(loaded.drops.list.len(), 1);
        assert_eq!(loaded.drops.list[0].pos, [10.0, 40.0, 10.0]);
        assert_eq!(loaded.inventory.held, None);
        assert_eq!(loaded.inventory.selected_block(), Some(Block::Wood));
    }

    #[test]
    fn version_four_worlds_still_load() {
        let dir = folder("fourth");
        let path = path_for(&dir, "Fourth");
        let mut game = Game::new(8, WorldOptions::default());
        game.inventory.add(Block::Dirt);
        game.drops.pop(Block::Sand.into(), [10.0, 40.0, 10.0]);
        let now = game.encode();
        let mut inventory = Vec::new();
        game.inventory.write(&mut inventory);
        // Five of the nine crafting slots did not exist.
        let extra = 1 + (SLOTS + 4) * 2;
        inventory.drain(extra..extra + 5 * 2);
        assert_eq!(inventory.len(), Inventory::POCKET_BYTES);
        let mut bytes = FOURTH_MAGIC.to_vec();
        bytes.extend(&now[4..32]);
        bytes.extend(inventory);
        bytes.extend(&now[32 + Inventory::BYTES..]);
        fs::create_dir_all(&dir).unwrap();
        fs::write(&path, &bytes).unwrap();
        let loaded = load(&path).unwrap();
        assert!(loaded.inventory == game.inventory);
        assert!(loaded.world == game.world);
        assert_eq!(loaded.drops.list.len(), 1);
        save(&path, &loaded).unwrap();
        assert_eq!(fs::read(path.with_extension("v4.old")).unwrap(), bytes);
        // A creative world from before gets a crafting table.
        let options = WorldOptions {
            mode: Mode::Creative,
            ..WorldOptions::default()
        };
        let mut creative = Game::new(8, options);
        creative.inventory = Inventory::empty();
        let now = creative.encode();
        let mut inventory = Vec::new();
        creative.inventory.write(&mut inventory);
        inventory.truncate(Inventory::POCKET_BYTES);
        let mut bytes = FOURTH_MAGIC.to_vec();
        bytes.extend(&now[4..32]);
        bytes.extend(inventory);
        bytes.extend(&now[32 + Inventory::BYTES..]);
        let loaded = Game::decode(&bytes).unwrap();
        assert_eq!(
            loaded.inventory.selected_block(),
            Some(Block::CraftingTable)
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn version_three_worlds_still_load() {
        let dir = folder("third");
        let path = path_for(&dir, "Third");
        let mut game = Game::new(8, WorldOptions::default());
        game.inventory.add(Block::Dirt);
        game.vitals.damage(4);
        let now = game.encode();
        let mut bytes = THIRD_MAGIC.to_vec();
        bytes.extend(&now[4..32]);
        bytes.extend(old_inventory(&game.inventory));
        // Mode, health, air and the animals did not change.
        let mut tail = Vec::new();
        game.herd.write(&mut tail);
        let start = 32 + Inventory::BYTES;
        bytes.extend(&now[start..start + 6 + tail.len()]);
        game.world.write_runs(&mut bytes);
        fs::create_dir_all(&dir).unwrap();
        fs::write(&path, &bytes).unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!((loaded.mode, loaded.vitals.health), (Mode::Survival, 16));
        assert!(loaded.inventory == game.inventory);
        assert!(loaded.world == game.world);
        assert!(loaded.drops.list.is_empty());
        save(&path, &loaded).unwrap();
        assert_eq!(fs::read(path.with_extension("v3.old")).unwrap(), bytes);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn survival_health_and_animals_are_kept() {
        let mut game = Game::new(9, WorldOptions::default());
        game.vitals.damage(5);
        game.vitals.air = 3.0;
        game.herd.mobs.truncate(3);
        let loaded = Game::decode(&game.encode()).unwrap();
        assert_eq!(loaded.mode, Mode::Survival);
        assert_eq!((loaded.vitals.health, loaded.vitals.air), (15, 3.0));
        assert_eq!(loaded.herd.mobs.len(), 3);
        assert_eq!(loaded.herd.mobs[2].pos, game.herd.mobs[2].pos);
        // A world saved on the death screen opens alive.
        game.vitals.damage(100);
        game.player.pos = [1.0, 40.0, 1.0];
        let revived = Game::decode(&game.encode()).unwrap();
        assert_eq!(revived.vitals.health, MAX_HEALTH);
        assert_ne!(revived.player.pos, game.player.pos);
    }

    #[test]
    fn version_two_worlds_become_creative_worlds_with_animals_and_water() {
        let dir = folder("second");
        let path = path_for(&dir, "Second");
        let mut game = Game::new(8, creative());
        // The old layout had no water item.
        game.inventory.slots[8] = None;
        let mut bytes = SECOND_MAGIC.to_vec();
        bytes.extend(&game.encode()[4..32]);
        bytes.extend(old_inventory(&game.inventory));
        game.world.write_runs(&mut bytes);
        fs::create_dir_all(&dir).unwrap();
        fs::write(&path, &bytes).unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!(loaded.mode, Mode::Creative);
        assert!(loaded.world == game.world);
        assert!(!loaded.herd.mobs.is_empty());
        // The same items, with water back in a free slot.
        assert!(loaded.inventory == Inventory::starter());
        save(&path, &loaded).unwrap();
        assert!(load(&path).is_ok());
        assert_eq!(fs::read(path.with_extension("v2.old")).unwrap(), bytes);
        assert_eq!(list(&dir), ["Second"]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn worlds_from_older_versions_still_load() {
        let dir = folder("upgrade");
        let path = path_for(&dir, "Old");
        let game = Game::new(8, WorldOptions::default());
        // The old layout: header, seed, six numbers, selected block, blocks.
        let mut bytes = FIRST_MAGIC.to_vec();
        bytes.extend(&game.encode()[4..32]);
        bytes.push(Block::Wood as u8);
        game.world.write_runs(&mut bytes);
        fs::create_dir_all(&dir).unwrap();
        fs::write(&path, &bytes).unwrap();
        let loaded = load(&path).unwrap();
        assert!(loaded.world == game.world);
        assert_eq!(loaded.inventory.selected_block(), Some(Block::Wood));
        save(&path, &loaded).unwrap();
        assert!(load(&path).is_ok());
        assert_eq!(fs::read(path.with_extension("old")).unwrap(), bytes);
        assert_eq!(list(&dir), ["Old"]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn damaged_files_are_rejected() {
        let good = Game::new(1, WorldOptions::default()).encode();
        assert!(Game::decode(&good).is_some());
        assert!(Game::decode(b"hello").is_none());
        for length in [0, 4, 10, 33, good.len() - 1] {
            assert!(Game::decode(&good[..length]).is_none());
        }
        let mut extra = good.clone();
        extra.extend([1, 0, 1]);
        assert!(Game::decode(&extra).is_none());
    }

    #[test]
    fn worlds_can_be_created_listed_and_deleted() {
        let dir = folder("manage");
        assert!(list(&dir).is_empty());
        assert_eq!(
            create(&dir, "", "7", WorldOptions::default()).unwrap(),
            "World 1"
        );
        assert_eq!(
            create(&dir, "  ", "", WorldOptions::default()).unwrap(),
            "World 2"
        );
        assert_eq!(
            create(&dir, " Base ", "hello", WorldOptions::default()).unwrap(),
            "Base"
        );
        assert!(create(&dir, "Base", "", WorldOptions::default()).is_err());
        assert!(create(&dir, "../escape", "", WorldOptions::default()).is_err());
        assert!(create(&dir, "con", "", WorldOptions::default()).is_err());
        assert_eq!(list(&dir).len(), 3);
        delete(&dir, "Base").unwrap();
        assert_eq!(list(&dir).len(), 2);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn old_worlds_are_imported_only_once() {
        let root = folder("import");
        let (old, new) = (root.join("old"), root.join("data").join("saves"));
        assert_eq!(import_saves(&old, &new).unwrap(), 0);
        create(&old, "First", "1", WorldOptions::default()).unwrap();
        create(&old, "Second", "2", WorldOptions::default()).unwrap();
        assert_eq!(import_saves(&old, &new).unwrap(), 2);
        assert_eq!(list(&new).len(), 2);
        assert_eq!(list(&old).len(), 2);
        delete(&new, "First").unwrap();
        assert_eq!(import_saves(&old, &new).unwrap(), 0);
        assert_eq!(list(&new), ["Second"]);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn seeds_are_repeatable() {
        assert_eq!(parse_seed("123"), 123);
        assert_eq!(parse_seed("castle"), parse_seed(" castle "));
        assert_ne!(parse_seed("castle"), parse_seed("forest"));
    }
}
