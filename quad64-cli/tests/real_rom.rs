use quad64_cli::run_from;
use sha1::{Digest, Sha1};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "../../quad64-sm64/tests/support/golden.rs"]
mod golden;

use golden::{address, commands, id, record, records, text};

fn fixture() -> Option<PathBuf> {
    let path = std::env::var_os("QUAD64_ROM")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../ROMs/baserom.us.z64"
            ))
        });
    if path.exists() {
        Some(path)
    } else {
        eprintln!("skipping: no fixture ROM (set QUAD64_ROM)");
        None
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("quad64-cli-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

fn cli(args: &[&str]) -> String {
    let mut out = Vec::new();
    let mut argv = vec!["quad64-cli"];
    argv.extend_from_slice(args);
    run_from(argv, &mut out).unwrap_or_else(|e| panic!("{args:?}: {e}"));
    String::from_utf8(out).unwrap()
}

fn sha1_hex(data: &[u8]) -> String {
    Sha1::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

fn level_ids() -> Vec<String> {
    records("levels")
        .iter()
        .map(|l| id(l).to_string())
        .collect()
}

fn area_ids() -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for area in records("areas") {
        let (level, area) = id(area).split_once(':').unwrap();
        out.entry(level.into()).or_default().push(area.into());
    }
    out
}

fn parse_dump_line(line: &str) -> [String; 4] {
    let (addrs, rest) = line
        .strip_prefix('[')
        .and_then(|l| l.split_once("] "))
        .unwrap_or_else(|| panic!("bad dump line {line:?}"));
    let (rom, seg) = addrs.split_once(" / ").unwrap();
    let (bytes, comment) = rest.split_once("// ").unwrap_or((rest, ""));
    [
        seg.to_string(),
        rom.to_string(),
        bytes.split_whitespace().collect(),
        comment.to_string(),
    ]
}

#[test]
fn inspect_reports_golden_metadata_and_levels() {
    let Some(rom) = fixture() else { return };
    let out = cli(&["inspect", s(&rom), "--areas"]);
    assert!(out.contains("region:        NA\n"), "{out}");
    assert!(out.contains("format:        Z64\n"));
    assert!(out.contains("crc1:          635A2BFF\n"));
    assert!(out.contains("crc2:          8B022326\n"));

    let areas = area_ids();
    let want: BTreeMap<String, String> = records("levels")
        .iter()
        .map(|level| {
            let id = id(level);
            let ids = areas.get(id).map_or(String::new(), |a| a.join(","));
            let start = text(level, "current_area");
            (id.to_string(), format!("areas {ids} start {start}"))
        })
        .collect();
    let got: BTreeMap<String, String> = out
        .lines()
        .skip_while(|l| *l != "levels:")
        .skip(1)
        .map(|l| {
            let l = l.trim_start();
            let detail = &l[l.find("areas").unwrap_or_else(|| panic!("{l}"))..];
            (l[..2].to_string(), detail.to_string())
        })
        .collect();
    assert_eq!(got, want);
}

fn dump(args: &[&str]) -> Vec<[String; 4]> {
    let mut argv = vec!["quad64-cli", "dump"];
    argv.extend_from_slice(args);
    argv.extend(["--seg", "--no-indent"]);
    let mut out = Vec::new();
    match run_from(argv, &mut out) {
        Ok(()) => String::from_utf8(out)
            .unwrap()
            .lines()
            .map(parse_dump_line)
            .collect(),
        Err(_) => Vec::new(),
    }
}

fn assert_commands(got: &[[String; 4]], want: &[[&str; 3]], name: &str) {
    assert_eq!(got.len(), want.len(), "{name}");
    for (i, (got, want)) in got.iter().zip(want).enumerate() {
        assert_eq!(got[..3], want[..], "{name} command {i}");
    }
}

#[test]
fn dump_levelscript_matches_golden_for_every_level() {
    let Some(rom) = fixture() else { return };
    for level in level_ids() {
        let args = [
            s(&rom),
            "--level",
            &level,
            "--kind",
            "levelscript",
            "--no-comments",
        ];
        let want = commands("level_scripts", &format!("{level}:"));
        assert!(!want.is_empty());
        assert_commands(&dump(&args), &want, &level);
    }
}

fn last_sources(
    section: &str,
    level: &str,
) -> BTreeMap<(&'static str, &'static str), &'static str> {
    records(section)
        .iter()
        .filter(|r| id(r).starts_with(&format!("{level}:")))
        .map(|r| {
            let (kind, source) = text(r, "source").split_once(':').unwrap();
            let flag = if kind == "area" { "--area" } else { "--model" };
            ((flag, source), id(r))
        })
        .collect()
}

#[test]
fn dump_geo_matches_golden_for_bob() {
    let Some(rom) = fixture() else { return };
    let sources = last_sources("geo_layouts", "09");
    assert!(sources.len() > 10);
    for ((flag, source), key) in sources {
        let args = [
            s(&rom),
            "--level",
            "09",
            "--kind",
            "geo",
            flag,
            source,
            "--no-comments",
        ];
        let want = commands("geo_commands", &format!("{key}:"));
        assert_commands(&dump(&args), &want, &format!("geo layout {flag} {source}"));
    }
}

#[test]
fn dump_fast3d_matches_golden_for_bob_and_castle_grounds() {
    let Some(rom) = fixture() else { return };
    for level in ["09", "10"] {
        let sources = last_sources("models", level);
        assert!(!sources.is_empty());
        for ((flag, source), key) in sources {
            let args = [
                s(&rom),
                "--level",
                level,
                "--kind",
                "fast3d",
                flag,
                source,
                "--no-comments",
            ];
            let got = dump(&args);
            let lines: String = got
                .iter()
                .map(|[seg, rom, bytes, _]| format!("{seg}\t{rom}\t{bytes}\n"))
                .collect();
            let want = record("models", key);
            assert_eq!(want["commands"], got.len(), "{level} {flag} {source}");
            assert_eq!(
                want["commands_sha1"],
                sha1_hex(lines.as_bytes()),
                "{level} {flag} {source}"
            );
        }
    }
}

#[test]
fn dump_behavior_matches_golden() {
    let Some(rom) = fixture() else { return };
    let mut addresses: Vec<&str> = records("behaviors")
        .iter()
        .map(|r| id(r).split_once(':').unwrap().0)
        .collect();
    addresses.dedup();
    let sample: Vec<&str> = addresses
        .iter()
        .copied()
        .step_by(addresses.len() / 24)
        .collect();
    assert!(sample.len() >= 24);
    for a in sample {
        let args = [
            s(&rom),
            "--level",
            "10",
            "--kind",
            "behavior",
            "--address",
            a,
        ];
        let got = dump(&args);
        let prefix = format!("{a}:");
        assert_commands(&got, &commands("behaviors", &prefix), a);
        let comments = records("behaviors")
            .iter()
            .filter(|r| id(r).starts_with(&prefix) && r["error"].is_null())
            .map(|r| text(r, "text"));
        assert!(got.iter().map(|c| c[3].as_str()).eq(comments), "{a}");
    }
}

struct Report {
    objects: BTreeMap<String, String>,
    warps: BTreeMap<String, String>,
    other: String,
}

fn diff(a: &Path, b: &Path) -> Report {
    let out = cli(&["diff", s(a), s(b)]);
    let mut r = Report {
        objects: BTreeMap::new(),
        warps: BTreeMap::new(),
        other: String::new(),
    };
    for line in out.lines() {
        if line.starts_with("summary ") || line.starts_with("other ") {
            r.other.push_str(line);
            r.other.push('\n');
            continue;
        }
        let (key, rest) = line
            .split_once("  ")
            .unwrap_or_else(|| panic!("unexpected diff line {line:?}"));
        let map = match key.matches(':').count() {
            3 => &mut r.objects,
            2 => &mut r.warps,
            _ => panic!("unexpected diff line {line:?}"),
        };
        map.insert(key.to_string(), rest.to_string());
    }
    r
}

#[test]
fn diff_attributes_object_edits() {
    let Some(rom) = fixture() else { return };
    let base = std::fs::read(&rom).unwrap();
    let mut edited = base.clone();
    let mut want = BTreeMap::new();
    for row in records("object_encodings") {
        let Some((area, index)) = id(row).split_once(":regular:") else {
            continue;
        };
        let Some(address) = address(record("objects", id(row)), "rom") else {
            continue;
        };
        let address = address as usize;
        let index: usize = index.parse().unwrap();
        let (before, after) = (text(row, "before"), text(row, "after"));
        let bytes = unhex(after);
        edited[address + 2..address + 2 + bytes.len()].copy_from_slice(&bytes);
        want.insert(format!("{area}:O:{index}"), (address, before, after));
    }
    let bulk = record("bulk_edits", "all_regular");
    assert_eq!(bulk["rom_sha1"], sha1_hex(&edited));
    assert_eq!(bulk["written"], want.len());
    let path = scratch("objects-edited.z64");
    std::fs::write(&path, &edited).unwrap();

    let got = diff(&rom, &path);
    assert!(got.warps.is_empty(), "{:?}", got.warps);
    assert_eq!(
        got.objects.keys().collect::<BTreeSet<_>>(),
        want.keys().collect::<BTreeSet<_>>()
    );
    for (key, (address, old, new)) in &want {
        let line = &got.objects[key];
        let model = format!("model: {} -> {}", &old[2..4], &new[2..4]);
        assert!(
            line.starts_with(&format!("@{address:08X}  {old} -> {new}  ")) && line.contains(&model),
            "{key}: {line}"
        );
    }
    assert!(
        got.other.contains(&format!(
            "summary {} objects, 0 warps, 0 other bytes differ",
            want.len()
        )),
        "{}",
        got.other
    );
    assert!(diff(&rom, &rom).objects.is_empty());
}

fn mutate_warps(base: &[u8], kind: &str, tag: char) -> (Vec<u8>, BTreeSet<String>) {
    let mut edited = base.to_vec();
    let mut keys = BTreeSet::new();
    let infix = format!(":{kind}:");
    for warp in records("warps") {
        let Some((area, index)) = id(warp).split_once(&infix) else {
            continue;
        };
        let Some(address) = address(warp, "rom") else {
            continue;
        };
        let address = address as usize;
        let masks = [
            ("from", 0xA5),
            ("to_level", 0x3C),
            ("to_area", 0x0F),
            ("to_warp", 0x5A),
        ];
        for (i, (field, mask)) in masks.into_iter().enumerate() {
            edited[address + 2 + i] = unhex(text(warp, field))[0] ^ mask;
        }
        keys.insert(format!("{area}:{tag}{index}"));
    }
    (edited, keys)
}

#[test]
fn diff_attributes_warp_edits() {
    let Some(rom) = fixture() else { return };
    let base = std::fs::read(&rom).unwrap();
    let (normal, normal_keys) = mutate_warps(&base, "warp", 'W');
    let (painting, painting_keys) = mutate_warps(&base, "painting", 'P');
    let bulk = |id| &record("bulk_edits", id)["rom_sha1"];
    assert_eq!(*bulk("all_warp"), sha1_hex(&normal));
    assert_eq!(*bulk("all_painting"), sha1_hex(&painting));
    let combined: Vec<u8> = base
        .iter()
        .zip(normal.iter().zip(&painting))
        .map(|(o, (w, p))| if w != o { *w } else { *p })
        .collect();
    let path = scratch("warps-edited.z64");
    std::fs::write(&path, &combined).unwrap();
    let got = diff(&rom, &path);
    assert!(got.objects.is_empty(), "{:?}", got.objects);
    let want: BTreeSet<&String> = normal_keys.iter().chain(&painting_keys).collect();
    assert_eq!(got.warps.keys().collect::<BTreeSet<_>>(), want);
    assert!(got.other.contains(" 0 other bytes differ"), "{}", got.other);
}

#[test]
fn patch_writes_golden_encoding_and_target_format() {
    let Some(rom) = fixture() else { return };
    let base = std::fs::read(&rom).unwrap();
    let object = "09:01:regular:001";
    let address = address(record("objects", object), "rom").unwrap() as usize;
    let m = unhex(text(record("object_encodings", object), "after"));
    let be16 = |i: usize| i16::from_be_bytes([m[i], m[i + 1]]).to_string();
    let sets = [
        format!("acts=0x{:02X}", m[0]),
        format!("model=0x{:02X}", m[1]),
        format!("x={}", be16(2)),
        format!("y={}", be16(4)),
        format!("z={}", be16(6)),
        format!("rx={}", be16(8)),
        format!("ry={}", be16(10)),
        format!("rz={}", be16(12)),
        format!("b1=0x{:02X}", m[14]),
        format!("b2=0x{:02X}", m[15]),
        format!("b3=0x{:02X}", m[16]),
        format!("b4=0x{:02X}", m[17]),
        format!(
            "behavior=0x{:08X}",
            u32::from_be_bytes([m[18], m[19], m[20], m[21]])
        ),
    ];
    let out = scratch("patched.z64");
    let mut args = vec![
        "patch",
        s(&rom),
        "--level",
        "09",
        "--area",
        "01",
        "--object",
        "O:1",
        "-o",
        s(&out),
    ];
    for set in &sets {
        args.extend(["--set", set.as_str()]);
    }
    cli(&args);
    let mut want = base.clone();
    want[address + 2..address + 2 + m.len()].copy_from_slice(&m);
    assert_eq!(std::fs::read(&out).unwrap(), want);

    let warp = record("warps", "09:01:warp:00");
    let warp_address = golden::address(warp, "rom").unwrap() as usize;
    let new_id = unhex(text(warp, "to_warp"))[0] ^ 0x5A;
    let swapped = scratch("patched.v64");
    let set = format!("warp=0x{new_id:02X}");
    cli(&[
        "patch",
        s(&out),
        "--level",
        "09",
        "--area",
        "01",
        "--warp",
        "W:0",
        "--set",
        &set,
        "-o",
        s(&swapped),
        "--format",
        "v64",
    ]);
    want[warp_address + 5] = new_id;
    let v64 = std::fs::read(&swapped).unwrap();
    let unswapped: Vec<u8> = v64.chunks(2).flat_map(|c| [c[1], c[0]]).collect();
    assert_eq!(unswapped, want);
}

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_quad64-cli"))
}

