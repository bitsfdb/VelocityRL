/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 * 
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! The Plugins page: what is in the plugins folder and what is published.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use tauri::Manager;

const PUBLISHED: &str = "https://api.velocityrl.tech/v2/plugins";

#[derive(serde::Serialize, Debug, PartialEq)]
pub struct Installed {
    id: String,
    name: String,
    version: String,
    description: String,
    needs: Vec<String>,
    error: Option<String>,
    /// It changes game files, so it has to be compiled in.
    code: bool,
    /// What it changes, in words, for the info window.
    changes: Vec<String>,
    options: Vec<Choice>,
    /// The id plugin.json declares, which may differ from the folder name.
    pub declared: String,
    /// Its script draws over the game and sees game inputs.
    pub overlay: bool,
    pub overlay_html: bool,
    /// It has its own HTML on its plugin page.
    pub page: bool,
}

/// One setting a plugin's `plugin.json` offers.
#[derive(serde::Serialize, serde::Deserialize, Debug, PartialEq, Clone)]
pub struct Choice {
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub default: serde_json::Value,
    #[serde(default)]
    pub choices: Vec<String>,
    #[serde(default)]
    pub live: bool,
    /// A line of help shown under the setting.
    #[serde(default)]
    pub description: String,
    /// A heading the setting sits under.
    #[serde(default)]
    pub section: String,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub step: Option<f64>,
    /// The size of a `position` setting's box, on the 1920 by 1080 sheet.
    #[serde(default)]
    pub w: Option<f64>,
    #[serde(default)]
    pub h: Option<f64>,
    /// Shown only while these other settings have these values.
    #[serde(default)]
    pub show_if: BTreeMap<String, serde_json::Value>,
}

