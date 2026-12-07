/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 * 
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! cargo run --example package_roundtrip -- <in.upk> <out.upk>
//! Opens a package, writes it back unchanged, then reopens the result and
//! checks every table and export body against the original.

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let keys = app_lib::upk::crypto::load_keys(include_str!("../resources/keys.txt"));
    let src = std::fs::read(&args[1]).expect("read input");
    let a = app_lib::upk::package::Package::open(&src, &keys).expect("open input");
    let out = a.write().expect("write");
    std::fs::write(&args[2], &out).expect("write output");
    let b = app_lib::upk::package::Package::open(&out, &keys).expect("reopen output");
    assert_eq!(a.names.len(), b.names.len());
    assert!(a.names.iter().zip(&b.names).all(|(x, y)| x.text == y.text));
    assert_eq!(a.imports.len(), b.imports.len());
    assert_eq!(a.exports.len(), b.exports.len());
    for (i, (x, y)) in a.exports.iter().zip(&b.exports).enumerate() {
        assert_eq!(x.data, y.data, "export {i} data");
        assert_eq!((x.class, x.outer, x.name, x.archetype), (y.class, y.outer, y.name, y.archetype), "export {i} header");
    }
    println!("ok: {} names, {} imports, {} exports, {} -> {} bytes", a.names.len(), a.imports.len(), a.exports.len(), src.len(), out.len());
}
