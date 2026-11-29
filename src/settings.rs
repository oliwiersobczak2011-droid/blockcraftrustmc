//! Player settings, kept in `data/settings.txt`. No Bevy here.

use std::{fs, io, path::Path};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    /// Soft shading: dark corners and sides, and shade under roofs and trees.
    pub shadows: bool,
    pub night: bool,
    /// Placing blocks does not use them up.
    pub infinite_blocks: bool,
    pub vsync: bool,
    pub fullscreen: bool,
    pub info_panel: bool,
    /// Field of view in degrees.
    pub fov: i32,
    /// Mouse speed in percent.
    pub mouse_speed: i32,
    /// Loudness of sounds in percent.
    pub volume: i32,
}

/// One press of a button in the settings menu.
#[derive(Clone, Copy)]
pub enum Change {
    Shadows,
    Night,
    InfiniteBlocks,
    Vsync,
    Fullscreen,
    InfoPanel,
    Fov(i32),
    MouseSpeed(i32),
    Volume(i32),
}

const FOV: (i32, i32) = (50, 110);
const MOUSE_SPEED: (i32, i32) = (10, 300);
const VOLUME: (i32, i32) = (0, 100);

impl Default for Settings {
    fn default() -> Self {
        Settings {
            shadows: true,
            night: false,
            infinite_blocks: false,
            vsync: false,
            fullscreen: false,
            info_panel: true,
            fov: 70,
            mouse_speed: 100,
            volume: 100,
        }
    }
}

impl Settings {
    pub fn apply(&mut self, change: Change) {
        match change {
            Change::Shadows => self.shadows = !self.shadows,
            Change::Night => self.night = !self.night,
            Change::InfiniteBlocks => self.infinite_blocks = !self.infinite_blocks,
            Change::Vsync => self.vsync = !self.vsync,
            Change::Fullscreen => self.fullscreen = !self.fullscreen,
            Change::InfoPanel => self.info_panel = !self.info_panel,
            Change::Fov(step) => self.fov = (self.fov + step).clamp(FOV.0, FOV.1),
            Change::MouseSpeed(step) => {
                self.mouse_speed = (self.mouse_speed + step).clamp(MOUSE_SPEED.0, MOUSE_SPEED.1);
            }
            Change::Volume(step) => {
                self.volume = (self.volume + step).clamp(VOLUME.0, VOLUME.1);
            }
        }
    }

    fn to_text(self) -> String {
        format!(
            "block_shadows={}\nnight={}\ninfinite_blocks={}\nvsync={}\nfullscreen={}\n\
             info_panel={}\nfov={}\nmouse_speed={}\nvolume={}\n",
            self.shadows,
            self.night,
            self.infinite_blocks,
            self.vsync,
            self.fullscreen,
            self.info_panel,
            self.fov,
            self.mouse_speed,
            self.volume
        )
    }

    /// Lines that are missing or wrong keep their default value.
    fn from_text(text: &str) -> Self {
        let mut settings = Settings::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            let flag = |old: bool| value.parse().unwrap_or(old);
            let number = |old: i32, (low, high): (i32, i32)| {
                value.parse().map_or(old, |n: i32| n.clamp(low, high))
            };
            match key.trim() {
                "block_shadows" => settings.shadows = flag(settings.shadows),
                "night" => settings.night = flag(settings.night),
                "infinite_blocks" => settings.infinite_blocks = flag(settings.infinite_blocks),
                "vsync" => settings.vsync = flag(settings.vsync),
                "fullscreen" => settings.fullscreen = flag(settings.fullscreen),
                "info_panel" => settings.info_panel = flag(settings.info_panel),
                "fov" => settings.fov = number(settings.fov, FOV),
                "mouse_speed" => settings.mouse_speed = number(settings.mouse_speed, MOUSE_SPEED),
                "volume" => settings.volume = number(settings.volume, VOLUME),
                _ => {}
            }
        }
        settings
    }

    pub fn load(path: &Path) -> Self {
        fs::read_to_string(path).map_or_else(|_| Self::default(), |text| Self::from_text(&text))
    }

    pub fn save(self, path: &Path) -> io::Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(path, self.to_text())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_saving() {
        let mut settings = Settings::default();
        for change in [
            Change::Shadows,
            Change::Night,
            Change::InfiniteBlocks,
            Change::Fullscreen,
            Change::Fov(20),
            Change::Volume(-30),
        ] {
            settings.apply(change);
        }
        assert_eq!(Settings::from_text(&settings.to_text()), settings);
        assert!(!settings.shadows && settings.fullscreen && settings.fov == 90);
    }

    #[test]
    fn values_stay_in_range_and_bad_lines_are_ignored() {
        let mut settings = Settings::default();
        settings.apply(Change::Fov(1000));
        settings.apply(Change::MouseSpeed(-1000));
        assert_eq!((settings.fov, settings.mouse_speed), (110, 10));
        let loaded =
            Settings::from_text("block_shadows=false\r\nfov=abc\nnonsense\nmouse_speed=9999");
        assert!(!loaded.shadows);
        // The setting of the removed sun shadows no longer does anything.
        assert!(Settings::from_text("shadows=false").shadows);
        assert_eq!((loaded.fov, loaded.mouse_speed), (70, 300));
    }
}
