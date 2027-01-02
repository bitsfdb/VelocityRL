/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 *
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! Installs reviewed plugins. Only what the marketplace key signed is written:
//! the signed list names each package's SHA-256, and the package names each
//! menu file's. An installed plugin stays off until the player turns it on.

use std::collections::BTreeMap;
use std::path::Path;

use base64::Engine;
use sha2::{Digest, Sha256};

const API: &str = "https://api.velocityrl.tech/v2/plugins";
const PUBLIC_KEY: &str = "/THgBx2KqAidOzO7Uu7JjjOeFChezaOwPf/qB6P/LAA=";
const CONTEXT: &[u8] = b"velocityrl-plugins-index-v1\n";

#[derive(serde::Deserialize)]
struct Signed {
    payload: String,
    signature: String,
}

#[derive(serde::Serialize, Clone, Debug)]
pub struct Done {
    pub id: String,
    pub name: String,
    pub version: String,
}

/// A published version, checked against the signed list.
pub struct Package {
    pub done: Done,
    pub source: String,
    pub config: serde_json::Value,
    pub scripts: BTreeMap<String, String>,
    pub files: BTreeMap<String, String>,
    /// Pictures of the `elements` folder, name to SHA-256.
    pub elements: BTreeMap<String, String>,
}

pub const MAX_ELEMENTS: usize = 32;
pub const MAX_ELEMENT: usize = 512 * 1024;

/// The type of a picture a plugin may keep in `elements`, by its name.
pub fn element_type(name: &str) -> Option<&'static str> {
    [(".png", "image/png"), (".jpg", "image/jpeg"), (".jpeg", "image/jpeg"), (".webp", "image/webp"), (".gif", "image/gif")]
        .into_iter().find(|(ending, _)| plain(name, ending)).map(|(_, kind)| kind)
}

pub fn valid_id(id: &str) -> bool {
    (3..=40).contains(&id.len()) && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn plain(name: &str, extension: &str) -> bool {
    name.strip_suffix(extension)
        .is_some_and(|stem| !stem.is_empty() && stem.len() <= 60 && stem.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'))
}

fn hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// The signed list, or an error if the signature is not the marketplace's.
fn verify_index(bytes: &[u8], public_key: &str) -> Result<serde_json::Value, String> {
    let bad = |_| "The plugin list is not signed by VelocityRL.".to_string();
    let decode = |s: &str| base64::engine::general_purpose::STANDARD.decode(s);
    let signed: Signed = serde_json::from_slice(bytes).map_err(|e| format!("The plugin list is damaged: {e}"))?;
    let payload = decode(&signed.payload).map_err(|e| format!("The plugin list is damaged: {e}"))?;
    let signature = decode(&signed.signature).map_err(|e| format!("The plugin list is damaged: {e}"))?;
    let key = decode(public_key).map_err(|e| e.to_string())?;
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, key)
        .verify(&[CONTEXT, &payload].concat(), &signature)
        .map_err(bad)?;
    serde_json::from_slice(&payload).map_err(|e| format!("The plugin list is damaged: {e}"))
}

async fn get(client: &reqwest::Client, url: String, most: usize) -> Result<Vec<u8>, String> {
    let failed = |e: reqwest::Error| format!("Could not reach the marketplace: {e}");
    let response = client.get(url).send().await.map_err(failed)?;
    if response.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
        return Err("The server is busy. Try again in a minute.".into());
    }
    let bytes = response.error_for_status().map_err(failed)?.bytes().await.map_err(failed)?;
    if bytes.len() > most {
        return Err("The download is too big.".into());
    }
    Ok(bytes.to_vec())
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder().timeout(std::time::Duration::from_secs(60)).no_proxy().build().map_err(|e| e.to_string())
}

/// The package for `version` of `id`, or its newest, proven to be the reviewed one.
pub async fn package(id: &str, version: Option<&str>) -> Result<Package, String> {
    if !valid_id(id) {
        return Err("That isn't a plugin id.".into());
    }
    let client = client()?;
    let index = verify_index(&get(&client, format!("{API}/index"), 4 << 20).await?, PUBLIC_KEY)?;
    let plugin = index["plugins"].as_array().into_iter().flatten().find(|p| p["id"] == id)
        .ok_or("No published plugin has that id.")?;
    let found = plugin["versions"].as_array().into_iter().flatten()
        .find(|v| version.is_none_or(|wanted| v["version"] == wanted))
        .ok_or("That version isn't published.")?;
    let number = found["version"].as_str().filter(|v| v.len() <= 20 && v.chars().all(|c| c.is_ascii_digit() || c == '.'))
        .ok_or("The plugin list is damaged.")?;
    let bytes = get(&client, format!("{API}/{id}/versions/{number}/package"), 4 << 20).await?;
    if found["sha256"].as_str() != Some(hex(&bytes).as_str()) {
        return Err("The download does not match what was reviewed.".into());
    }
    let json: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| format!("The plugin is damaged: {e}"))?;
    if json["manifest"]["id"] != id || json["manifest"]["version"] != number {
        return Err("The download is a different plugin.".into());
    }
    let map = |key: &str| serde_json::from_value::<BTreeMap<String, String>>(json[key].clone()).unwrap_or_default();
    Ok(Package {
        done: Done { id: id.into(), name: json["manifest"]["name"].as_str().unwrap_or(id).into(), version: number.into() },
        source: json["source"].as_str().unwrap_or_default().into(),
        config: json["config"].clone(),
        scripts: map("scripts"),
        files: map("files"),
        elements: map("elements"),
    })
}

