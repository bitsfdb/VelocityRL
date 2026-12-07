/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 * 
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! cargo run --example map_scan -- <Arena_P.upk>
//! Prints the level's actors, sublevels and the field/scenery split.

use app_lib::upk::mapscan::{self, Part};

fn main() {
    let path = std::env::args().nth(1).expect("map path");
    let keys = app_lib::upk::crypto::load_keys(include_str!("../resources/keys.txt"));
    let pkg = app_lib::upk::package::Package::open(&std::fs::read(&path).unwrap(), &keys).expect("open");
    let actors = mapscan::level_actors(&pkg).expect("actors");
    println!("actors: {}", actors.refs.len());
    for s in mapscan::streaming_levels(&pkg, &actors) {
        let name = s.package.unwrap_or_default();
        println!("  sublevel {:<40} {:<12} {}", name, mapscan::sublevel_kind(&name), if s.always_loaded { "always" } else { "" });
    }
    let meshes = mapscan::meshes(&pkg, &actors);
    let (mut field, mut scenery, mut unknown) = (Vec::new(), Vec::new(), 0);
    for m in &meshes {
        if !m.known {
            unknown += 1;
        }
        match mapscan::classify(m, false) {
            Part::Field => field.push(m),
            Part::Scenery => scenery.push(m),
        }
    }
    println!("meshes: {} (field {}, scenery {}, bounds unknown {})", meshes.len(), field.len(), scenery.len(), unknown);
    let mut names = |list: &Vec<&mapscan::MeshPlacement>| {
        let mut c: std::collections::BTreeMap<&str, usize> = Default::default();
        for m in list {
            *c.entry(m.mesh.as_str()).or_default() += 1;
        }
        let mut v: Vec<_> = c.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1));
        v.into_iter().take(12).map(|(n, k)| format!("{n} x{k}")).collect::<Vec<_>>().join(", ")
    };
    println!("field:   {}", names(&field));
    println!("scenery: {}", names(&scenery));
}
