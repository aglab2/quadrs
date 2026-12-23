//! Known single edits, fake-MIO0 and extra-level ROM variants vs the ORIGINAL C# code
//! (golden/regression.tsv, from tools/oracle/regression). Cases are shared with tests/regression.

use crate::ctx::Ctx;

#[path = "../../../../tests/regression/cases.rs"]
mod cases;

const GROUPS: [(&str, &str); 9] = [
    ("rom", "derived ROM variants are identical to the oracle's"),
    ("extra", "extra level IDs match original"),
    ("level", "known, unknown and extra levels match original"),
    ("bank", "fake-MIO0 segment bank matches original"),
    ("obj", "objects in a fake-MIO0 segment match original"),
    ("edit", "edited items have the original ROM address"),
    ("enc", "encoded objects match original updateROMData"),
    ("diff", "byte diff of each single edit matches original"),
    ("sha1", "ROM after each single edit matches original"),
];

pub fn run(r: &mut Ctx) {
    r.section("golden regression edits and edge-case ROM variants vs original Quad64");
    let Some(want) = r.golden("regression") else {
        return;
    };
    let got = match cases::rows(&r.rom, &want) {
        Ok(rows) => rows,
        Err(e) => {
            r.check("regression cases run", false, || e.to_string());
            return;
        }
    };
    let bad = cases::mismatches(&want, &got);
    for (group, name) in GROUPS {
        let prefix = format!("{group}:");
        let present = want.keys().any(|k| k.starts_with(&prefix));
        let failed: Vec<&str> = bad
            .iter()
            .filter(|m| m.starts_with(&prefix))
            .map(String::as_str)
            .take(10)
            .collect();
        r.check(name, present && failed.is_empty(), || failed.join("; "));
    }
    r.eq("row count", got.len(), want.len());
}