/// Lays the plugin out as a folder. Every file name comes from the package, so each is checked.
fn write(folder: &Path, package: &Package, menus: &[(String, Vec<u8>)], elements: &[(String, Vec<u8>)]) -> Result<(), String> {
    let failed = |e: std::io::Error| format!("Could not save the plugin: {e}");
    let mut config = package.config.clone();
    if !config.is_object() {
        return Err("The plugin has no settings file.".into());
    }
    if !package.source.is_empty() {
        let main = config["main"].as_str().unwrap_or("main.tas").to_string();
        if !plain(&main, ".tas") {
            return Err("The plugin names an unsafe file.".into());
        }
        config["main"] = main.as_str().into();
        std::fs::write(folder.join(main), &package.source).map_err(failed)?;
    }
    for (name, text) in &package.scripts {
        if !plain(name, ".js") && !plain(name, ".html") {
            return Err("The plugin names an unsafe file.".into());
        }
        std::fs::write(folder.join(name), text).map_err(failed)?;
    }
    for (path, bytes) in menus {
        let name = path.strip_prefix("gfx/").unwrap_or(path);
        if !plain(name, ".gfx") {
            return Err("The plugin names an unsafe file.".into());
        }
        if path.starts_with("gfx/") {
            std::fs::create_dir_all(folder.join("gfx")).map_err(failed)?;
        }
        std::fs::write(folder.join(path), bytes).map_err(failed)?;
    }
    for (name, bytes) in elements {
        if element_type(name).is_none() {
            return Err("The plugin names an unsafe file.".into());
        }
        std::fs::create_dir_all(folder.join("elements")).map_err(failed)?;
        std::fs::write(folder.join("elements").join(name), bytes).map_err(failed)?;
    }
    // The compiler wants the id to be the folder's name. The author's own id stays
    // as `asks_as`, for code that asks the app for its settings by that name.
    let id = package.done.id.as_str();
    if config["id"].as_str() != Some(id) {
        if config["id"].is_string() {
            config["asks_as"] = config["id"].take();
        }
        config["id"] = id.into();
    }
    let json = serde_json::to_vec_pretty(&config).map_err(|e| e.to_string())?;
    std::fs::write(folder.join("plugin.json"), json).map_err(failed)
}

/// Downloads the newest reviewed version of `id` into `plugins/<id>`.
pub async fn install(plugins: &Path, id: &str) -> Result<Done, String> {
    let package = package(id, None).await?;
    let client = client()?;
    let mut menus = Vec::new();
    for (path, sha) in &package.files {
        if sha.len() != 64 || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err("The plugin is damaged.".into());
        }
        let bytes = get(&client, format!("{API}/files/{sha}"), 10 << 20).await?;
        if hex(&bytes) != *sha {
            return Err("A menu file does not match what was reviewed.".into());
        }
        menus.push((path.clone(), bytes));
    }
    if package.elements.len() > MAX_ELEMENTS {
        return Err("The plugin has too many pictures.".into());
    }
    let mut elements = Vec::new();
    for (name, sha) in &package.elements {
        if sha.len() != 64 || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err("The plugin is damaged.".into());
        }
        let bytes = get(&client, format!("{API}/files/{sha}"), MAX_ELEMENT).await?;
        if hex(&bytes) != *sha {
            return Err("A picture does not match what was reviewed.".into());
        }
        elements.push((name.clone(), bytes));
    }
    // Built beside the old copy and swapped in, so a failed download changes nothing.
    let fresh = plugins.join(format!(".{id}.new"));
    let _ = std::fs::remove_dir_all(&fresh);
    std::fs::create_dir_all(&fresh).map_err(|e| e.to_string())?;
    let target = plugins.join(id);
    let done = write(&fresh, &package, &menus, &elements).and_then(|()| {
        if target.exists() {
            std::fs::remove_dir_all(&target).map_err(|e| format!("Could not replace the old version: {e}"))?;
        }
        std::fs::rename(&fresh, &target).map_err(|e| format!("Could not save the plugin: {e}"))
    });
    let _ = std::fs::remove_dir_all(&fresh);
    done.map(|()| package.done)
}

