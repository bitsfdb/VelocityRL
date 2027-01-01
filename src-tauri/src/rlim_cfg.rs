/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 * 
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! In-game settings for the TAGame hooks (MMR display, car anonymization).
//!
//! The hooks send a few `/rlim/cfg` requests every poll (about every 3 s) and
//! store each `KEY=VALUE` answer in the player's `UISavedValues`. Each answer
//! is the next setting the app changed, or else the next key in a rotation,
//! so a restarted game picks up every setting within about 20 seconds.

use std::collections::BTreeMap;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// Keys changed in the app that the game has not been sent yet, oldest first.
static PENDING: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
static ROTATION: AtomicUsize = AtomicUsize::new(0);

/// In-game messages waiting for the next `/rlim/cfg` poll, with the time queued.
static MESSAGES: Mutex<VecDeque<(std::time::Instant, String)>> = Mutex::new(VecDeque::new());
const MESSAGE_TTL: std::time::Duration = std::time::Duration::from_secs(60);
const MESSAGE_QUEUE_MAX: usize = 5;

fn clean_message_text(s: &str, max: usize) -> String {
    s.chars()
        .map(|c| if c == '|' || c.is_control() { ' ' } else { c })
        .filter(|c| c.is_ascii() && (*c as u32) >= 0x20)
        .take(max)
        .collect::<String>()
        .trim()
        .to_string()
}

/// Pop-ups waiting for the match to end, with the time they were queued.
static HELD: Mutex<Vec<(std::time::Instant, String, String)>> = Mutex::new(Vec::new());
/// A match left early never reports its end; show held pop-ups after this long.
const HELD_MAX: std::time::Duration = std::time::Duration::from_secs(8 * 60);

fn queue_line(line: String) {
    if let Ok(mut q) = MESSAGES.lock() {
        while q.len() >= MESSAGE_QUEUE_MAX {
            q.pop_front();
        }
        q.push_back((std::time::Instant::now(), line));
    }
}

/// A line only this player sees in the match chat, on the next poll.
pub fn push_chat(text: &str) {
    let text = clean_message_text(text, 120);
    if !text.is_empty() {
        crate::applog::event(&format!("rlim_cfg: queued chat line: {text}"));
        queue_line(format!("RLIM.Chat={text}"));
    }
}

/// Ask the game to file its recent-player report with the cheating reason.
/// Ask the game to drop restored spawned items from its live inventory, so
/// they disappear without a restart. IDs match the ones the proxy injects.
pub fn push_remove(items: &[(i32, i32)]) {
    for &(product, paint) in items {
        queue_line(format!("RLIM.Rm={:08x}{:08x}{:016x}", product as u32, paint.max(0) as u32, 0));
    }
}

/// Give the hooks the name-hiding switch and alias list from the Anonymize tab.
/// Sixteen slots, all different; a player's ID picks one.
pub fn sync_anon_names(cfg: &crate::psynet::NameAnonymizerPayload) {
    let aliases = crate::psynet::alias_pool(&cfg.aliases);
    let on = cfg.enabled && !aliases.is_empty();
    let mut changes = BTreeMap::from([("RLIM.AnonNames.v1".to_string(), if on { "1" } else { "0" }.to_string())]);
    for i in 0..16 {
        let alias = if aliases.is_empty() { String::new() } else { aliases[i % aliases.len()].clone() };
        changes.insert(format!("RLIM.Alias.v1.{i}"), alias);
    }
    let now = load();
    changes.retain(|k, v| now.get(k) != Some(v));
    if !changes.is_empty() {
        if let Err(e) = save(&changes) {
            crate::applog::event(&format!("rlim_cfg: could not save anonymized names: {e}"));
        }
    }
}

pub fn push_report(player_id: &str) {
    queue_line(format!("RLIM.Rep={player_id}"));
}

/// Show a pop-up once the current match ends.
pub fn hold_message(title: &str, body: &str) {
    if let Ok(mut held) = HELD.lock() {
        held.push((std::time::Instant::now(), title.to_string(), body.to_string()));
    }
}

