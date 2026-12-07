/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 * 
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! cargo run --example boost_build -- <GFX_Hud_SF.upk> <out.upk> BG=<png> FL=<png> TP=<png> GL=<png>
//! Builds the boost meter override package from pack images.

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let stock = std::fs::read(&a[1]).expect("read stock");
    let images = a[3..]
        .iter()
        .filter_map(|s| s.split_once('='))
        .map(|(k, v)| (k.to_string(), std::path::PathBuf::from(v)))
        .collect();
    let out = app_lib::boost_file::build(&stock, &images).expect("build");
    std::fs::write(&a[2], &out).expect("write");
    println!("ok: {} -> {} bytes", stock.len(), out.len());
}
