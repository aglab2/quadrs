use quad64_cli::run_from;
use serde_json::Value;
use sha1::{Digest, Sha1};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

type Rows = BTreeMap<String, Vec<String>>;

fn fixture() -> Option<PathBuf> {
    let path = std::env::var_os("QUAD64_ROM")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../baserom.us.z64"))
        });
    if path.exists() {
        Some(path)
    } else {
        eprintln!("skipping: no fixture ROM (set QUAD64_ROM)");
        None
    }
}

fn golden(name: &str) -> Rows {
    let path = format!(
        "{}/../quad64-sm64/golden/{name}.tsv",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("golden {path}: {e}"))
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let mut f = l.split('\t').map(str::to_string);
            (f.next().unwrap(), f.collect())
        })
        .collect()
}

fn records(section: &str) -> Vec<Value> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../ROMs/golden/us.json");
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("golden {path}: {e}"));
    let golden: Value = serde_json::from_str(&text).unwrap();
    golden[section].as_array().unwrap().clone()
}

fn text<'a>(record: &'a Value, field: &str) -> &'a str {
    record[field].as_str().unwrap()
}

fn rom_address(record: &Value) -> Option<usize> {
    usize::from_str_radix(record["rom"].as_str()?, 16).ok()
}

fn find<'a>(records: &'a [Value], id: &str) -> &'a Value {
    records.iter().find(|r| r["id"] == id).unwrap()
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
        .map(|l| text(l, "id").to_string())
        .collect()
}

fn area_ids() -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for area in records("areas") {
        let (level, id) = text(&area, "id").split_once(':').unwrap();
        out.entry(level.into()).or_default().push(id.into());
    }
    out
}

fn parse_dump_line(line: &str) -> (String, String, String, String) {
    let (addrs, rest) = line
        .strip_prefix('[')
        .and_then(|l| l.split_once("] "))
        .unwrap_or_else(|| panic!("bad dump line {line:?}"));
    let (rom, seg) = addrs.split_once(" / ").unwrap();
    let (bytes, comment) = rest.split_once("// ").unwrap_or((rest, ""));
    (
        seg.to_string(),
        rom.to_string(),
        bytes.split_whitespace().collect(),
        comment.to_string(),
    )
}

const DUMP_FLAGS: [&str; 3] = ["--seg", "--no-indent", "--no-comments"];