/// Move held pop-ups to the queue: all of them at match end, else only stale ones.
pub fn release_held(match_ended: bool) {
    let due: Vec<(String, String)> = match HELD.lock() {
        Ok(mut held) => {
            let (due, keep): (Vec<_>, Vec<_>) = held.drain(..).partition(|(at, ..)| match_ended || at.elapsed() >= HELD_MAX);
            *held = keep;
            due.into_iter().map(|(_, t, b)| (t, b)).collect()
        }
        Err(_) => return,
    };
    for (title, body) in due {
        push_message(&title, &body);
    }
}

/// Show a modal with `title` and `body` in game on its next poll (about 3 s).
/// Messages the game does not pick up within a minute are dropped.
pub fn push_message(title: &str, body: &str) {
    let title = clean_message_text(title, 40);
    let body = clean_message_text(body, 240);
    if title.is_empty() || body.is_empty() {
        return;
    }
    queue_line(format!("RLIM.Msg={title}|{body}"));
    crate::applog::event(&format!("rlim_cfg: queued in-game message: {title}: {body}"));
}

fn next_message() -> Option<String> {
    let mut q = MESSAGES.lock().ok()?;
    while let Some((at, line)) = q.pop_front() {
        if at.elapsed() <= MESSAGE_TTL {
            return Some(line);
        }
    }
    None
}

pub const KEYS: [&str; 81] = [
    // Ping shown to you only: "MINMAX" as two 3-digit numbers; empty = real ping.
    "RLIM.Ping.v1",
    // In-game clock: enable toggle and 12 h / 24 h format.
    "RLIM.Clock.v1",
    "RLIM.ClockFormat.v1",
    // Pushed fresh from the proxy; DrawTransition draws these everywhere.
    "RLIM.Clock12.v1",
    "RLIM.Clock24.v1",
    // Real decal product the user chose to swap out for the custom decal,
    // and the body that donor decal fits (used to drop stale donors).
    "RLIM.CDecal.ID.v1",
    "RLIM.CDecal.Body.v1",
    "RLIM.MMR.v1",
    "RLIM.MMRSource.v1",
    "RLIM.MMRWho.v1",
    "RLIM.HudFps.v1",
    "RLIM.HudBall.v1",
    "RLIM.HudBallUnit.v1",
    "RLIM.HudR.v1",
    "RLIM.HudG.v1",
    "RLIM.HudB.v1",
    "RLIM.HudBallPos.v1",
    "RLIM.HudA.v1",
    "RLIM.BallImg.v1",
    "RLIM.BallSlots.v1",
    "RLIM.DecalImg.v1",
    "RLIM.DecalSlots.v1",
    "RLIM.DecalBody.v1",
    "RLIM.Banner.v1",
    "RLIM.Banner.ID.v1",
    "RLIM.AnonCars.v1",
    "RLIM.AnonLook.v1.0",
    "RLIM.AnonLook.v1.1",
    "RLIM.AnonLook.v1.2",
    "RLIM.AnonLook.v1.3",
    "RLIM.AnonLook.v1.4",
    "RLIM.AnonLook.v1.5",
    "RLIM.AnonLook.v1.6",
    "RLIM.AnonLook.v1.7",
    "RLIM.AnonLook.v1.8",
    "RLIM.AnonLook.v1.9",
    "RLIM.AnonLook.v1.10",
    "RLIM.AnonLook.v1.11",
    "RLIM.AnonLook.v1.12",
    "RLIM.AnonLook.v1.13",
    "RLIM.AnonLook.v1.14",
    "RLIM.AnonLook.v1.15",
    "RLIM.AutoGG.v1",
    "RLIM.AutoGGText.v1",
    "RLIM.PostQueue.v1",
    "RLIM.PostLeave.v1",
    "RLIM.BoostImg.v1",
    "RLIM.BoostSlots.v1",
    "RLIM.GoalSpeed.v1",
    // Name shown for the decal turned into a custom in-garage item.
    "RLIM.CDecal.Name.v1",
    // Real body reported online for custom/spawned bodies (0 = use the swapped item).
    "RLIM.BodyDonor.v1",
    // Forced paints: "PPRRRGGGBBBIIIII" (paint, colour, item ID) for body, wheels, boost; empty = off.
    "RLIM.ForcePaint.v1",
    // Flip reset effect colour, "RRRGGGBBB"; empty keeps the game colour.
    "RLIM.FlipColor.v1",
    // Custom sounds: "1" when a file is chosen, plus their volume (0-100).
    "RLIM.SfxBump.v1",
    "RLIM.SfxDemo.v1",
    "RLIM.SfxCrossbar.v1",
    "RLIM.SfxVolume.v1",
    // VelocityRL's own name hiding: the switch and the 16 aliases it hands out.
    "RLIM.AnonNames.v1",
    // Main menu scene chosen by the user (0-31), empty for the game's own.
    "RLIM.MenuBG.v1",
    // Changes with the custom banner picture, so the game downloads it again.
    "RLIM.BannerRev.v1",
    // The banner art above on player banners: "0" off, "1" mine, "2" everyone.
    "RLIM.PlayerBanner.v1",
    "RLIM.Alias.v1.0",
    "RLIM.Alias.v1.1",
    "RLIM.Alias.v1.2",
    "RLIM.Alias.v1.3",
    "RLIM.Alias.v1.4",
    "RLIM.Alias.v1.5",
    "RLIM.Alias.v1.6",
    "RLIM.Alias.v1.7",
    "RLIM.Alias.v1.8",
    "RLIM.Alias.v1.9",
    "RLIM.Alias.v1.10",
    "RLIM.Alias.v1.11",
    "RLIM.Alias.v1.12",
    "RLIM.Alias.v1.13",
    "RLIM.Alias.v1.14",
    "RLIM.Alias.v1.15",
    // Send a separate "[SRV]" loadout to the server and draw your own car from your normal one.
    "RLIM.ServerLoadout.v1",
    // The account's real items as ",ID:PAINT:INSTANCE" entries. Worked out on load, never saved.
    "RLIM.RealItems.v1",
    // When this app run started: the game asks for the whole inventory once per value.
    "RLIM.InvRun.v1",
    // Colour steps ("RRRGGGBBB" each) the custom paint cycles through; empty = still.
    "RLIM.AnimPaint.v1",
];

