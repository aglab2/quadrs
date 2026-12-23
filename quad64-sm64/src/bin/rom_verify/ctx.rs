//! Shared harness for real-ROM checks. Keep this file small and generic.

use sha1::{Digest, Sha1};
use std::collections::BTreeMap;
use std::path::PathBuf;

pub struct Ctx {
    /// The ROM exactly as read from disk.
    pub rom: Vec<u8>,
    /// Directory holding oracle output (`golden/<area>.tsv`).
    pub golden_dir: PathBuf,
    pub passed: usize,
    pub failed: Vec<String>,
}

impl Ctx {
    pub fn section(&self, title: &str) {
        println!("[{title}]");
    }

    pub fn check(&mut self, name: &str, ok: bool, detail: impl FnOnce() -> String) {
        if ok {
            self.passed += 1;
            println!("  ok   {name}");
        } else {
            let msg = format!("{name}: {}", detail());
            println!("  FAIL {msg}");
            self.failed.push(msg);
        }
    }

    pub fn eq<T: PartialEq + std::fmt::Debug>(&mut self, name: &str, got: T, want: T) {
        let ok = got == want;
        self.check(name, ok, || format!("got {got:?}, want {want:?}"));
    }

    /// The decomp ROM: `$QUAD64_DECOMP_ROM`, else the HackerSM64 build in the repo root.
    pub fn decomp_rom(&mut self) -> Option<Vec<u8>> {
        let path = std::env::var_os("QUAD64_DECOMP_ROM")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../HackerSM64/build/us_n64/sm64.z64"
                ))
            });
        match std::fs::read(&path) {
            Ok(rom) => Some(rom),
            Err(e) => {
                self.check("decomp ROM", false, || format!("{}: {e}", path.display()));
                None
            }
        }
    }

    /// Load `golden/<name>.tsv` produced by `tools/oracle/gen_golden.sh <name> <rom>`.
    /// Returns rows split on tabs, keyed by the first column. A missing file is a hard FAIL
    /// (never a silent skip): it means the check was added without generating its golden data.
    pub fn golden(&mut self, name: &str) -> Option<BTreeMap<String, Vec<String>>> {
        let path = self.golden_dir.join(format!("{name}.tsv"));
        match std::fs::read_to_string(&path) {
            Ok(text) => Some(
                text.lines()
                    .filter(|l| !l.trim().is_empty())
                    .map(|l| {
                        let mut f = l.split('\t').map(str::to_string);
                        (f.next().unwrap(), f.collect())
                    })
                    .collect(),
            ),
            Err(e) => {
                self.check(&format!("golden file {name}.tsv"), false, || {
                    format!("{}: {e}", path.display())
                });
                None
            }
        }
    }
}

pub fn sha1_hex(data: &[u8]) -> String {
    Sha1::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub fn be32(d: &[u8], o: usize) -> u32 {
    u32::from_be_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]])
}
