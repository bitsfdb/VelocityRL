/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 * 
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */

use std::path::Path;
use std::process::Command;

fn git(root: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

fn compute_build(root: &Path) -> (String, String) {
    let env_num = std::env::var("VRL_BUILD_NUMBER").ok().filter(|s| !s.is_empty());
    let env_hash = std::env::var("VRL_BUILD_HASH").ok().filter(|s| !s.is_empty());

    let number = env_num.unwrap_or_else(|| {
        git(root, &["rev-list", "--count", "HEAD"]).unwrap_or_else(|| "0".to_string())
    });
    let hash = env_hash.unwrap_or_else(|| {
        git(root, &["rev-parse", "--short=7", "HEAD"]).unwrap_or_else(|| "dev".to_string())
    });
    (number, hash)
}

/// The small program `velocityrl://` links run (see link/opener.rs).
fn build_opener() {
    println!("cargo:rerun-if-changed=link/opener.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let var = |name: &str| std::env::var(name).expect(name);
    let done = Command::new(var("RUSTC"))
        .args(["--edition", "2021", "--crate-name", "velocityrl_link", "--target", &var("TARGET")])
        .args(["-C", "opt-level=z", "-C", "strip=symbols", "-C", "panic=abort", "-C", "target-feature=+crt-static"])
        .arg("link/opener.rs")
        .arg("-o")
        .arg(Path::new(&var("OUT_DIR")).join("velocityrl-link.exe"))
        .status()
        .expect("failed to run rustc for the link opener");
    assert!(done.success(), "the link opener did not compile");
}

fn main() {
    build_opener();
    println!("cargo:rerun-if-changed=windows/app.manifest");
    println!("cargo:rerun-if-changed=../ui");
    println!("cargo:rerun-if-changed=tauri.conf.json");
    println!("cargo:rerun-if-changed=capabilities");
    println!("cargo:rerun-if-env-changed=VRL_BUILD_NUMBER");
    println!("cargo:rerun-if-env-changed=VRL_BUILD_HASH");
    println!("cargo:rerun-if-env-changed=VRL_BUILD_ID");
    println!("cargo:rerun-if-env-changed=VRL_BUILD_SECRET");

    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest.parent().unwrap_or(manifest);
    if repo_root.join(".git").exists() {
        println!("cargo:rerun-if-changed=../.git/HEAD");
        println!("cargo:rerun-if-changed=../.git/refs/heads");
    }

    let (_git_num, hash) = compute_build(repo_root);
    let build_id = std::env::var("VRL_BUILD_ID")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "-659612010".to_string());

    let number = std::env::var("VRL_BUILD_NUMBER")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| build_id.clone());

    if let Ok(sec) = std::env::var("VRL_BUILD_SECRET") {
        if !sec.is_empty() {
            println!("cargo:rustc-env=VRL_BUILD_SECRET={sec}");
        }
    }

    println!("cargo:rustc-env=VRL_BUILD_NUMBER={number}");
    println!("cargo:rustc-env=VRL_BUILD_HASH={hash}");
    println!("cargo:rustc-env=VRL_BUILD_ID={build_id}");

    // Embed the manifest for tests too; tauri-build only links it into bins.
    let windows = tauri_build::WindowsAttributes::new_without_app_manifest();
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os == "windows" && target_env == "msvc" {
        let app_manifest = manifest.join("windows").join("app.manifest");
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg=/MANIFESTUAC:NO");
        println!(
            "cargo:rustc-link-arg=/MANIFESTINPUT:{}",
            app_manifest.display()
        );
    }
    let attrs = tauri_build::Attributes::new().windows_attributes(windows);
    tauri_build::try_build(attrs).expect("failed to run tauri build script");
}