fn default_for(key: &str) -> &'static str {
    match key {
        "RLIM.MMR.v1" => "0",
        // "0" = real MMR, "1" = Fake Ranks MMR for the local player's own row.
        "RLIM.MMRSource.v1" => "1",
        // "1" only me, "2" only others, "3" everyone.
        "RLIM.MMRWho.v1" => "3",
        // "0" km/h, "1" mph.
        // HudBallPos: "0" top right (under the FPS counter), "1" top left.
        "RLIM.HudFps.v1" | "RLIM.HudBall.v1" | "RLIM.HudBallUnit.v1" | "RLIM.HudBallPos.v1" => "0",
        // HUD text color, 0-255 per channel (white).
        "RLIM.HudR.v1" | "RLIM.HudG.v1" | "RLIM.HudB.v1" => "255",
        // Ball speed opacity, 0-255 (36%).
        "RLIM.HudA.v1" => "92",
        "RLIM.AnonCars.v1" | "RLIM.Clock.v1" => "0",
        "RLIM.ClockFormat.v1" => "12",
        "RLIM.AutoGG.v1" | "RLIM.PostQueue.v1" | "RLIM.GoalSpeed.v1" => "0",
        "RLIM.AutoGGText.v1" => "gg",
        "RLIM.SfxBump.v1" | "RLIM.SfxDemo.v1" | "RLIM.SfxCrossbar.v1" => "0",
        "RLIM.SfxVolume.v1" => "80",
        "RLIM.AnonNames.v1" => "0",
        "RLIM.PlayerBanner.v1" => "0",
        // "0" stay, "1" main menu, "2" free play.
        "RLIM.PostLeave.v1" => "0",
        // Real body reported online for custom bodies (0 = off/auto).
        "RLIM.BodyDonor.v1" => "0",
        "RLIM.ServerLoadout.v1" => "0",
        _ => "",
    }
}

