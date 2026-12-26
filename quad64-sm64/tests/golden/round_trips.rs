use crate::cases::{item_address, write_item};
use crate::edits::{mutate_ids, mutate_instant, mutations, write_lossless, write_verbatim};
use crate::format::{Failure, sha1_hex};
use crate::levels::RETAIL_LEVELS;
use crate::rom;
use crate::scripts::{BEHAVIOR_LEVEL, behavior_banks, known_behaviors};
use crate::textures::segment_02_textures;
use quad64_sm64::{
    BehaviorNames, CommandKind, GeoSource, ModelSource, RomDescriptor, RomFormat, RomSession,
    STARTUP_LEVEL, ScriptDump, SegmentBanks, ServiceError, decode_mio0, decode_texture,
    encode_mio0, parse_all_levels, parse_behavior_script, parse_level_geo_layouts,
    parse_level_script, parse_level_warps,
};

use std::sync::atomic::{AtomicUsize, Ordering};

const EDITED_WARPS_SHA1: &str = "38b9e8886d720821342c4e9a43ba59c261b406df";

#[test]
fn level_scripts_write_back() -> Result<(), Failure> {
    let Some(rom) = rom() else { return Ok(()) };
    let descriptor = RomDescriptor::from_bytes(rom.to_vec())?;
    let mut session = RomSession::from_bytes(rom.to_vec())?;
    let mut written = rom.to_vec();
    let mut unknown = 0;
    for id in RETAIL_LEVELS {
        let script = parse_level_script(&descriptor, id)?;
        script.write_to(&mut written)?;
        session.load_level(id)?;
        let dump = session.dump_levelscript()?;
        let nodes = script.flatten();
        assert_eq!(nodes.len(), dump.entries.len(), "{id:02X}");
        for (node, entry) in nodes.iter().zip(&dump.entries) {
            assert_eq!(node.command.to_bytes(), entry.bytes, "{id:02X}");
            unknown += usize::from(matches!(node.command.kind, CommandKind::Unknown { .. }));
        }
    }
    assert!(unknown > 0);
    assert!(written == rom);
    Ok(())
}

#[test]
fn mio0_blocks_survive_encoding() {
    let Some(rom) = rom() else { return };
    let blocks: Vec<Vec<u8>> = (0..rom.len())
        .step_by(4)
        .filter(|at| rom[*at..].starts_with(b"MIO0"))
        .filter_map(|at| decode_mio0(&rom[at..]).ok())
        .collect();
    assert!(!blocks.is_empty());
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(1, |n| n.get()) {
            scope.spawn(|| {
                while let Some(data) = blocks.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let packed = encode_mio0(data).unwrap();
                    assert!(decode_mio0(&packed).unwrap() == *data);
                }
            });
        }
    });
}

#[test]
fn warps_write_back() -> Result<(), Failure> {
    let Some(rom) = rom() else { return Ok(()) };
    let descriptor = RomDescriptor::from_bytes(rom.to_vec())?;
    let (mut same, mut edited) = (rom.to_vec(), rom.to_vec());
    for id in RETAIL_LEVELS {
        for mut area in parse_level_warps(&descriptor, id)? {
            area.write_to(&mut same)?;
            for w in &mut area.warps {
                mutate_ids([
                    &mut w.from_id,
                    &mut w.to_level,
                    &mut w.to_area,
                    &mut w.to_warp_id,
                ]);
            }
            for w in &mut area.painting_warps {
                mutate_ids([
                    &mut w.from_id,
                    &mut w.to_level,
                    &mut w.to_area,
                    &mut w.to_warp_id,
                ]);
            }
            area.instant_warps.iter_mut().for_each(mutate_instant);
            area.write_to(&mut edited)?;
        }
    }
    assert!(same == rom);
    assert_eq!(sha1_hex(&edited), EDITED_WARPS_SHA1);
    Ok(())
}

#[test]
fn lossless_writes_keep_what_they_do_not_understand() -> Result<(), Failure> {
    let Some(rom) = rom() else { return Ok(()) };
    let mut session = RomSession::from_bytes(rom.to_vec())?;
    let mutations = mutations(&mut session)?;
    let (mut verbatim, mut lossless) = (rom.to_vec(), rom.to_vec());
    let (mut same_verbatim, mut same_lossless) = (rom.to_vec(), rom.to_vec());
    for m in &mutations {
        write_verbatim(&m.before, &mut same_verbatim)?;
        write_lossless(&m.before, &mut same_lossless)?;
        write_verbatim(&m.after, &mut verbatim)?;
        write_lossless(&m.after, &mut lossless)?;
    }
    assert!(lossless == verbatim);
    for (i, old) in rom.iter().enumerate() {
        assert!(
            same_lossless[i] == *old || same_verbatim[i] != *old,
            "{i:X}"
        );
    }
    let reparsed = RomDescriptor::from_bytes(same_lossless)?;
    let original = RomDescriptor::from_bytes(rom.to_vec())?;
    assert!(parse_all_levels(&reparsed)? == parse_all_levels(&original)?);
    Ok(())
}

