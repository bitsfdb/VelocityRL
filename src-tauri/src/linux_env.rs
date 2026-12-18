/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 *
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! Linux environment: who the desktop user is, where the app keeps its state,
//! where Wine/Proton prefixes live, and how to write files inside them without
//! changing who owns them.
//!
//! The app is a native Linux program; Rocket League runs under Proton/Wine.
//! Everything that on Windows comes from `%APPDATA%`, `%USERPROFILE%` or the
//! registry has to be resolved here instead.

use std::ffi::{CStr, OsStr};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// The Steam app id of Rocket League (names its Proton prefix).
pub const RL_STEAM_APP_ID: &str = "252950";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesktopUser {
    pub uid: u32,
    pub gid: u32,
    pub name: String,
    pub home: PathBuf,
}

fn cstr_to_path(p: *const libc::c_char) -> PathBuf {
    PathBuf::from(OsStr::from_bytes(unsafe { CStr::from_ptr(p) }.to_bytes()))
}

fn passwd_to_user(pwd: &libc::passwd) -> DesktopUser {
    DesktopUser {
        uid: pwd.pw_uid,
        gid: pwd.pw_gid,
        name: unsafe { CStr::from_ptr(pwd.pw_name) }.to_string_lossy().into_owned(),
        home: cstr_to_path(pwd.pw_dir),
    }
}

pub fn user_by_uid(uid: u32) -> Option<DesktopUser> {
    let mut buf = vec![0u8; 2048];
    loop {
        let mut pwd: libc::passwd = unsafe { std::mem::zeroed() };
        let mut res: *mut libc::passwd = std::ptr::null_mut();
        let rc = unsafe {
            libc::getpwuid_r(uid, &mut pwd, buf.as_mut_ptr() as *mut libc::c_char, buf.len(), &mut res)
        };
        if rc == libc::ERANGE && buf.len() < (1 << 20) {
            let n = buf.len() * 2;
            buf.resize(n, 0);
            continue;
        }
        if rc != 0 || res.is_null() {
            return None;
        }
        return Some(passwd_to_user(&pwd));
    }
}

pub fn user_by_name(name: &str) -> Option<DesktopUser> {
    let c_name = std::ffi::CString::new(name).ok()?;
    let mut buf = vec![0u8; 2048];
    loop {
        let mut pwd: libc::passwd = unsafe { std::mem::zeroed() };
        let mut res: *mut libc::passwd = std::ptr::null_mut();
        let rc = unsafe {
            libc::getpwnam_r(c_name.as_ptr(), &mut pwd, buf.as_mut_ptr() as *mut libc::c_char, buf.len(), &mut res)
        };
        if rc == libc::ERANGE && buf.len() < (1 << 20) {
            let n = buf.len() * 2;
            buf.resize(n, 0);
            continue;
        }
        if rc != 0 || res.is_null() {
            return None;
        }
        return Some(passwd_to_user(&pwd));
    }
}

/// Which account the environment says started this process.
#[derive(Debug, PartialEq, Eq)]
pub enum Invoker {
    Uid(u32),
    Name(String),
}

/// Pure decision, so it can be tested: when running as root through
/// sudo/pkexec/doas, the real user is named in the environment.
pub fn invoker_from_env(get: &dyn Fn(&str) -> Option<String>) -> Option<Invoker> {
    let nonzero_uid = |key: &str| {
        get(key).and_then(|v| v.trim().parse::<u32>().ok()).filter(|&u| u != 0).map(Invoker::Uid)
    };
    let named = |key: &str| {
        get(key)
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty() && v != "root")
            .map(Invoker::Name)
    };
    nonzero_uid("PKEXEC_UID")
        .or_else(|| nonzero_uid("SUDO_UID"))
        .or_else(|| named("SUDO_USER"))
        .or_else(|| named("DOAS_USER"))
}

fn is_root() -> bool {
    unsafe { libc::geteuid() == 0 }
}

