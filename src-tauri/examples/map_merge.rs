/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 * 
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! cargo run --example map_merge -- <CookedPCConsole> <CoreArena> <SceneryArena> <out_dir>
//! Builds the merged core package and the scenery package into out_dir.

use app_lib::upk::{crypto, mapmerge};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let cooked = std::path::Path::new(&a[1]);
    let (core, scenery, out) = (&a[2], &a[3], std::path::Path::new(&a[4]));
    let keys = crypto::load_keys(include_str!("../resources/keys.txt"));
    let a_bytes = std::fs::read(cooked.join(format!("{scenery}.upk"))).unwrap();
    let b_bytes = std::fs::read(cooked.join(format!("{core}.upk"))).unwrap();
    let scene = mapmerge::build_scene(&a_bytes, &keys).expect("scene");
    let scene_name = format!("vrl_scene_{}", scenery.to_ascii_lowercase());
    let ground = mapmerge::has_ground(&a_bytes, &keys);
    let core_info = mapmerge::build_core(&b_bytes, &keys, &scene, &scene_name, ground).expect("core");
    std::fs::write(out.join(format!("{scene_name}.upk")), &scene.bytes).unwrap();
    std::fs::write(out.join(format!("{core}.upk")), &core_info.bytes).unwrap();
    println!(
        "scene: kept {} meshes/actors, sky={}, fog={}, A sublevels {:?}\ncore: hid {}, sublevels {:?}",
        scene.kept, scene.has_sky, scene.has_fog, scene.sublevels, core_info.hidden, core_info.sublevels
    );
}
