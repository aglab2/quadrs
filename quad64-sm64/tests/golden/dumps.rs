use crate::format::{Failure, Rows, Sections, hex2, hex8, row, text_sha1};
use crate::levels::RETAIL_LEVELS;
use quad64_core::Result as CoreResult;
use quad64_sm64::{
    DumpObjectSort, DumpOptions, GeoSource, RomSession, ScriptDump, SegmentBanks, ServiceError,
    ServiceResult, parse_behavior_script, parse_display_list, parse_geo_layout,
    parse_level_script_with,
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const NO_SCRIPT: &str = "<No script found>";
const UNREADABLE_LIST: &str = "<Error 80>";
const UNREADABLE_LIST_TEXT: &str = "Error: Quad64 cannot read display lists from segment 0.";

fn default_text(dump: &ScriptDump) -> String {
    dump.render(&DumpOptions::default())
}

fn all_texts(dump: &ScriptDump) -> String {
    (0..32u8)
        .map(|m| {
            dump.render(&DumpOptions {
                rom_address: m & 1 != 0,
                seg_address: m & 2 != 0,
                comments: m & 4 != 0,
                indent: m & 8 != 0,
                format: m & 16 != 0,
            })
        })
        .collect()
}

#[derive(Default)]
struct Dumps {
    texts: Rows,
    lists: Rows,
    behaviors: BTreeMap<u32, (usize, String, String)>,
    samples: BTreeMap<String, Vec<String>>,
}

impl Dumps {
    fn sample(&mut self, kind: &str, text: &str) {
        for line in text.lines() {
            let command = line.split_once(']').map_or(line, |(_, c)| c).trim_start();
            let seen = self
                .samples
                .entry(format!("{kind}:{}", &command[..2]))
                .or_default();
            if seen.len() < 3 && !seen.iter().any(|s| s == line) {
                seen.push(line.into());
            }
        }
    }

    fn summary(&mut self, kind: &str, dump: &ScriptDump) -> (usize, String, String) {
        let text = default_text(dump);
        self.sample(kind, &text);
        let all = text_sha1(&all_texts(dump));
        (dump.entries.len(), text_sha1(&text), all)
    }

    fn add(&mut self, id: String, (lines, sha1, all): (usize, String, String)) {
        self.texts.push(row! {
            "id": id,
            "lines": lines,
            "sha1": sha1,
            "all_options_sha1": all,
        });
    }

    fn model(&mut self, s: &RomSession, key: &str, source: GeoSource) -> ServiceResult<()> {
        if let Ok(dump) = s.dump_geolayout(source) {
            let summary = self.summary("geo", &dump);
            self.add(format!("{key}:geo"), summary);
        }
        let count = s.fast3d_display_list_count(source)?;
        if count == 0 {
            return Ok(());
        }
        let (mut texts, mut all) = (String::new(), String::new());
        let mut addresses = Vec::new();
        for i in 0..count {
            let dump = s.dump_fast3d(source, i)?;
            let text = default_text(&dump);
            self.sample("fast3d", &text);
            texts += &text;
            all += &all_texts(&dump);
            addresses.push(match dump.entries.first() {
                Some(e) => hex8(e.seg_address),
                None => UNREADABLE_LIST.into(),
            });
        }
        self.texts.push(row! {
            "id": format!("{key}:fast3d"),
            "sha1": text_sha1(&texts),
            "all_options_sha1": text_sha1(&all),
            "display_lists": addresses,
        });
        Ok(())
    }

    fn object_lists(&mut self, s: &RomSession, level: u16) -> ServiceResult<()> {
        let mut objects = s.dump_objects()?;
        for (kind, dump) in [
            ("geo", RomSession::dump_geolayout as fn(&_, _) -> _),
            ("fast3d", |s: &RomSession, m| s.dump_fast3d(m, 0)),
        ] {
            let text = |o: &quad64_sm64::DumpObject| {
                window_text(dump(s, GeoSource::Model(o.model_id)), UNREADABLE_LIST_TEXT)
            };
            let joined: String = objects
                .iter()
                .map(|o| format!("{}\n{}\n", o.name, text(o)))
                .collect();
            self.lists.push(row! {
                "id": format!("{level:02X}:window:{kind}"),
                "sha1": text_sha1(&joined),
            });
        }
        let joined: String = objects
            .iter()
            .map(|o| {
                format!(
                    "{}\n{}\n",
                    o.name,
                    window_text(s.dump_behavior(o.behavior), "")
                )
            })
            .collect();
        self.lists.push(row! {
            "id": format!("{level:02X}:window:behavior"),
            "sha1": text_sha1(&joined),
        });

        let mut selected = objects.len() / 2;
        let sorts = DumpObjectSort::ALL.into_iter();
        for (step, sort) in sorts.chain([DumpObjectSort::Name]).enumerate() {
            let item = objects[selected].clone();
            s.sort_dump_objects(&mut objects, sort)?;
            selected = objects.iter().position(|o| *o == item).unwrap_or(0);
            let list: String = objects
                .iter()
                .map(|o| {
                    let model = hex2(o.model_id);
                    format!(
                        "{}\t{model}\t{:08X}\t{:08X}\n",
                        o.name, o.model_address, o.behavior
                    )
                })
                .collect();
            self.lists.push(row! {
                "id": format!("{level:02X}:sort:{step}"),
                "sort": sort.label(),
                "objects": objects.len(),
                "selected": selected,
                "sha1": text_sha1(&list),
            });
        }
        Ok(())
    }

    fn level(&mut self, s: &mut RomSession, level: u16) -> Result<(), Failure> {
        s.load_level(level)?;
        let script = self.summary("level_script", &s.dump_levelscript()?);
        self.add(format!("{level:02X}:level_script"), script);
        for id in s.level()?.area_ids() {
            let key = format!("{level:02X}:area:{id:02X}");
            self.model(s, &key, GeoSource::Area(id))?;
        }
        for id in 0..=0xFF {
            if s.level()?.model(GeoSource::Model(id)).is_some() {
                let key = format!("{level:02X}:model:{id:02X}");
                self.model(s, &key, GeoSource::Model(id))?;
            }
        }
        let behaviors: BTreeSet<u32> = s.dump_objects()?.iter().map(|o| o.behavior).collect();
        for address in behaviors {
            let summary = self.summary("behavior", &s.dump_behavior(address)?);
            if self.behaviors.get(&address) != Some(&summary) {
                self.behaviors.insert(address, summary.clone());
                self.add(format!("{level:02X}:behavior:{address:08X}"), summary);
            }
        }
        Ok(self.object_lists(s, level)?)
    }
}

fn window_text(dump: ServiceResult<ScriptDump>, empty: &str) -> String {
    match dump {
        Ok(d) if d.entries.is_empty() => empty.into(),
        Ok(d) => default_text(&d),
        Err(ServiceError::ScriptNotFound(_)) => NO_SCRIPT.into(),
        Err(e) => format!("Error: {e}"),
    }
}

pub fn dumps(rom: &[u8]) -> Sections {
    let mut session = RomSession::from_bytes(rom.to_vec())?;
    let mut dumps = Dumps::default();
    for id in RETAIL_LEVELS {
        dumps.level(&mut session, id)?;
    }
    let mut samples = Rows::new();
    for (key, lines) in &dumps.samples {
        for (n, line) in lines.iter().enumerate() {
            samples.push(row! { "id": format!("{key}:{n}"), "text": line });
        }
    }
    Ok(vec![
        ("dump_texts", dumps.texts),
        ("dump_objects", dumps.lists),
        ("dump_samples", samples),
    ])
}

fn synthetic_dump(kind: &str, blob: &[u8], entry: u32) -> CoreResult<ScriptDump> {
    let mut banks = SegmentBanks::default();
    banks.load_raw(blob, 0x19, 0, blob.len() as u32, None)?;
    Ok(match kind {
        "level_script" => {
            let script =
                parse_level_script_with(blob, &mut banks, 0x09, 0x19, entry & 0x00FF_FFFF)?;
            ScriptDump::from_level_script(&script, banks.dialect())
        }
        "geo" => ScriptDump::from_geo_layout(
            &parse_geo_layout(banks.with_rom(blob), entry, None)?,
            banks.dialect(),
        ),
        "fast3d" => {
            ScriptDump::from_display_list(&parse_display_list(banks.with_rom(blob), entry, None))
        }
        _ => ScriptDump::from_behavior(
            &parse_behavior_script(banks.with_rom(blob), entry)?,
            banks.dialect(),
        ),
    })
}

pub fn synthetic_dumps(_: &[u8]) -> Sections {
    let scripts: Vec<Value> = serde_json::from_str(include_str!("synthetic_scripts.json"))?;
    let mut rows = Rows::new();
    for script in &scripts {
        let field = |name: &str| script[name].as_str().unwrap();
        let id = field("id");
        let blob = field("bytes")
            .as_bytes()
            .chunks(2)
            .map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap(), 16))
            .collect::<Result<Vec<u8>, _>>()?;
        let entry = u32::from_str_radix(field("entry"), 16)?;
        let dump = synthetic_dump(field("kind"), &blob, entry)?;
        rows.push(row! {
            "id": id,
            "lines": dump.entries.len(),
            "all_options_sha1": text_sha1(&all_texts(&dump)),
        });
        for (n, line) in default_text(&dump).lines().enumerate() {
            rows.push(row! { "id": format!("{id}:{n:04}"), "text": line });
        }
    }
    Ok(vec![("synthetic_dumps", rows)])
}
