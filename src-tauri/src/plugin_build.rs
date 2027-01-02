/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 *
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! Compiles the plugins that are turned on into the game's packages, on this PC.
//!
//! velocityrlHelper does the compiling. The files it starts from are kept in
//! `.velocity-plugins/base`, so plugins never pile up on top of each other and
//! turning them off puts the game files back.
//!
//! Nothing ending in `.upk` may be left under the game folder: Rocket League
//! reads every subfolder, and a second `TAGame.upk` crashes it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use tauri::Manager;

const HELPER_URL: &str = "https://github.com/bitsfdb/tauscript/releases/download/helper-v1.2.0/velocityrlHelper.exe";
const HELPER_SHA256: &str = "3a74b1f46bdc7ed09e93f6f5b93ba9b986da6d0d9c4e331c35678f883ea95526";
const SCRIPT_PACKAGES: [&str; 9] = [
    "Core.upk", "Engine.upk", "GFxUI.upk", "AkAudio.upk", "IpDrv.upk", "OnlineSubsystemEOS.upk",
    "OnlineSubsystemSteamworks.upk", "ProjectX.upk", "TAGame.upk",
];

#[derive(serde::Serialize, serde::Deserialize, Default, Debug)]
struct Built {
    base: String,
    built: String,
}

#[derive(serde::Serialize, serde::Deserialize, Default, Debug)]
struct State {
    stamp: String,
    files: BTreeMap<String, Built>,
}

fn stage(cooked: &Path) -> PathBuf {
    cooked.join(".velocity-plugins")
}

fn load(cooked: &Path) -> State {
    std::fs::read(stage(cooked).join("state.json")).ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn save(cooked: &Path, state: &State) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(state).map_err(|e| e.to_string())?;
    std::fs::write(stage(cooked).join("state.json"), bytes).map_err(|e| format!("Cannot save plugin state: {e}"))
}

fn hash(path: &Path) -> Result<String, String> {
    let mut file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut sum = Sha256::new();
    std::io::copy(&mut file, &mut sum).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(format!("{:x}", sum.finalize()))
}

fn copy(from: &Path, to: &Path) -> Result<(), String> {
    let part = to.with_extension("part");
    std::fs::copy(from, &part)
        .and_then(|_| std::fs::rename(&part, to))
        .map_err(|e| format!("Cannot write {}: {e}", to.display()))
}

/// True when `name` is our build of the official file whose hash is `official`,
/// so the game file update must leave it alone.
pub fn built_from(cooked: &Path, name: &str, official: &str) -> bool {
    load(cooked).files.get(name).is_some_and(|f| {
        f.base.eq_ignore_ascii_case(official) && hash(&cooked.join(name)).is_ok_and(|h| h == f.built)
    })
}