pub fn choices(json: &serde_json::Value) -> Vec<Choice> {
    json["options"].as_array().into_iter().flatten()
        .filter_map(|o| serde_json::from_value::<Choice>(o.clone()).ok())
        .filter(|o| !o.id.is_empty() && o.id.len() <= 40 && o.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
        .filter(|o| matches!(o.kind.as_str(), "toggle" | "number" | "slider" | "text" | "select" | "multiselect" | "color" | "key" | "position" | "setups"))
        .take(32)
        .collect()
}

const FIELDS: [&str; 8] = ["player location", "player velocity", "player rotation", "player angularvelocity",
    "ball location", "ball velocity", "ball rotation", "ball angularvelocity"];

/// The setups in a pasted text. Only finite numbers are kept.
fn parse_setups(text: &str) -> Vec<[[f64; 3]; 8]> {
    let mut setups: Vec<[[f64; 3]; 8]> = Vec::new();
    for part in text.to_ascii_lowercase().split([';', '\n']) {
        let part = part.split_whitespace().collect::<Vec<_>>().join(" ");
        let Some(at) = FIELDS.iter().position(|f| part.starts_with(f)) else { continue };
        if at == 0 && setups.len() < 30 {
            setups.push([[0.0; 3]; 8]);
        }
        let Some(setup) = setups.last_mut() else { continue };
        let numbers = part[FIELDS[at].len()..].split([' ', ',']).filter_map(|n| n.parse::<f64>().ok()).filter(|n| n.is_finite());
        for (slot, n) in setup[at].iter_mut().zip(numbers) {
            *slot = n.clamp(-10_000_000.0, 10_000_000.0);
        }
    }
    setups
}

/// Which setups are removed ones still holding their number.
fn empty_slots(text: &str) -> Vec<bool> {
    text.to_ascii_lowercase().split([';', '\n']).map(|part| part.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|part| part.starts_with(FIELDS[0])).map(|part| part[FIELDS[0].len()..].trim() == "empty").collect()
}

fn setup_value(field: &str, values: &[f64; 3]) -> String {
    let write = |n: &f64| if field.ends_with("rotation") { format!("{}", *n as i64) } else { format!("{n:.2}") };
    values.iter().map(write).collect::<Vec<_>>().join(", ")
}

static LIVE: std::sync::Mutex<BTreeMap<String, String>> = std::sync::Mutex::new(BTreeMap::new());

/// What the game may ask for while it runs: each plugin's setups text.
#[tauri::command]
pub fn plugins_live(setups: BTreeMap<String, String>) {
    if let Ok(mut live) = LIVE.lock() {
        *live = setups;
        write_game_file(&live);
    }
}

const GAME_FILE: &str = "VelocityRLPlugins.ini";

/// `impulse-setups-5b083547` is the section `IMPULSE-SETUPS-5b083547`.
fn section(id: &str) -> Option<String> {
    let (name, number) = id.rsplit_once('-')?;
    (number.len() == 8 && number.bytes().all(|b| b.is_ascii_hexdigit())).then(|| format!("{}-{number}", name.to_ascii_uppercase()))
}

/// Every installed plugin's setups, for game code that reads them itself.
/// Only names and finite numbers are written.
fn game_text(setups: &BTreeMap<String, String>) -> String {
    let mut out = String::new();
    for (id, text) in setups {
        let Some(section) = section(id) else { continue };
        out.push_str(&format!("[{section}]\r\n"));
        let mut names = Vec::new();
        let (mut name, mut inside) = (String::new(), false);
        for line in text.replace(';', "\n").lines().map(str::trim).filter(|l| !l.is_empty()) {
            let lower = line.to_ascii_lowercase();
            if lower.starts_with("player location") {
                names.push(std::mem::take(&mut name));
                inside = true;
            } else if !(lower.starts_with("player ") || lower.starts_with("ball ")) {
                name = line.chars().filter(|c| !c.is_control() && !"[]:".contains(*c)).take(60).collect();
                inside = false;
            } else if !inside {
                name.clear();
            }
        }
        let empty = empty_slots(text);
        for (i, setup) in parse_setups(text).iter().enumerate() {
            if empty.get(i) == Some(&true) {
                continue;
            }
            out.push_str(&format!("SETUP{}: {}\r\n", i + 1, names.get(i).map_or("", String::as_str)));
            for (field, values) in FIELDS.iter().zip(setup) {
                let numbers = setup_value(field, values).replace(',', "");
                out.push_str(&format!("{field} {numbers};\r\n"));
            }
        }
        out.push_str("\r\n");
    }
    out
}

/// For the settings loop: the game folder may be found after the setups arrive.
pub(crate) fn refresh_game_file() {
    if let Ok(live) = LIVE.lock() {
        if !live.is_empty() {
            write_game_file(&live);
        }
    }
}

fn write_game_file(setups: &BTreeMap<String, String>) {
    let Some(path) = crate::vanilla::game_config_file(GAME_FILE) else { return };
    let text = game_text(setups);
    if std::fs::read(&path).is_ok_and(|old| old == text.as_bytes()) {
        return;
    }
    if let Err(e) = crate::presets_file::write_text(&path, &text) {
        crate::applog::event(&format!("plugins: could not write {e}"));
    }
}

/// Setup `n` of a plugin as eight 40-character fields after `VI|`, so the game
/// can cut it apart without any variables.
pub fn live_setup(id: &str, n: usize) -> Option<String> {
    let text = LIVE.lock().ok()?.get(id)?.clone();
    let at = n.checked_sub(1)?;
    if empty_slots(&text).get(at) == Some(&true) {
        return None;
    }
    let setup = *parse_setups(&text).get(at)?;
    let mut out = String::from("VI|");
    for (field, values) in FIELDS.iter().zip(&setup) {
        out.push_str(&format!("{:<40.40}", setup_value(field, values)));
    }
    Some(out)
}

/// A live setup's values come from the app, so only the number of keys is built
/// into the game. Keys come in tens: adding or removing a setup needs no compile.
pub fn key_slots(setups: usize) -> usize {
    setups.max(1).div_ceil(10) * 10
}

/// Repeats each `{{#setups}} … {{/setups}}` in `code` once for every setup in
/// `text`. A setup starts at its `player location` line. Only finite numbers
/// ever reach the code.
pub fn repeat_setups(code: &str, text: &str, live: bool) -> String {
    let mut setups = parse_setups(text);
    if live {
        setups.resize(key_slots(setups.len()), Default::default());
    }
    let mut out = String::new();
    let mut rest = code;
    while let Some((before, after)) = rest.split_once("{{#setups}}") {
        let Some((block, after)) = after.split_once("{{/setups}}") else { break };
        out.push_str(before);
        for (i, setup) in setups.iter().enumerate() {
            let mut one = block.replace("{{n}}", &(i + 1).to_string());
            for (field, values) in FIELDS.iter().zip(setup) {
                one = one.replace(&format!("{{{{{}}}}}", field.replace(' ', "_")), &setup_value(field, values));
            }
            out.push_str(&one);
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// `#rrggbb` as its three numbers.
pub fn rgb(color: &str) -> Option<[u8; 3]> {
    let hex = color.strip_prefix('#').filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let part = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some([part(0)?, part(2)?, part(4)?])
}

/// `value` as it is written into a `.tas` file, falling back to the default.
/// Text is escaped so it stays inside the quotes the author put around it.
pub fn written(option: &Choice, value: Option<&serde_json::Value>) -> String {
    let known = |v: &serde_json::Value| v.as_str().is_some_and(|s| option.choices.iter().any(|c| c == s));
    let fits = |v: &&serde_json::Value| match option.kind.as_str() {
        "toggle" => v.is_boolean(),
        "number" | "slider" => v.as_f64().is_some_and(f64::is_finite),
        "select" => known(v),
        "multiselect" => v.as_array().is_some_and(|a| a.iter().all(known)),
        "color" => v.as_str().and_then(rgb).is_some(),
        "key" => v.as_str().is_some_and(|s| s.len() <= 12 && s.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())),
        _ => v.as_str().is_some_and(|s| s.len() <= 200),
    };
    let escaped = |s: &str| s.chars().filter(|c| !c.is_control())
        .flat_map(|c| (c == '"' || c == '\\').then_some('\\').into_iter().chain([c]))
        .collect::<String>();
    match value.filter(fits).or_else(|| Some(&option.default).filter(fits)) {
        Some(serde_json::Value::String(s)) => escaped(s),
        Some(serde_json::Value::Array(all)) => escaped(&all.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(",")),
        Some(v) => match v.as_f64() {
            // A number stays inside the limits the author gave.
            Some(n) => {
                let held = n.max(option.min.unwrap_or(n)).min(option.max.unwrap_or(n));
                if held == n { v.to_string() } else { held.to_string() }
            }
            None => v.to_string(),
        },
        None => match option.kind.as_str() {
            "toggle" => "false".into(),
            "number" | "slider" => option.min.unwrap_or(0.0).to_string(),
            "color" => "#ffffff".into(),
            _ => String::new(),
        },
    }
}

fn folder(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_config_dir().map_err(|e| e.to_string())?.join("plugins");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok(dir)
}

/// Every folder holding a `plugin.json`, broken ones included so they can be fixed.
fn scan(dir: &Path) -> Vec<Installed> {
    let mut found: Vec<Installed> = std::fs::read_dir(dir)
        .map(|d| d.flatten().filter_map(|e| read(&e.path())).collect())
        .unwrap_or_default();
    found.sort_by(|a, b| a.id.cmp(&b.id));
    found
}

fn read(path: &Path) -> Option<Installed> {
    let bytes = std::fs::read(path.join("plugin.json")).ok()?;
    let id = path.file_name()?.to_string_lossy().into_owned();
    let parsed = serde_json::from_slice::<serde_json::Value>(&bytes);
    let error = parsed.as_ref().err().map(|e| format!("plugin.json: {e}"));
    let json = parsed.unwrap_or_default();
    let text = |key: &str| json[key].as_str().unwrap_or_default().to_string();
    Some(Installed {
        name: Some(text("name")).filter(|n| !n.is_empty()).unwrap_or_else(|| id.clone()),
        version: text("version"),
        description: text("description"),
        needs: json["dependencies"].as_object().map(|d| d.keys().cloned().collect()).unwrap_or_default(),
        error,
        changes: [("main", "Game code"), ("movies", "Game menus"), ("ui", "Runs a script in this app"), ("page", "Adds its own page"), ("overlay", "Draws over the game and sees your inputs")].iter()
            .filter(|(key, _)| json[*key].is_string() || json[*key].as_bool() == Some(true) || json[*key].as_array().is_some_and(|a| !a.is_empty()))
            .map(|(_, what)| what.to_string())
            .collect(),
        options: choices(&json),
        overlay: json["overlay"].is_string() || json["overlay"].as_bool() == Some(true),
        overlay_html: json["overlay"].is_string(),
        page: json["page"].is_string(),
        declared: Some(text("asks_as")).filter(|a| !a.is_empty()).unwrap_or_else(|| text("id")),
        code: json["main"].is_string() || json["movies"].as_array().is_some_and(|m| !m.is_empty()),
        id,
    })
}

#[tauri::command]
pub fn plugins_installed(app: tauri::AppHandle) -> Result<Vec<Installed>, String> {
    Ok(scan(&folder(&app)?))
}

/// The `ui` script a plugin names, or nothing. It must be a file of the plugin.
fn named(dir: &Path, id: &str, key: &str) -> Result<Option<String>, String> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err("Not a plugin id".into());
    }
    let root = dir.join(id);
    let json: serde_json::Value = std::fs::read(root.join("plugin.json"))
        .map_err(|e| e.to_string())
        .and_then(|b| serde_json::from_slice(&b).map_err(|e| format!("plugin.json: {e}")))?;
    let Some(name) = json[key].as_str() else { return Ok(None) };
    let file = root.join(name).canonicalize().map_err(|e| format!("{name}: {e}"))?;
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    if !file.starts_with(&root) || std::fs::metadata(&file).map_or(true, |m| !m.is_file() || m.len() > 1024 * 1024) {
        return Err(format!("{name}: not a file inside the plugin folder"));
    }
    std::fs::read_to_string(file).map(Some).map_err(|e| format!("{name}: {e}"))
}

fn script(dir: &Path, id: &str) -> Result<Option<String>, String> {
    named(dir, id, "ui")
}

#[tauri::command]
pub fn plugins_html(app: tauri::AppHandle, id: String, which: String) -> Result<Option<String>, String> {
    if which != "page" && which != "overlay" {
        return Err("Not a plugin page".into());
    }
    named(&folder(&app)?, &id, &which)
}

/// The pictures in a plugin's `elements` folder, by file name.
fn element_files(root: &Path) -> Vec<(String, Vec<u8>)> {
    let mut found: Vec<(String, Vec<u8>)> = std::fs::read_dir(root.join("elements")).into_iter().flatten().flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            crate::marketplace::element_type(&name)?;
            if e.metadata().ok()?.len() > crate::marketplace::MAX_ELEMENT as u64 {
                return None;
            }
            Some((name, std::fs::read(e.path()).ok()?))
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found.truncate(crate::marketplace::MAX_ELEMENTS);
    found
}

/// Those pictures as `data:` links, which a sealed plugin page can show.
#[tauri::command]
pub fn plugins_elements(app: tauri::AppHandle, id: String) -> Result<std::collections::BTreeMap<String, String>, String> {
    use base64::Engine;
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err("Not a plugin id".into());
    }
    Ok(element_files(&folder(&app)?.join(id)).into_iter().map(|(name, bytes)| {
        let kind = crate::marketplace::element_type(&name).unwrap_or_default();
        let data = base64::engine::general_purpose::STANDARD.encode(bytes);
        (name, format!("data:{kind};base64,{data}"))
    }).collect())
}

