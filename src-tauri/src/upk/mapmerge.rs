/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 *
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! Map merge: one arena's scenery around another arena's playable core.
//!
//! Arena A gives the scenery, arena B the core (field, cage, goals, stadium
//! shell and every gameplay actor). Two packages come out:
//!  - `vrl_scene_<a>`: A's main level with only its scenery left (meshes away
//!    from the field, sky, fog, foliage, crowd and effects outside the field),
//!    no game actors, no match Kismet and no sublevels of its own. A new
//!    package name, so it is encrypted with the game's default key.
//!  - `<B>`: B's main level with its own scenery meshes hidden (characteristic
//!    props near the field stay), its sky and fog removed when A brings its
//!    own, its scenery sublevels swapped for A's, and `vrl_scene_<a>` added as
//!    an always-loaded sublevel.

use super::mapscan::{self, MeshPlacement, Part};
use super::package::Package;

/// Key the game uses for package names it has no key of its own for.
pub const DEFAULT_KEY: [u8; 32] = [
    0xC7, 0xDF, 0x6B, 0x13, 0x25, 0x2A, 0xCC, 0x71, 0x47, 0xBB, 0x51, 0xC9, 0x8A, 0xD7, 0xE3, 0x4B, 0x7F, 0xE5, 0x00,
    0xB7, 0x7F, 0xA5, 0xFA, 0xB2, 0x93, 0xE2, 0xF2, 0x4E, 0x6B, 0x17, 0xE7, 0x79,
];

const B_MARGIN: f32 = 200.0;

fn is_scene_actor(cls: &str) -> bool {
    matches!(cls, "StaticMeshActor" | "StaticMeshCollectionActor" | "InterpActor" | "InteractiveFoliageActor")
}
fn is_keep_actor(cls: &str) -> bool {
    matches!(cls, "WorldInfo" | "Brush" | "DefaultPhysicsVolume")
}
fn is_fog(cls: &str) -> bool {
    matches!(cls, "ExponentialHeightFog" | "HeightFog")
}
fn is_capture(cls: &str) -> bool {
    cls.starts_with("SceneCapture") && cls.ends_with("Actor")
}
fn is_scene_other(cls: &str) -> bool {
    cls.starts_with("SkeletalMeshActor") || matches!(cls, "Terrain" | "Emitter" | "InterpActor")
}
fn is_live_other(cls: &str) -> bool {
    cls.starts_with("SkeletalMeshActor") || cls.contains("Crowd") || matches!(cls, "Emitter" | "FlockActor_TA")
}

fn has_any(s: &str, words: &[&str]) -> bool {
    let s = s.to_ascii_lowercase();
    words.iter().any(|w| s.contains(w))
}

fn is_sky(m: &MeshPlacement) -> bool {
    let n = m.mesh.to_ascii_lowercase();
    let named = ["skysphere", "skydome", "sky_sphere", "sky_dome", "sky_box", "skybox"].iter().any(|w| n.contains(w));
    let big_glow = ["circle_sprite", "spritexy", "sprite_xy", "sun_glow", "sunglow", "lensflare"].iter().any(|w| n.contains(w))
        && (m.bounds.max[0] - m.bounds.min[0]).abs() > 16_000.0;
    named || big_glow
}

/// Characteristic props of the core arena (trees, rocks, statues...) that stay.
fn is_prop(m: &MeshPlacement) -> bool {
    const PROP: &[&str] = &[
        "tree", "bush", "shrub", "plant", "palm", "pine", "poplar", "oak", "birch", "willow", "hedge", "ivy", "vine", "bamboo",
        "blossom", "sakura", "cherry", "foliage", "flower", "leaf", "leaves", "rock", "stone", "boulder", "cactus", "statue",
        "lamp", "lantern", "bench", "barrel", "crate", "tent", "umbrella", "boat",
    ];
    const STRUCT: &[&str] = &[
        "stand", "seat", "crowd", "bleacher", "tribune", "stadium", "roof", "building", "tower", "skyline", "skybox", "sky_",
        "dome", "ceiling", "terrain", "landscape", "ground", "floor", "wall", "backdrop", "bg_", "background", "mountain", "cliff",
    ];
    if has_any(&m.mesh, STRUCT) {
        return false;
    }
    let size = [0, 1, 2].iter().map(|&i| m.bounds.max[i] - m.bounds.min[i]).fold(0.0f32, f32::max);
    if has_any(&m.mesh, PROP) {
        m.gap < 40_000.0 && size < 80_000.0
    } else {
        m.gap < 4_000.0 && size < 2_500.0
    }
}