/// Game files a plugin's `movies` entries name.
fn movie_packages(plugins: &Path, id: &str) -> Vec<String> {
    let json: serde_json::Value = std::fs::read(plugins.join(id).join("plugin.json")).ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    json["movies"].as_array().into_iter().flatten()
        .filter_map(|m| m["package"].as_str())
        .filter(|p| p.strip_suffix(".upk").is_some_and(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')))
        .map(str::to_string)
        .collect()
}

type Options = std::collections::HashMap<String, serde_json::Map<String, serde_json::Value>>;

fn manifest(folder: &Path) -> serde_json::Value {
    std::fs::read(folder.join("plugin.json")).ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn copy_folder(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            copy_folder(&entry.path(), &to.join(entry.file_name()))?;
        } else if entry.file_type()?.is_file() {
            std::fs::copy(entry.path(), to.join(entry.file_name()))?;
        }
    }
    Ok(())
}

/// A copy of the plugins with every `{{option:name}}` in their code filled in.
fn filled(plugins: &Path, to: &Path, options: &Options) -> Result<(), String> {
    copy_folder(plugins, to).map_err(|e| format!("Cannot copy the plugins: {e}"))?;
    for entry in std::fs::read_dir(to).into_iter().flatten().flatten() {
        let json = manifest(&entry.path());
        let choices = crate::plugins::choices(&json);
        let Some(main) = json["main"].as_str().filter(|m| !m.contains("..") && !Path::new(m).is_absolute()) else { continue };
        let Ok(mut code) = std::fs::read_to_string(entry.path().join(main)) else { continue };
        let chosen = options.get(&entry.file_name().to_string_lossy().into_owned());
        for choice in &choices {
            let value = chosen.and_then(|c| c.get(&choice.id));
            if choice.kind == "setups" {
                let text = value.and_then(|v| v.as_str()).or_else(|| choice.default.as_str()).unwrap_or_default();
                code = crate::plugins::repeat_setups(&code, text, choice.live);
                continue;
            }
            let value = crate::plugins::written(choice, value);
            if choice.kind == "color" {
                // `{{option:name.r}}`, `.g` and `.b`, for SetDrawColor.
                for (part, number) in ["r", "g", "b"].iter().zip(crate::plugins::rgb(&value).unwrap_or([255; 3])) {
                    code = code.replace(&format!("{{{{option:{}.{part}}}}}", choice.id), &number.to_string());
                }
            }
            code = code.replace(&format!("{{{{option:{}}}}}", choice.id), &value);
        }
        std::fs::write(entry.path().join(main), code).map_err(|e| format!("Cannot write {main}: {e}"))?;
    }
    Ok(())
}

/// Changes when a chosen plugin's files do.
fn stamp(plugins: &Path, ids: &[String], options: &Options) -> String {
    let mut sum = Sha256::new();
    for id in ids {
        if let Some(chosen) = options.get(id).filter(|c| !c.is_empty()) {
            let manifest: serde_json::Value = std::fs::read(plugins.join(id).join("plugin.json")).ok()
                .and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
            let mut chosen = chosen.clone();
            for option in manifest["options"].as_array().into_iter().flatten().filter(|o| o["live"] == true) {
                if let Some(value) = option["id"].as_str().and_then(|k| chosen.get_mut(k)) {
                    let rows = value.as_str().map_or(0, |t| t.to_ascii_lowercase().matches("player location").count());
                    *value = crate::plugins::key_slots(rows).into();
                }
            }
            sum.update(serde_json::to_string(&chosen).unwrap_or_default().as_bytes());
        }
        let mut folders = vec![plugins.join(id)];
        let mut files = BTreeSet::new();
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                match entry.file_type() {
                    Ok(t) if t.is_dir() => folders.push(entry.path()),
                    Ok(t) if t.is_file() => { files.insert(entry.path()); }
                    _ => {}
                }
            }
        }
        sum.update(id.as_bytes());
        for file in files {
            sum.update(file.to_string_lossy().as_bytes());
            sum.update(hash(&file).unwrap_or_default().as_bytes());
        }
    }
    format!("{:x}", sum.finalize())
}

async fn helper(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    if !cfg!(windows) {
        return Err("Compiling plugins is only available on Windows for now".into());
    }
    let dir = app.path().app_config_dir().map_err(|e| e.to_string())?.join("bin");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let exe = dir.join("velocityrlHelper.exe");
    if hash(&exe).is_ok_and(|h| h == HELPER_SHA256) {
        return Ok(exe);
    }
    let failed = |e: reqwest::Error| format!("Could not download the plugin compiler: {e}");
    let client = reqwest::Client::builder().no_proxy().timeout(std::time::Duration::from_secs(300)).build().map_err(failed)?;
    let bytes = client.get(HELPER_URL).send().await.map_err(failed)?.error_for_status().map_err(failed)?.bytes().await.map_err(failed)?;
    if format!("{:x}", Sha256::digest(&bytes)) != HELPER_SHA256 {
        return Err("The downloaded plugin compiler failed its check and was not saved".into());
    }
    std::fs::write(&exe, &bytes).map_err(|e| format!("Cannot save the plugin compiler: {e}"))?;
    Ok(exe)
}