#[test]
fn inspect_reports_oracle_metadata_and_levels() {
    let Some(rom) = fixture() else { return };
    let out = cli(&["inspect", s(&rom), "--areas"]);
    let region = &golden("behavior")["region"][0];
    assert_eq!(region, "NORTH_AMERICA");
    assert!(out.contains("region:        NA\n"), "{out}");
    assert!(out.contains("format:        Z64\n"));
    assert!(out.contains("crc1:          635A2BFF\n"));
    assert!(out.contains("crc2:          8B022326\n"));

    let areas = area_ids();
    let want: BTreeMap<String, String> = records("levels")
        .iter()
        .map(|level| {
            let id = text(level, "id");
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

#[test]
fn dump_levelscript_matches_oracle_for_every_level() {
    let Some(rom) = fixture() else { return };
    let want = golden("levelscript");
    let mut got = Rows::new();
    for level in level_ids() {
        let mut args = vec![
            "dump",
            s(&rom),
            "--level",
            level.as_str(),
            "--kind",
            "levelscript",
        ];
        args.extend(DUMP_FLAGS);
        for (i, line) in cli(&args).lines().enumerate() {
            let (seg, rom, bytes, _) = parse_dump_line(line);
            got.insert(format!("{level}:{i:04}"), vec![seg, rom, bytes]);
        }
    }
    assert_eq!(got.len(), want.len());
    assert!(got == want, "levelscript dumps differ from oracle");
}

fn last_sources(rows: &Rows, level: &str) -> BTreeMap<(String, String), String> {
    let mut last = BTreeMap::new();
    for (k, v) in rows.range(format!("{level}:")..format!("{level};")) {
        if k.matches(':').count() == 1 {
            let kind = if v[0] == "A" { "area" } else { "model" };
            last.insert((kind.to_string(), v[1].clone()), k.clone());
        }
    }
    last
}

#[test]
fn dump_geo_matches_oracle_for_bob() {
    let Some(rom) = fixture() else { return };
    let want = golden("geolayout");
    let sources = last_sources(&want, "09");
    assert!(sources.len() > 10);
    for ((kind, id), key) in sources {
        let mut args = vec![
            "dump",
            s(&rom),
            "--level",
            "09",
            "--kind",
            "geo",
            if kind == "area" { "--area" } else { "--model" },
            &id,
        ];
        args.extend(DUMP_FLAGS);
        let got: Rows = cli(&args)
            .lines()
            .enumerate()
            .map(|(i, line)| {
                let (seg, rom, bytes, _) = parse_dump_line(line);
                (format!("{key}:c{i:04}"), vec![seg, rom, bytes])
            })
            .collect();
        let expected: Rows = want
            .range(format!("{key}:c")..format!("{key}:d"))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        assert_eq!(got, expected, "geo layout {kind} {id}");
    }
}

#[test]
fn dump_fast3d_matches_oracle_for_bob_and_castle_grounds() {
    let Some(rom) = fixture() else { return };
    let want = golden("fast3d");
    for level in ["09", "10"] {
        let sources = last_sources(&want, level);
        assert!(!sources.is_empty());
        for ((kind, id), key) in sources {
            let row = &want[&key];
            let mut args = vec![
                "dump",
                s(&rom),
                "--level",
                level,
                "--kind",
                "fast3d",
                if kind == "area" { "--area" } else { "--model" },
                &id,
            ];
            args.extend(DUMP_FLAGS);
            let mut argv = vec!["quad64-cli"];
            argv.extend_from_slice(&args);
            let mut out = Vec::new();
            let lines: Vec<String> = match run_from(argv, &mut out) {
                Ok(()) => String::from_utf8(out)
                    .unwrap()
                    .lines()
                    .map(|l| {
                        let (seg, rom, bytes, _) = parse_dump_line(l);
                        format!("{seg}\t{rom}\t{bytes}")
                    })
                    .collect(),
                Err(_) => Vec::new(),
            };
            let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
            assert_eq!(
                (lines.len().to_string(), sha1_hex(text.as_bytes())),
                (row[5].clone(), row[6].clone()),
                "fast3d {level} {kind} {id}"
            );
        }
    }
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\r', "\\r")
        .replace('\n', "\\n")
}

#[test]
fn dump_behavior_matches_oracle() {
    let Some(rom) = fixture() else { return };
    let want = golden("behavior");
    let mut addresses: Vec<String> = want
        .keys()
        .filter_map(|k| k.strip_prefix("beh:"))
        .filter_map(|k| k.split(':').next())
        .map(str::to_string)
        .collect();
    addresses.dedup();
    let sample: Vec<&String> = addresses.iter().step_by(addresses.len() / 24).collect();
    assert!(sample.len() >= 24);
    for a in sample {
        let args = [
            "dump",
            s(&rom),
            "--level",
            "10",
            "--kind",
            "behavior",
            "--address",
            a,
            "--seg",
            "--no-indent",
        ];
        let mut argv = vec!["quad64-cli"];
        argv.extend_from_slice(&args);
        let mut out = Vec::new();
        let got: Rows = match run_from(argv, &mut out) {
            Ok(()) => String::from_utf8(out)
                .unwrap()
                .lines()
                .enumerate()
                .map(|(i, l)| {
                    let (seg, rom, bytes, comment) = parse_dump_line(l);
                    (
                        format!("beh:{a}:{i:04}"),
                        vec![seg, rom, bytes, esc(&comment)],
                    )
                })
                .collect(),
            Err(_) => [(format!("beh:{a}:err"), Vec::new())].into(),
        };
        let expected: Rows = want
            .range(format!("beh:{a}:")..format!("beh:{a};"))
            .map(|(k, v)| {
                let v = if k.ends_with(":err") {
                    Vec::new()
                } else {
                    v.clone()
                };
                (k.clone(), v)
            })
            .collect();
        assert_eq!(got, expected, "behavior {a}");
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
fn diff_attributes_oracle_object_edits() {
    let Some(rom) = fixture() else { return };
    let base = std::fs::read(&rom).unwrap();
    let objects = records("objects");
    let mutation = golden("mutation");
    let areas = area_ids();
    let mut edited = base.clone();
    let mut want = BTreeMap::new();
    for (k, v) in &mutation {
        let Some(rest) = k.strip_prefix("E:O:") else {
            continue;
        };
        let (level, tail) = rest.split_once(':').unwrap();
        let (ai, index) = tail.split_once(':').unwrap();
        let area = &areas[level][ai.parse::<usize>().unwrap()];
        let index: usize = index.parse().unwrap();
        let object = find(&objects, &format!("{level}:{area}:regular:{index:03}"));
        let Some(address) = rom_address(object) else {
            continue;
        };
        let bytes = unhex(&v[1]);
        edited[address + 2..address + 2 + bytes.len()].copy_from_slice(&bytes);
        want.insert(
            format!("{level}:{area}:O:{index}"),
            (address, v[0].clone(), v[1].clone()),
        );
    }
    assert_eq!(sha1_hex(&edited), mutation["mutated:O"][0]);
    assert_eq!(want.len().to_string(), mutation["counts"][0]);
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
        let Some((area, index)) = text(&warp, "id").split_once(&infix) else {
            continue;
        };
        let Some(address) = rom_address(&warp) else {
            continue;
        };
        let masks = [
            ("from", 0xA5),
            ("to_level", 0x3C),
            ("to_area", 0x0F),
            ("to_warp", 0x5A),
        ];
        for (i, (field, mask)) in masks.into_iter().enumerate() {
            edited[address + 2 + i] = unhex(text(&warp, field))[0] ^ mask;
        }
        keys.insert(format!("{area}:{tag}{index}"));
    }
    (edited, keys)
}

#[test]
fn diff_attributes_oracle_warp_edits() {
    let Some(rom) = fixture() else { return };
    let base = std::fs::read(&rom).unwrap();
    let mutation = golden("mutation");
    let (normal, normal_keys) = mutate_warps(&base, "warp", 'W');
    let (painting, painting_keys) = mutate_warps(&base, "painting", 'P');
    assert_eq!(sha1_hex(&normal), mutation["mutated:W"][0]);
    assert_eq!(sha1_hex(&painting), mutation["mutated:P"][0]);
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
fn patch_writes_oracle_encoding_and_target_format() {
    let Some(rom) = fixture() else { return };
    let base = std::fs::read(&rom).unwrap();
    let mutation = golden("mutation");
    let address = rom_address(find(&records("objects"), "09:01:regular:001")).unwrap();
    let m = unhex(&mutation["E:O:09:0:1"][1]);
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

    let warps = records("warps");
    let warp = find(&warps, "09:01:warp:00");
    let warp_address = rom_address(warp).unwrap();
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
    assert!(String::from_utf8_lossy(&read_only.stderr).contains("cannot be edited"));
}
