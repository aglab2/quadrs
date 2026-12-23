//! Service seam: RomSession end-to-end (open -> metadata -> load level/area -> list objects/warps ->
//! script dumps -> textures -> edit -> save/save-as -> reopen) vs golden data from the ORIGINAL C# code
//! (objects, warps, levelscript, geolayout, fast3d, behavior, texture, mutation .tsv) and public ROM facts.

use super::mutation::{mutate_placed, mutate_regular};
use crate::ctx::{Ctx, sha1_hex};
use quad64_sm64::{
    GeoSource, LevelObject, LevelWarp, ModelSource, RomFormat, RomKind, RomRegion, RomSession,
    ScriptDump, ServiceError, TextureFormat, WarpEntry,
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const DUMP_LEVEL: u16 = 0x09;
const BEHAVIOR_LEVEL: u16 = 0x10;
const RETAIL_SHA1: &str = "9bef1128717f958171a4afac3ed78ee2bb4e86ce";

type Rows = BTreeMap<String, Vec<String>>;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

fn lines_sha1(rows: &[String]) -> String {
    let text: String = rows.iter().map(|r| format!("{r}\n")).collect();
    sha1_hex(text.as_bytes())
}

fn addr(a: Option<u32>) -> String {
    a.map_or("N/A".into(), |a| format!("{a:08X}"))
}

fn warp_addr(a: Option<u32>) -> String {
    a.map_or("N/A".into(), |a| format!("0x{a:X}"))
}

fn rom_addr(a: Option<u32>) -> String {
    format!("{:08X}", a.unwrap_or(0xFFFF_FFFF))
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\r', "\\r")
        .replace('\n', "\\n")
}

fn object_row(o: &LevelObject) -> Vec<String> {
    let d = o.data();
    match o {
        LevelObject::Regular(o) => {
            let mut row = vec![
                addr(o.address),
                format!("{:02X}", d.model_id),
                format!("{:08X}", d.behavior),
            ];
            row.extend(d.behavior_params.iter().map(|b| format!("{b:02X}")));
            row.push(u8::from(d.all_acts).to_string());
            row.push(format!("{:02X}", d.act_mask()));
            row.extend(d.position.iter().chain(&d.rotation).map(i16::to_string));
            row
        }
        LevelObject::Macro(o) => {
            let mut row = vec![addr(o.address), format!("{:04X}", o.preset_id)];
            row.extend(placed_tail(d));
            row
        }
        LevelObject::Special(o) => {
            let mut row = vec![
                addr(o.address),
                format!("{:04X}", o.preset_id),
                o.length.to_string(),
            ];
            row.extend(placed_tail(d));
            row
        }
    }
}

fn placed_tail(d: &quad64_sm64::ObjectData) -> Vec<String> {
    let mut row = vec![
        format!("{:02X}", d.model_id),
        format!("{:08X}", d.behavior),
        format!("{:02X}", d.behavior_params[0]),
        format!("{:02X}", d.behavior_params[1]),
    ];
    row.extend(d.position.iter().map(i16::to_string));
    row.push(d.rotation[1].to_string());
    row
}

fn warp_row(w: &LevelWarp) -> Vec<String> {
    let mut row = match w {
        LevelWarp::Normal(w) => vec![w.from_id, w.to_level, w.to_area, w.to_warp_id]
            .into_iter()
            .map(|b| format!("{b:02X}"))
            .chain([warp_addr(w.rom_address)])
            .collect::<Vec<_>>(),
        LevelWarp::Painting(w) => vec![w.from_id, w.to_level, w.to_area, w.to_warp_id]
            .into_iter()
            .map(|b| format!("{b:02X}"))
            .chain([warp_addr(w.rom_address)])
            .collect(),
        LevelWarp::Instant(w) => vec![
            format!("{:02X}", w.trigger_id),
            format!("{:02X}", w.to_area),
            w.teleport[0].to_string(),
            w.teleport[1].to_string(),
            w.teleport[2].to_string(),
            warp_addr(w.rom_address),
        ],
    };
    row.push(w.to_string());
    row
}

fn mutate_warp(w: &mut LevelWarp) {
    match w {
        LevelWarp::Normal(w) => {
            w.from_id ^= 0xA5;
            w.to_level ^= 0x3C;
            w.to_area ^= 0x0F;
            w.to_warp_id ^= 0x5A;
        }
        LevelWarp::Painting(w) => {
            w.from_id ^= 0xA5;
            w.to_level ^= 0x3C;
            w.to_area ^= 0x0F;
            w.to_warp_id ^= 0x5A;
        }
        LevelWarp::Instant(w) => {
            w.trigger_id ^= 0xA5;
            w.to_area ^= 0x0F;
            w.teleport[0] ^= 0x1234;
            w.teleport[1] = (w.teleport[1] as i16 ^ 0x8001u16 as i16).into();
            w.teleport[2] ^= 0x7F7F;
        }
    }
}

fn compare(r: &mut Ctx, name: &str, want: &Rows, got: &Rows) {
    let mismatches: Vec<String> = want
        .iter()
        .filter(|(k, v)| got.get(*k) != Some(*v))
        .map(|(k, v)| format!("{k}: got {:?}, want {v:?}", got.get(k)))
        .chain(
            got.keys()
                .filter(|k| !want.contains_key(*k))
                .map(|k| format!("{k}: extra")),
        )
        .take(10)
        .collect();
    let n = got.len();
    r.check(name, n > 0 && mismatches.is_empty(), || {
        if n == 0 {
            "no rows produced".into()
        } else {
            mismatches.join("; ")
        }
    });
}

struct Goldens {
    objects: Rows,
    warps: Rows,
    levelscript: Rows,
    geolayout: Rows,
    fast3d: Rows,
    behavior: Rows,
    texture: Rows,
    mutation: Rows,
}

fn goldens(r: &mut Ctx) -> Option<Goldens> {
    Some(Goldens {
        objects: r.golden("objects")?,
        warps: r.golden("warps")?,
        levelscript: r.golden("levelscript")?,
        geolayout: r.golden("geolayout")?,
        fast3d: r.golden("fast3d")?,
        behavior: r.golden("behavior")?,
        texture: r.golden("texture")?,
        mutation: r.golden("mutation")?,
    })
}

fn read_views(r: &mut Ctx, s: &mut RomSession, g: &Goldens) {
    let (mut objects, mut warps, mut ls, mut geo, mut f3d) = (
        Rows::new(),
        Rows::new(),
        Rows::new(),
        Rows::new(),
        Rows::new(),
    );
    let mut errors = Vec::new();
    for info in s.list_levels() {
        let id = info.level_id;
        let (area_ids, current) = match s.load_level(id) {
            Ok(l) => (l.area_ids(), l.current_area_id()),
            Err(e) => {
                errors.push(format!("{}: {e}", info.name));
                continue;
            }
        };
        objects.insert(
            format!("{id:02X}"),
            vec![area_ids.len().to_string(), format!("{current:02X}")],
        );
        for (ai, &area_id) in area_ids.iter().enumerate() {
            if let Err(e) = s.load_area(area_id) {
                errors.push(format!("{}: area {area_id}: {e}", info.name));
            }
            let entries = match s.list_objects(area_id) {
                Ok(e) => e,
                Err(e) => {
                    errors.push(format!("{}: {e}", info.name));
                    continue;
                }
            };
            let count = |k| {
                entries
                    .iter()
                    .filter(|e| e.id.kind == k)
                    .count()
                    .to_string()
            };
            let geo_layout = s
                .level()
                .ok()
                .and_then(|l| l.area(area_id))
                .map_or(0, |a| a.geo_layout);
            objects.insert(
                format!("{id:02X}:{ai}"),
                vec![
                    format!("{area_id:02X}"),
                    format!("{geo_layout:08X}"),
                    count(quad64_sm64::ObjectKind::Regular),
                    count(quad64_sm64::ObjectKind::Macro),
                    count(quad64_sm64::ObjectKind::Special),
                ],
            );
            for e in &entries {
                let tag = match e.id.kind {
                    quad64_sm64::ObjectKind::Regular => "O",
                    quad64_sm64::ObjectKind::Macro => "M",
                    quad64_sm64::ObjectKind::Special => "S",
                };
                objects.insert(
                    format!("{id:02X}:{ai}:{tag}:{}", e.id.index),
                    object_row(&e.object),
                );
            }
        }
        let warp_areas: Vec<u8> = s
            .level()
            .map(|l| l.warps.iter().map(|w| w.area_id).collect())
            .unwrap_or_default();
        for area_id in warp_areas {
            let list: Vec<WarpEntry> = match s.list_warps(area_id) {
                Ok(l) => l,
                Err(e) => {
                    errors.push(format!("{}: warps: {e}", info.name));
                    continue;
                }
            };
            for e in list {
                let tag = match e.id.kind {
                    quad64_sm64::WarpKind::Normal => 'W',
                    quad64_sm64::WarpKind::Painting => 'P',
                    quad64_sm64::WarpKind::Instant => 'I',
                };
                warps.insert(
                    format!("{id:02X}:{area_id:02X}:{tag}{:02}", e.id.index),
                    warp_row(&e.warp),
                );
            }
        }
        match s.dump_levelscript() {
            Ok(d) => {
                for (i, e) in d.entries.iter().enumerate() {
                    ls.insert(
                        format!("{id:02X}:{i:04}"),
                        vec![
                            format!("{:08X}", e.seg_address),
                            rom_addr(e.rom_address),
                            hex(&e.bytes),
                        ],
                    );
                }
            }
            Err(e) => errors.push(format!("{}: levelscript dump: {e}", info.name)),
        }
        let Ok(level) = s.level() else { continue };
        for (inv, lm) in level.models.iter().enumerate() {
            let (kind, sid) = match lm.source {
                ModelSource::Area(a) => ("A", a.into()),
                ModelSource::GeoModel(m) => ("M", m),
                ModelSource::DisplayListModel(m) => ("D", m),
            };
            let mut cmds = Vec::new();
            for dl in &lm.display_lists {
                let d = ScriptDump::from_display_list(&dl.display_list);
                cmds.extend(d.entries.iter().map(|e| {
                    format!(
                        "{:08X}\t{}\t{}",
                        e.seg_address,
                        rom_addr(e.rom_address),
                        hex(&e.bytes)
                    )
                }));
            }
            let last = match lm.source {
                ModelSource::Area(a) => GeoSource::Area(a),
                ModelSource::GeoModel(m) | ModelSource::DisplayListModel(m) => GeoSource::Model(m),
            };
            if level.model(last).is_some_and(|m| std::ptr::eq(m, lm)) {
                for (i, dl) in lm.display_lists.iter().enumerate() {
                    if s.dump_fast3d(last, i).ok()
                        != Some(ScriptDump::from_display_list(&dl.display_list))
                    {
                        errors.push(format!("{}: dump_fast3d({last:?}, {i}) differs", info.name));
                    }
                }
            }
            let fog = lm.model.fog.as_ref().map_or("-".to_string(), |f| {
                let locs: Vec<String> =
                    f.rom_locations.iter().map(|l| format!("{l:08X}")).collect();
                format!("{}:{}", hex(&f.color), locs.join(","))
            });
            f3d.insert(
                format!("{id:02X}:{inv:03}"),
                vec![
                    kind.into(),
                    format!("{sid:02X}"),
                    format!("{:08X}", lm.entry),
                    lm.area.map_or("-".into(), |a| format!("{a:02X}")),
                    u8::from(lm.error.is_some()).to_string(),
                    cmds.len().to_string(),
                    lines_sha1(&cmds),
                    lm.model.meshes.len().to_string(),
                    lm.model.triangle_count.to_string(),
                    fog,
                ],
            );
        }
        if id == DUMP_LEVEL {
            let mut last: BTreeMap<(String, String), String> = BTreeMap::new();
            for (k, v) in g
                .geolayout
                .range(format!("{id:02X}:")..format!("{id:02X};"))
            {
                if k.matches(':').count() == 1 {
                    last.insert((v[0].clone(), v[1].clone()), k.clone());
                }
            }
            for ((kind, sid), key) in last {
                let sid = u16::from_str_radix(&sid, 16).unwrap_or(0);
                let source = if kind == "A" {
                    GeoSource::Area(sid as u8)
                } else {
                    GeoSource::Model(sid)
                };
                match s.dump_geolayout(source) {
                    Ok(d) => {
                        for (i, e) in d.entries.iter().enumerate() {
                            geo.insert(
                                format!("{key}:c{i:04}"),
                                vec![
                                    format!("{:08X}", e.seg_address),
                                    rom_addr(e.rom_address),
                                    hex(&e.bytes),
                                ],
                            );
                        }
                    }
                    Err(e) => errors.push(format!("geo dump {source:?}: {e}")),
                }
            }
        }
    }
    r.check(
        "every level loads through RomSession and every view is produced",
        errors.is_empty(),
        || errors.join("; "),
    );
    let objects_keys = |k: &str| !k.contains(":P") && !k.starts_with("MP:");
    let objects_want: Rows = g
        .objects
        .iter()
        .filter(|(k, _)| objects_keys(k))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    compare(
        r,
        "list_objects: areas and regular/macro/special objects of every level match original",
        &objects_want,
        &objects,
    );
    let warps_want: Rows = g
        .warps
        .iter()
        .filter(|(k, _)| k.matches(':').count() == 2)
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    compare(
        r,
        "list_warps: normal/painting/instant warps of every level match original",
        &warps_want,
        &warps,
    );
    compare(
        r,
        "dump_levelscript: every command of every level matches original (seg, rom, bytes)",
        &g.levelscript,
        &ls,
    );
    let f3d_want: Rows = g
        .fast3d
        .iter()
        .filter(|(k, _)| k.matches(':').count() == 1)
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    compare(
        r,
        "level geometry and dump_fast3d: every area/model of every level matches original (commands, meshes, triangles, fog)",
        &f3d_want,
        &f3d,
    );
    let geo_want: Rows = geo
        .keys()
        .filter_map(|k| g.geolayout.get(k).map(|v| (k.clone(), v.clone())))
        .collect();
    let geo_expected = g
        .geolayout
        .keys()
        .filter(|k| k.contains(":c"))
        .filter(|k| {
            let prefix = &k[..k.find(":c").unwrap()];
            geo.keys().any(|g| g.starts_with(&format!("{prefix}:c")))
        })
        .count();
    r.eq(
        "dump_geolayout: command count for level 0x09 sources",
        geo.len(),
        geo_expected,
    );
    compare(
        r,
        "dump_geolayout: commands of every level 0x09 area/model match original",
        &geo_want,
        &geo,
    );
}

fn behaviors(r: &mut Ctx, s: &mut RomSession, g: &Goldens) {
    if let Err(e) = s.load_level(BEHAVIOR_LEVEL) {
        r.check("load level 0x10 for behavior dumps", false, || {
            e.to_string()
        });
        return;
    }
    let mut addresses: Vec<String> = g
        .behavior
        .keys()
        .filter_map(|k| k.strip_prefix("beh:"))
        .filter_map(|k| k.split(':').next())
        .map(str::to_string)
        .collect();
    addresses.dedup();
    let mut got = Rows::new();
    for a in &addresses {
        let address = u32::from_str_radix(a, 16).unwrap_or(0);
        match s.dump_behavior(address) {
            Ok(d) => {
                for (i, e) in d.entries.iter().enumerate() {
                    got.insert(
                        format!("beh:{a}:{i:04}"),
                        vec![
                            format!("{:08X}", e.seg_address),
                            rom_addr(e.rom_address),
                            hex(&e.bytes),
                            esc(&e.description),
                        ],
                    );
                }
            }
            Err(_) => {
                got.insert(format!("beh:{a}:err"), Vec::new());
            }
        }
    }
    let want: Rows = g
        .behavior
        .iter()
        .filter(|(k, _)| k.starts_with("beh:"))
        .map(|(k, v)| {
            let v = if k.ends_with(":err") {
                Vec::new()
            } else {
                v.clone()
            };
            (k.clone(), v)
        })
        .collect();
    compare(
        r,
        "dump_behavior: every combo behavior script dump (bytes, addresses, descriptions) and failure matches original",
        &want,
        &got,
    );
}

fn textures(r: &mut Ctx, s: &mut RomSession, g: &Goldens) {
    let mut bad = Vec::new();
    let mut n = 0;
    for (key, cols) in g.texture.iter().filter(|(k, _)| k.starts_with("tex:")) {
        let p: Vec<&str> = key.split(':').collect();
        let off = u32::from_str_radix(p[1], 16).unwrap_or(0);
        let format = TextureFormat::from_byte(u8::from_str_radix(p[2], 16).unwrap_or(0));
        let (w, h) = p[3].split_once('x').unwrap_or(("0", "0"));
        let (w, h) = (w.parse().unwrap_or(0), h.parse().unwrap_or(0));
        n += 1;
        match s.texture_decode(0x0200_0000 | off, format, w, h, &[]) {
            Ok(rgba) if sha1_hex(&rgba) == cols[0] => {}
            Ok(_) => bad.push(key.clone()),
            Err(e) => bad.push(format!("{key}: {e}")),
        }
    }
    r.check(
        "texture_decode of segment 0x02 textures matches original (sha1 of RGBA)",
        n > 0 && bad.is_empty(),
        || bad.join(", "),
    );
    let compressed = s
        .level_textures()
        .ok()
        .and_then(|t| t.into_iter().find(|t| t.rom_address.is_none()));
    let refused = compressed.map(|t| {
        let rgba = vec![0u8; t.width as usize * t.height as usize * 4];
        s.texture_encode(
            t.address,
            t.format,
            t.width as usize,
            t.height as usize,
            &rgba,
        )
    });
    r.check(
        "texture_encode over MIO0 data is refused like the original and leaves the ROM clean",
        matches!(refused, Some(Err(ServiceError::CompressedTexture(_)))) && !s.is_dirty(),
        || format!("{refused:?}"),
    );
}

fn edit_all(s: &mut RomSession, errors: &mut Vec<String>) -> [usize; 6] {
    let mut counter = [0usize; 3];
    let mut written = [0usize; 6];
    for info in s.list_levels() {
        let area_ids = match s.load_level(info.level_id) {
            Ok(l) => l.area_ids(),
            Err(e) => {
                errors.push(format!("{}: {e}", info.name));
                continue;
            }
        };
        for area_id in area_ids {
            let entries = s.list_objects(area_id).unwrap_or_default();
            for e in entries {
                let mut o = e.object;
                let k = match &mut o {
                    LevelObject::Regular(m) => {
                        mutate_regular(&mut m.data, counter[0]);
                        0
                    }
                    LevelObject::Macro(m) => {
                        mutate_placed(&mut m.preset_id, &mut m.data, counter[1]);
                        1
                    }
                    LevelObject::Special(m) => {
                        mutate_placed(&mut m.preset_id, &mut m.data, counter[2]);
                        2
                    }
                };
                counter[k] += 1;
                match s.edit_object(e.id, o) {
                    Ok(()) => written[k] += 1,
                    Err(ServiceError::ReadOnly) if e.object.is_read_only() => {}
                    Err(err) => errors.push(format!("{}: {:?}: {err}", info.name, e.id)),
                }
            }
        }
        let warp_areas: Vec<u8> = s
            .level()
            .map(|l| l.warps.iter().map(|w| w.area_id).collect())
            .unwrap_or_default();
        for area_id in warp_areas {
            for e in s.list_warps(area_id).unwrap_or_default() {
                let mut w = e.warp;
                mutate_warp(&mut w);
                let k = 3 + e.id.kind as usize;
                match s.edit_warp(e.id, w) {
                    Ok(()) => written[k] += 1,
                    Err(ServiceError::ReadOnly) if e.warp.is_read_only() => {}
                    Err(err) => errors.push(format!("{}: {:?}: {err}", info.name, e.id)),
                }
            }
        }
    }
    written
}

fn file_sha1(path: &Path) -> String {
    std::fs::read(path).map_or_else(|e| format!("unreadable: {e}"), |b| sha1_hex(&b))
}

fn edit_and_save(r: &mut Ctx, g: &Goldens, dir: &Path) {
    let want_all = g
        .mutation
        .get("mutated:all")
        .and_then(|v| v.first())
        .cloned();
    let want_counts = g.mutation.get("counts").cloned();
    let in_place = dir.join("in_place.z64");
    if let Err(e) = std::fs::write(&in_place, &r.rom) {
        r.check("write scratch ROM", false, || e.to_string());
        return;
    }
    let mut s = match RomSession::open(&in_place) {
        Ok(s) => s,
        Err(e) => {
            r.check("open scratch ROM", false, || e.to_string());
            return;
        }
    };
    let mut errors = Vec::new();
    let written = edit_all(&mut s, &mut errors);
    r.check(
        "edit_object/edit_warp accept every editable item and refuse only read-only ones",
        errors.is_empty(),
        || {
            errors
                .iter()
                .take(10)
                .cloned()
                .collect::<Vec<_>>()
                .join("; ")
        },
    );
    r.eq(
        "edits written per kind (regular, macro, special, warp, painting, instant)",
        Some(written.iter().map(usize::to_string).collect::<Vec<_>>()),
        want_counts,
    );
    r.check("session is dirty after edits", s.is_dirty(), || {
        "clean".into()
    });
    let saved = s.save();
    r.check(
        "save() writes in place",
        saved.is_ok() && !s.is_dirty(),
        || format!("{saved:?}"),
    );
    r.eq(
        "save() in place: file sha1 equals original fully edited ROM (mutated:all)",
        Some(file_sha1(&in_place)),
        want_all.clone(),
    );
    let v64 = dir.join("saved.v64");
    let as_v64 = s.save_as(&v64, RomFormat::V64);
    r.check("save_as(V64) succeeds", as_v64.is_ok(), || {
        format!("{as_v64:?}")
    });
    match RomSession::open(&v64) {
        Ok(mut reopened) => {
            r.eq(
                "reopened save_as file is V64",
                reopened.metadata().format,
                RomFormat::V64,
            );
            r.eq(
                "reopened V64 normalises to the original fully edited ROM (mutated:all)",
                Some(sha1_hex(reopened.data())),
                want_all.clone(),
            );
            let z64 = dir.join("saved.z64");
            let as_z64 = reopened.save_as(&z64, RomFormat::Z64);
            r.check(
                "save_as(Z64) of reopened V64 succeeds",
                as_z64.is_ok(),
                || format!("{as_z64:?}"),
            );
            r.eq(
                "save_as(Z64) file sha1 equals original fully edited ROM (mutated:all)",
                Some(file_sha1(&z64)),
                want_all,
            );
            let reload = reopened.load_level(DUMP_LEVEL).map(|l| l.area_ids().len());
            r.check("reopened edited ROM loads a level", reload.is_ok(), || {
                format!("{reload:?}")
            });
        }
        Err(e) => r.check("reopen save_as V64 file", false, || e.to_string()),
    }
}

pub fn run(r: &mut Ctx) {
    r.section("RomSession service seam end-to-end vs original Quad64 goldens");
    let Some(g) = goldens(r) else {
        return;
    };
    let mut s = match RomSession::from_bytes(r.rom.clone()) {
        Ok(s) => s,
        Err(e) => {
            r.check("RomSession::from_bytes", false, || e.to_string());
            return;
        }
    };
    let m = s.metadata();
    r.eq("metadata format", m.format, RomFormat::Z64);
    r.eq("metadata region", m.region, RomRegion::NorthAmerica);
    r.eq("metadata kind", m.kind, RomKind::Vanilla);
    r.eq(
        "metadata internal name",
        m.internal_name.as_str(),
        "SUPER MARIO 64      ",
    );
    r.eq("metadata game code", m.game_code.as_str(), "NSME");
    r.eq("metadata crc", (m.crc1, m.crc2), (0x635A_2BFF, 0x8B02_2326));
    r.eq("metadata size", m.size, 8 * 1024 * 1024);

    read_views(r, &mut s, &g);
    behaviors(r, &mut s, &g);
    textures(r, &mut s, &g);
    r.eq(
        "unedited session encodes to the retail ROM",
        sha1_hex(&s.encoded(RomFormat::Z64)),
        RETAIL_SHA1.to_string(),
    );

    let dir: PathBuf =
        std::env::temp_dir().join(format!("quad64-rom-verify-{}", std::process::id()));
    if let Err(e) = std::fs::create_dir_all(&dir) {
        r.check("create scratch dir", false, || e.to_string());
        return;
    }
    edit_and_save(r, &g, &dir);
    let _ = std::fs::remove_dir_all(&dir);
}