/// Where the untouched copy of a game file is kept. Not named `.upk`, see above.
fn original(cooked: &Path, name: &str) -> PathBuf {
    stage(cooked).join("base").join(format!("{name}.base"))
}

/// Earlier builds left `.upk` files in our folder.
fn tidy(cooked: &Path) {
    for entry in std::fs::read_dir(stage(cooked).join("base")).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "upk") {
            let _ = std::fs::rename(&path, path.with_extension("upk.base"));
        }
    }
    let _ = std::fs::remove_dir_all(stage(cooked).join("work"));
}

/// Put every file we built back as it was, unless something else replaced it since.
fn restore(cooked: &Path, state: &mut State, keep: &[String]) -> Result<(), String> {
    let done: Vec<String> = state.files.keys().filter(|n| !keep.contains(n)).cloned().collect();
    for name in done {
        let target = cooked.join(&name);
        if hash(&target).is_ok_and(|h| h == state.files[&name].built) {
            copy(&original(cooked, &name), &target)?;
            crate::integrity::invalidate_file_hash(&target);
        }
        state.files.remove(&name);
    }
    Ok(())
}

/// Compile `ids` (those with game code) into the game. Returns what happened,
/// or an empty string when there was nothing to do.
fn apply(exe: Option<&Path>, cooked: &Path, plugins: &Path, ids: &[String], options: &Options, starting: &dyn Fn()) -> Result<String, String> {
    tidy(cooked);
    let mut state = load(cooked);
    // A game file that was updated or repaired since is the new starting point.
    state.files.retain(|name, f| hash(&cooked.join(name)).is_ok_and(|h| h == f.built || h == f.base));
    let wanted = if ids.is_empty() { String::new() } else { stamp(plugins, ids, options) };
    let current = state.stamp == wanted
        && state.files.iter().all(|(n, f)| hash(&cooked.join(n)).is_ok_and(|h| h == f.built));
    if current && (ids.is_empty() || !state.files.is_empty()) {
        return Ok(String::new());
    }
    if crate::psynet::rocket_league_running() {
        return Err("Close Rocket League, then try again".into());
    }
    let base = stage(cooked).join("base");
    std::fs::create_dir_all(&base).map_err(|e| format!("{}: {e}", base.display()))?;
    if ids.is_empty() {
        restore(cooked, &mut state, &[])?;
        state.stamp = wanted;
        save(cooked, &state)?;
        return Ok("Game files put back without plugins".into());
    }
    let exe = exe.ok_or("The plugin compiler is missing")?;
    starting();
    let work = std::env::temp_dir().join(format!("velocityrl-plugins-{}", std::process::id()));
    let (game, out) = (work.join("game"), work.join("out"));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&game).map_err(|e| format!("{}: {e}", game.display()))?;
    let source = |state: &State, name: &str| if state.files.contains_key(name) { original(cooked, name) } else { cooked.join(name) };
    let mut needed: BTreeSet<String> = SCRIPT_PACKAGES.iter().map(|s| s.to_string()).collect();
    // Dependencies can name movies too, so look at every installed plugin.
    for entry in std::fs::read_dir(plugins).into_iter().flatten().flatten() {
        needed.extend(movie_packages(plugins, &entry.file_name().to_string_lossy()));
    }
    for name in &needed {
        let from = source(&state, name);
        if from.is_file() {
            std::fs::copy(&from, game.join(name)).map_err(|e| format!("Cannot copy {name}: {e}"))?;
        }
    }
    let with_options = work.join("plugins");
    filled(plugins, &with_options, options)?;
    let mut command = std::process::Command::new(exe);
    command.arg("build").arg("--game").arg(&game).arg("--plugins").arg(&with_options).arg("--out").arg(&out)
        .arg("--enable").arg(ids.join(","));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // no console window
    }
    let output = command.output().map_err(|e| format!("Could not run the plugin compiler: {e}"))?;
    let text = String::from_utf8_lossy(&output.stdout);
    let result: serde_json::Value = text.lines().last().and_then(|l| serde_json::from_str(l).ok())
        .ok_or("The plugin compiler gave no result")?;
    if result["ok"] != true {
        let who = result["plugin"].as_str().map(|p| format!("{p}: ")).unwrap_or_default();
        return Err(format!("{who}{}", result["error"].as_str().unwrap_or("compile failed")));
    }
    let files: Vec<String> = result["files"].as_array().into_iter().flatten()
        .filter_map(|f| f.as_str()).filter(|f| needed.contains(*f)).map(str::to_string).collect();
    // It may have been started while we were compiling.
    if crate::psynet::rocket_league_running() {
        let _ = std::fs::remove_dir_all(&work);
        return Err("Rocket League started while compiling. Close it, then try again".into());
    }
    restore(cooked, &mut state, &files)?;
    for name in &files {
        if !state.files.contains_key(name) {
            copy(&cooked.join(name), &original(cooked, name))?;
        }
        let entry = Built { base: hash(&original(cooked, name))?, built: hash(&out.join(name))? };
        copy(&out.join(name), &cooked.join(name))?;
        crate::integrity::invalidate_file_hash(&cooked.join(name));
        state.files.insert(name.clone(), entry);
        save(cooked, &state)?;
    }
    state.stamp = wanted;
    save(cooked, &state)?;
    let _ = std::fs::remove_dir_all(&work);
    Ok(format!("Compiled {} into the game", ids.join(", ")))
}

