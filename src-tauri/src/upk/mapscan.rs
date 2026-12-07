/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 *
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! Reading arena packages: tagged properties, the persistent level's actors,
//! streaming sublevels, and every static mesh's world bounds, classified as
//! field (the playable core: pitch, walls, goals, stadium shell) or scenery
//! (everything around it) against the standard field volume.

use super::package::{Export, Package};
use std::collections::BTreeMap;

/// Standard Rocket League field in game units: side walls at +-4096, goal
/// backs at +-6000, ceiling near 2044.
pub const FIELD_X: f32 = 4096.0;
pub const FIELD_Y: f32 = 6000.0;
pub const FIELD_Z0: f32 = -60.0;
pub const FIELD_Z1: f32 = 2100.0;

#[derive(Clone, Debug)]
pub struct Prop {
    pub type_: String,
    /// Struct name for StructProperty, enum name for ByteProperty.
    pub extra: Option<String>,
    /// Offset of the value inside the export's data.
    pub at: usize,
    pub size: usize,
    pub int: Option<i32>,
    pub float: Option<f32>,
    pub name: Option<String>,
    pub bool_: Option<bool>,
    /// Element count for ArrayProperty.
    pub count: Option<i32>,
}

pub struct Props {
    pub map: BTreeMap<String, Prop>,
    /// Offset just past the terminating "None" tag, if the chain was read.
    pub end: Option<usize>,
}

fn i32_at(d: &[u8], o: usize) -> Option<i32> {
    d.get(o..o + 4).map(|b| i32::from_le_bytes(b.try_into().unwrap()))
}
fn f32_at(d: &[u8], o: usize) -> Option<f32> {
    d.get(o..o + 4).map(|b| f32::from_le_bytes(b.try_into().unwrap()))
}

fn name_of(pkg: &Package, idx: i32) -> Option<&str> {
    pkg.names.get(usize::try_from(idx).ok()?).map(|n| n.text.as_str())
}

/// Does a property chain starting at `o` reach "None" inside the data?
fn chain_ok(pkg: &Package, d: &[u8], mut o: usize) -> bool {
    for _ in 0..2048 {
        let (Some(n), Some(num)) = (i32_at(d, o), i32_at(d, o + 4)) else { return false };
        let Some(name) = name_of(pkg, n) else { return false };
        if num < 0 {
            return false;
        }
        if name == "None" {
            return true;
        }
        let (Some(t), Some(size)) = (i32_at(d, o + 8), i32_at(d, o + 16)) else { return false };
        let Some(t) = name_of(pkg, t) else { return false };
        if !t.ends_with("Property") || size < 0 || o + 24 > d.len() {
            return false;
        }
        o += 24;
        if t == "BoolProperty" {
            o += 1;
            continue;
        }
        if t == "StructProperty" || t == "ByteProperty" {
            o += 8;
        }
        o += size as usize;
    }
    false
}

/// Properties start after the net index (4), component data (8/16) or the
/// script state of scripted actors; only a start whose chain reads to "None"
/// counts.
fn prop_start(pkg: &Package, d: &[u8]) -> Option<usize> {
    [4usize, 8, 16, 26, 22, 30].into_iter().find(|&s| chain_ok(pkg, d, s))
}

pub fn props(pkg: &Package, e: &Export) -> Props {
    let d = &e.data;
    let mut map = BTreeMap::new();
    let Some(mut o) = prop_start(pkg, d) else { return Props { map, end: None } };
    for _ in 0..512 {
        let Some(name) = i32_at(d, o).and_then(|i| name_of(pkg, i)) else { break };
        if name == "None" {
            return Props { map, end: Some(o + 8) };
        }
        let type_ = i32_at(d, o + 8).and_then(|i| name_of(pkg, i)).unwrap_or("").to_string();
        let size = i32_at(d, o + 16).unwrap_or(0).max(0) as usize;
        let idx = i32_at(d, o + 20).unwrap_or(0);
        o += 24;
        let key = if idx != 0 { format!("{name}[{idx}]") } else { name.to_string() };
        if type_ == "BoolProperty" {
            let v = d.get(o).copied().unwrap_or(0) != 0;
            map.insert(key, Prop { type_, extra: None, at: o, size: 1, int: None, float: None, name: None, bool_: Some(v), count: None });
            o += 1;
            continue;
        }
        let mut extra = None;
        if type_ == "StructProperty" || type_ == "ByteProperty" {
            extra = i32_at(d, o).and_then(|i| name_of(pkg, i)).map(str::to_string);
            o += 8;
        }
        let mut p = Prop { type_: type_.clone(), extra, at: o, size, int: None, float: None, name: None, bool_: None, count: None };
        match type_.as_str() {
            "IntProperty" | "ObjectProperty" => p.int = i32_at(d, o),
            "FloatProperty" => p.float = f32_at(d, o),
            "NameProperty" => p.name = i32_at(d, o).and_then(|i| name_of(pkg, i)).map(str::to_string),
            "ByteProperty" if size == 8 => p.name = i32_at(d, o).and_then(|i| name_of(pkg, i)).map(str::to_string),
            "ArrayProperty" => p.count = i32_at(d, o),
            _ => {}
        }
        map.insert(key, p);
        o += size;
    }
    Props { map, end: None }
}