#[tauri::command]
pub fn plugins_script(app: tauri::AppHandle, id: String) -> Result<Option<String>, String> {
    script(&folder(&app)?, &id)
}

#[tauri::command]
pub fn plugins_open_folder(app: tauri::AppHandle) -> Result<(), String> {
    let dir = folder(&app)?;
    let opener = if cfg!(windows) { "explorer" } else { "xdg-open" };
    std::process::Command::new(opener).arg(dir).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// True only when everything on disk is what was reviewed and approved.
#[tauri::command]
pub async fn plugins_verified(app: tauri::AppHandle, id: String) -> Result<bool, String> {
    if !crate::marketplace::valid_id(&id) {
        return Ok(false);
    }
    let root = folder(&app)?.join(&id);
    let json: serde_json::Value = std::fs::read(root.join("plugin.json")).ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let Some(version) = json["version"].as_str() else { return Ok(false) };
    let package = match crate::marketplace::package(&id, Some(version)).await {
        Ok(package) => package,
        Err(e) if e.starts_with("No published") || e.starts_with("That version") => return Ok(false),
        Err(e) => return Err(e),
    };
    Ok(matches(&root, &json, &package))
}

fn matches(root: &Path, json: &serde_json::Value, package: &crate::marketplace::Package) -> bool {
    let same = |name: &str, text: &str| std::fs::read_to_string(root.join(name)).is_ok_and(|s| s.replace("\r\n", "\n") == text.replace("\r\n", "\n"));
    let code = match json["main"].as_str() {
        Some(main) => same(main, &package.source),
        None => package.source.is_empty(),
    };
    let script = ["ui", "page", "overlay"].iter().filter_map(|key| json[*key].as_str())
        .all(|name| package.scripts.get(name).is_some_and(|text| same(name, text)));
    let menus = json["movies"].as_array().into_iter().flatten().all(|movie| {
        movie["file"].as_str().is_some_and(|file| package.files.get(file).is_some_and(|sha| {
            std::fs::read(root.join(file)).is_ok_and(|bytes| format!("{:x}", <sha2::Sha256 as sha2::Digest>::digest(bytes)) == *sha)
        }))
    });
    let here = element_files(root);
    let pictures = here.len() == package.elements.len() && here.iter().all(|(name, bytes)| {
        package.elements.get(name).is_some_and(|sha| format!("{:x}", <sha2::Sha256 as sha2::Digest>::digest(bytes)) == *sha)
    });
    code && script && menus && pictures && json["movies"] == package.config["movies"]
}

#[tauri::command]
pub async fn plugins_install(app: tauri::AppHandle, id: String) -> Result<crate::marketplace::Done, String> {
    crate::marketplace::install(&folder(&app)?, id.trim()).await
}

/// Deletes one plugin's folder. The id can't name anything outside the plugins folder.
fn remove(dir: &Path, id: &str) -> Result<(), String> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err("Not a plugin id".into());
    }
    let folder = dir.join(id);
    if !folder.join("plugin.json").is_file() {
        return Err("That plugin is not installed".into());
    }
    std::fs::remove_dir_all(&folder).map_err(|e| format!("Cannot delete {id}: {e}"))
}

