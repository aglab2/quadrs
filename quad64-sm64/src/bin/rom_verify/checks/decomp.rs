//! HackerSM64 decomp ROM vs the build that produced it (golden/decomp.tsv, from
//! tools/oracle/decomp: linker symbols and the uncompressed segment files).

use crate::ctx::{Ctx, sha1_hex};
use quad64_sm64::{DecompLayout, SegmentBanks, decode_lz4t, is_lz4t};
use std::collections::BTreeMap;

type Golden = BTreeMap<String, Vec<String>>;

pub fn run(r: &mut Ctx) {
    r.section("decomp ROM vs HackerSM64 build output");
    let Some(rom) = r.decomp_rom() else { return };
    let Some(want) = r.golden("decomp") else {
        return;
    };
    r.eq(
        "golden data belongs to this ROM",
        sha1_hex(&rom),
        want["rom"][0].clone(),
    );
    layout(r, &rom, &want);
    blocks(r, &rom, &want);
}

fn layout(r: &mut Ctx, rom: &[u8], want: &Golden) {
    match DecompLayout::detect(rom) {
        Ok(Some(l)) => {
            let hex = |v: &[u32]| v.iter().map(|v| format!("{v:08X}")).collect::<Vec<_>>();
            r.eq(
                "level script segment and entry point",
                hex(&[l.scripts.0, l.scripts.1, l.script_entry]),
                want["scripts"].clone(),
            );
            r.eq(
                "segment 0x02 location",
                hex(&[l.segment_02.0, l.segment_02.1]),
                want["segment2"].clone(),
            );
        }
        other => r.check("DecompLayout::detect", false, || format!("{other:?}")),
    }
    let vanilla = DecompLayout::detect(&r.rom);
    r.check(
        "the retail ROM is not taken for a decomp ROM",
        matches!(vanilla, Ok(None)),
        || format!("{vanilla:?}"),
    );
}

fn blocks(r: &mut Ctx, rom: &[u8], want: &Golden) {
    let found: Vec<String> = (0..rom.len().saturating_sub(16))
        .step_by(4)
        .filter(|at| is_lz4t(&rom[*at..]) && rom[at + 10..at + 12] == [0, 0])
        .map(|at| format!("block:{at:08X}"))
        .collect();
    let expected: Vec<String> = want
        .keys()
        .filter(|k| k.starts_with("block:"))
        .cloned()
        .collect();
    r.eq("LZ4T block offsets", found, expected.clone());
    let bad: Vec<String> = expected
        .iter()
        .filter_map(|key| {
            let at = usize::from_str_radix(&key[6..], 16).ok()?;
            let row = &want[key];
            match decode_lz4t(&rom[at..]) {
                Ok(d) if d.len().to_string() == row[0] && sha1_hex(&d) == row[1] => None,
                Ok(d) => Some(format!("{}: {} bytes, {}", row[2], d.len(), sha1_hex(&d))),
                Err(e) => Some(format!("{}: {e}", row[2])),
            }
        })
        .collect();
    r.check(
        "every LZ4T block unpacks to the file that was packed (len + sha1)",
        bad.is_empty(),
        || bad.join("; "),
    );
    let banks = quad64_sm64::RomDescriptor::from_bytes(rom.to_vec())
        .and_then(|rom| SegmentBanks::for_rom(&rom));
    match banks {
        Ok(banks) => {
            let key = format!("block:{}", want["segment2"][0]);
            r.eq(
                "segment 0x02 bank content",
                banks.with_rom(rom).data(0x02, None).map(sha1_hex),
                want.get(&key).map(|row| row[1].clone()),
            );
        }
        Err(e) => r.check("SegmentBanks::for_rom", false, || e.to_string()),
    }
}