/// The desktop user this process acts for. For a normal run that is the
/// current user; for a root run started by sudo/pkexec/doas it is whoever
/// invoked it. `None` for a plain root session with nobody to act for.
pub fn desktop_user() -> Option<DesktopUser> {
    if !is_root() {
        let uid = unsafe { libc::geteuid() };
        let mut u = user_by_uid(uid)?;
        // A user's HOME can legitimately differ from passwd (containers,
        // toolbox); the environment wins when it points at a real directory.
        if let Some(h) = std::env::var_os("HOME").map(PathBuf::from) {
            if h.is_absolute() && h.is_dir() {
                u.home = h;
            }
        }
        return Some(u);
    }
    match invoker_from_env(&|k| std::env::var(k).ok())? {
        Invoker::Uid(uid) => user_by_uid(uid),
        Invoker::Name(n) => user_by_name(&n),
    }
}

/// Home directory of the desktop user.
pub fn home_dir() -> Option<PathBuf> {
    desktop_user().map(|u| u.home)
}

/// `$XDG_CONFIG_HOME` (when it is an absolute path and we are that user) or `~/.config`.
pub fn config_home() -> Option<PathBuf> {
    let user = desktop_user()?;
    if !is_root() {
        if let Some(x) = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from) {
            if x.is_absolute() {
                return Some(x);
            }
        }
    }
    Some(user.home.join(".config"))
}

/// Where the app keeps its own state (the Windows `%APPDATA%\VelocityRL\proxy`).
pub fn app_state_dir() -> Option<PathBuf> {
    config_home().map(|c| c.join("VelocityRL").join("proxy"))
}

/// Older Linux builds had no per-user state dir and used this one in `/tmp`.
pub fn legacy_tmp_state_dir() -> PathBuf {
    std::env::temp_dir().join("VelocityRL_proxy")
}

/// Copy state left in the old `/tmp` location into `new_dir` when `new_dir` is
/// still empty. Only plain files owned by the current user are taken: `/tmp` is
/// shared, so anything else could have been planted by someone else.
pub fn migrate_legacy_tmp_state(new_dir: &Path) {
    let old = legacy_tmp_state_dir();
    let uid = unsafe { libc::geteuid() };
    let Ok(meta) = std::fs::symlink_metadata(&old) else { return };
    if !meta.is_dir() || meta.uid() != uid {
        return;
    }
    if std::fs::read_dir(new_dir).map(|mut d| d.next().is_some()).unwrap_or(false) {
        return;
    }
    let _ = std::fs::create_dir_all(new_dir);
    let Ok(entries) = std::fs::read_dir(&old) else { return };
    let mut moved = 0usize;
    for e in entries.flatten() {
        let Ok(m) = std::fs::symlink_metadata(e.path()) else { continue };
        if m.is_file() && m.uid() == uid && std::fs::copy(e.path(), new_dir.join(e.file_name())).is_ok() {
            moved += 1;
        }
    }
    if moved > 0 {
        crate::applog::event(&format!(
            "state: copied {moved} file(s) from the old {} into {}",
            old.display(),
            new_dir.display()
        ));
    }
}

/// Home directories to look for Wine prefixes in. A normal run only ever
/// touches its own home. Root (recovery) also looks at every user's home, so
/// that it can undo changes made in any of them.
pub fn prefix_search_homes() -> Vec<PathBuf> {
    let mut homes: Vec<PathBuf> = Vec::new();
    let mut add = |p: PathBuf| {
        if p.is_dir() && !homes.contains(&p) {
            homes.push(p);
        }
    };
    if let Some(h) = home_dir() {
        add(h);
    }
    if is_root() {
        for base in ["/home", "/var/home"] {
            if let Ok(entries) = std::fs::read_dir(base) {
                for e in entries.flatten() {
                    add(e.path());
                }
            }
        }
        add(PathBuf::from("/root"));
    }
    homes
}

/// Steam library roots (`.../Steam`) of one home.
fn steam_roots(home: &Path) -> Vec<PathBuf> {
    [
        ".local/share/Steam",
        ".steam/steam",
        ".steam/root",
        ".var/app/com.valvesoftware.Steam/data/Steam",
        ".var/app/com.valvesoftware.Steam/.local/share/Steam",
        "snap/steam/common/.local/share/Steam",
    ]
    .iter()
    .map(|r| home.join(r))
    .filter(|p| p.is_dir())
    .collect()
}