#[tauri::command]
pub fn plugins_uninstall(app: tauri::AppHandle, id: String) -> Result<(), String> {
    remove(&folder(&app)?, &id)
}

/// The website's "Install with VelocityRL" button.
pub async fn install_from_site(id: &str) -> Result<crate::marketplace::Done, String> {
    use tauri::{Emitter, Manager};
    let app = crate::proxy::get_app_handle().ok_or("VelocityRL is still starting. Try again.")?;
    let done = crate::marketplace::install(&folder(&app)?, id).await?;
    let _ = app.emit("plugin-installed", &done);
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
    Ok(done)
}

#[tauri::command]
pub async fn plugins_published() -> Result<serde_json::Value, String> {
    let failed = |e: reqwest::Error| format!("Could not load the plugin list: {e}");
    let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(15)).build().map_err(failed)?;
    client.get(PUBLISHED).send().await.map_err(failed)?.error_for_status().map_err(failed)?.json().await.map_err(failed)
}

#[cfg(test)]
mod live_tests {
    #[test]
    fn a_removed_setup_keeps_its_number() {
        let text = "player location empty;\n\nB\nplayer location 1 2 3;";
        assert_eq!(super::empty_slots(text), [true, false]);
        let file = super::game_text(&[("x-0123abcd".to_string(), text.to_string())].into());
        assert!(!file.contains("SETUP1:") && file.contains("SETUP2: B"), "{file}");
    }

