/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 * 
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! cargo run --example retarget_check -- <source.upk> <target.upk> <out.upk>
//! Writes the source level under the target's key and GUID, then checks the
//! result decrypts only with the target's key.

use app_lib::upk::{crypto, package::Package};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let keys = crypto::load_keys(include_str!("../resources/keys.txt"));
    let target = Package::open(&std::fs::read(&a[2]).unwrap(), &keys).expect("target");
    let source = std::fs::read(&a[1]).unwrap();
    let src_key = Package::open(&source, &keys).expect("source").key();
    let mut pkg = Package::open(&source, &keys).unwrap();
    pkg.set_key(target.key());
    pkg.set_guid(target.guid());
    let out = pkg.write().unwrap();
    std::fs::write(&a[3], &out).unwrap();
    let back = Package::open(&out, &[target.key()]).expect("decrypts with the target key");
    assert_eq!(back.guid(), target.guid());
    assert_eq!(back.exports.len(), pkg.exports.len());
    println!("ok: keys differ={} exports={} guid matches target", src_key != target.key(), back.exports.len());
    if src_key != target.key() {
        assert!(Package::open(&out, &[src_key]).is_err(), "must not decrypt with the source key");
    }
}
