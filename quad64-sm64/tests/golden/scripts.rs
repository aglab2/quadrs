use crate::format::{Sections, hex, hex2, hex8, lines_sha1, row, sha1_hex, text_sha1};
use crate::levels::RETAIL_LEVELS;
use quad64_sm64::{
    BehaviorNames, ObjectCombos, RomDescriptor, RomFormat, RomRegion, RomSession, SegmentBank,
    SegmentBanks, behavior_names_file_name, compare_names, decode_header, decode_mio0,
    find_jals_in_function, find_segment_02, object_combos_file_name, parse_behavior_script,
    parse_level_script_with, seg02_init_function,
};
use std::collections::BTreeSet;

pub const BEHAVIOR_LEVEL: u16 = 0x10;
const REGIONS: [(RomRegion, &str); 5] = [
    (RomRegion::NorthAmerica, "NA"),
    (RomRegion::Europe, "EU"),
    (RomRegion::Japan, "JP"),
    (RomRegion::JapanShindou, "JS"),
    (RomRegion::IQue, "IQ"),
];

pub fn rom_info(rom: &[u8]) -> Sections {
    let session = RomSession::from_bytes(rom.to_vec())?;
    let mut rows = Vec::new();
    for (format, tag) in [
        (RomFormat::Z64, "z64"),
        (RomFormat::V64, "v64"),
        (RomFormat::N64, "n64"),
    ] {
        let reopened = RomSession::from_bytes(session.encoded(format))?;
        assert!(reopened.data() == rom, "{tag} changes the ROM");
        let m = reopened.metadata();
        for (name, text) in [
            ("Internal Name", m.internal_name),
            ("Region", m.region.label().into()),
            ("Endianness", m.format.endian_label().into()),
            ("Size (MB)", (m.size / 1024 / 1024).to_string()),
        ] {
            rows.push(row! { "id": format!("{tag}:{name}"), "text": text });
        }
    }
    Ok(vec![("rom_info", rows)])
}

pub fn level_scripts(rom: &[u8]) -> Sections {
    let mut session = RomSession::from_bytes(rom.to_vec())?;
    let mut rows = Vec::new();
    for id in RETAIL_LEVELS {
        session.load_level(id)?;
        for (i, e) in session.dump_levelscript()?.entries.iter().enumerate() {
            rows.push(row! {
                "id": format!("{id:02X}:{i:04}"),
                "seg": hex8(e.seg_address),
                "rom": e.rom_address.map(hex8),
                "bytes": hex(&e.bytes),
                "text": e.description,
            });
        }
    }
    Ok(vec![("level_scripts", rows)])
}

fn bank_row(id: String, rom: &[u8], bank: &SegmentBank, resolved: Option<u32>) -> String {
    let data = bank.bytes(rom);
    row! {
        "id": id,
        "rom": hex8(bank.rom_start),
        "compressed": bank.is_compressed,
        "size": data.len(),
        "sha1": sha1_hex(data),
        "offset_40": resolved.map(hex8),
    }
}

pub fn segments(rom: &[u8]) -> Sections {
    let rom = RomDescriptor::from_bytes(rom.to_vec())?;
    let (function, ram_to_rom) = seg02_init_function(rom.region);
    let mut setup: Vec<String> = find_jals_in_function(&rom.data, function, ram_to_rom)?
        .iter()
        .enumerate()
        .map(|(i, call)| {
            row! {
                "id": format!("call:{i:02}"),
                "target": hex8(call.target),
                "args": call.args.iter().map(|a| hex8(*a)).collect::<Vec<_>>(),
            }
        })
        .collect();
    let s = find_segment_02(&rom.data, rom.region)?;
    setup.push(row! {
        "id": "segment_02",
        "start": hex8(s.rom_start),
        "end": hex8(s.rom_end),
        "mio0": s.is_mio0,
        "fake_mio0": s.is_fake_mio0,
        "uncompressed_offset": hex8(s.uncompressed_offset),
    });

    let mut banks = SegmentBanks::for_rom(&rom)?;
    let mut rows: Vec<String> = banks
        .global_banks()
        .map(|(segment, bank)| bank_row(format!("startup:{segment:02X}"), &rom.data, bank, None))
        .collect();
    for id in RETAIL_LEVELS {
        banks.clear_level();
        parse_level_script_with(&rom.data, &mut banks, id, 0x15, 0)?;
        for (segment, bank) in banks.global_banks() {
            let resolved = banks.resolve_parts(segment, 0x40, None).ok();
            rows.push(bank_row(
                format!("{id:02X}:{segment:02X}"),
                &rom.data,
                bank,
                resolved,
            ));
        }
        for (area, segment, bank) in banks.area_banks() {
            let resolved = banks.resolve_parts(segment, 0x40, Some(area)).ok();
            let id = format!("{id:02X}:{segment:02X}:area:{area:02X}");
            rows.push(bank_row(id, &rom.data, bank, resolved));
        }
    }
    Ok(vec![("segment_setup", setup), ("segments", rows)])
}