pub fn export(pkg: &Package, r: i32) -> Option<&Export> {
    if r > 0 { pkg.exports.get(r as usize - 1) } else { None }
}

pub fn class_of(pkg: &Package, e: &Export) -> String {
    pkg.class_name(e.class)
}

/// Object references stored in an ArrayProperty of ints/objects.
pub fn array_refs(e: &Export, p: &Prop) -> Vec<i32> {
    let n = p.count.unwrap_or(0).clamp(0, 200_000) as usize;
    (0..n).filter_map(|i| i32_at(&e.data, p.at + 4 + i * 4)).collect()
}

pub struct LevelActors {
    pub level: usize,
    /// Offset of the Actors count inside the PersistentLevel export's data.
    pub actors_at: usize,
    pub refs: Vec<i32>,
}

/// The PersistentLevel's Actors array (TTransArray: owner ref, then TArray).
pub fn level_actors(pkg: &Package) -> Result<LevelActors, String> {
    let level = pkg
        .exports
        .iter()
        .position(|e| pkg.class_name(e.class) == "Level" && pkg.name(e.name) == "PersistentLevel")
        .ok_or("PersistentLevel not found")?;
    let e = &pkg.exports[level];
    let end = props(pkg, e).end.ok_or("level properties not read")?;
    let actors_at = end + 4;
    let n = i32_at(&e.data, actors_at).ok_or("level data too short")?;
    if !(1..=200_000).contains(&n) {
        return Err(format!("implausible actor count {n}"));
    }
    let refs = (0..n as usize).filter_map(|i| i32_at(&e.data, actors_at + 4 + i * 4)).collect();
    Ok(LevelActors { level, actors_at, refs })
}

#[derive(Clone, Debug)]
pub struct Streaming {
    pub class: String,
    pub package: Option<String>,
    pub always_loaded: bool,
}

/// Streaming sublevels listed in WorldInfo (the first actor of the level).
pub fn streaming_levels(pkg: &Package, actors: &LevelActors) -> Vec<Streaming> {
    let Some(wi) = actors.refs.first().and_then(|&r| export(pkg, r)) else { return Vec::new() };
    if class_of(pkg, wi) != "WorldInfo" {
        return Vec::new();
    }
    let p = props(pkg, wi);
    let Some(sl) = p.map.get("StreamingLevels") else { return Vec::new() };
    array_refs(wi, sl)
        .into_iter()
        .filter_map(|r| export(pkg, r))
        .map(|e| {
            let class = class_of(pkg, e);
            Streaming {
                package: props(pkg, e).map.get("PackageName").and_then(|p| p.name.clone()),
                always_loaded: class == "LevelStreamingAlwaysLoaded",
                class,
            }
        })
        .collect()
}

/// Sublevel role from its package name.
pub fn sublevel_kind(package: &str) -> &'static str {
    let s = package.to_ascii_lowercase();
    if s.ends_with("_field") || s.ends_with("_cage") || s.contains("grass") {
        "field"
    } else if s.contains("_art_") || s.ends_with("_art") {
        "mixed"
    } else if s.contains("sfx") || s.contains("audio") {
        "audio"
    } else if s.contains("light") {
        "light"
    } else if s.ends_with("_sky") {
        "sky"
    } else {
        "scenery"
    }
}

type Mat3 = [[f32; 3]; 3];

#[derive(Clone, Copy, Debug)]
pub struct Xform {
    pub l: [f32; 3],
    pub r: Option<Mat3>,
    pub s: [f32; 3],
}

const IDENTITY: Xform = Xform { l: [0.0; 3], r: None, s: [1.0; 3] };

/// Rotation matrix of a Rotator (Pitch, Yaw, Roll in 1/65536 turns).
fn rot_matrix(r: [i32; 3]) -> Option<Mat3> {
    if r == [0, 0, 0] {
        return None;
    }
    let t = |v: i32| v as f32 * std::f32::consts::TAU / 65536.0;
    let (sp, cp) = t(r[0]).sin_cos();
    let (sy, cy) = t(r[1]).sin_cos();
    let (sr, cr) = t(r[2]).sin_cos();
    Some([
        [cp * cy, cp * sy, sp],
        [sr * sp * cy - cr * sy, sr * sp * sy + cr * cy, -sr * cp],
        [-(cr * sp * cy + sr * sy), cy * sr - cr * sp * sy, cr * cp],
    ])
}

