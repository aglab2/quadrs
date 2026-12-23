//! ROM mutation rules: Rust RomWrite for objects and warps vs the ORIGINAL C# Object3D/Warp/WarpInstant
//! updateROMData (golden/mutation.tsv, from tools/oracle/mutation).

use crate::ctx::{Ctx, sha1_hex};
use quad64_sm64::{
    AreaWarps, LEVEL_IDS, Level, MacroObject, Object3D, ObjectData, RomDescriptor, RomWrite,
    SegmentBanks, SpecialObject, parse_level, warps_from_script,
};
use std::collections::BTreeMap;

const KINDS: [&str; 6] = ["O", "M", "S", "W", "P", "I"];

pub(super) fn mutate_regular(d: &mut ObjectData, k: usize) {
    if k.is_multiple_of(5) {
        d.set_all_acts(true);
    } else {
        d.set_act_mask(((d.act_mask() as usize ^ (k * 7)) & 0x3F) as u8);
    }
    d.model_id ^= 0x5A;
    d.position[0] ^= 0x1234;
    d.position[1] ^= 0x8001u16 as i16;
    d.position[2] ^= 0x0F0F;
    d.rotation[0] ^= 0x2222;
    d.rotation[1] ^= 0x4444;
    d.rotation[2] ^= 0x1111;
    xor_common(d);
}

pub(super) fn mutate_placed(preset_id: &mut u16, d: &mut ObjectData, k: usize) {
    *preset_id = (*preset_id ^ (k as u16 & 0x3F)) & 0x1FF;
    d.model_id ^= 0x5A;
    d.position[0] ^= 0x1234;
    d.position[1] ^= 0x8001u16 as i16;
    d.position[2] ^= 0x0F0F;
    d.rotation[1] ^= if k.is_multiple_of(2) {
        0x8123u16 as i16
    } else {
        (0x0101 + k % 97) as i16
    };
    xor_common(d);
}

fn xor_common(d: &mut ObjectData) {
    for (b, x) in d.behavior_params.iter_mut().zip([0x11, 0x22, 0x33, 0x44]) {
        *b ^= x;
    }
    d.behavior ^= 0x00AB_CDEF;
}

fn mutate_warps(a: &mut AreaWarps) {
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
}

fn encoded<T: RomWrite + Clone>(item: &T, force: impl FnOnce(&mut T)) -> String {
    let mut c = item.clone();
    force(&mut c);
    c.patch_verbatim().map_or_else(String::new, |p| {
        p.bytes.iter().map(|b| format!("{b:02X}")).collect()
    })
}

struct Roms {
    verbatim: Vec<Vec<u8>>,
    all_verbatim: Vec<u8>,
    all_preserving: Vec<u8>,
    identity_verbatim: Vec<u8>,
    identity_preserving: Vec<u8>,
    errors: Vec<String>,
}

impl Roms {
    fn write<T: RomWrite>(&mut self, kind: usize, original: &T, edited: &T) {
        let verbatim = |item: &T, rom: &mut Vec<u8>| match item.patch_verbatim() {
            Some(p) => p.apply(rom),
            None => Ok(()),
        };
        let results = [
            verbatim(original, &mut self.identity_verbatim),
            verbatim(edited, &mut self.verbatim[kind]),
            verbatim(edited, &mut self.all_verbatim),
            original.write_rom(&mut self.identity_preserving).map(drop),
            edited.write_rom(&mut self.all_preserving).map(drop),
        ];
        for e in results.into_iter().filter_map(Result::err) {
            self.errors.push(format!("{}: {e}", KINDS[kind]));
        }
    }
}