pub fn mio0(rom: &[u8]) -> Sections {
    let mut rows = Vec::new();
    for at in (0..rom.len()).step_by(4) {
        let block = &rom[at..];
        if !block.starts_with(b"MIO0") {
            continue;
        }
        let (Ok(header), Ok(data)) = (decode_header(block), decode_mio0(block)) else {
            continue;
        };
        rows.push(row! {
            "id": hex8(at as u32),
            "size": header.dest_size,
            "compressed_offset": header.comp_offset,
            "uncompressed_offset": header.uncomp_offset,
            "sha1": sha1_hex(&data),
        });
    }
    Ok(vec![("mio0", rows)])
}

pub fn behavior_banks(rom: &RomDescriptor) -> quad64_core::Result<SegmentBanks> {
    let mut banks = SegmentBanks::for_rom(rom)?;
    banks.clear_level();
    parse_level_script_with(&rom.data, &mut banks, BEHAVIOR_LEVEL, 0x15, 0)?;
    Ok(banks)
}

pub fn known_behaviors(region: RomRegion) -> BTreeSet<u32> {
    let names = BehaviorNames::bundled();
    let combos = ObjectCombos::bundled(region, &names);
    let named = names.entries().iter().map(|e| e.behavior);
    named
        .chain(combos.entries().iter().map(|c| c.behavior))
        .collect()
}

pub fn behaviors(rom: &[u8]) -> Sections {
    let rom = RomDescriptor::from_bytes(rom.to_vec())?;
    let banks = behavior_banks(&rom)?;
    let mut rows = Vec::new();
    for b in known_behaviors(rom.region) {
        match parse_behavior_script(banks.with_rom(&rom.data), b) {
            Ok(script) => rows.extend(script.commands.iter().enumerate().map(|(i, c)| {
                row! {
                    "id": format!("{b:08X}:{i:04}"),
                    "seg": hex8(c.seg_address),
                    "rom": c.rom_address.map(hex8),
                    "bytes": hex(&c.bytes),
                    "text": c.description(),
                }
            })),
            Err(e) => rows.push(row! { "id": format!("{b:08X}:error"), "error": e.to_string() }),
        }
    }
    Ok(vec![("behaviors", rows)])
}

pub fn data_files(_: &[u8]) -> Sections {
    let names = BehaviorNames::bundled();
    let lines: Vec<String> = names
        .entries()
        .iter()
        .map(|e| format!("{:08X}\t{}", e.behavior, e.name))
        .collect();
    let mut rows = vec![row! {
        "id": "behavior_names",
        "file": behavior_names_file_name(RomRegion::NorthAmerica),
        "entries": lines.len(),
        "sha1": lines_sha1(&lines),
    }];
    for (region, tag) in REGIONS {
        let combos = ObjectCombos::bundled(region, &names);
        let lines: Vec<String> = combos
            .entries()
            .iter()
            .map(|c| {
                serde_json::json!([
                    c.name,
                    hex2(c.model_id),
                    hex8(c.model_address),
                    hex8(c.behavior),
                    c.behavior_name,
                    c.bp_names,
                    c.bp_descriptions,
                ])
                .to_string()
            })
            .collect();
        let mut sorted: Vec<&str> = combos.entries().iter().map(|c| c.name.as_str()).collect();
        sorted.sort_by(|a, b| compare_names(a, b));
        sorted.dedup();
        rows.push(row! {
            "id": format!("object_combos:{tag}"),
            "file": object_combos_file_name(region),
            "entries": lines.len(),
            "sha1": lines_sha1(&lines),
            "names": sorted.len(),
            "sorted_names_sha1": text_sha1(&sorted.join("\n")),
        });
    }
    Ok(vec![("data_files", rows)])
}