#[test]
fn errors_exit_non_zero_with_stderr_and_help_lists_subcommands() {
    let help = bin().arg("--help").output().unwrap();
    assert!(help.status.success());
    let text = String::from_utf8_lossy(&help.stdout);
    for cmd in ["inspect", "dump", "list", "diff", "patch"] {
        assert!(text.contains(cmd), "{cmd} missing from help: {text}");
    }
    let dump_help =
        String::from_utf8_lossy(&bin().args(["dump", "--help"]).output().unwrap().stdout)
            .into_owned();
    for kind in ["levelscript", "geo", "fast3d", "behavior"] {
        assert!(dump_help.contains(kind), "{dump_help}");
    }

    let missing = bin()
        .args(["inspect", "/nonexistent/quad64/rom.z64"])
        .output()
        .unwrap();
    assert!(!missing.status.success());
    assert!(missing.stdout.is_empty());
    assert!(String::from_utf8_lossy(&missing.stderr).starts_with("error: "));

    let bad_args = bin()
        .args(["dump", "x.z64", "--kind", "nope"])
        .output()
        .unwrap();
    assert!(!bad_args.status.success());
    assert!(!bad_args.stderr.is_empty());

    let Some(rom) = fixture() else { return };
    let bad_level = bin()
        .args([
            "dump",
            s(&rom),
            "--level",
            "09",
            "--kind",
            "geo",
            "--model",
            "FE",
        ])
        .output()
        .unwrap();
    assert!(!bad_level.status.success());
    assert!(!bad_level.stderr.is_empty());
    let read_only = bin()
        .args([
            "patch",
            s(&rom),
            "--level",
            "09",
            "--area",
            "01",
            "--object",
            "M:0",
            "--set",
            "model=1",
            "-o",
            s(&scratch("never.z64")),
        ])
        .output()
        .unwrap();
    assert!(!read_only.status.success());
    assert!(String::from_utf8_lossy(&read_only.stderr).contains("needs an extended ROM"));
}