fn zero_i32(pkg: &mut Package, export_ref: i32, at: usize) {
    if let Some(e) = pkg.exports.get_mut(export_ref as usize - 1) {
        if at + 4 <= e.data.len() {
            e.data[at..at + 4].copy_from_slice(&0i32.to_le_bytes());
        }
    }
}

/// Clear a component's StaticMesh reference so it draws nothing.
fn hide_mesh(pkg: &mut Package, m: &MeshPlacement) {
    let Some(ce) = mapscan::export(pkg, m.component) else { return };
    let Some(at) = mapscan::props(pkg, ce).map.get("StaticMesh").map(|p| p.at) else { return };
    zero_i32(pkg, m.component, at);
}

/// Remove an actor from the level's Actors array (its slot becomes None).
fn drop_actor(pkg: &mut Package, actors: &mapscan::LevelActors, slot: usize) {
    let at = actors.actors_at + 4 + slot * 4;
    zero_i32(pkg, actors.level as i32 + 1, at);
}

/// Replace an int/object array (count + values) inside an export's data; with
/// `tagged`, also fix the size in the property tag right before it.
fn set_array(pkg: &mut Package, export_idx: usize, at: usize, old_count: usize, values: &[i32], tagged: bool) {
    let e = &mut pkg.exports[export_idx];
    let mut arr = Vec::with_capacity(4 + values.len() * 4);
    arr.extend_from_slice(&(values.len() as i32).to_le_bytes());
    for v in values {
        arr.extend_from_slice(&v.to_le_bytes());
    }
    let end = at + 4 + 4 * old_count;
    let size = arr.len() as i32;
    e.data.splice(at..end, arr);
    if tagged && at >= 8 {
        e.data[at - 8..at - 4].copy_from_slice(&size.to_le_bytes());
    }
}

fn read_i32(d: &[u8], o: usize) -> Option<i32> {
    d.get(o..o + 4).map(|b| i32::from_le_bytes(b.try_into().unwrap()))
}

fn read_fstring_len(d: &[u8], o: usize) -> Option<usize> {
    let len = read_i32(d, o)?;
    let bytes = if len >= 0 { len as usize } else { (-(len as i64)) as usize * 2 };
    Some(4 + bytes)
}

/// Offset of the level's GameSequences array (Kismet): after Actors come URL
/// (four strings, an options array, two ints and a bool), Model and
/// ModelComponents, then GameSequences.
fn game_sequences_at(pkg: &Package, actors: &mapscan::LevelActors) -> Option<usize> {
    let e = &pkg.exports[actors.level];
    let d = &e.data;
    let mut o = actors.actors_at + 4 + actors.refs.len() * 4;
    for _ in 0..4 {
        o += read_fstring_len(d, o)?;
    }
    let ops = read_i32(d, o)?;
    if !(0..=64).contains(&ops) {
        return None;
    }
    o += 4;
    for _ in 0..ops {
        o += read_fstring_len(d, o)?;
    }
    o += 8 + 4;
    let mc = read_i32(d, o)?;
    if !(0..=100_000).contains(&mc) {
        return None;
    }
    o += 4 + 4 * mc as usize;
    let gs = read_i32(d, o)?;
    if !(0..=64).contains(&gs) {
        return None;
    }
    for i in 0..gs as usize {
        let r = read_i32(d, o + 4 + 4 * i)?;
        if mapscan::export(pkg, r).map(|x| mapscan::class_of(pkg, x)) != Some("Sequence".into()) {
            return None;
        }
    }
    Some(o)
}

