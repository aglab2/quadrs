//! Script dump texts (descriptions, byte grouping, indentation, all option combinations) and the object list
//! of the dump window vs the ORIGINAL C# ScriptDumps form (golden/dumps.tsv, from tools/oracle/dumps).

use crate::ctx::{Ctx, sha1_hex};
use quad64_sm64::{
    BehaviorNames, DumpObject, DumpObjectSort, DumpOptions, GeoSource, LEVEL_IDS, ObjectCombos,
    RomRegion, RomSession, ScriptDump, SegmentBanks, ServiceResult, compare_names,
    parse_behavior_script, parse_display_list, parse_geo_layout, parse_level_script_with,
};
use std::collections::BTreeMap;

type Rows = BTreeMap<String, Vec<String>>;

const GROUPS: [(&str, &str); 7] = [
    ("ls", "level script texts of every level match original"),
    (
        "geo",
        "geo layout texts of every area and model match original",
    ),
    (
        "f3d",
        "display list texts and list addresses match original",
    ),
    ("beh", "behavior script texts match original"),
    (
        "sort",
        "object list in every sort order and its labels match original",
    ),
    ("line", "sample lines of every opcode match original"),
    (
        "names",
        "combo names of every region sort like the original",
    ),
];

fn all_options() -> impl Iterator<Item = DumpOptions> {
    (0..32u8).map(|m| DumpOptions {
        rom_address: m & 1 != 0,
        seg_address: m & 2 != 0,
        comments: m & 4 != 0,
        indent: m & 8 != 0,
        format: m & 16 != 0,
    })
}

fn all_texts(dump: &ScriptDump) -> String {
    all_options().map(|o| dump.render(&o)).collect()
}

fn sha(text: &str) -> String {
    sha1_hex(text.as_bytes())
}

#[derive(Default)]
struct Collector {
    rows: Rows,
    behaviors: BTreeMap<u32, Vec<String>>,
}

impl Collector {
    fn sample(&mut self, kind: &str, text: &str) {
        for line in text.lines() {
            let command = line.split_once(']').map_or(line, |(_, c)| c).trim_start();
            let prefix = format!("line:{kind}:{}", &command[..2]);
            for n in 0..3 {
                let seen = self
                    .rows
                    .entry(format!("{prefix}:{n}"))
                    .or_insert_with(|| vec![line.to_string()]);
                if seen[0] == line {
                    break;
                }
            }
        }
    }

    fn summary(&mut self, kind: &str, dump: &ScriptDump) -> Vec<String> {
        let text = dump.render(&DumpOptions::default());
        self.sample(kind, &text);
        vec![
            dump.entries.len().to_string(),
            sha(&text),
            sha(&all_texts(dump)),
        ]
    }

    fn model(&mut self, s: &RomSession, key: &str, source: GeoSource) -> ServiceResult<()> {
        if let Ok(dump) = s.dump_geolayout(source) {
            let summary = self.summary("geo", &dump);
            self.rows.insert(format!("geo:{key}"), summary);
        }
        let count = s.fast3d_display_list_count(source)?;
        if count == 0 {
            return Ok(());
        }
        let (mut texts, mut all) = (String::new(), String::new());
        let mut addresses = Vec::new();
        for i in 0..count {
            let dump = s.dump_fast3d(source, i)?;
            let text = dump.render(&DumpOptions::default());
            self.sample("f3d", &text);
            texts += &text;
            all += &all_texts(&dump);
            addresses.push(
                dump.entries
                    .first()
                    .map_or("<Error 80>".into(), |e| format!("{:08X}", e.seg_address)),
            );
        }
        self.rows.insert(
            format!("f3d:{key}"),
            vec![
                count.to_string(),
                sha(&texts),
                sha(&all),
                addresses.join(","),
            ],
        );
        Ok(())
    }

    fn sorts(&mut self, s: &RomSession, level: u16) -> ServiceResult<()> {
        let mut objects = s.dump_objects()?;
        let mut selected = objects.len() / 2;
        for (step, sort) in DumpObjectSort::ALL
            .into_iter()
            .chain([DumpObjectSort::Name])
            .enumerate()
        {
            let item = objects[selected].clone();
            s.sort_dump_objects(&mut objects, sort)?;
            selected = objects.iter().position(|o| *o == item).unwrap_or(0);
            let list: String = objects
                .iter()
                .map(|o: &DumpObject| {
                    format!(
                        "{}\t{:02X}\t{:08X}\t{:08X}\n",
                        o.name, o.model_id, o.model_address, o.behavior
                    )
                })
                .collect();
            self.rows.insert(
                format!("sort:{level:02X}:{step}"),
                vec![objects.len().to_string(), sha(&list), selected.to_string()],
            );
        }
        Ok(())
    }

    fn level(&mut self, s: &mut RomSession, level: u16) -> ServiceResult<()> {
        s.load_level(level)?;
        let script = s.dump_levelscript()?;
        let summary = self.summary("ls", &script);
        self.rows.insert(format!("ls:{level:02X}"), summary);
        for id in s.level()?.area_ids() {
            self.model(s, &format!("{level:02X}:A{id:02X}"), GeoSource::Area(id))?;
        }
        for id in 0..=0xFF {
            if s.level()?.model(GeoSource::Model(id)).is_some() {
                self.model(s, &format!("{level:02X}:M{id:02X}"), GeoSource::Model(id))?;
            }
        }
        let mut addresses: Vec<u32> = s.dump_objects()?.iter().map(|o| o.behavior).collect();
        addresses.sort_unstable();
        addresses.dedup();
        for address in addresses {
            let row = match s.dump_behavior(address) {
                Ok(dump) => self.summary("beh", &dump),
                Err(e) => vec!["err".into(), e.to_string()],
            };
            if self.behaviors.get(&address) != Some(&row) {
                self.behaviors.insert(address, row.clone());
                self.rows
                    .insert(format!("beh:{level:02X}:{address:08X}"), row);
            }
        }
        self.sorts(s, level)
    }

