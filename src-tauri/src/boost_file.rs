/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 *
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! Stock boost meter cleanup. The custom boost-meter feature was removed, so
//! nothing is ever written to the game files. This only undoes an override an
//! earlier version may have left in `CookedPCConsole\mods`, restoring the
//! game's own `GFX_Hud_SF.upk`, so upgrading players get the stock meter back.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

const FILE: &str = "GFX_Hud_SF.upk";
const MODS: &str = "mods";
/// The game's own file was renamed aside while an old override was active.
const PARKED: &str = "GFX_Hud_SF.upk.vrl_bak";

static LOCK: Mutex<()> = Mutex::new(());
static COOKED: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn set_game_dir(game_dir: &Path) {
    if let Ok(mut d) = COOKED.lock() {
        *d = crate::upk::palette::resolve_cooked_dir(game_dir).ok();
    }
}

fn remove(cooked: &Path) -> Result<(), String> {
    let path = cooked.join(MODS).join(FILE);
    if path.exists() {
        std::fs::remove_file(&path).map_err(|e| format!("{FILE}: {e}"))?;
        crate::applog::event("boost meter: old override removed");
    }
    let parked = cooked.join(PARKED);
    let original = cooked.join(FILE);
    if parked.exists() && !original.exists() {
        std::fs::rename(&parked, &original).map_err(|e| format!("{FILE}: {e}"))?;
    }
    Ok(())
}

/// Take out any leftover override and restore the game's own HUD file.
pub fn sync(_active: bool) -> Result<(), String> {
    let Some(cooked) = COOKED.lock().ok().and_then(|d| d.clone()) else { return Ok(()) };
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let result = remove(&cooked);
    if let Err(e) = &result {
        crate::applog::event(&format!("boost meter: {e}"));
    }
    result
}

/// Follow the vanilla switch (see `vanilla::write`): clean up off the hot path.
pub fn follow(active: bool) {
    if active {
        std::thread::spawn(move || {
            let _ = sync(true);
        });
    } else {
        let _ = sync(false);
    }
}