#[test]
fn sessions_save_every_edit_in_place_and_in_other_formats() -> Result<(), Failure> {
    let Some(rom) = rom() else { return Ok(()) };
    let dir = std::env::temp_dir().join(format!("quad64-golden-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let in_place = dir.join("in_place.z64");
    std::fs::write(&in_place, rom)?;
    let mut s = RomSession::open(&in_place)?;
    let mutations = mutations(&mut RomSession::from_bytes(rom.to_vec())?)?;
    let mut want = rom.to_vec();
    let mut level = None;
    for m in &mutations {
        if level != Some(m.level) {
            s.load_level(m.level)?;
            level = Some(m.level);
        }
        write_verbatim(&m.after, &mut want)?;
        match write_item(&mut s, m.after) {
            Ok(()) => assert!(item_address(&m.before).is_some()),
            Err(ServiceError::ReadOnly) => assert!(item_address(&m.before).is_none()),
            Err(e) => return Err(e.into()),
        }
    }
    assert!(s.is_dirty());
    s.save()?;
    assert!(!s.is_dirty());
    assert!(std::fs::read(&in_place)? == want);
    let v64 = dir.join("saved.v64");
    s.save_as(&v64, RomFormat::V64)?;
    let mut reopened = RomSession::open(&v64)?;
    assert_eq!(reopened.metadata().format, RomFormat::V64);
    assert!(reopened.data() == want);
    let z64 = dir.join("saved.z64");
    reopened.save_as(&z64, RomFormat::Z64)?;
    assert!(std::fs::read(&z64)? == want);
    reopened.load_level(0x09)?;
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn session_views_match_the_parsers() -> Result<(), Failure> {
    let Some(rom) = rom() else { return Ok(()) };
    let descriptor = RomDescriptor::from_bytes(rom.to_vec())?;
    let mut s = RomSession::from_bytes(rom.to_vec())?;
    let mut banks = SegmentBanks::for_rom(&descriptor)?;
    for id in RETAIL_LEVELS {
        for area in s.load_level(id)?.area_ids() {
            s.load_area(area)?;
        }
        let level = s.level()?;
        for lm in &level.models {
            let source = match lm.source {
                ModelSource::Area(a) => GeoSource::Area(a),
                ModelSource::GeoModel(m) | ModelSource::DisplayListModel(m) => GeoSource::Model(m),
            };
            if !level.model(source).is_some_and(|m| std::ptr::eq(m, &**lm)) {
                continue;
            }
            for (i, d) in lm.display_lists.iter().enumerate() {
                let want = ScriptDump::from_display_list(&d.display_list);
                assert!(s.dump_fast3d(source, i)? == want, "{id:02X} {source:?}");
            }
        }
        banks.clear_level();
        let layouts = parse_level_geo_layouts(&descriptor.data, &mut banks, id)?;
        for (i, geo) in layouts.iter().enumerate() {
            if layouts[i + 1..]
                .iter()
                .any(|later| later.source == geo.source)
            {
                continue;
            }
            let dump = s.dump_geolayout(geo.source)?;
            let want: Vec<_> = geo.layout.flatten();
            assert_eq!(dump.entries.len(), want.len(), "{id:02X} {:?}", geo.source);
            for (e, n) in dump.entries.iter().zip(want) {
                assert_eq!(
                    (e.seg_address, e.rom_address, e.bytes.as_slice()),
                    (n.seg_address, n.rom_address, n.command.raw())
                );
            }
        }
    }
    s.load_level(BEHAVIOR_LEVEL)?;
    let banks = behavior_banks(&descriptor)?;
    for address in known_behaviors(descriptor.region) {
        let want = parse_behavior_script(banks.with_rom(&descriptor.data), address)
            .map(|script| ScriptDump::from_behavior(&script, banks.dialect()));
        assert!(s.dump_behavior(address).ok() == want.ok(), "{address:08X}");
    }
    Ok(())
}

#[test]
fn sessions_decode_segment_02_textures() -> Result<(), Failure> {
    let Some(rom) = rom() else { return Ok(()) };
    let mut s = RomSession::from_bytes(rom.to_vec())?;
    s.load_level(0x09)?;
    let bank = s.segments()?.data(0x02, None).unwrap().to_vec();
    let textures = segment_02_textures(&s)?;
    assert!(!textures.is_empty());
    for (id, t) in textures {
        let (w, h) = (t.width as usize, t.height as usize);
        let at = (t.address & 0xFF_FFFF) as usize;
        let data = &bank[at..at + t.format.data_size(w, h)];
        let want = decode_texture(t.format, data, w, h, &[])?;
        assert!(
            s.texture_decode(t.address, t.format, w, h, &[])? == want,
            "{id}"
        );
    }
    Ok(())
}

#[test]
fn levels_without_areas_are_refused() -> Result<(), Failure> {
    let Some(rom) = rom() else { return Ok(()) };
    let mut s = RomSession::from_bytes(rom.to_vec())?;
    let started = s.switch_level(STARTUP_LEVEL)?;
    assert_eq!((started.level_id(), started.current_area_id()), (0x10, 1));
    assert!(matches!(
        s.switch_level(0x30),
        Err(ServiceError::NoAreas(0x30))
    ));
    assert_eq!(s.level()?.level_id(), STARTUP_LEVEL);
    Ok(())
}

#[test]
fn behaviors_are_named() {
    let names = BehaviorNames::bundled();
    for (behavior, name) in [
        (0x0000_0000, "Undefined Behavior"),
        (0x13FF_FFFC, "Undefined Behavior"),
        (0x1300_00AC, "Mr. I particle"),
        (0x1300_2250, "[!] Box"),
    ] {
        assert_eq!(names.name_or_undefined(behavior), name);
    }
}