    fn names(&mut self) {
        let behaviors = BehaviorNames::bundled();
        for (code, region) in [
            ("NA", RomRegion::NorthAmerica),
            ("EU", RomRegion::Europe),
            ("JP", RomRegion::Japan),
            ("JS", RomRegion::JapanShindou),
            ("IQ", RomRegion::IQue),
        ] {
            let combos = ObjectCombos::bundled(region, &behaviors);
            let mut names: Vec<&str> = combos.entries().iter().map(|c| c.name.as_str()).collect();
            names.sort_by(|a, b| compare_names(a, b));
            names.dedup();
            self.rows.insert(
                format!("names:{code}"),
                vec![names.len().to_string(), sha(&names.join("\n"))],
            );
        }
    }
}

fn synthetic_dump(kind: &str, blob: &[u8], entry: u32) -> Result<ScriptDump, String> {
    let error = |e: quad64_core::Quad64CoreError| e.to_string();
    let mut banks = SegmentBanks::default();
    banks
        .load_raw(blob, 0x19, 0, blob.len() as u32, None)
        .map_err(error)?;
    Ok(match kind {
        "ls" => ScriptDump::from_level_script(
            &parse_level_script_with(blob, &mut banks, 0x09, 0x19, entry & 0x00FF_FFFF)
                .map_err(error)?,
            banks.dialect(),
        ),
        "geo" => ScriptDump::from_geo_layout(
            &parse_geo_layout(&banks, entry, None).map_err(error)?,
            banks.dialect(),
        ),
        "f3d" => ScriptDump::from_display_list(&parse_display_list(&banks, entry, None)),
        _ => ScriptDump::from_behavior(
            &parse_behavior_script(&banks, entry).map_err(error)?,
            banks.dialect(),
        ),
    })
}

fn synthetic(want: &Rows) -> (usize, Vec<String>) {
    let mut bad = Vec::new();
    let mut count = 0;
    for (key, row) in want.iter().filter(|(k, _)| k.starts_with("syn:")) {
        count += 1;
        let kind = key.split(':').nth(1).unwrap_or_default();
        let blob: Vec<u8> = (0..row[0].len() / 2)
            .filter_map(|i| u8::from_str_radix(&row[0][i * 2..i * 2 + 2], 16).ok())
            .collect();
        let entry = u32::from_str_radix(&row[1], 16).unwrap_or(0);
        match synthetic_dump(kind, &blob, entry) {
            Ok(dump) => {
                let expected = row[2].replace("\\n", "\n");
                let text = dump.render(&DumpOptions::default());
                let differing = text.lines().zip(expected.lines()).find(|(g, w)| g != w);
                if let Some((g, w)) = differing {
                    bad.push(format!("{key}: got {g:?}, want {w:?}"));
                } else if text != expected || sha(&all_texts(&dump)) != row[3] {
                    bad.push(format!("{key}: length or option combination differs"));
                }
            }
            Err(e) => bad.push(format!("{key}: {e}")),
        }
    }
    (count, bad)
}

pub fn run(r: &mut Ctx) {
    r.section("script dump window vs original Quad64 ScriptDumps form");
    let Some(want) = r.golden("dumps") else {
        return;
    };
    let mut s = match RomSession::from_bytes(r.rom.clone()) {
        Ok(s) => s,
        Err(e) => {
            r.check("RomSession::from_bytes", false, || e.to_string());
            return;
        }
    };
    let mut c = Collector::default();
    let errors: Vec<String> = LEVEL_IDS
        .iter()
        .filter_map(|&(name, id)| Some(format!("{name}: {}", c.level(&mut s, id).err()?)))
        .collect();
    r.check("every level dumps", errors.is_empty(), || errors.join("; "));
    c.names();
    for (i, sort) in DumpObjectSort::ALL.into_iter().enumerate() {
        c.rows
            .insert(format!("sort:label:{i}"), vec![sort.label().into()]);
    }
    for (group, name) in GROUPS {
        let prefix = format!("{group}:");
        let of_group = |rows: &Rows| -> Rows {
            rows.iter()
                .filter(|(k, _)| k.starts_with(&prefix))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect()
        };
        let (got, want) = (of_group(&c.rows), of_group(&want));
        let bad: Vec<String> = want
            .iter()
            .filter(|(k, v)| got.get(*k) != Some(*v))
            .map(|(k, v)| format!("{k}: got {:?}, want {v:?}", got.get(k)))
            .chain(
                got.keys()
                    .filter(|k| !want.contains_key(*k))
                    .map(|k| format!("{k}: extra")),
            )
            .collect();
        r.check(name, !want.is_empty() && bad.is_empty(), || {
            format!(
                "{} of {} rows differ: {}",
                bad.len(),
                want.len(),
                bad[..bad.len().min(5)].join("; ")
            )
        });
    }
    let (count, bad) = synthetic(&want);
    r.check(
        "synthetic scripts covering every command match original",
        count > 0 && bad.is_empty(),
        || bad.join("; "),
    );
}
