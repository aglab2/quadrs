use crate::fields::{
    changed_fields, describe_object, describe_warp, object_fields, object_key, object_patch,
    warp_fields, warp_key, warp_patch,
};
use quad64_sm64::{ObjectEntry, RomPatch, RomSession, WarpEntry};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::ops::Range;

const MAX_LISTED_RUNS: usize = 32;

type View = (
    Option<RomPatch>,
    Vec<(&'static str, String)>,
    String,
    Option<u32>,
);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    Object,
    Warp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Modified {
        address: Option<u32>,
        bytes_a: Vec<u8>,
        bytes_b: Vec<u8>,
        fields: String,
    },
    OnlyInA(String),
    OnlyInB(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffItem {
    pub key: String,
    pub kind: ItemKind,
    pub change: Change,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiffReport {
    pub metadata: Vec<String>,
    pub items: Vec<DiffItem>,
    pub errors: Vec<String>,
    pub other_runs: Vec<Range<usize>>,
    pub size_a: usize,
    pub size_b: usize,
}

impl DiffReport {
    pub fn other_bytes(&self) -> usize {
        self.other_runs.iter().map(|r| r.len()).sum()
    }

    pub fn render(&self) -> String {
        let mut out = String::new();
        for m in &self.metadata {
            let _ = writeln!(out, "header {m}");
        }
        for item in &self.items {
            let _ = match &item.change {
                Change::Modified {
                    address,
                    bytes_a,
                    bytes_b,
                    fields,
                } => writeln!(
                    out,
                    "{}  {}  {} -> {}  {fields}",
                    item.key,
                    address.map_or_else(|| "read-only".into(), |a| format!("@{a:08X}")),
                    hex(bytes_a),
                    hex(bytes_b),
                ),
                Change::OnlyInA(d) => writeln!(out, "{}  only in A  {d}", item.key),
                Change::OnlyInB(d) => writeln!(out, "{}  only in B  {d}", item.key),
            };
        }
        for e in &self.errors {
            let _ = writeln!(out, "error {e}");
        }
        if self.size_a != self.size_b {
            let _ = writeln!(out, "size {} -> {}", self.size_a, self.size_b);
        }
        if !self.other_runs.is_empty() {
            let _ = writeln!(
                out,
                "other {} bytes differ outside objects/warps in {} runs",
                self.other_bytes(),
                self.other_runs.len()
            );
            for r in self.other_runs.iter().take(MAX_LISTED_RUNS) {
                let _ = writeln!(out, "  {:08X}..{:08X}", r.start, r.end);
            }
        }
        let count = |k| self.items.iter().filter(|i| i.kind == k).count();
        let _ = writeln!(
            out,
            "summary {} objects, {} warps, {} other bytes differ",
            count(ItemKind::Object),
            count(ItemKind::Warp),
            self.other_bytes()
        );
        out
    }
}

fn hex(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return "-".into();
    }
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

fn slice(data: &[u8], patch: &Option<RomPatch>) -> Vec<u8> {
    patch
        .as_ref()
        .and_then(|p| data.get(p.range()))
        .map_or_else(Vec::new, <[u8]>::to_vec)
}

fn metadata_changes(a: &RomSession, b: &RomSession) -> Vec<String> {
    let (ma, mb) = (a.metadata(), b.metadata());
    let pairs = [
        (
            "region",
            ma.region.as_str().into(),
            mb.region.as_str().into(),
        ),
        ("kind", format!("{:?}", ma.kind), format!("{:?}", mb.kind)),
        ("internal name", ma.internal_name, mb.internal_name),
        ("game code", ma.game_code, mb.game_code),
        (
            "crc1",
            format!("{:08X}", ma.crc1),
            format!("{:08X}", mb.crc1),
        ),
        (
            "crc2",
            format!("{:08X}", ma.crc2),
            format!("{:08X}", mb.crc2),
        ),
    ];
    pairs
        .into_iter()
        .filter(|(_, x, y)| x != y)
        .map(|(k, x, y)| format!("{k}: {x} -> {y}"))
        .collect()
}

#[derive(Default)]
struct Snapshot {
    areas: BTreeSet<u8>,
    objects: BTreeMap<String, ObjectEntry>,
    warps: BTreeMap<String, WarpEntry>,
}

fn snapshot(s: &mut RomSession, level: u16) -> Result<Snapshot, String> {
    let loaded = s.load_level(level).map_err(|e| e.to_string())?;
    let mut snap = Snapshot::default();
    snap.areas.extend(loaded.area_ids());
    snap.areas.extend(loaded.warps.iter().map(|w| w.area_id));
    let areas: Vec<u8> = snap.areas.iter().copied().collect();
    for a in areas {
        if let Ok(objects) = s.list_objects(a) {
            for e in objects {
                snap.objects.insert(object_key(level, &e.id), e);
            }
        }
        for e in s.list_warps(a).map_err(|e| e.to_string())? {
            snap.warps.insert(warp_key(level, &e.id), e);
        }
    }
    Ok(snap)
}

fn compare<T: PartialEq>(
    report: &mut DiffReport,
    kind: ItemKind,
    a: &BTreeMap<String, T>,
    b: &BTreeMap<String, T>,
    sides: (&[u8], &[u8]),
    view: impl Fn(&T) -> View,
    covered: &mut Vec<Range<usize>>,
) {
    let keys: BTreeSet<&String> = a.keys().chain(b.keys()).collect();
    for key in keys {
        let change = match (a.get(key), b.get(key)) {
            (Some(x), Some(y)) => {
                let (pa, fa, _, address) = view(x);
                let (pb, fb, _, _) = view(y);
                covered.extend(pa.iter().chain(&pb).map(RomPatch::range));
                let bytes_a = slice(sides.0, &pa);
                let bytes_b = slice(sides.1, &pb);
                if x == y && bytes_a == bytes_b {
                    continue;
                }
                Change::Modified {
                    address,
                    bytes_a,
                    bytes_b,
                    fields: changed_fields(&fa, &fb),
                }
            }
            (Some(x), None) => {
                let (p, _, d, _) = view(x);
                covered.extend(p.iter().map(RomPatch::range));
                Change::OnlyInA(d)
            }
            (None, Some(y)) => {
                let (p, _, d, _) = view(y);
                covered.extend(p.iter().map(RomPatch::range));
                Change::OnlyInB(d)
            }
            (None, None) => continue,
        };
        report.items.push(DiffItem {
            key: key.clone(),
            kind,
            change,
        });
    }
}

pub fn diff_sessions(a: &mut RomSession, b: &mut RomSession, levels: &[u16]) -> DiffReport {
    let mut report = DiffReport {
        metadata: metadata_changes(a, b),
        size_a: a.data().len(),
        size_b: b.data().len(),
        ..DiffReport::default()
    };
    let mut covered: Vec<Range<usize>> = Vec::new();
    for &level in levels {
        let (sa, sb) = match (snapshot(a, level), snapshot(b, level)) {
            (Ok(x), Ok(y)) => (x, y),
            (ra, rb) => {
                for (side, r) in [("A", ra.err()), ("B", rb.err())] {
                    if let Some(e) = r {
                        report
                            .errors
                            .push(format!("level {level:02X} in {side}: {e}"));
                    }
                }
                continue;
            }
        };
        let sides = (a.data(), b.data());
        compare(
            &mut report,
            ItemKind::Object,
            &sa.objects,
            &sb.objects,
            sides,
            |e| {
                (
                    object_patch(&e.object),
                    object_fields(&e.object),
                    describe_object(&e.object),
                    e.object.address(),
                )
            },
            &mut covered,
        );
        compare(
            &mut report,
            ItemKind::Warp,
            &sa.warps,
            &sb.warps,
            sides,
            |e| {
                (
                    warp_patch(&e.warp),
                    warp_fields(&e.warp),
                    describe_warp(a, &e.warp),
                    e.warp.address(),
                )
            },
            &mut covered,
        );
    }
    report.other_runs = other_runs(a.data(), b.data(), &mut covered);
    report
}

fn other_runs(a: &[u8], b: &[u8], covered: &mut [Range<usize>]) -> Vec<Range<usize>> {
    covered.sort_by_key(|r| r.start);
    let mut runs: Vec<Range<usize>> = Vec::new();
    let mut ci = 0;
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        if x == y {
            continue;
        }
        while ci < covered.len() && covered[ci].end <= i {
            ci += 1;
        }
        if covered[ci..]
            .iter()
            .take_while(|r| r.start <= i)
            .any(|r| r.contains(&i))
        {
            continue;
        }
        match runs.last_mut() {
            Some(r) if r.end == i => r.end = i + 1,
            _ => runs.push(i..i + 1),
        }
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_runs_skip_covered_ranges_and_merge() {
        let a = [0u8; 16];
        let mut b = a;
        for i in [1, 2, 3, 6, 10, 11] {
            b[i] = 1;
        }
        let mut covered = vec![5..8, 0..2];
        assert_eq!(other_runs(&a, &b, &mut covered), vec![2..4, 10..12]);
    }
}