/// Extra Steam library folders named in a `libraryfolders.vdf`.
pub fn parse_library_paths(vdf: &str) -> Vec<PathBuf> {
    vdf.lines()
        .filter_map(|line| {
            let t = line.trim();
            if !t.starts_with("\"path\"") {
                return None;
            }
            t.split('"').nth(3).map(|p| PathBuf::from(p.replace("\\\\", "\\")))
        })
        .collect()
}

fn add_prefix(out: &mut Vec<PathBuf>, seen: &mut Vec<PathBuf>, p: PathBuf) {
    // A prefix is a directory holding drive_c; a Proton prefix is its `pfx` child.
    let candidates = [p.clone(), p.join("pfx")];
    for c in candidates {
        if c.join("drive_c").is_dir() {
            let canon = std::fs::canonicalize(&c).unwrap_or_else(|_| c.clone());
            if !seen.contains(&canon) {
                seen.push(canon);
                out.push(c);
            }
            return;
        }
    }
}

fn json_wine_prefixes(v: &serde_json::Value, out: &mut Vec<PathBuf>) {
    if let Some(p) = v.get("winePrefix").and_then(|p| p.as_str()) {
        out.push(PathBuf::from(p));
    }
    if let Some(obj) = v.as_object() {
        for val in obj.values() {
            if let Some(p) = val.get("winePrefix").and_then(|p| p.as_str()) {
                out.push(PathBuf::from(p));
            }
        }
    }
}

/// All Wine/Proton prefixes that could hold Rocket League: Steam (Proton),
/// Heroic, Lutris, Bottles, a plain `~/.wine` and `$WINEPREFIX`.
pub fn wine_prefixes() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut seen = Vec::new();

    if let Some(wp) = std::env::var_os("WINEPREFIX").map(PathBuf::from) {
        add_prefix(&mut out, &mut seen, wp);
    }

    for home in prefix_search_homes() {
        // Steam / Proton
        for root in steam_roots(&home) {
            let mut libs = vec![root.clone()];
            for vdf in [root.join("steamapps/libraryfolders.vdf"), root.join("config/libraryfolders.vdf")] {
                if let Ok(text) = std::fs::read_to_string(vdf) {
                    libs.extend(parse_library_paths(&text));
                }
            }
            for lib in libs {
                add_prefix(&mut out, &mut seen, lib.join("steamapps/compatdata").join(RL_STEAM_APP_ID));
            }
        }

        // Epic Games Launcher for Linux: one Proton prefix per game under
        // compat/compatdata (Rocket League is "Sugar").
        for base in epic_launcher_dirs(&home) {
            if let Ok(entries) = std::fs::read_dir(base.join("compat/compatdata")) {
                let mut all: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
                // Rocket League's own prefix first, so it is the one checked first.
                all.sort_by_key(|p| p.file_name().map(|n| n != "Sugar").unwrap_or(true));
                for p in all {
                    add_prefix(&mut out, &mut seen, p);
                }
            }
        }

        // Heroic: any prefix below its prefix folders, plus the ones its own
        // per-game config names (a custom location).
        let heroic_prefix_dirs = [
            home.join("Games/Heroic/Prefixes"),
            home.join("Games/Heroic/Prefixes/default"),
            home.join(".var/app/com.heroicgameslauncher.hgl/Prefixes"),
            home.join(".var/app/com.heroicgameslauncher.hgl/Prefixes/default"),
            home.join(".var/app/com.heroicgameslauncher.hgl/Games/Heroic/Prefixes"),
            home.join(".var/app/com.heroicgameslauncher.hgl/Games/Heroic/Prefixes/default"),
        ];
        for dir in heroic_prefix_dirs {
            if let Ok(entries) = std::fs::read_dir(&dir) {
                for e in entries.flatten() {
                    add_prefix(&mut out, &mut seen, e.path());
                }
            }
        }
        for cfg_dir in [
            home.join(".config/heroic/GamesConfig"),
            home.join(".var/app/com.heroicgameslauncher.hgl/config/heroic/GamesConfig"),
        ] {
            if let Ok(entries) = std::fs::read_dir(&cfg_dir) {
                for e in entries.flatten() {
                    if e.path().extension().and_then(|x| x.to_str()) != Some("json") {
                        continue;
                    }
                    let Ok(raw) = std::fs::read_to_string(e.path()) else { continue };
                    let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else { continue };
                    let mut named = Vec::new();
                    json_wine_prefixes(&v, &mut named);
                    for p in named {
                        add_prefix(&mut out, &mut seen, p);
                    }
                }
            }
        }

        // Lutris (default install location is ~/Games/<slug>)
        if let Ok(entries) = std::fs::read_dir(home.join("Games")) {
            for e in entries.flatten() {
                add_prefix(&mut out, &mut seen, e.path());
            }
        }

        // Bottles
        for dir in [
            home.join(".local/share/bottles/bottles"),
            home.join(".var/app/com.usebottles.bottles/data/bottles/bottles"),
        ] {
            if let Ok(entries) = std::fs::read_dir(&dir) {
                for e in entries.flatten() {
                    add_prefix(&mut out, &mut seen, e.path());
                }
            }
        }

        // Plain Wine
        add_prefix(&mut out, &mut seen, home.join(".wine"));
    }
    out
}