/// Every value the hooks read is a small number, or empty for "game default".
fn valid_value(key: &str, value: &str) -> bool {
    match key {
        "RLIM.MMR.v1" => matches!(value, "0" | "1"),
        "RLIM.MMRSource.v1" => matches!(value, "0" | "1"),
        "RLIM.MMRWho.v1" => matches!(value, "1" | "2" | "3"),
        "RLIM.HudFps.v1" | "RLIM.HudBall.v1" | "RLIM.HudBallUnit.v1" | "RLIM.HudBallPos.v1" => matches!(value, "0" | "1"),
        "RLIM.HudR.v1" | "RLIM.HudG.v1" | "RLIM.HudB.v1" | "RLIM.HudA.v1" => value.parse::<u8>().is_ok() && !value.starts_with('+'),
        "RLIM.AnonCars.v1" => matches!(value, "0" | "1" | "2" | "3"),
        "RLIM.AutoGG.v1" | "RLIM.PostQueue.v1" | "RLIM.GoalSpeed.v1" => matches!(value, "0" | "1"),
        "RLIM.SfxBump.v1" | "RLIM.SfxDemo.v1" | "RLIM.SfxCrossbar.v1" => matches!(value, "0" | "1"),
        "RLIM.SfxVolume.v1" => value.parse::<u8>().is_ok_and(|v| v <= 100) && !value.starts_with('+'),
        "RLIM.AnonNames.v1" => matches!(value, "0" | "1"),
        "RLIM.BannerRev.v1" => value.len() <= 16 && value.bytes().all(|b| b.is_ascii_hexdigit()),
        // Only scenes the menu map still loads; the others give a black screen.
        // Custom banners were removed; "0" switches them off in game files that still know them.
        "RLIM.PlayerBanner.v1" => value == "0",
        "RLIM.MenuBG.v1" => {
            matches!(value, "" | "0" | "1" | "21" | "22" | "23" | "24" | "26" | "27" | "28" | "29" | "30" | "31")
        }
        k if k.starts_with("RLIM.Alias.v1.") => value.chars().count() <= 24 && !value.chars().any(char::is_control),
        "RLIM.FlipColor.v1" => {
            value.is_empty()
                || (value.len() == 9
                    && value.bytes().all(|b| b.is_ascii_digit())
                    && [0, 3, 6].iter().all(|&i| value[i..i + 3].parse::<u8>().is_ok()))
        }
        "RLIM.PostLeave.v1" => matches!(value, "0" | "1" | "2"),
        "RLIM.AutoGGText.v1" => !value.is_empty() && value.len() <= 60 && value.bytes().all(|b| (0x20..0x7f).contains(&b)),
        // Image hashes: empty (off) or up to 16 hex characters.
        "RLIM.BallImg.v1" | "RLIM.DecalImg.v1" | "RLIM.BoostImg.v1" => {
            value.len() <= 16 && value.bytes().all(|b| b.is_ascii_hexdigit())
        }
        // AI banner: "" off, "1" enabled. Team index comes from the game URL.
        // Bot banners are not modified: the custom banner is yours only.
        "RLIM.Banner.v1" => matches!(value, "" | "0"),
        // Real banner product to replace, or empty for none.
        "RLIM.Banner.ID.v1" => value.is_empty() || (value.len() <= 7 && value.bytes().all(|b| b.is_ascii_digit())),
        // Slot codes present in a pack, e.g. "BD,BS" or "D,N".
        "RLIM.BallSlots.v1" | "RLIM.DecalSlots.v1" => {
            value.len() <= 20 && value.bytes().all(|b| b.is_ascii_uppercase() || b == b',')
        }
        // Blue (or both teams) and orange-only ("O" prefix) slots, comma-wrapped.
        "RLIM.BoostSlots.v1" => value.len() <= 40 && value.bytes().all(|b| b.is_ascii_uppercase() || b == b','),
        // Car body product ID the decal is for, or empty for any.
        "RLIM.DecalBody.v1" => value.len() <= 7 && value.bytes().all(|b| b.is_ascii_digit()),
        "RLIM.Clock.v1" => matches!(value, "" | "0" | "1"),
        "RLIM.ClockFormat.v1" => matches!(value, "" | "12" | "24"),
        // In-game clock: alternating "h:mm AM" and "HH:mm", generated fresh.
        "RLIM.Clock12.v1" | "RLIM.Clock24.v1" => {
            value.is_empty() || (value.len() <= 10 && value.bytes().all(|b| (0x20..0x7f).contains(&b)))
        }
        // Real decal product to swap out, or empty for none.
        // The decal to replace is no longer chosen: a custom decal goes on the car it is for
        // when that car has no decal. Anything saved earlier is dropped.
        "RLIM.CDecal.ID.v1" => value.is_empty(),
        // Car body the chosen donor decal fits, or empty when unknown/none.
        "RLIM.CDecal.Body.v1" => value.is_empty() || (value.len() <= 7 && value.bytes().all(|b| b.is_ascii_digit())),
        // Custom in-garage decal name; empty restores the original decal label.
        "RLIM.CDecal.Name.v1" => value.is_empty() || (value.len() <= 60 && value.bytes().all(|b| (0x20..0x7f).contains(&b))),
        // The hitbox stand-in is always picked automatically, so only "0" is valid.
        // This also drops any donor saved by an earlier test build.
        "RLIM.BodyDonor.v1" => value == "0",
        "RLIM.ServerLoadout.v1" => value == "0" || value == "1",
        "RLIM.AnimPaint.v1" => value.len() <= 720 && value.len() % 9 == 0 && value.bytes().all(|b| b.is_ascii_digit()),
        "RLIM.RealItems.v1" => value.len() <= REAL_ITEMS_MAX && value.bytes().all(|b| b.is_ascii_alphanumeric() || b == b',' || b == b':'),
        "RLIM.InvRun.v1" => value.len() <= 12 && value.bytes().all(|b| b.is_ascii_digit()),
        "RLIM.Ping.v1" => value.is_empty() || (value.len() == 6 && value.bytes().all(|b| b.is_ascii_digit())),
        // Three "PPRRRGGGBBBIIIII" groups, or empty.
        "RLIM.ForcePaint.v1" => value.is_empty() || (value.len() == 48 && value.bytes().all(|b| b.is_ascii_digit())),
        k if k.starts_with("RLIM.AnonLook.v1.") => {
            value.is_empty() || (value.len() <= 7 && value.bytes().all(|b| b.is_ascii_digit()))
        }
        _ => false,
    }
}

