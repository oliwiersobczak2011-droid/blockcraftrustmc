//! Which sounds the game has and when a file can be used. No Bevy here.

use crate::world::Block;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Sound {
    // Breaking, placing and stepping on blocks.
    Stone,
    Dirt,
    Grass,
    Wood,
    Sand,
    Glass,
    Splash,
    Hurt,
    Eat,
    Pickup,
    Pig,
    PigHurt,
    Cow,
    CowHurt,
    Click,
    ToolBreak,
}

impl Sound {
    pub const ALL: [Sound; 16] = [
        Sound::Stone,
        Sound::Dirt,
        Sound::Grass,
        Sound::Wood,
        Sound::Sand,
        Sound::Glass,
        Sound::Splash,
        Sound::Hurt,
        Sound::Eat,
        Sound::Pickup,
        Sound::Pig,
        Sound::PigHurt,
        Sound::Cow,
        Sound::CowHurt,
        Sound::Click,
        Sound::ToolBreak,
    ];

    /// The file name in `data/sounds`, without `.wav` or `.ogg`.
    pub fn file(self) -> &'static str {
        match self {
            Sound::Stone => "stone",
            Sound::Dirt => "dirt",
            Sound::Grass => "grass",
            Sound::Wood => "wood",
            Sound::Sand => "sand",
            Sound::Glass => "glass",
            Sound::Splash => "splash",
            Sound::Hurt => "hurt",
            Sound::Eat => "eat",
            Sound::Pickup => "pickup",
            Sound::Pig => "pig",
            Sound::PigHurt => "pig_hurt",
            Sound::Cow => "cow",
            Sound::CowHurt => "cow_hurt",
            Sound::Click => "click",
            Sound::ToolBreak => "tool_break",
        }
    }

    /// The sound of a block.
    pub fn of_block(block: Block) -> Sound {
        match block {
            Block::Grass | Block::Leaves => Sound::Grass,
            Block::Dirt => Sound::Dirt,
            Block::Wood | Block::Planks | Block::CraftingTable | Block::Torch => Sound::Wood,
            Block::Sand => Sound::Sand,
            Block::Glowstone => Sound::Glass,
            _ if block.is_water() => Sound::Splash,
            _ => Sound::Stone,
        }
    }
}

/// Does a file start like a WAV or an OGG sound?
pub fn looks_like_sound(bytes: &[u8]) -> bool {
    let wav = bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WAVE".as_slice());
    wav || bytes.starts_with(b"OggS")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn every_sound_has_a_starter_file() {
        let folder = Path::new(file!()).parent().unwrap().join("../data/sounds");
        for sound in Sound::ALL {
            let path = folder.join(format!("{}.wav", sound.file()));
            let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
            assert!(looks_like_sound(&bytes), "{path:?}");
        }
    }

    #[test]
    fn other_files_are_not_sounds() {
        assert!(looks_like_sound(b"OggS\0\x02"));
        assert!(!looks_like_sound(b"ID3\x03"));
        assert!(!looks_like_sound(b"RIFF\0\0\0\0AVI "));
        assert!(!looks_like_sound(b""));
    }
}
