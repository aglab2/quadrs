//! Level scripts: Rust walker vs the ORIGINAL C# traversal (golden/levelscript.tsv, from tools/oracle/levelscript).

use crate::ctx::Ctx;
use quad64_sm64::{CommandKind, LEVEL_IDS, RomDescriptor, parse_level_script};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

pub fn run(r: &mut Ctx) {
    r.section("level scripts vs original Quad64 traversal");
    let Some(want) = r.golden("levelscript") else {
        return;
    };
    let rom = match RomDescriptor::from_bytes(r.rom.clone()) {
        Ok(d) => d,
        Err(e) => {
            r.check("RomDescriptor::from_bytes", false, || e.to_string());
            return;
        }
    };

    let mut got = std::collections::BTreeMap::new();
    let (mut parse_errors, mut bad_rt, mut unknown) = (Vec::new(), Vec::new(), 0usize);
    let mut written = rom.data.clone();
    for (name, id) in LEVEL_IDS {
        let script = match parse_level_script(&rom, id) {
            Ok(s) => s,
            Err(e) => {
                parse_errors.push(format!("{name}: {e}"));
                continue;
            }
        };
        if let Err(e) = script.write_to(&mut written) {
            bad_rt.push(format!("{name}: {e}"));
        }
        for (i, node) in script.flatten().into_iter().enumerate() {
            let bytes = node.command.to_bytes();
            if matches!(node.command.kind, CommandKind::Unknown { .. }) {
                unknown += 1;
            }
            got.insert(
                format!("{id:02X}:{i:04}"),
                vec![
                    format!("{:08X}", node.seg_address),
                    format!("{:08X}", node.rom_address.unwrap_or(0xFFFF_FFFF)),
                    hex(&bytes),
                ],
            );
        }
    }
    r.check("every level parses", parse_errors.is_empty(), || {
        parse_errors.join("; ")
    });
    r.eq("command count", got.len(), want.len());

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
        "every command matches original (seg addr, rom addr, bytes)",
        mismatches.is_empty(),
        || mismatches.join("; "),
    );
    r.check(
        "unknown opcodes preserved (0x3C present in vanilla)",
        unknown > 0,
        || "no Unknown variants seen".into(),
    );
    r.check(
        "write_to of unmodified trees leaves ROM identical",
        bad_rt.is_empty() && written == rom.data,
        || {
            if bad_rt.is_empty() {
                "ROM bytes changed".into()
            } else {
                bad_rt.join("; ")
            }
        },
    );
}