fn path() -> PathBuf {
    crate::psynet::config_dir().join("rlim_cfg.json")
}

/// All settings, with defaults filled in for keys never saved.
/// Longest list sent to the game, about 1300 items.
const REAL_ITEMS_MAX: usize = 300_000;

/// `,ID:PAINT:INSTANCE` for every item in the server's untouched inventory
/// reply, with a closing comma. The game matches a spawned item against it.
/// One entry per product and paint: duplicates of an item add nothing.
fn real_items(reply: &str) -> String {
    fn walk(value: &serde_json::Value, seen: &mut std::collections::HashSet<(i64, i64)>, out: &mut String) {
        match value {
            serde_json::Value::Object(map) => {
                let id = map.get("ProductID").and_then(|v| v.as_i64());
                let instance = map.get("InstanceID").and_then(|v| v.as_str())
                    .filter(|v| v.len() == 32 && v.bytes().all(|b| b.is_ascii_hexdigit()));
                if let (Some(id), Some(instance)) = (id, instance) {
                    let paint = map.get("Attributes").and_then(|v| v.as_array()).and_then(|list| {
                        list.iter().find(|a| a.get("Key").and_then(|k| k.as_str()) == Some("Painted"))
                    }).and_then(|a| a.get("Value")).and_then(|v| v.as_i64().or_else(|| v.as_str()?.parse().ok())).unwrap_or(0);
                    let entry = format!(",{id}:{paint}:{instance}");
                    if out.len() + entry.len() < REAL_ITEMS_MAX && seen.insert((id, paint)) {
                        out.push_str(&entry);
                    }
                }
                map.values().for_each(|v| walk(v, seen, out));
            }
            serde_json::Value::Array(list) => list.iter().for_each(|v| walk(v, seen, out)),
            _ => {}
        }
    }
    let mut out = String::new();
    if let Ok(value) = serde_json::from_str(reply) {
        walk(&value, &mut Default::default(), &mut out);
    }
    if !out.is_empty() {
        out.push(',');
    }
    out
}

/// (modified time, length) of a file, or None when it is missing.
fn stamp(p: &std::path::Path) -> Option<(std::time::SystemTime, u64)> {
    let m = std::fs::metadata(p).ok()?;
    Some((m.modified().ok()?, m.len()))
}

