//! GeoLayouts: Rust parse_level_geo_layouts vs the ORIGINAL C# GeoScripts traversal (golden/geolayout.tsv, from tools/oracle/geolayout).

use crate::ctx::{Ctx, sha1_hex};
use quad64_sm64::{
    GeoCommandKind, GeoSource, LEVEL_IDS, RomDescriptor, SegmentBanks, parse_level_geo_layouts,
};
use std::collections::BTreeMap;

const DUMP_LEVEL: u16 = 0x09;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

fn lines_sha1(rows: &[String]) -> String {
    let text: String = rows.iter().map(|r| format!("{r}\n")).collect();
    sha1_hex(text.as_bytes())
}

pub fn run(r: &mut Ctx) {
    r.section("geo layouts vs original Quad64 GeoScripts");
    let Some(want) = r.golden("geolayout") else {
        return;
    };
    let rom = match RomDescriptor::from_bytes(r.rom.clone()) {
        Ok(d) => d,
        Err(e) => {
            r.check("RomDescriptor::from_bytes", false, || e.to_string());
            return;
        }
    };
    let mut banks = match SegmentBanks::for_rom(&rom) {
        Ok(b) => b,
        Err(e) => {
            r.check("SegmentBanks::for_rom", false, || e.to_string());
            return;
        }
    };

    let mut got: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut errors = Vec::new();
    let (mut typed, mut unknown, mut dl_refs) = (0usize, 0usize, 0usize);
    for (name, id) in LEVEL_IDS {
        banks.clear_level();
        let layouts = match parse_level_geo_layouts(&rom.data, &mut banks, id) {
            Ok(l) => l,
            Err(e) => {
                errors.push(format!("{name}: {e}"));
                got.insert(format!("{id:02X}:fail"), vec!["1".into()]);
                continue;
            }
        };
        for (inv, lg) in layouts.iter().enumerate() {
            let key = format!("{id:02X}:{inv:03}");
            let cmds: Vec<String> = lg
                .layout
                .flatten()
                .iter()
                .map(|n| {
                    if matches!(n.command.kind, GeoCommandKind::Unknown { .. }) {
                        unknown += 1;
                    } else {
                        typed += 1;
                    }
                    format!(
                        "{:08X}\t{:08X}\t{}",
                        n.seg_address,
                        n.rom_address.unwrap_or(0xFFFF_FFFF),
                        hex(n.command.raw())
                    )
                })
                .collect();
            let dls: Vec<String> = lg
                .layout
                .display_lists
                .iter()
                .map(|d| {
                    format!(
                        "{}\t{:08X}\t{}\t{}\t{}\t{:08X}\t{}",
                        d.layer,
                        d.address,
                        d.offset[0],
                        d.offset[1],
                        d.offset[2],
                        d.scale,
                        u8::from(d.first_use)
                    )
                })
                .collect();
            dl_refs += dls.len();
            let (kind, sid) = match lg.source {
                GeoSource::Area(a) => ("A", a.into()),
                GeoSource::Model(m) => ("M", m),
            };
            got.insert(
                key.clone(),
                vec![
                    kind.into(),
                    format!("{sid:02X}"),
                    format!("{:08X}", lg.layout.entry),
                    lg.layout.area.map_or("-".into(), |a| format!("{a:02X}")),
                    u8::from(lg.error.is_some()).to_string(),
                    cmds.len().to_string(),
                    lines_sha1(&cmds),
                    dls.len().to_string(),
                    lines_sha1(&dls),
                ],
            );
            if id == DUMP_LEVEL {
                for (i, c) in cmds.iter().enumerate() {
                    got.insert(
                        format!("{key}:c{i:04}"),
                        c.split('\t').map(str::to_string).collect(),
                    );
                }
                for (i, d) in dls.iter().enumerate() {
                    got.insert(
                        format!("{key}:d{i:04}"),
                        d.split('\t').map(str::to_string).collect(),
                    );
                }
            }
        }
    }
    r.check("every level's geo layouts parse", errors.is_empty(), || {
        errors.join("; ")
    });
    r.eq("row count", got.len(), want.len());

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
    r.check(
        "every area/model geo layout matches original (commands, rom addrs, display list refs, offsets, scale)",
        mismatches.is_empty(),
        || mismatches.join("; "),
    );
    r.check(
        "typed commands and display list refs present",
        typed > 0 && dl_refs > 0,
        || format!("typed {typed}, dl refs {dl_refs}"),
    );
    r.check(
        "unknown opcodes preserved as opaque nodes",
        unknown > 0,
        || "no Unknown variants seen".into(),
    );
}