fn world_info(pkg: &Package) -> Option<usize> {
    pkg.exports.iter().position(|e| pkg.class_name(e.class) == "WorldInfo")
}

/// Sublevel role, with Kismet-loaded levels told apart.
fn sublevel_role(pkg: &Package, r: i32) -> (&'static str, String) {
    let Some(e) = mapscan::export(pkg, r) else { return ("other", String::new()) };
    let name = mapscan::props(pkg, e).map.get("PackageName").and_then(|p| p.name.clone()).unwrap_or_default();
    if mapscan::class_of(pkg, e) == "LevelStreamingKismet" {
        ("kismet", name)
    } else {
        (mapscan::sublevel_kind(&name), name)
    }
}

pub struct SceneInfo {
    pub bytes: Vec<u8>,
    pub kept: usize,
    pub has_sky: bool,
    pub has_fog: bool,
    /// A's own scenery and sky sublevels, to load next to the core.
    pub sublevels: Vec<String>,
}

/// `vrl_scene_<a>`: arena A's main level reduced to its scenery.
pub fn build_scene(a_bytes: &[u8], keys: &[[u8; 32]]) -> Result<SceneInfo, String> {
    let mut pkg = Package::open(a_bytes, keys).map_err(|e| format!("scenery arena: {e}"))?;
    let actors = mapscan::level_actors(&pkg)?;
    let meshes = mapscan::meshes(&pkg, &actors);
    let keep_mesh = |m: &MeshPlacement| mapscan::classify(m, false) == Part::Scenery || is_sky(m);
    let mut scene_actors = std::collections::HashSet::new();
    let mut kept = 0;
    for m in &meshes {
        if is_scene_actor(&m.actor_class) && keep_mesh(m) {
            scene_actors.insert(m.actor);
            kept += 1;
        }
    }
    let has_sky = meshes.iter().any(is_sky);
    for m in meshes.iter().filter(|m| scene_actors.contains(&m.actor) && !keep_mesh(m)) {
        hide_mesh(&mut pkg, m);
    }
    let mut has_fog = false;
    for (slot, &a) in actors.refs.iter().enumerate() {
        let Some(e) = mapscan::export(&pkg, a) else { continue };
        let cls = mapscan::class_of(&pkg, e);
        if is_fog(&cls) {
            has_fog = true;
            continue;
        }
        if is_keep_actor(&cls) || is_capture(&cls) || scene_actors.contains(&a) || cls == "InstancedFoliageActor" {
            continue;
        }
        if is_scene_other(&cls) {
            let loc = mapscan::props(&pkg, e).map.get("Location").and_then(|p| {
                let d = &e.data;
                Some([f32::from_le_bytes(d.get(p.at..p.at + 4)?.try_into().ok()?), f32::from_le_bytes(d.get(p.at + 4..p.at + 8)?.try_into().ok()?), f32::from_le_bytes(d.get(p.at + 8..p.at + 12)?.try_into().ok()?)])
            });
            if loc.is_some_and(|l| l[0].abs() > mapscan::FIELD_X + 300.0 || l[1].abs() > mapscan::FIELD_Y + 300.0 || l[2] > mapscan::FIELD_Z1 + 300.0) {
                kept += 1;
                continue;
            }
        }
        drop_actor(&mut pkg, &actors, slot);
    }
    if kept == 0 {
        return Err("that arena has no scenery to use".into());
    }
    let kismet_visual_only = pkg.exports.iter().all(|e| {
        let c = pkg.class_name(e.class);
        !c.starts_with("Seq")
            || matches!(c.as_str(), "Sequence" | "SequenceFrame" | "SeqEvent_LevelLoaded" | "SeqAct_Interp" | "SeqAct_Delay" | "SeqAct_SetMatInstScalarParam" | "SeqAct_InstanceMaterial_TA")
            || c.starts_with("SeqVar_")
    });
    if !kismet_visual_only {
        if let Some(at) = game_sequences_at(&pkg, &actors) {
            let n = read_i32(&pkg.exports[actors.level].data, at).unwrap_or(0) as usize;
            set_array(&mut pkg, actors.level, at, n, &[], false);
        }
    }
    let mut sublevels = Vec::new();
    if let Some(wi) = world_info(&pkg) {
        let wie = &pkg.exports[wi];
        if let Some(sl) = mapscan::props(&pkg, wie).map.get("StreamingLevels").cloned() {
            for r in mapscan::array_refs(wie, &sl) {
                let (role, name) = sublevel_role(&pkg, r);
                if (role == "scenery" || role == "sky") && !name.is_empty() {
                    sublevels.push(name);
                }
            }
            let n = sl.count.unwrap_or(0).max(0) as usize;
            set_array(&mut pkg, wi, sl.at, n, &[], true);
        }
    }
    pkg.set_key(DEFAULT_KEY);
    let bytes = pkg.write().map_err(|e| format!("write scenery: {e}"))?;
    let check = Package::open(&bytes, &[DEFAULT_KEY]).map_err(|e| format!("check scenery: {e}"))?;
    let check_actors = mapscan::level_actors(&check)?;
    if !mapscan::streaming_levels(&check, &check_actors).is_empty() {
        return Err("scenery check failed".into());
    }
    Ok(SceneInfo { bytes, kept, has_sky, has_fog, sublevels })
}