type Stamp = Option<(std::time::SystemTime, u64)>;
/// `load()` result with the file stamps it was built from. The game polls every
/// ~3 s with several requests; re-reading and re-parsing the 600 KB+ inventory
/// each time cost real time on the proxy, so reload only when a file changed.
static LOAD_CACHE: Mutex<Option<(Stamp, Stamp, BTreeMap<String, String>)>> = Mutex::new(None);
static SKILL_CACHE: Mutex<Option<(Stamp, Vec<(String, String)>)>> = Mutex::new(None);

pub fn load() -> BTreeMap<String, String> {
    let inv_path = crate::psynet::config_dir().join("real_inventory.json");
    let (a, b) = (stamp(&path()), stamp(&inv_path));
    if let Ok(g) = LOAD_CACHE.lock() {
        if let Some((ca, cb, v)) = g.as_ref() {
            if *ca == a && *cb == b {
                return v.clone();
            }
        }
    }
    let v = load_uncached();
    if let Ok(mut g) = LOAD_CACHE.lock() {
        *g = Some((a, b, v.clone()));
    }
    v
}

fn load_uncached() -> BTreeMap<String, String> {
    let saved: BTreeMap<String, String> = std::fs::read_to_string(path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let mut settings: BTreeMap<String, String> = KEYS.iter()
        .map(|k| {
            let v = saved
                .get(*k)
                .filter(|v| valid_value(k, v))
                .cloned()
                .unwrap_or_else(|| default_for(k).to_string());
            (k.to_string(), v)
        })
        .collect();
    let real = std::fs::read_to_string(crate::psynet::config_dir().join("real_inventory.json"))
        .map(|raw| real_items(&raw))
        .unwrap_or_default();
    settings.insert("RLIM.RealItems.v1".to_string(), real);
    static RUN: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0).to_string()
    });
    settings.insert("RLIM.InvRun.v1".to_string(), RUN.clone());
    settings
}

/// Merge `changes` into the saved settings. Unknown keys or invalid values
/// are rejected before anything is written.
pub fn save(changes: &BTreeMap<String, String>) -> Result<BTreeMap<String, String>, String> {
    for (k, v) in changes {
        if !KEYS.contains(&k.as_str()) {
            return Err(format!("Unknown setting {k}"));
        }
        if !valid_value(k, v) {
            return Err(format!("Invalid value for {k}: {v:?}"));
        }
    }
    let mut all = load();
    for (k, v) in changes {
        all.insert(k.clone(), v.clone());
    }
    if let Ok(mut pending) = PENDING.lock() {
        for key in KEYS.iter().filter(|k| changes.contains_key(**k)) {
            pending.retain(|p| p != key);
            pending.push_back(key.to_string());
        }
    }
    let dir = crate::psynet::config_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    let json = serde_json::to_string_pretty(&all).map_err(|e| e.to_string())?;
    std::fs::write(path(), json).map_err(|e| format!("Could not save settings: {e}"))?;
    crate::applog::event(&format!("rlim_cfg: saved {}", changes.keys().cloned().collect::<Vec<_>>().join(", ")));
    Ok(all)
}

/// The local player's real skill per playlist, from the proxy's real_skill.json:
/// `RLIM.RealMu.<playlist>` and `RLIM.RealPrevMu.<playlist>`. The hooks use them
/// when the MMR source is "Real" and Fake Ranks change the game's own values.
fn real_skill_lines() -> Vec<(String, String)> {
    let p = crate::psynet::config_dir().join("real_skill.json");
    let st = stamp(&p);
    if let Ok(g) = SKILL_CACHE.lock() {
        if let Some((cs, v)) = g.as_ref() {
            if *cs == st {
                return v.clone();
            }
        }
    }
    let v = real_skill_lines_uncached();
    if let Ok(mut g) = SKILL_CACHE.lock() {
        *g = Some((st, v.clone()));
    }
    v
}

