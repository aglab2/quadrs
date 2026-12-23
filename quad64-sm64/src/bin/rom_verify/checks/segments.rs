//! Segment banks: Rust SegmentBanks vs the ORIGINAL C# segment state (golden/segments.tsv, from tools/oracle/segments).

use crate::ctx::{Ctx, sha1_hex};
use quad64_sm64::{
    LEVEL_IDS, RomDescriptor, SegmentBank, SegmentBanks, find_jals_in_function, find_segment_02,
    parse_level_script_with, seg02_init_function,
};
use std::collections::BTreeMap;

fn bank_row(bank: &SegmentBank, resolved: Option<u32>) -> Vec<String> {
    let mut row = vec![
        format!("{:08X}", bank.rom_start),
        u8::from(bank.is_compressed).to_string(),
        bank.data.len().to_string(),
        sha1_hex(&bank.data),
    ];
    if let Some(r) = resolved {
        row.push(format!("{r:08X}"));
    }
    row
}

pub fn run(r: &mut Ctx) {
    r.section("segment banks vs original Quad64 ROM/AssemblyReader");
    let Some(want) = r.golden("segments") else {
        return;
    };
    let rom = match RomDescriptor::from_bytes(r.rom.clone()) {
        Ok(d) => d,
        Err(e) => {
            r.check("RomDescriptor::from_bytes", false, || e.to_string());
            return;
        }
    };

    let mut got: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut errors = Vec::new();
    let (func, ram_to_rom) = seg02_init_function(rom.region);
    match find_jals_in_function(&rom.data, func, ram_to_rom) {
        Ok(calls) => {
            for (i, c) in calls.iter().enumerate() {
                let mut row = vec![format!("{:08X}", c.target)];
                row.extend(c.args.iter().map(|a| format!("{a:08X}")));
                got.insert(format!("jal:{i:02}"), row);
            }
        }
        Err(e) => errors.push(format!("find_jals_in_function: {e}")),
    }
    match find_segment_02(&rom.data, rom.region) {
        Ok(s) => {
            got.insert(
                "seg02".into(),
                vec![
                    format!("{:08X}", s.rom_start),
                    format!("{:08X}", s.rom_end),
                    u8::from(s.is_mio0).to_string(),
                    u8::from(s.is_fake_mio0).to_string(),
                    format!("{:08X}", s.uncompressed_offset),
                ],
            );
        }
        Err(e) => errors.push(format!("find_segment_02: {e}")),
    }

    let mut banks = match SegmentBanks::for_rom(&rom) {
        Ok(b) => b,
        Err(e) => {
            r.check("SegmentBanks::for_rom", false, || e.to_string());
            return;
        }
    };
    for (seg, bank) in banks.global_banks() {
        got.insert(format!("init:{seg:02X}"), bank_row(bank, None));
    }
    for (name, id) in LEVEL_IDS {
        banks.clear_level();
        if let Err(e) = parse_level_script_with(&rom.data, &mut banks, id, 0x15, 0) {
            errors.push(format!("{name}: {e}"));
            continue;
        }
        let resolve =
            |seg: u8, area: Option<u8>| banks.resolve_parts(seg, 0x40, area).unwrap_or(0xFFFF_FFFF);
        for (seg, bank) in banks.global_banks() {
            got.insert(
                format!("{id:02X}:G:{seg:02X}"),
                bank_row(bank, Some(resolve(seg, None))),
            );
        }
        for (area, seg, bank) in banks.area_banks() {
            got.insert(
                format!("{id:02X}:A{area:02X}:{seg:02X}"),
                bank_row(bank, Some(resolve(seg, Some(area)))),
            );
        }
    }
    r.check(
        "segment setup and every level parse succeed",
        errors.is_empty(),
        || errors.join("; "),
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
        "seg02 discovery, 0x02/0x15 init and per-level banks match original (start, mio0, data sha1, resolve)",
        mismatches.is_empty(),
        || mismatches.join("; "),
    );
}
