//! HackerSM64 built with every `COMPRESS` option vs the files each build packed
//! (golden/decomp_compression.tsv, from tools/oracle/decomp/compression.py).

use super::decomp_service::level_ids;
use crate::ctx::{Ctx, sha1_hex};
use quad64_sm64::find_compressor;
use quad64_sm64::{RomDescriptor, RomSession, SegmentBanks};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::thread;

const LEVELS: usize = 31;
const SUPPORTED: [(&str, &str); 6] = [
    ("mio0", "MIO0"),
    ("lz4t", "LZ4T"),
    ("yay0", "Yay0"),
    ("gzip", "DEFLATE"),
    ("rnc1", "RNC1"),
    ("rnc2", "RNC2"),
];
const UNCOMPRESSED: &str = "uncomp";

type Golden = BTreeMap<String, Vec<String>>;
type Problems = Vec<String>;

fn variant_dir() -> PathBuf {
    std::env::var_os("QUAD64_DECOMP_VARIANTS")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../decomp-variants"))
        })
}

fn blocks(rom: &[u8], variant: &str, format: &str, want: &Golden) -> (usize, Problems) {
    let prefix = format!("{variant}:block:");
    let rows: Vec<_> = want
        .iter()
        .filter_map(|(key, row)| Some((key.strip_prefix(&prefix)?, row)))
        .collect();
    let bad = rows
        .iter()
        .filter_map(|(at, row)| {
            let block = usize::from_str_radix(at, 16)
                .ok()
                .and_then(|at| rom.get(at..));
            let Some((block, found)) = block.and_then(|b| Some((b, find_compressor(b)?))) else {
                return Some(format!("{}: not recognized", row[2]));
            };
            if found.name() != format {
                return Some(format!("{}: taken for {}", row[2], found.name()));
            }
            match found.decode(block) {
                Ok(d) if d.len().to_string() == row[0] && sha1_hex(&d) == row[1] => None,
                Ok(d) => Some(format!("{}: {} bytes, {}", row[2], d.len(), sha1_hex(&d))),
                Err(e) => Some(format!("{}: {e}", row[2])),
            }
        })
        .collect();
    (rows.len(), bad)
}

fn levels(rom: Vec<u8>) -> Problems {
    let mut session = match RomSession::from_bytes(rom) {
        Ok(s) => s,
        Err(e) => return vec![e.to_string()],
    };
    let levels = level_ids(&session);
    let mut problems: Problems = levels
        .iter()
        .filter_map(|id| {
            let error = session.load_level(*id).err()?;
            Some(format!("{id:02X}: {error}"))
        })
        .collect();
    if levels.len() != LEVELS {
        problems.push(format!("{} levels", levels.len()));
    }
    problems
}

pub fn run(r: &mut Ctx) {
    r.section("decomp ROMs in every compression format vs HackerSM64 build output");
    let Some(want) = r.golden("decomp_compression") else {
        return;
    };
    let mut roms = BTreeMap::new();
    for variant in SUPPORTED.iter().map(|(v, _)| *v).chain([UNCOMPRESSED]) {
        let path = variant_dir().join(variant).join("sm64.z64");
        match std::fs::read(&path) {
            Ok(rom) => {
                r.eq(
                    &format!("{variant}: golden data belongs to this ROM"),
                    sha1_hex(&rom),
                    want[&format!("{variant}:rom")][0].clone(),
                );
                roms.insert(variant, rom);
            }
            Err(e) => r.check(&format!("{variant}: ROM"), false, || {
                format!("{}: {e}", path.display())
            }),
        }
    }
    let opened: BTreeMap<&str, Problems> = thread::scope(|scope| {
        let running: Vec<_> = SUPPORTED
            .iter()
            .map(|(v, _)| *v)
            .chain([UNCOMPRESSED])
            .filter_map(|v| Some((v, roms.get(v)?.clone())))
            .map(|(v, rom)| (v, scope.spawn(move || levels(rom))))
            .collect();
        running
            .into_iter()
            .map(|(v, job)| (v, job.join().unwrap()))
            .collect()
    });
    for (variant, format) in SUPPORTED {
        let Some(rom) = roms.get(variant) else {
            continue;
        };
        let (count, bad) = blocks(rom, variant, format, &want);
        r.check(
            &format!("{variant}: {count} blocks unpack to the files that were packed"),
            count > 0 && bad.is_empty(),
            || bad.join("; "),
        );
        let segment_02 = &want[&format!("{variant}:segment2")];
        let banks = RomDescriptor::from_bytes(rom.clone()).and_then(|d| SegmentBanks::for_rom(&d));
        match banks {
            Ok(banks) => {
                r.eq(
                    &format!("{variant}: segment 0x02 location"),
                    banks.decomp().map(|l| {
                        [l.segment_02.0, l.segment_02.1]
                            .map(|v| format!("{v:08X}"))
                            .to_vec()
                    }),
                    Some(segment_02.clone()),
                );
                r.eq(
                    &format!("{variant}: segment 0x02 content"),
                    banks.with_rom(rom).data(0x02, None).map(sha1_hex),
                    want.get(&format!("{variant}:block:{}", segment_02[0]))
                        .map(|row| row[1].clone()),
                );
            }
            Err(e) => r.check(&format!("{variant}: SegmentBanks::for_rom"), false, || {
                e.to_string()
            }),
        }
        let bad = &opened[variant];
        r.check(
            &format!("{variant}: all {} levels open", LEVELS),
            bad.is_empty(),
            || bad.join("; "),
        );
    }
    let Some(rom) = roms.get(UNCOMPRESSED) else {
        return;
    };
    let packed = &want[&format!("{0}:block:{1}", "mio0", want["mio0:segment2"][0])];
    let banks = RomDescriptor::from_bytes(rom.clone()).and_then(|d| SegmentBanks::for_rom(&d));
    r.eq(
        "uncomp: segment 0x02 content",
        banks
            .ok()
            .and_then(|b| Some(sha1_hex(b.with_rom(rom).data(0x02, None)?))),
        Some(packed[1].clone()),
    );
    let bad = &opened[UNCOMPRESSED];
    r.check(
        &format!("uncomp: all {LEVELS} levels open"),
        bad.is_empty(),
        || bad.join("; "),
    );
}