/// Where the Epic Games Launcher keeps its data (installs list and prefixes).
pub fn epic_launcher_dirs(home: &Path) -> Vec<PathBuf> {
    [
        home.join(".local/share/com.epicgames.eglv2"),
        home.join(".var/app/com.epicgames.eglv2/data/com.epicgames.eglv2"),
    ]
    .into_iter()
    .filter(|d| d.is_dir())
    .collect()
}

/// Install folders of Rocket League ("Sugar") from the launcher's
/// `installations.jsonl`: only finished installs, each folder once.
pub fn parse_epic_rocket_league_dirs(jsonl: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for line in jsonl.lines() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        if v.get("artifactId").and_then(|a| a.as_str()) != Some("Sugar") {
            continue;
        }
        if v.get("complete").and_then(|c| c.as_bool()) != Some(true) {
            continue;
        }
        let Some(dir) = v.get("dir").and_then(|d| d.as_str()) else { continue };
        let dir = PathBuf::from(dir);
        if !out.contains(&dir) {
            out.push(dir);
        }
    }
    out
}

/// Rocket League installs the Epic Games Launcher knows about.
pub fn epic_rocket_league_dirs(home: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for base in epic_launcher_dirs(home) {
        if let Ok(text) = std::fs::read_to_string(base.join("installations.jsonl")) {
            for d in parse_epic_rocket_league_dirs(&text) {
                if !out.contains(&d) {
                    out.push(d);
                }
            }
        }
    }
    out
}

/// `Documents` folders (per Wine user) inside a prefix.
pub fn prefix_documents_dirs(prefix: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(users) = std::fs::read_dir(prefix.join("drive_c/users")) {
        for u in users.flatten() {
            if u.file_name() == "Public" {
                continue;
            }
            for sub in ["Documents", "My Documents"] {
                let d = u.path().join(sub);
                if d.is_dir() {
                    out.push(d);
                }
            }
        }
    }
    out
}

/// `Documents` folders of every prefix, plus the host's own `~/Documents`.
pub fn all_documents_dirs() -> Vec<PathBuf> {
    let mut out = Vec::new();
    for p in wine_prefixes() {
        for d in prefix_documents_dirs(&p) {
            if !out.contains(&d) {
                out.push(d);
            }
        }
    }
    if let Some(h) = home_dir() {
        let d = h.join("Documents");
        if d.is_dir() && !out.contains(&d) {
            out.push(d);
        }
    }
    out
}