fn apply(x: &Xform, v: [f32; 3]) -> [f32; 3] {
    let w = [v[0] * x.s[0], v[1] * x.s[1], v[2] * x.s[2]];
    let w = match x.r {
        Some(m) => [0, 1, 2].map(|j| w[0] * m[0][j] + w[1] * m[1][j] + w[2] * m[2][j]),
        None => w,
    };
    [w[0] + x.l[0], w[1] + x.l[1], w[2] + x.l[2]]
}

fn vec3(e: &Export, p: Option<&Prop>) -> Option<[f32; 3]> {
    let p = p.filter(|p| p.type_ == "StructProperty" && p.size == 12)?;
    Some([f32_at(&e.data, p.at)?, f32_at(&e.data, p.at + 4)?, f32_at(&e.data, p.at + 8)?])
}
fn rot3(e: &Export, p: Option<&Prop>) -> Option<[i32; 3]> {
    let p = p.filter(|p| p.type_ == "StructProperty" && p.size == 12)?;
    Some([i32_at(&e.data, p.at)?, i32_at(&e.data, p.at + 4)?, i32_at(&e.data, p.at + 8)?])
}

fn actor_xform(e: &Export, p: &Props) -> Xform {
    let ds = p.map.get("DrawScale").and_then(|p| p.float).unwrap_or(1.0);
    let d3 = vec3(e, p.map.get("DrawScale3D")).unwrap_or([1.0; 3]);
    Xform {
        l: vec3(e, p.map.get("Location")).unwrap_or([0.0; 3]),
        r: rot3(e, p.map.get("Rotation")).and_then(rot_matrix),
        s: d3.map(|v| v * ds),
    }
}

