//! F3DEX2 display lists of the HackerSM64 decomp ROM vs its C sources (golden/decomp.tsv, from
//! tools/oracle/decomp), and level geometry vs the same levels of the retail ROM.

use super::decomp_service::level_ids;
use crate::ctx::{Ctx, sha1_hex};
use quad64_sm64::{
    DisplayList, Fast3DCommandKind, GeoSource, LevelModel, Microcode, ModelSource, RomSession,
};
use std::collections::BTreeMap;

const LIGHT_COLOR: u8 = 0x0A;
const LIGHT: u8 = 0x0A;
/// HackerSM64 moved a wall of the igloo from x = -1975 to x = -1945.
/// In Tiny-Huge Island area 2 a decal follows the closed scale node. The engine draws it unscaled, the original
/// Quad64, which our retail path follows, keeps the scale.
const DIFFERENT_AREAS: [(u16, u8); 2] = [(0x0A, 2), (0x0D, 2)];

fn triangle_line(t: [usize; 3]) -> String {
    format!("T {} {} {}\n", t[0], t[1], t[2])
}

fn text(list: &DisplayList) -> String {
    use Fast3DCommandKind as K;
    let mut out = String::new();
    for node in list.flatten() {
        let c = &node.command;
        out += &match c.kind {
            K::IndexedVertex {
                count,
                first,
                address,
            } => format!("V {address:08X} {count} {first}\n"),
            K::IndexedTriangles { .. } => {
                let triangles = [c.triangle_indices(), c.second_triangle_indices()];
                triangles.into_iter().flatten().map(triangle_line).collect()
            }
            K::DisplayList { mode, address } => {
                format!("{} {address:08X}\n", if mode == 0 { "D" } else { "B" })
            }
            K::EndDisplayList => "E\n".into(),
            K::SetTextureImage {
                format,
                width,
                address,
            } => format!("I {format} {width} {address:08X}\n"),
            K::Texture {
                scale_s, scale_t, ..
            } => format!("X {scale_s} {scale_t}\n"),
            K::GeometryMode { keep, set } => format!("G {keep:06X} {set:06X}\n"),
            K::MoveWord {
                offset,
                index: LIGHT_COLOR,
                data,
            } => format!("C {offset} {data:08X}\n"),
            K::MoveMemOffset {
                index: LIGHT,
                offset,
                address,
                ..
            } => format!("M {} {address:08X}\n", (offset as i32 - 24) / 24),
            K::SetTileSize {
                uls,
                ult,
                tile,
                lrs,
                lrt,
            } => format!("S {tile} {uls} {ult} {lrs} {lrt}\n"),
            K::SetTile { format, params, .. } => format!(
                "P {format} {} {} {}\n",
                (params >> 24) & 7,
                (params >> 18) & 3,
                (params >> 8) & 3
            ),
            K::SetFogColor { rgba: [r, g, b, a] } => format!("F {r} {g} {b} {a}\n"),
            _ => String::new(),
        };
    }
    out
}

fn water_rows(session: &RomSession, level: u16) -> Vec<(String, Vec<String>)> {
    let mut rows = Vec::new();
    let areas = session.level().map(|l| l.area_ids()).unwrap_or_default();
    for area in areas {
        let mut counts = BTreeMap::<u32, usize>::new();
        for s in session.water_surfaces(area).unwrap_or_default() {
            let place = counts.entry(s.number).or_default();
            let corners = s.corners.as_flattened().iter().map(i16::to_string);
            let row = [
                s.water_box.to_string(),
                s.height.to_string(),
                corners.collect::<Vec<_>>().join(" "),
                format!("{:08X}", s.texture),
                s.color[3].to_string(),
                s.texture_coordinates[0][1].to_string(),
                s.texture_coordinates[1][0].to_string(),
            ];
            let key = format!("water:{level:02X}:{area:02X}:{:04X}:{place}", s.number);
            rows.push((key, row.to_vec()));
            *place += 1;
        }
    }
    rows
}

fn geometry(model: &LevelModel) -> (usize, Vec<[u32; 3]>) {
    let mut positions: Vec<[u32; 3]> = model
        .model
        .meshes
        .iter()
        .flat_map(|m| {
            m.indices
                .iter()
                .map(|i| m.positions[*i as usize].map(f32::to_bits))
        })
        .collect();
    positions.sort_unstable();
    (model.model.triangle_count, positions)
}

