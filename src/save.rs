//! Saved worlds: the file format and the saves folder. No Bevy here.

use crate::{
    inventory::{Inventory, STACK, Stack},
    world::{Block, Player, World, WorldOptions},
};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

/// First bytes of every save file. Change it if the format changes.
const MAGIC: &[u8; 4] = b"BCW2";
/// Version 0.4 and older: no inventory, only the selected block.
const OLD_MAGIC: &[u8; 4] = b"BCW1";
const EXTENSION: &str = "bcw";
pub const MAX_NAME: usize = 24;

/// Everything that is stored for one world.
pub struct Game {
    pub seed: u32,
    pub world: World,
    pub player: Player,
    pub yaw: f32,
    pub pitch: f32,
    pub inventory: Inventory,
}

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
    pub fn new(seed: u32, options: WorldOptions) -> Self {
        let world = World::generate(seed, options);
        let player = Player::spawn(&world);
        Game {
            seed,
            world,
            player,
            yaw: 0.0,
            pitch: 0.0,
            inventory: Inventory::starter(),
        }
    }

    /// Breaks a block and collects it, along with a torch standing on it.
    /// Returns the height of the highest cell that changed.
    pub fn break_block(&mut self, [x, y, z]: [i32; 3]) -> Option<i32> {
        let block = self.world.get(x, y, z);
        if block == Block::Air {
            return None;
        }
        self.world.set(x, y, z, Block::Air);
        self.inventory.add(block);
        if block.solid() && self.world.get(x, y + 1, z) == Block::Torch {
            self.world.set(x, y + 1, z, Block::Air);
            self.inventory.add(Block::Torch);
            return Some(y + 1);
        }
        Some(y)
    }

    /// Places the selected block in an empty cell, if the rules allow it.
    /// With `infinite` the stack does not get smaller.
    pub fn place_block(&mut self, cell: [i32; 3], infinite: bool) -> bool {
        let [x, y, z] = cell;
        let Some(block) = self.inventory.selected_block() else {
            return false;
        };
        let allowed = World::in_bounds(x, y, z)
            && self.world.get(x, y, z) == Block::Air
            && if block == Block::Torch {
                // A torch needs a block to stand on.
                y > 0 && self.world.get(x, y - 1, z).solid()
            } else {
                !self.player.overlaps(cell)
            };
        if allowed {
            self.world.set(x, y, z, block);
            if !infinite {
                self.inventory.use_selected();
            }
        }
        allowed
    }

    fn encode(&self) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        out.extend(self.seed.to_le_bytes());
        let [x, y, z] = self.player.pos;
        for value in [x, y, z, self.player.velocity_y, self.yaw, self.pitch] {
            out.extend(value.to_le_bytes());
        }
        self.inventory.write(&mut out);
        self.world.write_runs(&mut out);
        out
    }

    /// Returns `None` if the data is damaged or is not a save file.
    fn decode(bytes: &[u8]) -> Option<Self> {
        let (mut rest, old) = match bytes.strip_prefix(MAGIC) {
            Some(rest) => (rest, false),
            None => (bytes.strip_prefix(OLD_MAGIC)?, true),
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
        let inventory = if old {
            // Give old worlds the starting blocks and keep the selected one.
            let [id] = take(&mut rest)?;
            let block = Block::from_id(id).filter(|&b| b != Block::Air)?;
            let mut inventory = Inventory::starter();
            let found = inventory.slots.iter().position(|&slot| {
                slot == Some(Stack {
                    block,
                    count: STACK,
                })
            });
            inventory.selected = found?;
            inventory
        } else {
            Inventory::read(&take(&mut rest)?)?
        };
        Some(Game {
            seed,
            world: World::from_runs(rest)?,
            player: Player {
                pos: [x, y, z],
                velocity_y,
                on_ground: false,
            },
            yaw,
            pitch,
            inventory,
        })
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
    let backup = path.with_extension("old");
    if !backup.exists() && fs::read(path).is_ok_and(|bytes| bytes.starts_with(OLD_MAGIC)) {
        fs::copy(path, backup)?;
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

    /// A fresh empty folder for one test.
    fn folder(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("blockcraft-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn changes_survive_saving_and_loading() {
        let dir = folder("roundtrip");
        let path = path_for(&dir, "Home");
        let mut game = Game::new(42, WorldOptions::default());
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
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn worlds_from_older_versions_still_load() {
        let dir = folder("upgrade");
        let path = path_for(&dir, "Old");
        let game = Game::new(8, WorldOptions::default());
        // The old layout: header, seed, six numbers, selected block, blocks.
        let mut bytes = OLD_MAGIC.to_vec();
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
    fn breaking_collects_and_placing_uses_up() {
        let mut game = Game::new(3, WorldOptions::default());
        game.world = World::empty();
        game.inventory = Inventory::empty();
        game.player.pos = [50.0, 20.0, 50.0];
        game.world.set(5, 5, 5, Block::Stone);
        game.world.set(5, 6, 5, Block::Torch);
        assert_eq!(game.break_block([5, 5, 5]), Some(6));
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