const SITE_ORIGIN: &str = "https://velocityrl.tech";
/// The website posts here, so installing into an open app needs no second launch (and no UAC prompt).
const SITE_PORT: u16 = 15761;

/// The id in a `velocityrl://install/<id>` link, used when the app was closed.
pub fn link_id(arg: &str) -> Option<&str> {
    let id = arg.strip_prefix("velocityrl://install/")?.trim_end_matches('/');
    valid_id(id).then_some(id)
}

/// What a request gets before anything is installed: its refusal, or the id to install.
/// Browsers set Origin themselves, so no other website can ask.
fn asked<'a>(method: &hyper::Method, path: &str, origin: Option<&str>, query: &'a str) -> Result<&'a str, u16> {
    // The link opener is not a browser and sends no Origin; a web page always does.
    if path == "/link" {
        if origin.is_some() {
            return Err(403);
        }
        if method != hyper::Method::POST {
            return Err(405);
        }
        return query.strip_prefix("u=").filter(|link| link.starts_with("velocityrl://")).ok_or(400);
    }
    if origin != Some(SITE_ORIGIN) {
        return Err(403);
    }
    if path != "/install" {
        return Err(404);
    }
    if method == hyper::Method::OPTIONS {
        return Err(204);
    }
    if method != hyper::Method::POST {
        return Err(405);
    }
    query.strip_prefix("id=").filter(|id| valid_id(id)).ok_or(400)
}

async fn answer(request: hyper::Request<hyper::body::Incoming>) -> Result<hyper::Response<http_body_util::Full<hyper::body::Bytes>>, std::convert::Infallible> {
    let origin = request.headers().get(hyper::header::ORIGIN).and_then(|o| o.to_str().ok());
    let (status, body) = match asked(request.method(), request.uri().path(), origin, request.uri().query().unwrap_or_default()) {
        Err(status) => (status, String::new()),
        Ok(link) if request.uri().path() == "/link" => (if crate::take_link(link) { 200 } else { 503 }, String::new()),
        Ok(id) => match crate::plugins::install_from_site(id).await {
            Ok(done) => (200, serde_json::json!({ "installed": done.name, "version": done.version }).to_string()),
            Err(e) => {
                crate::applog::event(&format!("plugin install from the website failed: {e}"));
                (400, serde_json::json!({ "error": e }).to_string())
            }
        },
    };
    Ok(hyper::Response::builder()
        .status(status)
        .header("Content-Type", "application/json")
        .header("Cache-Control", "no-store")
        .header("Access-Control-Allow-Origin", SITE_ORIGIN)
        .header("Access-Control-Allow-Methods", "POST")
        .header("Access-Control-Allow-Private-Network", "true")
        .body(http_body_util::Full::new(body.into()))
        .unwrap_or_default())
}

/// Makes `velocityrl://` links open this program.
#[cfg(windows)]
pub fn register_links() {
    use std::os::windows::process::CommandExt;
    let Ok(exe) = std::env::current_exe() else { return };
    let root = r"HKCU\Software\Classes\velocityrl";
    // Through the opener an open app is reached without asking for admin rights.
    let open = match write_opener() {
        Some(opener) => format!("\"{}\" \"{}\" \"%1\"", opener.display(), exe.display()),
        None => format!("\"{}\" \"%1\"", exe.display()),
    };
    let command = format!(r"{root}\shell\open\command");
    for args in [
        vec!["add", root, "/ve", "/d", "URL:VelocityRL", "/f"],
        vec!["add", root, "/v", "URL Protocol", "/d", "", "/f"],
        vec!["add", &command, "/ve", "/d", &open, "/f"],
    ] {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("reg").args(args).creation_flags(CREATE_NO_WINDOW).status();
    }
}

#[cfg(windows)]
fn write_opener() -> Option<std::path::PathBuf> {
    const OPENER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/velocityrl-link.exe"));
    let folder = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("com.velocityrl.app");
    let path = folder.join("velocityrl-link.exe");
    if std::fs::read(&path).is_ok_and(|now| now == OPENER) {
        return Some(path);
    }
    std::fs::create_dir_all(&folder).ok()?;
    std::fs::write(&path, OPENER).ok()?;
    Some(path)
}

/// Installs what a `velocityrl://install/<id>` argument asks for.
pub fn open_link(arg: &str) {
    let Some(id) = link_id(arg).map(str::to_string) else { return };
    tauri::async_runtime::spawn(async move {
        if let Err(e) = crate::plugins::install_from_site(&id).await {
            crate::applog::event(&format!("plugin install from a link failed: {e}"));
        }
    });
}