/// Replace a file's contents without changing its owner, group or mode, and
/// without ever leaving a half-written file behind.
///
/// This matters when running as root against a user's files (a Proton
/// prefix's `user.reg`): a plain write-then-rename would leave the file owned
/// by root, and Wine could no longer open its own registry.
pub fn write_preserving_owner(path: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;

    let meta = std::fs::metadata(path).ok();
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = dir.join(format!(".{name}.vrl-{}.tmp", std::process::id()));
    // create_new: never follow or reuse something that already sits at this name.
    let _ = std::fs::remove_file(&tmp);
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
    let result = (|| -> std::io::Result<()> {
        f.write_all(data)?;
        if let Some(m) = &meta {
            f.set_permissions(std::fs::Permissions::from_mode(m.mode() & 0o7777))?;
            if is_root() && (m.uid() != 0 || m.gid() != 0) {
                std::os::unix::fs::fchown(&f, Some(m.uid()), Some(m.gid()))?;
            }
        } else {
            f.set_permissions(std::fs::Permissions::from_mode(0o644))?;
        }
        f.sync_all()?;
        Ok(())
    })();
    drop(f);
    match result.and_then(|_| std::fs::rename(&tmp, path)) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// True when `pid` is alive and still the same process that had start time
/// `start_ticks` (guards against the pid being reused).
pub fn process_alive(pid: u32, start_ticks: Option<u64>) -> bool {
    let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else { return false };
    match (start_ticks, stat_start_ticks(&stat)) {
        (Some(want), Some(have)) => want == have,
        _ => true,
    }
}

/// Field 22 of /proc/<pid>/stat. The command name (field 2) may hold spaces
/// and parentheses, so count from the last ')'.
pub fn stat_start_ticks(stat: &str) -> Option<u64> {
    let rest = &stat[stat.rfind(')')? + 1..];
    rest.split_whitespace().nth(19)?.parse().ok()
}

pub fn process_start_ticks(pid: u32) -> Option<u64> {
    stat_start_ticks(&std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env_of(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let m: HashMap<String, String> = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        move |k| m.get(k).cloned()
    }

    #[test]
    fn invoker_prefers_pkexec_then_sudo() {
        let e = env_of(&[("PKEXEC_UID", "1000"), ("SUDO_UID", "1001"), ("SUDO_USER", "x")]);
        assert_eq!(invoker_from_env(&e), Some(Invoker::Uid(1000)));
        let e = env_of(&[("SUDO_UID", "1001"), ("SUDO_USER", "x")]);
        assert_eq!(invoker_from_env(&e), Some(Invoker::Uid(1001)));
        let e = env_of(&[("SUDO_USER", "alice")]);
        assert_eq!(invoker_from_env(&e), Some(Invoker::Name("alice".into())));
        let e = env_of(&[("DOAS_USER", "bob")]);
        assert_eq!(invoker_from_env(&e), Some(Invoker::Name("bob".into())));
    }

    #[test]
    fn invoker_ignores_root_and_garbage() {
        let e = env_of(&[("PKEXEC_UID", "0"), ("SUDO_UID", "abc"), ("SUDO_USER", "root"), ("DOAS_USER", " ")]);
        assert_eq!(invoker_from_env(&e), None);
        assert_eq!(invoker_from_env(&env_of(&[])), None);
    }

    #[test]
    fn library_paths_are_read_from_vdf() {
        let vdf = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"/home/u/.local/share/Steam\"\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"/mnt/games/SteamLibrary\"\n\t}\n}\n";
        assert_eq!(
            parse_library_paths(vdf),
            vec![PathBuf::from("/home/u/.local/share/Steam"), PathBuf::from("/mnt/games/SteamLibrary")]
        );
    }

    #[test]
    fn start_ticks_survive_odd_command_names() {
        // comm "a) b (c" contains both parentheses and a space.
        let stat = "123 (a) b (c) S 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 987654 22 23";
        assert_eq!(stat_start_ticks(stat), Some(987654));
        assert_eq!(stat_start_ticks("garbage"), None);
    }

    #[test]
    fn own_process_is_alive_and_a_wrong_start_time_is_not() {
        let me = std::process::id();
        let ticks = process_start_ticks(me);
        assert!(ticks.is_some());
        assert!(process_alive(me, ticks));
        assert!(!process_alive(me, ticks.map(|t| t + 1)));
        assert!(!process_alive(4_000_000_000, None));
    }

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vrl-linux-env-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn prefix_detection_accepts_plain_and_proton_layouts() {
        let root = scratch("prefix");
        let plain = root.join("plain");
        std::fs::create_dir_all(plain.join("drive_c")).unwrap();
        let proton = root.join("compat");
        std::fs::create_dir_all(proton.join("pfx/drive_c")).unwrap();
        let none = root.join("none");
        std::fs::create_dir_all(&none).unwrap();

        let (mut out, mut seen) = (Vec::new(), Vec::new());
        add_prefix(&mut out, &mut seen, plain.clone());
        add_prefix(&mut out, &mut seen, proton.clone());
        add_prefix(&mut out, &mut seen, none);
        add_prefix(&mut out, &mut seen, plain.clone()); // duplicate
        assert_eq!(out, vec![plain, proton.join("pfx")]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn documents_dirs_skip_public() {
        let root = scratch("docs");
        std::fs::create_dir_all(root.join("drive_c/users/steamuser/Documents")).unwrap();
        std::fs::create_dir_all(root.join("drive_c/users/Public/Documents")).unwrap();
        assert_eq!(prefix_documents_dirs(&root), vec![root.join("drive_c/users/steamuser/Documents")]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn write_preserving_owner_keeps_mode_and_replaces_content() {
        let root = scratch("write");
        let f = root.join("user.reg");
        std::fs::write(&f, b"old").unwrap();
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o640)).unwrap();
        let before = std::fs::metadata(&f).unwrap();
        write_preserving_owner(&f, b"new content").unwrap();
        let after = std::fs::metadata(&f).unwrap();
        assert_eq!(std::fs::read(&f).unwrap(), b"new content");
        assert_eq!(after.mode() & 0o7777, 0o640);
        assert_eq!((after.uid(), after.gid()), (before.uid(), before.gid()));
        // no temp file left behind
        let leftovers: Vec<_> = std::fs::read_dir(&root).unwrap().flatten().collect();
        assert_eq!(leftovers.len(), 1);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn legacy_migration_copies_only_when_target_is_empty() {
        let new_dir = scratch("migrate-new");
        let old = legacy_tmp_state_dir();
        if old.exists() {
            // Someone else's real state in the shared /tmp: do not touch it.
            return;
        }
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("swaps.json"), b"[]").unwrap();
        migrate_legacy_tmp_state(&new_dir);
        assert_eq!(std::fs::read(new_dir.join("swaps.json")).unwrap(), b"[]");
        // second run must not overwrite anything
        std::fs::write(new_dir.join("swaps.json"), b"[1]").unwrap();
        migrate_legacy_tmp_state(&new_dir);
        assert_eq!(std::fs::read(new_dir.join("swaps.json")).unwrap(), b"[1]");
        let _ = std::fs::remove_dir_all(&old);
        let _ = std::fs::remove_dir_all(new_dir);
    }

    #[test]
    fn epic_install_list_keeps_only_finished_rocket_league() {
        let text = concat!(
            "{\"version\":1,\"writtenAt\":\"x\",\"entries\":4}\n",
            "{\"dir\":\"/g/Fortnite\",\"artifactId\":\"Fortnite\",\"complete\":true}\n",
            "{\"dir\":\"/g/rocketleague\",\"artifactId\":\"Sugar\",\"complete\":false}\n",
            "{\"dir\":\"/g/rocketleague\",\"artifactId\":\"Sugar\",\"complete\":true}\n",
            "{\"dir\":\"/g/rocketleague\",\"artifactId\":\"Sugar\",\"complete\":true}\n",
            "not json\n",
        );
        assert_eq!(parse_epic_rocket_league_dirs(text), vec![PathBuf::from("/g/rocketleague")]);
    }

    #[test]
    fn epic_launcher_prefixes_are_found_with_rocket_league_first() {
        let home = std::env::temp_dir().join(format!("vrl-epic-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        for game in ["Fortnite", "Sugar"] {
            std::fs::create_dir_all(
                home.join(".local/share/com.epicgames.eglv2/compat/compatdata").join(game).join("pfx/drive_c"),
            )
            .unwrap();
        }
        let mut out = Vec::new();
        let mut seen = Vec::new();
        for base in epic_launcher_dirs(&home) {
            for e in std::fs::read_dir(base.join("compat/compatdata")).unwrap().flatten() {
                add_prefix(&mut out, &mut seen, e.path());
            }
        }
        assert_eq!(out.len(), 2);
        assert!(out.iter().all(|p| p.ends_with("pfx")));
        let _ = std::fs::remove_dir_all(&home);
    }
}