    #[test]
    fn a_setup_is_served_in_fixed_fields() {
        super::plugins_live([("p".to_string(), "A\nplayer location -1 2 3;\nball rotation 4 5 6;".to_string())].into());
        let reply = super::live_setup("p", 1).unwrap();
        assert_eq!(reply.len(), 3 + 8 * 40);
        assert_eq!(reply[3..43].trim(), "-1.00, 2.00, 3.00");
        assert_eq!(reply[3 + 6 * 40..3 + 7 * 40].trim(), "4, 5, 6");
        assert!(super::live_setup("p", 2).is_none() && super::live_setup("p", 0).is_none() && super::live_setup("q", 1).is_none());
    }
}

#[cfg(test)]
mod uninstall_tests {
    #[test]
    fn only_a_plugin_folder_is_deleted() {
        let root = std::env::temp_dir().join(format!("vrl-uninstall-{}", std::process::id()));
        std::fs::create_dir_all(root.join("plugins/mine")).unwrap();
        std::fs::write(root.join("plugins/mine/plugin.json"), "{}").unwrap();
        std::fs::write(root.join("plugin.json"), "{}").unwrap();
        for bad in ["", "..", "../plugins", "mine/..", "other"] {
            assert!(super::remove(&root.join("plugins"), bad).is_err(), "{bad}");
        }
        assert!(super::remove(&root.join("plugins"), "mine").is_ok());
        assert!(!root.join("plugins/mine").exists() && root.join("plugin.json").exists());
        let _ = std::fs::remove_dir_all(root);
    }
}

#[cfg(test)]
mod game_file_tests {
    #[test]
    fn setups_are_written_by_plugin_with_names_and_numbers() {
        let text = "Right wall\nplayer location -200 4938 0;\nplayer velocity -700 -32 0;\n\nplayer location 1 2 3;";
        let map = [("impulse-setups-5b083547".to_string(), text.to_string()), ("impulse-setups".to_string(), text.to_string())];
        let out = super::game_text(&map.into_iter().collect());
        assert_eq!(out.matches('[').count(), 1, "{out}");
        assert!(out.starts_with("[IMPULSE-SETUPS-5b083547]\r\nSETUP1: Right wall\r\nplayer location -200.00 4938.00 0.00;\r\n"), "{out}");
        assert!(out.contains("SETUP2: \r\nplayer location 1.00 2.00 3.00;"), "{out}");
    }
}