static BUSY: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[tauri::command]
pub async fn plugins_apply(app: tauri::AppHandle, game_dir: String, ids: Vec<String>, options: Option<Options>) -> Result<String, String> {
    let options = options.unwrap_or_default();
    let _busy = BUSY.lock().await;
    let plugins = app.path().app_config_dir().map_err(|e| e.to_string())?.join("plugins");
    let mut ids: Vec<String> = ids.into_iter()
        .filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        .collect();
    ids.sort();
    let cooked = crate::detect_install_cooked_dir(Path::new(&game_dir));
    let cooked = match cooked {
        Ok(c) => c,
        Err(_) if ids.is_empty() => return Ok(String::new()),
        Err(e) => return Err(e),
    };
    let exe = if ids.is_empty() { None } else { Some(helper(&app).await?) };
    let result = tauri::async_runtime::spawn_blocking(move || {
        use tauri::Emitter;
        apply(exe.as_deref(), &cooked, &plugins, &ids, &options, &|| { let _ = app.emit("plugins-compiling", ()); })
    })
        .await.map_err(|e| e.to_string())?;
    match &result {
        Ok(message) if !message.is_empty() => crate::applog::event(&format!("plugins: {message}")),
        Err(e) => crate::applog::event(&format!("plugins: {e}")),
        _ => {}
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_keys_come_in_tens() {
        use crate::plugins::{key_slots, repeat_setups};
        assert_eq!([0, 1, 10, 11, 30].map(key_slots), [10, 10, 10, 20, 30]);
        assert_eq!(repeat_setups("{{#setups}}{{n}};{{/setups}}", "player location 1 2 3", true), "1;2;3;4;5;6;7;8;9;10;");
    }

    #[test]
    fn option_values_are_written_safely() {
        let json = serde_json::json!({ "options": [
            { "id": "word", "type": "text", "default": "a" },
            { "id": "speed", "type": "number", "default": 2 },
            { "id": "side", "type": "select", "choices": ["left", "right"], "default": "left" },
            { "id": "bad id", "type": "text" }
        ] });
        let choices = crate::plugins::choices(&json);
        assert_eq!(choices.len(), 3);
        let write = |i: usize, v: serde_json::Value| crate::plugins::written(&choices[i], Some(&v));
        assert_eq!(write(0, serde_json::json!("x\"); Evil(\"\\")), "x\\\"); Evil(\\\"\\\\");
        assert_eq!(write(1, serde_json::json!("9; Evil()")), "2");
        assert_eq!(write(2, serde_json::json!("up")), "left");
        assert_eq!(write(2, serde_json::json!("right")), "right");
        let more = crate::plugins::choices(&serde_json::json!({ "options": [
            { "id": "tint", "type": "color", "default": "#102030" },
            { "id": "size", "type": "slider", "default": 5, "min": 1, "max": 10 },
            { "id": "show", "type": "multiselect", "choices": ["a", "b"], "default": ["a"] },
            { "id": "bind", "type": "key", "default": "F5" }
        ] }));
        let write = |i: usize, v: serde_json::Value| crate::plugins::written(&more[i], Some(&v));
        assert_eq!(write(0, serde_json::json!("red")), "#102030");
        assert_eq!(write(1, serde_json::json!(99)), "10");
        assert_eq!(write(2, serde_json::json!(["a", "b"])), "a,b");
        assert_eq!(write(2, serde_json::json!(["a\""])), "a");
        assert_eq!(write(3, serde_json::json!("x\"; Evil()")), "F5");
        assert_eq!(crate::plugins::rgb("#ff8000"), Some([255, 128, 0]));
    }

    #[test]
    fn setups_become_code_with_only_numbers() {
        let text = "Name\nplayer location -1 2 3; player rotation 100000 0 5\nball velocity 1,2,3);Evil( 4\n\nplayer location 7 8 9";
        let code = crate::plugins::repeat_setups("a {{#setups}}{{n}}:({{player_location}})({{player_rotation}})({{ball_velocity}});{{/setups}} z", text, false);
        assert_eq!(code, "a 1:(-1.00, 2.00, 3.00)(100000, 0, 5)(1.00, 2.00, 0.00);2:(7.00, 8.00, 9.00)(0, 0, 0)(0.00, 0.00, 0.00); z");
    }

    /// Writes a plugin with its default options filled in (VRL_TEST_PLUGINS to VRL_TEST_FILLED).
    #[test]
    #[ignore]
    fn fills_plugins_for_a_check() {
        let var = |name: &str| PathBuf::from(std::env::var(name).unwrap());
        filled(&var("VRL_TEST_PLUGINS"), &var("VRL_TEST_FILLED"), &Options::new()).unwrap();
    }

    /// Needs VRL_TEST_HELPER, VRL_TEST_COOKED (a throwaway copy) and VRL_TEST_PLUGINS.
    #[test]
    #[ignore]
    fn compiles_into_a_copy_and_puts_it_back() {
        let var = |name: &str| PathBuf::from(std::env::var(name).unwrap());
        let (exe, cooked, plugins) = (var("VRL_TEST_HELPER"), var("VRL_TEST_COOKED"), var("VRL_TEST_PLUGINS"));
        let tagame = cooked.join("TAGame.upk");
        let before = hash(&tagame).unwrap();
        let ids = vec!["rlim-log".to_string()];
        println!("{}", apply(Some(&exe), &cooked, &plugins, &ids, &Options::new(), &|| {}).unwrap());
        let after = hash(&tagame).unwrap();
        assert_ne!(before, after);
        assert!(built_from(&cooked, "TAGame.upk", &before));
        for folder in std::fs::read_dir(&cooked).unwrap().flatten().filter(|e| e.path().is_dir()) {
            let mut left = vec![folder.path()];
            while let Some(dir) = left.pop() {
                for e in std::fs::read_dir(dir).unwrap().flatten() {
                    assert!(e.path().extension().is_none_or(|x| x != "upk"), "{}", e.path().display());
                    if e.path().is_dir() { left.push(e.path()); }
                }
            }
        }
        assert_eq!(apply(Some(&exe), &cooked, &plugins, &ids, &Options::new(), &|| {}).unwrap(), "");
        println!("{}", apply(None, &cooked, &plugins, &[], &Options::new(), &|| {}).unwrap());
        assert_eq!(hash(&tagame).unwrap(), before);
    }
}