fn comp_xform(e: &Export, p: &Props) -> Xform {
    let sc = p.map.get("Scale").and_then(|p| p.float).unwrap_or(1.0);
    let s3 = vec3(e, p.map.get("Scale3D")).unwrap_or([1.0; 3]);
    Xform {
        l: vec3(e, p.map.get("Translation")).unwrap_or([0.0; 3]),
        r: rot3(e, p.map.get("Rotation")).and_then(rot_matrix),
        s: s3.map(|v| v * sc),
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Aabb {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

/// Local bounds of a StaticMesh in this package (FBoxSphereBounds right after
/// its properties: origin, extent, radius).
fn mesh_bounds(pkg: &Package, r: i32) -> Option<([f32; 3], [f32; 3])> {
    let e = export(pkg, r)?;
    if class_of(pkg, e) != "StaticMesh" {
        return None;
    }
    let end = props(pkg, e).end?;
    let f: Vec<f32> = (0..7).map(|k| f32_at(&e.data, end + 4 * k)).collect::<Option<_>>()?;
    if f.iter().all(|v| v.is_finite()) && f[3] >= 0.0 && f[4] >= 0.0 && f[5] >= 0.0 && f[6] < 1e7 {
        Some(([f[0], f[1], f[2]], [f[3], f[4], f[5]]))
    } else {
        None
    }
}

/// Distance from a box to the field volume (0 = touching or inside).
pub fn field_gap(b: &Aabb) -> f32 {
    let dx = (b.min[0] - FIELD_X).max(-FIELD_X - b.max[0]).max(0.0);
    let dy = (b.min[1] - FIELD_Y).max(-FIELD_Y - b.max[1]).max(0.0);
    let dz = (b.min[2] - FIELD_Z1).max(FIELD_Z0 - b.max[2]).max(0.0);
    (dx * dx + dy * dy + dz * dz).sqrt()
}

#[derive(Clone, Debug)]
pub struct MeshPlacement {
    /// Index in the level's Actors array.
    pub slot: usize,
    pub actor: i32,
    pub component: i32,
    pub actor_class: String,
    pub mesh: String,
    pub bounds: Aabb,
    pub gap: f32,
    /// Bounds came from the mesh itself (false: mesh lives in another package).
    pub known: bool,
}

/// Every static mesh placed in the persistent level, with world bounds.
pub fn meshes(pkg: &Package, actors: &LevelActors) -> Vec<MeshPlacement> {
    let mut out = Vec::new();
    for (slot, &a) in actors.refs.iter().enumerate() {
        let Some(ae) = export(pkg, a) else { continue };
        let cls = class_of(pkg, ae);
        let ap = props(pkg, ae);
        let comps: Vec<i32> = if cls == "StaticMeshCollectionActor" {
            ap.map.get("StaticMeshComponents").map(|p| array_refs(ae, p)).unwrap_or_default()
        } else {
            ap.map.get("StaticMeshComponent").and_then(|p| p.int).into_iter().collect()
        };
        if comps.is_empty() {
            continue;
        }
        let at = if cls == "StaticMeshCollectionActor" { IDENTITY } else { actor_xform(ae, &ap) };
        for c in comps {
            let Some(ce) = export(pkg, c) else { continue };
            let cp = props(pkg, ce);
            let Some(sm) = cp.map.get("StaticMesh").and_then(|p| p.int).filter(|&r| r != 0) else { continue };
            let local = mesh_bounds(pkg, sm);
            let corners: Vec<[f32; 3]> = match local {
                Some((o, e)) => {
                    let mut v = Vec::with_capacity(8);
                    for sx in [-1.0, 1.0] {
                        for sy in [-1.0, 1.0] {
                            for sz in [-1.0, 1.0] {
                                v.push([o[0] + sx * e[0], o[1] + sy * e[1], o[2] + sz * e[2]]);
                            }
                        }
                    }
                    v
                }
                None => vec![[0.0; 3]],
            };
            let ct = comp_xform(ce, &cp);
            let mut b = Aabb { min: [f32::INFINITY; 3], max: [f32::NEG_INFINITY; 3] };
            for p in corners {
                let w = apply(&at, apply(&ct, p));
                for i in 0..3 {
                    b.min[i] = b.min[i].min(w[i]);
                    b.max[i] = b.max[i].max(w[i]);
                }
            }
            out.push(MeshPlacement {
                slot,
                actor: a,
                component: c,
                actor_class: cls.clone(),
                mesh: pkg.object_name(sm),
                gap: field_gap(&b),
                bounds: b,
                known: local.is_some(),
            });
        }
    }
    out
}

fn center_outside(b: &Aabb, margin: f32) -> bool {
    let c = [0, 1, 2].map(|i| (b.min[i] + b.max[i]) / 2.0);
    c[0].abs() > FIELD_X + margin || c[1].abs() > FIELD_Y + margin || c[2] > FIELD_Z1 + margin
}

fn encloses(b: &Aabb, g: f32) -> bool {
    b.min[0] < -FIELD_X - g && b.max[0] > FIELD_X + g && b.min[1] < -FIELD_Y - g && b.max[1] > FIELD_Y + g
}

fn has_word(s: &str, words: &[&str]) -> bool {
    let s = s.to_ascii_lowercase();
    words.iter().any(|w| s.contains(w))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Field,
    Scenery,
}

/// Field (playable core) or scenery for one placed mesh.
pub fn classify(m: &MeshPlacement, keep_ground: bool) -> Part {
    let field_class = matches!(m.actor_class.as_str(), "DynamicMeshActor_TA" | "GroundStaticMeshActor_TA" | "DecalBlockingActor_TA");
    let field_name = has_word(&m.mesh, &["field", "goal", "cage", "crossbar", "trim", "pitch", "boostpad", "net_", "_net"]);
    if field_class || has_word(&m.mesh, &["collision"]) {
        return Part::Field;
    }
    if !m.known {
        return if !field_name && m.gap > 1500.0 { Part::Scenery } else { Part::Field };
    }
    if has_word(&m.mesh, &["bleacher", "stand", "seat", "tribune", "crowd", "spectator"]) && center_outside(&m.bounds, 0.0) {
        return Part::Scenery;
    }
    if encloses(&m.bounds, 2000.0) {
        return Part::Scenery;
    }
    if field_name {
        return Part::Field;
    }
    if keep_ground && m.bounds.max[2] < 400.0 && m.gap < 3000.0 {
        return Part::Field;
    }
    if m.gap > 0.0 || center_outside(&m.bounds, 300.0) || encloses(&m.bounds, 500.0) {
        return Part::Scenery;
    }
    Part::Field
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotator_quarter_turn_yaw() {
        let m = rot_matrix([0, 16384, 0]).unwrap();
        let x = Xform { l: [0.0; 3], r: Some(m), s: [1.0; 3] };
        let v = apply(&x, [1.0, 0.0, 0.0]);
        assert!((v[0]).abs() < 1e-4 && (v[1] - 1.0).abs() < 1e-4);
    }

    #[test]
    fn gap_is_zero_inside_field() {
        let b = Aabb { min: [-100.0, -100.0, 0.0], max: [100.0, 100.0, 100.0] };
        assert_eq!(field_gap(&b), 0.0);
        let far = Aabb { min: [9000.0, 0.0, 0.0], max: [9100.0, 10.0, 10.0] };
        assert!((field_gap(&far) - (9000.0 - FIELD_X)).abs() < 1e-3);
    }

    #[test]
    fn sublevel_names() {
        assert_eq!(sublevel_kind("Stadium_Field"), "field");
        assert_eq!(sublevel_kind("Park_Sky"), "sky");
        assert_eq!(sublevel_kind("Park_SFX"), "audio");
        assert_eq!(sublevel_kind("Park_Trees"), "scenery");
    }
}