pub async fn listen_for_site() {
    let listener = match tokio::net::TcpListener::bind(("127.0.0.1", SITE_PORT)).await {
        Ok(listener) => listener,
        Err(e) => return crate::applog::event(&format!("plugin installs from the website are off: {e}")),
    };
    while let Ok((stream, _)) = listener.accept().await {
        tokio::spawn(async move {
            let io = hyper_util::rt::TokioIo::new(stream);
            let _ = hyper::server::conn::http1::Builder::new().serve_connection(io, hyper::service::service_fn(answer)).await;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::KeyPair;

    fn signed(key: &ring::signature::Ed25519KeyPair, payload: &[u8], context: &[u8]) -> Vec<u8> {
        let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
        serde_json::to_vec(&serde_json::json!({ "payload": b64(payload), "signature": b64(key.sign(&[context, payload].concat()).as_ref()) })).unwrap()
    }

    #[test]
    fn only_the_marketplace_key_is_believed() {
        let pair = |seed: u8| ring::signature::Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).unwrap();
        let ours = base64::engine::general_purpose::STANDARD.encode(pair(1).public_key().as_ref());
        assert!(verify_index(&signed(&pair(1), b"{\"plugins\":[]}", CONTEXT), &ours).is_ok());
        assert!(verify_index(&signed(&pair(2), b"{}", CONTEXT), &ours).is_err());
        assert!(verify_index(&signed(&pair(1), b"{}", b"something else"), &ours).is_err());
    }

    #[test]
    fn a_package_cannot_write_outside_its_folder() {
        let dir = std::env::temp_dir().join(format!("vrl-install-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut package = Package {
            done: Done { id: "abc".into(), name: "A".into(), version: "1.0.0".into() },
            source: "function A.B {}".into(),
            config: serde_json::json!({ "name": "A" }),
            scripts: BTreeMap::new(),
            files: BTreeMap::new(),
            elements: BTreeMap::new(),
        };
        assert!(write(&dir, &package, &[("gfx/menu.gfx".into(), b"GFX".to_vec())], &[("a.png".into(), b"PNG".to_vec())]).is_ok());
        assert!(dir.join("main.tas").is_file() && dir.join("gfx/menu.gfx").is_file() && dir.join("elements/a.png").is_file());
        assert!(write(&dir, &package, &[], &[("../a.png".into(), Vec::new())]).is_err());
        assert!(write(&dir, &package, &[], &[("a.exe".into(), Vec::new())]).is_err());
        package.config = serde_json::json!({ "id": "mine", "name": "A" });
        assert!(write(&dir, &package, &[], &[]).is_ok());
        let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("plugin.json")).unwrap()).unwrap();
        assert_eq!((saved["id"].as_str(), saved["asks_as"].as_str()), (Some("abc"), Some("mine")));
        assert!(write(&dir, &package, &[("../out.gfx".into(), Vec::new())], &[]).is_err());
        package.config = serde_json::json!({ "main": "..\\out.tas" });
        assert!(write(&dir, &package, &[], &[]).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_the_website_can_ask() {
        let post = hyper::Method::POST;
        assert_eq!(asked(&post, "/install", Some(SITE_ORIGIN), "id=abc-1"), Ok("abc-1"));
        assert_eq!(asked(&post, "/install", Some("https://evil.example"), "id=abc-1"), Err(403));
        assert_eq!(asked(&post, "/install", None, "id=abc-1"), Err(403));
        assert_eq!(asked(&hyper::Method::GET, "/install", Some(SITE_ORIGIN), "id=abc-1"), Err(405));
        assert_eq!(asked(&post, "/install", Some(SITE_ORIGIN), "id=../x"), Err(400));
        assert_eq!(asked(&post, "/link", None, "u=velocityrl://auth?steam_id=1&x=2"), Ok("velocityrl://auth?steam_id=1&x=2"));
        assert_eq!(asked(&post, "/link", Some(SITE_ORIGIN), "u=velocityrl://install/abc-1"), Err(403));
        assert_eq!(asked(&post, "/link", Some("null"), "u=velocityrl://install/abc-1"), Err(403));
        assert_eq!(asked(&post, "/link", None, "u=https://evil.example"), Err(400));
        assert_eq!(link_id("velocityrl://install/abc-1/"), Some("abc-1"));
        assert_eq!(link_id("velocityrl://install/../x"), None);
    }

    #[test]
    fn the_built_in_key_is_a_key() {
        assert_eq!(base64::engine::general_purpose::STANDARD.decode(PUBLIC_KEY).unwrap().len(), 32);
    }

    #[test]
    fn ids_are_plain() {
        assert!(valid_id("impulse-setups-5b083547"));
        assert!(!valid_id("../x") && !valid_id("a") && !valid_id("A-B"));
    }
}
