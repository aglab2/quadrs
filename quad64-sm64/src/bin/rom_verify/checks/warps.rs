//! Warps: Rust warps module vs the ORIGINAL C# Warp/WarpInstant (golden/warps.tsv, from tools/oracle/warps).

use crate::ctx::{Ctx, sha1_hex};
use quad64_sm64::{LEVEL_IDS, RomDescriptor, SegmentBanks, parse_level_warps_with};
use std::collections::BTreeMap;

fn address(a: Option<u32>) -> String {
    a.map_or("N/A".into(), |a| format!("0x{a:X}"))
}

pub fn run(r: &mut Ctx) {
    r.section("warps vs original Quad64 Warp/WarpInstant");
    let Some(want) = r.golden("warps") else {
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
    let mut identity = rom.data.clone();
    let mut mutated = rom.data.clone();
    for (name, id) in LEVEL_IDS {
        let areas = match parse_level_warps_with(&rom.data, &mut banks, id) {
            Ok(a) => a,
            Err(e) => {
                errors.push(format!("{name}: {e}"));
                continue;
            }
        };
        for a in &areas {
            let key = |kind: char, i: usize| format!("{id:02X}:{:02X}:{kind}{i:02}", a.area_id);
            for (i, w) in a.warps.iter().enumerate() {
                got.insert(
                    key('W', i),
                    vec![
                        format!("{:02X}", w.from_id),
                        format!("{:02X}", w.to_level),
                        format!("{:02X}", w.to_area),
                        format!("{:02X}", w.to_warp_id),
                        address(w.rom_address),
                        w.to_string(),
                    ],
                );
            }
            for (i, w) in a.painting_warps.iter().enumerate() {
                got.insert(
                    key('P', i),
                    vec![
                        format!("{:02X}", w.from_id),
                        format!("{:02X}", w.to_level),
                        format!("{:02X}", w.to_area),
                        format!("{:02X}", w.to_warp_id),
                        address(w.rom_address),
                        w.to_string(),
                    ],
                );
            }
            for (i, w) in a.instant_warps.iter().enumerate() {
                got.insert(
                    key('I', i),
                    vec![
                        format!("{:02X}", w.trigger_id),
                        format!("{:02X}", w.to_area),
                        w.teleport[0].to_string(),
                        w.teleport[1].to_string(),
                        w.teleport[2].to_string(),
                        address(w.rom_address),
                        w.to_string(),
                    ],
                );
            }
            if let Err(e) = a.write_to(&mut identity) {
                errors.push(format!("{name}: identity write: {e}"));
            }
        }
        for a in areas {
            let mut a = a;
            for w in &mut a.warps {
                w.from_id ^= 0xA5;
                w.to_level ^= 0x3C;
                w.to_area ^= 0x0F;
                w.to_warp_id ^= 0x5A;
            }
            for w in &mut a.painting_warps {
                w.from_id ^= 0xA5;
                w.to_level ^= 0x3C;
                w.to_area ^= 0x0F;
                w.to_warp_id ^= 0x5A;
            }
            for w in &mut a.instant_warps {
                w.trigger_id ^= 0xA5;
                w.to_area ^= 0x0F;
                w.teleport[0] ^= 0x1234;
                w.teleport[1] = (w.teleport[1] as i16 ^ 0x8001u16 as i16).into();
                w.teleport[2] ^= 0x7F7F;
            }
            if let Err(e) = a.write_to(&mut mutated) {
                errors.push(format!("{name}: mutated write: {e}"));
            }
        }
    }
    got.insert("mutated".into(), vec![sha1_hex(&mutated)]);

    r.check(
        "every level's warps parse and write back",
        errors.is_empty(),
        || errors.join("; "),
    );
    r.check(
        "unmodified warps write back byte-identical",
        identity == rom.data,
        || {
            let first = identity.iter().zip(&rom.data).position(|(a, b)| a != b);
            format!("first differing byte at {first:X?}")
        },
    );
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
        "warp/painting/instant fields, address, label and updateROMData writes match original",
        mismatches.is_empty(),
        || mismatches.join("; "),
    );
}