pub struct CoreInfo {
    pub bytes: Vec<u8>,
    pub hidden: usize,
    pub sublevels: Vec<String>,
}

/// `<B>`: core arena B with its scenery swapped for `scene_name` and A's
/// scenery sublevels.
pub fn build_core(b_bytes: &[u8], keys: &[[u8; 32]], scene: &SceneInfo, scene_name: &str, a_has_ground: bool) -> Result<CoreInfo, String> {
    let mut pkg = Package::open(b_bytes, keys).map_err(|e| format!("core arena: {e}"))?;
    let actors = mapscan::level_actors(&pkg)?;
    let meshes = mapscan::meshes(&pkg, &actors);
    let keep_ground = !a_has_ground;
    let mut hidden = 0;
    for m in &meshes {
        if scene.has_sky && is_sky(m) {
            hide_mesh(&mut pkg, m);
            hidden += 1;
            continue;
        }
        let far = m.gap > B_MARGIN && mapscan::classify(m, keep_ground) == Part::Scenery;
        if !far || is_prop(m) {
            continue;
        }
        hide_mesh(&mut pkg, m);
        hidden += 1;
    }
    for (slot, &a) in actors.refs.iter().enumerate() {
        let Some(e) = mapscan::export(&pkg, a) else { continue };
        let cls = mapscan::class_of(&pkg, e);
        let drop = (scene.has_fog && is_fog(&cls)) || {
            is_live_other(&cls)
                && mapscan::props(&pkg, e).map.get("Location").is_some_and(|p| {
                    let d = &e.data;
                    let v = |k: usize| d.get(p.at + k..p.at + k + 4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).unwrap_or(0.0);
                    v(0).abs() > mapscan::FIELD_X + 300.0 || v(4).abs() > mapscan::FIELD_Y + 300.0 || v(8) > mapscan::FIELD_Z1 + 300.0
                })
        };
        if drop {
            drop_actor(&mut pkg, &actors, slot);
            hidden += 1;
        }
    }

    let wi = world_info(&pkg).ok_or("core arena has no WorldInfo")?;
    let wie = pkg.exports[wi].clone();
    let sl = mapscan::props(&pkg, &wie).map.get("StreamingLevels").cloned().ok_or("core arena has no sublevels")?;
    let refs = mapscan::array_refs(&wie, &sl);
    let a_sky = !scene.sublevels.is_empty() && scene.sublevels.iter().any(|s| mapscan::sublevel_kind(s) == "sky");
    let keep: Vec<i32> = refs
        .iter()
        .copied()
        .filter(|&r| {
            let (role, _) = sublevel_role(&pkg, r);
            role != "scenery" && !(role == "sky" && a_sky)
        })
        .collect();
    let kept_names: std::collections::HashSet<String> = keep.iter().map(|&r| sublevel_role(&pkg, r).1.to_ascii_lowercase()).collect();
    let mut add: Vec<String> = scene.sublevels.iter().filter(|s| !kept_names.contains(&s.to_ascii_lowercase())).cloned().collect();
    add.push(scene_name.to_string());

    let template = refs
        .iter()
        .copied()
        .find(|&r| mapscan::export(&pkg, r).is_some_and(|e| mapscan::class_of(&pkg, e) == "LevelStreamingAlwaysLoaded"))
        .ok_or("core arena is not compatible (no always-loaded sublevel)")?;
    let tpl = pkg.exports[template as usize - 1].clone();
    let pn_at = mapscan::props(&pkg, &tpl).map.get("PackageName").map(|p| p.at).ok_or("sublevel has no package name")?;
    let mut num = pkg.exports.iter().filter(|e| e.name[0] == tpl.name[0]).map(|e| e.name[1]).max().unwrap_or(0);
    let mut new_refs = Vec::new();
    for name in &add {
        let mut e = tpl.clone();
        e.data[0..4].copy_from_slice(&(-1i32).to_le_bytes());
        let ni = pkg.name_index(name);
        e.data[pn_at..pn_at + 4].copy_from_slice(&ni.to_le_bytes());
        e.data[pn_at + 4..pn_at + 8].copy_from_slice(&0i32.to_le_bytes());
        num += 1;
        e.name = [tpl.name[0], num];
        e.net_objects.clear();
        e.guid = [0; 16];
        pkg.exports.push(e);
        new_refs.push(pkg.exports.len() as i32);
    }
    let all: Vec<i32> = keep.iter().copied().chain(new_refs).collect();
    set_array(&mut pkg, wi, sl.at, refs.len(), &all, true);

    let bytes = pkg.write().map_err(|e| format!("write core: {e}"))?;
    let check = Package::open(&bytes, &[pkg.key()]).map_err(|e| format!("check core: {e}"))?;
    let check_actors = mapscan::level_actors(&check)?;
    let got: Vec<String> = mapscan::streaming_levels(&check, &check_actors).into_iter().map(|s| s.package.unwrap_or_default().to_ascii_lowercase()).collect();
    let want: Vec<String> = keep.iter().map(|&r| sublevel_role(&pkg, r).1.to_ascii_lowercase()).chain(add.iter().map(|s| s.to_ascii_lowercase())).collect();
    if got != want {
        return Err(format!("core check failed: sublevels {got:?} != {want:?}"));
    }
    Ok(CoreInfo { bytes, hidden, sublevels: want })
}

/// Does the scenery arena bring its own ground around the field?
pub fn has_ground(a_bytes: &[u8], keys: &[[u8; 32]]) -> bool {
    let Ok(pkg) = Package::open(a_bytes, keys) else { return false };
    let Ok(actors) = mapscan::level_actors(&pkg) else { return false };
    mapscan::meshes(&pkg, &actors).iter().any(|m| {
        m.known
            && m.bounds.max[2] < 600.0
            && m.bounds.min[0] < -mapscan::FIELD_X - 1500.0
            && m.bounds.max[0] > mapscan::FIELD_X + 1500.0
            && m.bounds.min[1] < -mapscan::FIELD_Y - 1500.0
            && m.bounds.max[1] > mapscan::FIELD_Y + 1500.0
            && mapscan::classify(m, false) == Part::Scenery
    })
}