pub fn run(r: &mut Ctx) {
    r.section("ROM mutation rules vs original Quad64 Object3D/Warp/WarpInstant updateROMData");
    let Some(want) = r.golden("mutation") else {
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

    let mut roms = Roms {
        verbatim: vec![rom.data.clone(); KINDS.len()],
        all_verbatim: rom.data.clone(),
        all_preserving: rom.data.clone(),
        identity_verbatim: rom.data.clone(),
        identity_preserving: rom.data.clone(),
        errors: Vec::new(),
    };
    let mut got: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut counter = [0usize; 3];
    let mut written = [0usize; 6];
    let mut parsed: Vec<(Level, Vec<AreaWarps>)> = Vec::new();
    for (name, id) in LEVEL_IDS {
        let level = match parse_level(&rom, &mut banks, id) {
            Ok(l) => l,
            Err(e) => {
                roms.errors.push(format!("{name}: {e}"));
                continue;
            }
        };
        let warps = match warps_from_script(&level.script) {
            Ok(w) => w,
            Err(e) => {
                roms.errors.push(format!("{name} warps: {e}"));
                continue;
            }
        };
        for (ai, area) in level.areas.iter().enumerate() {
            let mut row = |kind: usize, oi: usize, identity: String, mutated: String| {
                got.insert(
                    format!("E:{}:{id:02X}:{ai}:{oi}", KINDS[kind]),
                    vec![identity, mutated],
                );
            };
            for (oi, o) in area.objects.iter().enumerate() {
                let mut m: Object3D = *o;
                mutate_regular(&mut m.data, counter[0]);
                counter[0] += 1;
                written[0] += usize::from(o.address.is_some());
                roms.write(0, o, &m);
                let force = |c: &mut Object3D| c.address = Some(0);
                row(0, oi, encoded(o, force), encoded(&m, force));
            }
            for (oi, o) in area.macro_objects.iter().enumerate() {
                let mut m: MacroObject = *o;
                mutate_placed(&mut m.preset_id, &mut m.data, counter[1]);
                counter[1] += 1;
                written[1] += usize::from(o.address.is_some());
                roms.write(1, o, &m);
                let force = |c: &mut MacroObject| c.address = Some(0);
                row(1, oi, encoded(o, force), encoded(&m, force));
            }
            for (oi, o) in area.special_objects.iter().enumerate() {
                let mut m: SpecialObject = *o;
                mutate_placed(&mut m.preset_id, &mut m.data, counter[2]);
                counter[2] += 1;
                written[2] += usize::from(o.address.is_some());
                roms.write(2, o, &m);
                let force = |c: &mut SpecialObject| c.address = Some(0);
                row(2, oi, encoded(o, force), encoded(&m, force));
            }
        }
        for a in &warps {
            let mut m = a.clone();
            mutate_warps(&mut m);
            for (o, e) in a.warps.iter().zip(&m.warps) {
                written[3] += usize::from(o.rom_address.is_some());
                roms.write(3, o, e);
            }
            for (o, e) in a.painting_warps.iter().zip(&m.painting_warps) {
                written[4] += usize::from(o.rom_address.is_some());
                roms.write(4, o, e);
            }
            for (o, e) in a.instant_warps.iter().zip(&m.instant_warps) {
                written[5] += usize::from(o.rom_address.is_some());
                roms.write(5, o, e);
            }
        }
        parsed.push((level, warps));
    }

    got.insert(
        "counts".into(),
        written.iter().map(usize::to_string).collect(),
    );
    for (kind, data) in KINDS.iter().zip(&roms.verbatim) {
        got.insert(format!("mutated:{kind}"), vec![sha1_hex(data)]);
    }
    got.insert("mutated:all".into(), vec![sha1_hex(&roms.all_verbatim)]);
    let changed = roms
        .all_verbatim
        .iter()
        .zip(&rom.data)
        .filter(|(a, b)| a != b)
        .count();
    got.insert("changed:all".into(), vec![changed.to_string()]);
    got.insert("identity".into(), vec![sha1_hex(&roms.identity_verbatim)]);
    for (i, (old, new)) in rom.data.iter().zip(&roms.identity_verbatim).enumerate() {
        if old != new {
            got.insert(
                format!("idiff:{i:08X}"),
                vec![format!("{old:02X}"), format!("{new:02X}")],
            );
        }
    }

    r.check(
        "every level parses and every object/warp write-back is in bounds",
        roms.errors.is_empty(),
        || roms.errors.join("; "),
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
        "read-only counts, per-object encodings and patched-ROM sha1s match original updateROMData",
        mismatches.is_empty(),
        || mismatches.join("; "),
    );

    let want_all = want.get("mutated:all").and_then(|v| v.first()).cloned();
    r.eq(
        "lossless write-back of fully edited objects/warps equals original bytes",
        Some(sha1_hex(&roms.all_preserving)),
        want_all,
    );
    let lossy: Vec<usize> = roms
        .identity_preserving
        .iter()
        .zip(&roms.identity_verbatim)
        .enumerate()
        .zip(&rom.data)
        .filter(|((_, (p, v)), o)| p != o && v == o)
        .map(|((i, _), _)| i)
        .take(10)
        .collect();
    r.check(
        "lossless write-back of unedited data never changes a byte the original leaves untouched",
        lossy.is_empty(),
        || format!("bytes {lossy:X?}"),
    );
    let reparse_errors: Vec<String> =
        match RomDescriptor::from_bytes(roms.identity_preserving.clone())
            .and_then(|d| SegmentBanks::for_rom(&d).map(|b| (d, b)))
        {
            Err(e) => vec![e.to_string()],
            Ok((d, mut b)) => parsed
                .iter()
                .filter_map(|(level, warps)| {
                    let reparsed = parse_level(&d, &mut b, level.level_id).and_then(|l| {
                        let w = warps_from_script(&l.script)?;
                        Ok((l.areas, w))
                    });
                    match reparsed {
                        Ok((areas, w)) if areas == level.areas && &w == warps => None,
                        Ok(_) => Some(format!("{:02X}: model changed", level.level_id)),
                        Err(e) => Some(format!("{:02X}: {e}", level.level_id)),
                    }
                })
                .collect(),
        };
    r.check(
        "unedited write-back re-parses to the identical object/warp model",
        reparse_errors.is_empty(),
        || reparse_errors.join("; "),
    );
}