pub fn run(r: &mut Ctx) {
    r.section("decomp ROM F3DEX2 display lists vs HackerSM64 sources and retail geometry");
    let Some(rom) = r.decomp_rom() else { return };
    let Some(golden) = r.golden("decomp") else {
        return;
    };
    let sessions = RomSession::from_bytes(rom).and_then(|decomp| {
        let retail = RomSession::from_bytes(r.rom.clone())?;
        Ok((decomp, retail))
    });
    let (mut decomp, mut retail) = match sessions {
        Ok(s) => s,
        Err(e) => return r.check("open ROMs", false, || e.to_string()),
    };
    let mut got = BTreeMap::new();
    let mut surfaces = BTreeMap::new();
    let mut water = BTreeMap::new();
    let mut errors = Vec::new();
    let mut microcodes = Vec::new();
    let mut different_areas = Vec::new();
    let mut triangles = 0;
    for id in level_ids(&retail) {
        if decomp.load_level(id).is_ok() {
            water.extend(water_rows(&decomp, id));
        }
        let (level, original) = match (decomp.load_level(id), retail.load_level(id)) {
            (Ok(a), Ok(b)) => (a, b),
            (a, b) => {
                errors.push(format!("{id:02X}: {:?} {:?}", a.err(), b.err()));
                continue;
            }
        };
        for model in &level.models {
            if let Some(e) = &model.error {
                errors.push(format!("{id:02X} {:?}: {e}", model.source));
            }
            for list in model.display_lists.iter() {
                let list = &list.display_list;
                if !microcodes.contains(&list.microcode) {
                    microcodes.push(list.microcode);
                }
                for stop in list.stops() {
                    errors.push(format!("{id:02X}: stopped at {:08X}", stop.seg_address));
                }
                let text = text(list);
                let sha1 = sha1_hex(text.as_bytes());
                got.insert(
                    format!("f3d:{:08X}:{}", list.address, &sha1[..16]),
                    text.lines().count().to_string(),
                );
            }
        }
        for model in &level.models {
            let source = match model.source {
                ModelSource::Area(area) => format!("A{area:02X}"),
                ModelSource::GeoModel(id) | ModelSource::DisplayListModel(id) => {
                    format!("M{id:04X}")
                }
            };
            let lists = model.geo_layout.iter().flat_map(|g| &g.display_lists);
            for s in lists.filter_map(|d| d.moving) {
                let color = u32::from_be_bytes(s.color);
                let row = [
                    format!("{:08X}", s.vertices),
                    format!("{:08X}", s.texture),
                    s.vertex_count.to_string(),
                    format!("{color:08X}"),
                    s.layer.to_string(),
                ];
                surfaces.insert(
                    format!("movtex:{id:02X}:{source}:{:04X}", s.id),
                    row.to_vec(),
                );
            }
        }
        for area in level.area_ids() {
            let source = GeoSource::Area(area);
            let pair = (level.model(source), original.model(source));
            let (Some(a), Some(b)) = pair else {
                different_areas.push(format!("{id:02X}:{area:02X} missing"));
                continue;
            };
            let (a, b) = (geometry(a), geometry(b));
            triangles += a.0;
            let same = if DIFFERENT_AREAS.contains(&(id, area)) {
                a.0 == b.0 && a.1 != b.1
            } else {
                a == b
            };
            if !same {
                different_areas.push(format!("{id:02X}:{area:02X} {} vs {}", a.0, b.0));
            }
        }
    }
    r.check("every display list is decoded", errors.is_empty(), || {
        errors.join("; ")
    });
    r.eq("microcode", microcodes, vec![Microcode::F3dex2]);
    let want_surfaces: BTreeMap<_, _> = golden
        .iter()
        .filter(|(k, _)| k.starts_with("movtex:"))
        .map(|(k, row)| (k.clone(), row[1..].to_vec()))
        .collect();
    r.check(
        &format!(
            "{} surfaces with moving textures match the sources",
            want_surfaces.len()
        ),
        surfaces == want_surfaces && !surfaces.is_empty(),
        || format!("got {surfaces:?}, want {want_surfaces:?}"),
    );
    let want_water: BTreeMap<_, _> = golden
        .iter()
        .filter(|(k, _)| k.starts_with("water:"))
        .map(|(k, row)| (k.clone(), row.clone()))
        .collect();
    r.check(
        &format!(
            "{} surfaces of water and mist match the sources",
            want_water.len()
        ),
        water == want_water && !water.is_empty(),
        || format!("got {water:?}, want {want_water:?}"),
    );
    let want: BTreeMap<String, String> = golden
        .into_iter()
        .filter(|(k, _)| k.starts_with("f3d:"))
        .map(|(k, row)| (k, row[1].clone()))
        .collect();
    let missing: Vec<&String> = want.keys().filter(|k| !got.contains_key(*k)).collect();
    let extra: Vec<&String> = got.keys().filter(|k| !want.contains_key(*k)).collect();
    r.check(
        &format!(
            "{} display lists match the sources (vertices, triangles, textures, lights)",
            want.len()
        ),
        missing.is_empty() && extra.is_empty() && !want.is_empty(),
        || {
            let sample = |v: &[&String]| format!("{} {:?}", v.len(), &v[..v.len().min(8)]);
            format!("missing {}, extra {}", sample(&missing), sample(&extra))
        },
    );
    r.check(
        &format!("{triangles} triangles of every area are where the retail ROM has them"),
        different_areas.is_empty() && triangles > 0,
        || different_areas.join("; "),
    );
}
