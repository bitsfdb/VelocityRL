/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 * 
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! cargo run --example boost_preview -- <CookedPCConsole> <out_dir>
//! Writes original.png and ice.png previews of the boost meter.

use base64::Engine;

fn save(url: &str, path: std::path::PathBuf) {
    let b64 = url.split_once(',').unwrap().1;
    std::fs::write(path, base64::engine::general_purpose::STANDARD.decode(b64).unwrap()).unwrap();
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    app_lib::boost_file::set_game_dir(std::path::Path::new(&a[1]));
    let out = std::path::PathBuf::from(&a[2]);
    save(&app_lib::boost_file::boost_preview(None).unwrap(), out.join("original.png"));
    let ice: app_lib::boost_file::BoostStyle = serde_json::from_str(
        r##"{"fill_a":"#9ff3ff","fill_b":"#2f7bff","lines":"#bfe9ff","bg":"#0b1626","bg_alpha":100,"image_alpha":100}"##,
    )
    .unwrap();
    save(&app_lib::boost_file::boost_preview(Some(ice)).unwrap(), out.join("ice.png"));
    println!("ok");
}
