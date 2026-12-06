//! Custom ball and car decal images.
//!
//! The app stores each image as a 1024x1024 PNG and serves it on the local
//! proxy (`/rlim/ball/<hash>.png`, `/rlim/decal/<hash>-<mode>.png`). The game
//! hooks download it with the game's own image downloader and put it on the
//! ball / your car's body material. The hash is sent as a setting
//! (`RLIM.BallImg.v1`, `RLIM.DecalImg.v1`) so a new image means a new URL.

use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::PathBuf;

const SIZE: u32 = 1024;

#[derive(Clone, Copy)]
pub enum Kind {
    Ball,
    Decal,
}

impl Kind {
    fn parse(kind: &str) -> Result<Self, String> {
        match kind {
            "ball" => Ok(Kind::Ball),
            "decal" => Ok(Kind::Decal),
            other => Err(format!("Unknown image kind {other:?}")),
        }
    }
    fn file(self) -> &'static str {
        match self {
            Kind::Ball => "ball.png",
            Kind::Decal => "decal.png",
        }
    }
    fn key(self) -> &'static str {
        match self {
            Kind::Ball => "RLIM.BallImg.v1",
            Kind::Decal => "RLIM.DecalImg.v1",
        }
    }
}

fn dir() -> PathBuf {
    crate::psynet::config_dir().join("custom_images")
}

/// Decode any PNG/JPEG/WebP, stretch it to SIZE x SIZE and encode as PNG.
fn normalize(raw: &[u8]) -> Result<Vec<u8>, String> {
    let img = image::load_from_memory(raw).map_err(|e| format!("Could not read the image: {e}"))?;
    let img = img.resize_exact(SIZE, SIZE, image::imageops::FilterType::Lanczos3).to_rgba8();
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| format!("Could not encode the image: {e}"))?;
    Ok(out.into_inner())
}

fn decode_source(source: &str) -> Result<Vec<u8>, String> {
    let src = source.trim();
    if src.starts_with("data:") {
        let comma = src.find(',').ok_or("Invalid data URL")?;
        return base64::Engine::decode(&base64::engine::general_purpose::STANDARD, &src[comma + 1..])
            .map_err(|e| format!("Base64 decode failed: {e}"));
    }
    std::fs::read(src).map_err(|e| format!("Could not read {src}: {e}"))
}

/// The PNG the proxy serves for a `/rlim/ball/...` or `/rlim/decal/...` request.
pub fn served_png(path: &str) -> Option<Vec<u8>> {
    let kind = if path.starts_with("/rlim/ball/") {
        Kind::Ball
    } else if path.starts_with("/rlim/decal/") {
        Kind::Decal
    } else {
        return None;
    };
    std::fs::read(dir().join(kind.file())).ok()
}

#[tauri::command]
pub fn set_custom_image(kind: String, source: String) -> Result<BTreeMap<String, String>, String> {
    let kind = Kind::parse(&kind)?;
    let png = normalize(&decode_source(&source)?)?;
    std::fs::create_dir_all(dir()).map_err(|e| format!("Could not create {}: {e}", dir().display()))?;
    std::fs::write(dir().join(kind.file()), &png).map_err(|e| format!("Could not save the image: {e}"))?;
    let hash: String = Sha256::digest(&png).iter().take(6).map(|b| format!("{b:02x}")).collect();
    let mut changes = BTreeMap::new();
    changes.insert(kind.key().to_string(), hash);
    crate::rlim_cfg::save(&changes)
}

#[tauri::command]
pub fn clear_custom_image(kind: String) -> Result<BTreeMap<String, String>, String> {
    let kind = Kind::parse(&kind)?;
    let _ = std::fs::remove_file(dir().join(kind.file()));
    let mut changes = BTreeMap::new();
    changes.insert(kind.key().to_string(), String::new());
    crate::rlim_cfg::save(&changes)
}

/// Data URLs of the saved images, for the previews in the app.
#[tauri::command]
pub fn get_custom_images() -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for (name, kind) in [("ball", Kind::Ball), ("decal", Kind::Decal)] {
        if let Ok(png) = std::fs::read(dir().join(kind.file())) {
            let b64 = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &png);
            out.insert(name.to_string(), format!("data:image/png;base64,{b64}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_to_square_png() {
        let mut src = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgba8(300, 120).write_to(&mut src, image::ImageFormat::Png).unwrap();
        let png = normalize(&src.into_inner()).unwrap();
        let img = image::load_from_memory(&png).unwrap();
        assert_eq!((img.width(), img.height()), (SIZE, SIZE));
    }

    #[test]
    fn serves_only_known_paths() {
        assert!(served_png("/rlim/other/x.png").is_none());
    }
}
