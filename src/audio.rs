//! Plays the files in `data/sounds` (the Bevy side of `sounds`).

use crate::{
    Options, Session, save,
    sounds::{self, Sound},
};
use bevy::{
    audio::{Decodable, Volume},
    prelude::*,
};
use std::{
    collections::HashMap,
    panic::{self, AssertUnwindSafe},
    path::Path,
};

#[derive(Resource, Default)]
pub struct Sounds {
    handles: HashMap<Sound, Handle<AudioSource>>,
    /// Sounds to start this frame, with their loudness.
    queue: Vec<(Sound, f32)>,
}

impl Sounds {
    pub fn play(&mut self, sound: Sound, loudness: f32) {
        self.queue.push((sound, loudness));
    }

    /// Reads all sounds. Returns messages about files that could not be used.
    fn load(&mut self, assets: &mut Assets<AudioSource>) -> Vec<String> {
        let folder = save::data_dir().join("sounds");
        let mut problems = Vec::new();
        self.handles.clear();
        for sound in Sound::ALL {
            match read(&folder, sound.file()) {
                Ok(source) => {
                    self.handles.insert(sound, assets.add(source));
                }
                Err(error) => problems.push(format!("sound {}: {error}", sound.file())),
            }
        }
        for problem in &problems {
            warn!("{problem}");
        }
        problems
    }
}

/// Reads one sound. An `.ogg` file is used instead of a `.wav` with the same
/// name.
fn read(folder: &Path, name: &str) -> Result<AudioSource, String> {
    let path = ["ogg", "wav"]
        .map(|extension| folder.join(format!("{name}.{extension}")))
        .into_iter()
        .find(|path| path.is_file())
        .ok_or("file not found")?;
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    if !sounds::looks_like_sound(&bytes) {
        return Err("not a WAV or OGG file".into());
    }
    let source = AudioSource {
        bytes: bytes.into(),
    };
    // Bevy stops the game when it cannot decode a file, so try it here first.
    let decodes = panic::catch_unwind(AssertUnwindSafe(|| {
        let _ = source.decoder();
    }));
    match decodes {
        Ok(()) => Ok(source),
        Err(_) => Err("this kind of sound file cannot be played".into()),
    }
}

/// Loads the sounds at the start, for the menu buttons.
pub fn setup(mut sounds: ResMut<Sounds>, mut assets: ResMut<Assets<AudioSource>>) {
    sounds.load(&mut assets);
}

/// Reads the sounds again when a world is opened, so changed files are used.
pub fn reload(
    mut sounds: ResMut<Sounds>,
    mut assets: ResMut<Assets<AudioSource>>,
    session: Option<ResMut<Session>>,
) {
    if let Some(mut session) = session {
        if session.is_added() {
            let problems = sounds.load(&mut assets);
            session.problems.extend(problems);
        }
    }
}

/// Starts the sounds made during this frame.
pub fn play(
    mut commands: Commands,
    mut sounds: ResMut<Sounds>,
    options: Res<Options>,
    session: Option<ResMut<Session>>,
) {
    if let Some(mut session) = session {
        sounds.queue.extend(session.game.take_sounds());
    }
    // The same sound only starts once per frame, at its loudest.
    let mut starting: HashMap<Sound, f32> = HashMap::new();
    for (sound, loudness) in sounds.queue.drain(..) {
        let loudest = starting.entry(sound).or_insert(0.0);
        *loudest = loudest.max(loudness);
    }
    let volume = options.0.volume as f32 / 100.0;
    for (sound, loudness) in starting {
        if let Some(handle) = sounds.handles.get(&sound) {
            if loudness * volume > 0.0 {
                commands.spawn((
                    AudioPlayer::new(handle.clone()),
                    PlaybackSettings::DESPAWN.with_volume(Volume::Linear(loudness * volume)),
                ));
            }
        }
    }
}
