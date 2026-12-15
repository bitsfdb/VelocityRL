/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 *
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! Custom sounds for bumps, demos and crossbar hits. The game hooks report the
//! event to the local proxy and the app plays the user's file over the game
//! audio (the game cannot load outside audio files itself).

use std::collections::{BTreeMap, HashMap};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Event names used by the hooks and the UI, with the setting each one owns.
pub const EVENTS: [(&str, &str); 3] = [
    ("bump", "RLIM.SfxBump.v1"),
    ("demo", "RLIM.SfxDemo.v1"),
    ("crossbar", "RLIM.SfxCrossbar.v1"),
];
const EXTENSIONS: [&str; 4] = ["wav", "mp3", "ogg", "flac"];
const MAX_BYTES: u64 = 8 * 1024 * 1024;
/// One hit can report several times (contact points, both cars).
const REPEAT_GUARD: Duration = Duration::from_millis(400);

static LAST_PLAYED: Mutex<Option<HashMap<&'static str, Instant>>> = Mutex::new(None);

fn dir() -> PathBuf {
    crate::psynet::config_dir().join("sfx")
}

fn event(name: &str) -> Option<(&'static str, &'static str)> {
    EVENTS.iter().copied().find(|(e, _)| *e == name)
}

fn file_for(name: &str) -> Option<PathBuf> {
    EXTENSIONS.iter().map(|ext| dir().join(format!("{name}.{ext}"))).find(|p| p.is_file())
}

fn remove_files(name: &str) {
    for ext in EXTENSIONS {
        let _ = std::fs::remove_file(dir().join(format!("{name}.{ext}")));
    }
    let _ = std::fs::remove_file(dir().join(format!("{name}.name")));
}

fn set_key(key: &str, value: &str) -> Result<(), String> {
    crate::rlim_cfg::save(&BTreeMap::from([(key.to_string(), value.to_string())])).map(|_| ())
}

fn decodes(path: &Path) -> bool {
    std::fs::File::open(path)
        .ok()
        .and_then(|f| rodio::Decoder::try_from(f).ok())
        .is_some()
}

/// Copy the chosen file into the app's folder and switch the event on.
pub fn set(name: &str, source: &str) -> Result<(), String> {
    let (name, key) = event(name).ok_or("Unknown sound event")?;
    let source = Path::new(source);
    let ext = source
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .filter(|e| EXTENSIONS.contains(&e.as_str()))
        .ok_or("Pick a WAV, MP3, OGG or FLAC file")?;
    let size = std::fs::metadata(source).map_err(|e| format!("Could not read the file: {e}"))?.len();
    if size > MAX_BYTES {
        return Err("The sound must be smaller than 8 MB".into());
    }
    if !decodes(source) {
        return Err("That file could not be played".into());
    }
    let label = source.file_name().and_then(|n| n.to_str()).unwrap_or("sound").to_string();
    std::fs::create_dir_all(dir()).map_err(|e| format!("Could not create the sound folder: {e}"))?;
    // Read first: the source may be the file we are about to remove.
    let bytes = std::fs::read(source).map_err(|e| format!("Could not read the file: {e}"))?;
    remove_files(name);
    std::fs::write(dir().join(format!("{name}.{ext}")), bytes).map_err(|e| format!("Could not save the sound: {e}"))?;
    let _ = std::fs::write(dir().join(format!("{name}.name")), label);
    set_key(key, "1")
}

pub fn clear(name: &str) -> Result<(), String> {
    let (name, key) = event(name).ok_or("Unknown sound event")?;
    remove_files(name);
    set_key(key, "0")
}

/// Original file name of each chosen sound, keyed by event.
pub fn status() -> BTreeMap<&'static str, String> {
    EVENTS
        .iter()
        .filter(|(name, _)| file_for(name).is_some())
        .map(|(name, _)| {
            let label = std::fs::read_to_string(dir().join(format!("{name}.name"))).unwrap_or_else(|_| "custom sound".into());
            (*name, label)
        })
        .collect()
}

/// Play the event's sound, if one is chosen. Returns at once.
pub fn play(name: &str) {
    let Some((name, _)) = event(name) else { return };
    let Some(path) = file_for(name) else { return };
    {
        let Ok(mut guard) = LAST_PLAYED.lock() else { return };
        let last = guard.get_or_insert_with(HashMap::new);
        if last.get(name).is_some_and(|at| at.elapsed() < REPEAT_GUARD) {
            return;
        }
        last.insert(name, Instant::now());
    }
    let volume = crate::rlim_cfg::load()
        .get("RLIM.SfxVolume.v1")
        .and_then(|v| v.parse::<f32>().ok())
        .unwrap_or(80.0)
        / 100.0;
    std::thread::spawn(move || {
        let result = (|| -> Result<(), String> {
            let mut stream = rodio::OutputStreamBuilder::open_default_stream().map_err(|e| e.to_string())?;
            stream.log_on_drop(false);
            let file = std::fs::File::open(&path).map_err(|e| e.to_string())?;
            let sink = rodio::play(stream.mixer(), BufReader::new(file)).map_err(|e| e.to_string())?;
            sink.set_volume(volume);
            sink.sleep_until_end();
            Ok(())
        })();
        if let Err(e) = result {
            crate::applog::event(&format!("sfx: could not play {name}: {e}"));
        }
    });
}