fn real_skill_lines_uncached() -> Vec<(String, String)> {
    let Ok(text) = std::fs::read_to_string(crate::psynet::config_dir().join("real_skill.json")) else {
        return Vec::new();
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for e in v.get("skills").and_then(|s| s.as_array()).into_iter().flatten() {
        let Some(pl) = e.get("playlist").and_then(|p| p.as_i64()) else { continue };
        if let Some(mu) = e.get("mu").and_then(|m| m.as_f64()) {
            out.push((format!("RLIM.RealMu.{pl}"), format!("{mu:.4}")));
        }
        let prev = e.get("prev_mu").and_then(|m| m.as_f64()).map(|m| format!("{m:.4}")).unwrap_or_default();
        out.push((format!("RLIM.RealPrevMu.{pl}"), prev));
    }
    out
}

/// Queue the real-skill keys so the game gets new values right away.
pub fn real_skill_changed() {
    if let Ok(mut pending) = PENDING.lock() {
        for (key, _) in real_skill_lines() {
            if !pending.contains(&key) {
                pending.push_back(key);
            }
        }
    }
}

/// Rotation keys a freshly started game still has to be sent.
static ROTATION_LEFT: AtomicUsize = AtomicUsize::new(usize::MAX);
/// (version, minute and state it was last checked against).
static VERSION: Mutex<(u64, String, String)> = Mutex::new((0, String::new(), String::new()));

/// A game just started: send it every setting once more.
pub fn restart_rotation() {
    ROTATION_LEFT.store(usize::MAX, Ordering::Relaxed);
}

/// The `RLIM.Ver=N` line. The game skips its full poll while N stays the same,
/// so N moves on every ask until there is nothing left to deliver. `state` is
/// whatever else the full poll would pick up (title, recorded loadout).
pub fn version_line(state: &str) -> String {
    release_held(false);
    let all = load();
    let total = KEYS.len() + real_skill_lines().len();
    if ROTATION_LEFT.load(Ordering::Relaxed) == usize::MAX {
        ROTATION_LEFT.store(total, Ordering::Relaxed);
    }
    let mut version = VERSION.lock().unwrap_or_else(|e| e.into_inner());
    // A seed per app run, so an old number saved by the game never matches.
    if version.0 == 0 {
        version.0 = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(1);
    }
    let minute = if all.get("RLIM.Clock.v1").is_some_and(|v| v == "1") {
        chrono::Local::now().format("%H:%M").to_string()
    } else {
        String::new()
    };
    let minute_changed = minute != version.1;
    let state_changed = state != version.2;
    let waiting = PENDING.lock().is_ok_and(|p| !p.is_empty())
        || MESSAGES.lock().is_ok_and(|m| !m.is_empty())
        || ROTATION_LEFT.load(Ordering::Relaxed) > 0;
    if minute_changed || state_changed || waiting {
        version.0 += 1;
        version.1 = minute;
        version.2 = state.to_string();
    }
    format!("RLIM.Ver={}", version.0)
}

/// The next `KEY=VALUE` line for a `/rlim/cfg` request: a changed setting
/// first, otherwise the next key in the rotation (settings, then real skill).
pub fn next_line() -> String {
    release_held(false);
    if let Some(msg) = next_message() {
        return msg;
    }
    // Fresh wall clock every third request for each line: about every 6 s.
    static CLOCK_TICK: AtomicUsize = AtomicUsize::new(0);
    match CLOCK_TICK.fetch_add(1, Ordering::Relaxed) % 6 {
        0 => {
            let now = chrono::Local::now();
            return format!("RLIM.Clock12.v1={}", now.format("%-I:%M %p"));
        }
        3 => {
            let now = chrono::Local::now();
            return format!("RLIM.Clock24.v1={}", now.format("%H:%M"));
        }
        _ => {}
    }
    let all = load();
    let real = real_skill_lines();
    let lookup = |key: &str| -> String {
        all.get(key).cloned()
            .or_else(|| real.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone()))
            .unwrap_or_default()
    };
    if let Some(key) = PENDING.lock().ok().and_then(|mut p| p.pop_front()) {
        return format!("{key}={}", lookup(&key));
    }
    let total = KEYS.len() + real.len();
    let i = ROTATION.fetch_add(1, Ordering::Relaxed) % total.max(1);
    let _ = ROTATION_LEFT.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
        (n != usize::MAX && n > 0).then(|| n - 1)
    });
    let key = if i < KEYS.len() { KEYS[i].to_string() } else { real[i - KEYS.len()].0.clone() };
    format!("{key}={}", lookup(&key))
}

#[cfg(test)]
#[path = "../local_tests/rlim_cfg/tests.rs"]
mod tests;
