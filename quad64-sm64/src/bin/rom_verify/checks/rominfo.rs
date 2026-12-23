//! ROM info and level selector text vs the ORIGINAL C# ROM.cs, ROMInfoForm and SelectLevelForm
//! (golden/rominfo.tsv, from tools/oracle/rominfo), plus the MainForm.switchLevel no-area rule.

use crate::ctx::Ctx;
use quad64_sm64::{RomFormat, RomSession, STARTUP_LEVEL, ServiceError};
use std::collections::BTreeMap;

pub fn run(r: &mut Ctx) {
    r.section("ROM info and level selector vs original ROMInfoForm/SelectLevelForm");
    let Some(mut want) = r.golden("rominfo") else {
        return;
    };
    let mut s = match RomSession::from_bytes(r.rom.clone()) {
        Ok(s) => s,
        Err(e) => {
            r.check("RomSession::from_bytes", false, || e.to_string());
            return;
        }
    };
    let mut got: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (format, ext) in [
        (RomFormat::Z64, "z64"),
        (RomFormat::V64, "v64"),
        (RomFormat::N64, "n64"),
    ] {
        let m = match RomSession::from_bytes(s.encoded(format)) {
            Ok(s) => s.metadata(),
            Err(e) => {
                r.check(ext, false, || e.to_string());
                continue;
            }
        };
        want.remove(&format!("info:{ext}:File Name"));
        for (name, text) in [
            ("Internal Name", m.internal_name),
            ("Region", m.region.label().into()),
            ("Endianness", m.format.endian_label().into()),
            ("Size (MB)", (m.size / 1024 / 1024).to_string()),
        ] {
            got.insert(format!("info:{ext}:{name}"), vec![text]);
        }
    }
    let levels = s.list_levels();
    let index = |id: u16| levels.iter().position(|l| l.level_id == id).unwrap_or(0);
    for (i, l) in levels.iter().enumerate() {
        got.insert(
            format!("level:{i:02}"),
            vec![
                l.label(),
                format!("{:02X}", l.level_id),
                index(l.level_id).to_string(),
            ],
        );
    }
    got.insert("index:unknown".into(), vec![index(0x30).to_string()]);
    r.eq("ROM info rows and level list match original", got, want);

    let started = s
        .switch_level(STARTUP_LEVEL)
        .map(|l| (l.level_id(), l.current_area_id()));
    r.check(
        "startup level is 0x10, first area",
        matches!(started, Ok((0x10, 1))),
        || format!("{started:?}"),
    );
    let refused = s.switch_level(0x30).map(|l| l.level_id());
    r.check(
        "a level without areas is refused and the current level is kept",
        matches!(refused, Err(ServiceError::NoAreas(0x30)))
            && s.level().is_ok_and(|l| l.level_id() == STARTUP_LEVEL),
        || format!("{refused:?}"),
    );
}
