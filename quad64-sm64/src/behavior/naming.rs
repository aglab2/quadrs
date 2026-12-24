use super::table::{Behavior, find_behaviors};
use super::{BehaviorCommandKind as K, BehaviorFormat};
use crate::combos::{BehaviorNameEntry, BehaviorNames};
use crate::segments::SegmentBanks;
use crate::symbols::SymbolMap;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

const KNOWN_BEHAVIORS_JSON: &str = include_str!("../../data/DecompBehaviors.json");
const BEHAVIOR_PREFIX: &str = "bhv";
const FUNCTION_PREFIX: &str = "bhv_";
const OR_LONG: &str = "or_long";
const OR_INT: &str = "or_int";
const MAIN_FUNCTION: &str = "_loop";
const FUNCTION_SUFFIXES: [&str; 3] = [MAIN_FUNCTION, "_init", "_update"];

static KNOWN_BEHAVIORS: LazyLock<Vec<KnownBehavior>> = LazyLock::new(|| {
    serde_json::from_str(KNOWN_BEHAVIORS_JSON).expect("bundled DecompBehaviors.json is valid")
});

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct KnownBehavior {
    name: String,
    #[serde(flatten)]
    script: Script,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Script {
    commands: String,
    functions: Vec<Option<String>>,
}

impl Script {
    fn new(behavior: &Behavior, format: &BehaviorFormat, symbols: Option<&SymbolMap>) -> Self {
        let commands: Vec<&str> = behavior
            .commands
            .iter()
            .filter(|(_, kind)| !matches!(kind, K::RandomizeObject))
            .map(|(opcode, _)| format.commands[*opcode as usize].name.as_str())
            .collect();
        let functions = behavior.commands.iter().filter_map(|(_, kind)| match kind {
            K::CallNative { function } => {
                Some(symbols.and_then(|s| s.name(*function)).map(str::to_string))
            }
            _ => None,
        });
        Self {
            commands: commands.join(" "),
            functions: functions.collect(),
        }
    }

    fn named_functions(&self) -> impl Iterator<Item = &str> {
        self.functions.iter().flatten().map(String::as_str)
    }

    fn may_be(&self, other: &Self) -> bool {
        self.commands == other.commands
            && std::iter::zip(&self.functions, &other.functions)
                .all(|(a, b)| a.is_none() || b.is_none() || a == b)
    }
}

/// Games without `or_long` set the same flags with `or_int`.
fn known_behaviors(format: &BehaviorFormat) -> Vec<KnownBehavior> {
    let mut known = KNOWN_BEHAVIORS.clone();
    if !format.commands.iter().any(|c| c.name == OR_LONG) {
        for behavior in &mut known {
            behavior.script.commands = behavior.script.commands.replace(OR_LONG, OR_INT);
        }
    }
    known
}

/// Some compilers emit the behaviors of a file from the last one to the first.
fn in_link_order(scripts: &[Script], known: Vec<KnownBehavior>) -> Vec<KnownBehavior> {
    let reversed: Vec<_> = known.iter().rev().cloned().collect();
    let matches = |known: &[KnownBehavior]| align(scripts, known, &BTreeMap::new()).len();
    if matches(&reversed) > matches(&known) {
        reversed
    } else {
        known
    }
}

type Users<'a> = BTreeMap<&'a str, BTreeSet<usize>>;

fn function_users<'a>(scripts: impl Iterator<Item = &'a Script>) -> Users<'a> {
    let mut users = Users::new();
    for (i, script) in scripts.enumerate() {
        for function in script.named_functions() {
            users.entry(function).or_default().insert(i);
        }
    }
    users
}

fn only_user(users: &Users, function: &str) -> Option<usize> {
    let users = users.get(function)?;
    users.first().copied().filter(|_| users.len() == 1)
}

/// Forks add and remove behaviors but keep the others in order, so scripts that look the same are told apart by their
/// place: this is the longest common subsequence, which must agree with the pairs that are already `sure`.
fn align(
    scripts: &[Script],
    known: &[KnownBehavior],
    sure: &BTreeMap<usize, usize>,
) -> BTreeMap<usize, usize> {
    let taken: BTreeSet<_> = sure.values().collect();
    let weight = |i: usize, j: usize| match sure.get(&i) {
        Some(sure) => u32::from(*sure == j) * 3,
        None => u32::from(!taken.contains(&j) && scripts[i].may_be(&known[j].script)),
    };
    let width = known.len() + 1;
    let mut best = vec![0; (scripts.len() + 1) * width];
    for i in (0..scripts.len()).rev() {
        for j in (0..known.len()).rev() {
            let at = i * width + j;
            let paired = match weight(i, j) {
                0 => 0,
                weight => weight + best[at + width + 1],
            };
            best[at] = paired.max(best[at + width]).max(best[at + 1]);
        }
    }
    let mut pairs = BTreeMap::new();
    let (mut i, mut j) = (0, 0);
    while i < scripts.len() && j < known.len() {
        let at = i * width + j;
        let weight = weight(i, j);
        if weight > 0 && best[at] == weight + best[at + width + 1] {
            pairs.insert(i, j);
            i += 1;
            j += 1;
        } else if best[at] == best[at + width] {
            i += 1;
        } else {
            j += 1;
        }
    }
    pairs
}

fn name_from_function(function: &str) -> String {
    let stem = function.strip_prefix(FUNCTION_PREFIX).unwrap_or(function);
    let stem = FUNCTION_SUFFIXES
        .iter()
        .find_map(|suffix| stem.strip_suffix(suffix))
        .unwrap_or(stem);
    let words = stem.split('_').filter_map(|word| {
        let first = word.chars().next()?;
        Some(first.to_ascii_uppercase().to_string() + &word[first.len_utf8()..])
    });
    BEHAVIOR_PREFIX.to_string() + &words.collect::<String>()
}

fn is_behavior_name(name: &str) -> bool {
    name.strip_prefix(BEHAVIOR_PREFIX).is_some_and(|rest| {
        rest.starts_with(|c: char| c.is_ascii_uppercase() || c.is_ascii_digit())
    })
}

fn name_scripts(
    scripts: &[Script],
    known: &[KnownBehavior],
) -> Vec<Option<(String, Option<String>)>> {
    let users = function_users(scripts.iter());
    let known_users = function_users(known.iter().map(|k| &k.script));
    let own_functions = |i: usize| {
        scripts[i]
            .named_functions()
            .filter(|f| only_user(&users, f).is_some())
    };
    let known_by_function = |i| {
        own_functions(i).find_map(|function| Some((only_user(&known_users, function)?, function)))
    };
    let sure = (0..scripts.len())
        .filter_map(|i| Some((i, known_by_function(i)?.0)))
        .collect();
    let aligned = align(scripts, known, &sure);
    let name = |i: usize| {
        let calls = |function: &str| Some(format!("Only this behavior calls {function}"));
        if let Some((known_index, function)) = known_by_function(i) {
            return Some((known[known_index].name.clone(), calls(function)));
        }
        let mut own = own_functions(i).peekable();
        if let Some(first) = own.peek().copied() {
            let function = own.find(|f| f.ends_with(MAIN_FUNCTION)).unwrap_or(first);
            return Some((name_from_function(function), calls(function)));
        }
        if let Some(j) = aligned.get(&i) {
            let evidence = "Has the same commands and place as in HackerSM64";
            return Some((known[*j].name.clone(), Some(evidence.into())));
        }
        let shared = scripts[i]
            .named_functions()
            .min_by_key(|f| users[f].len())?;
        Some((format!("calls {shared}"), None))
    };
    (0..scripts.len()).map(name).collect()
}

pub(crate) fn name_behaviors(rom: &[u8], banks: &SegmentBanks) -> BehaviorNames {
    let behaviors = find_behaviors(banks);
    let symbols = SymbolMap::find(rom);
    let format = banks.dialect().behavior_format();
    let scripts: Vec<Script> = behaviors
        .iter()
        .map(|b| Script::new(b, format, symbols.as_ref()))
        .collect();
    let guesses = name_scripts(&scripts, &in_link_order(&scripts, known_behaviors(format)));
    std::iter::zip(&behaviors, guesses)
        .filter_map(|(behavior, guess)| {
            let symbol = symbols
                .iter()
                .flat_map(|s| s.names(behavior.address))
                .find(|name| is_behavior_name(name));
            let (name, evidence) = symbol.map(|name| (name.to_string(), None)).or(guess)?;
            Some(BehaviorNameEntry {
                name,
                behavior: behavior.address,
                evidence,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rom::RomRegion;
    use crate::service::load_startup_script;
    use std::path::Path;

    fn script(commands: &str, functions: &[&str]) -> Script {
        let name = |f: &&str| Some(f.to_string()).filter(|f| f != "?");
        Script {
            commands: commands.into(),
            functions: functions.iter().map(name).collect(),
        }
    }

    fn known(name: &str, commands: &str, functions: &[&str]) -> KnownBehavior {
        KnownBehavior {
            name: name.into(),
            script: script(commands, functions),
        }
    }

    #[test]
    fn known_behaviors_follow_the_link_order() {
        let known = ["begin goto", "begin hide", "begin break"]
            .map(|commands| known(commands, commands, &[]));
        let mut scripts = known.clone().map(|k| k.script);
        assert_eq!(in_link_order(&scripts, known.to_vec()), known);
        scripts.reverse();
        let found = name_scripts(&scripts, &in_link_order(&scripts, known.to_vec()));
        let names = found.into_iter().map(|n| n.unwrap().0);
        assert!(names.eq(known.iter().rev().map(|k| k.name.clone())));
    }

    #[test]
    fn names_come_from_functions_then_from_places() {
        let known = [
            known("bhvPurple", "begin call_native", &["bhv_piranha_loop"]),
            known("bhvFirst", "begin goto", &[]),
            known("bhvLava", "begin call_native", &["bhv_lava_loop"]),
            known("bhvSecond", "begin goto", &[]),
        ];
        let scripts = [
            script("begin hide call_native", &["bhv_piranha_loop"]),
            script("begin goto", &[]),
            script("begin call_native", &["?"]),
            script("begin goto", &[]),
            script(
                "begin call_native call_native",
                &["bhv_a_init", "bhv_new_one_loop"],
            ),
            script("begin call_native", &["shared"]),
            script("begin hide", &[]),
            script("begin call_native", &["shared"]),
        ];
        let names = name_scripts(&scripts, &known);
        let names: Vec<_> = names
            .iter()
            .map(|n| {
                n.as_ref()
                    .map(|(name, evidence)| (name.as_str(), evidence.is_some()))
            })
            .collect();
        assert_eq!(
            names,
            [
                Some(("bhvPurple", true)),
                Some(("bhvFirst", true)),
                Some(("bhvLava", true)),
                Some(("bhvSecond", true)),
                Some(("bhvNewOne", true)),
                Some(("calls shared", false)),
                None,
                Some(("calls shared", false)),
            ]
        );
    }

    #[test]
    fn known_behaviors_are_those_of_hackersm64() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let build = root.join("../_testing/HackerSM64/build/us_n64");
        let Ok(rom) = std::fs::read(build.join("sm64.z64")) else {
            eprintln!("skipping: no {}", build.display());
            return;
        };
        let map = std::fs::read_to_string(build.join("sm64.us.map")).unwrap();
        let linked: BTreeMap<u32, &str> = map
            .lines()
            .filter_map(|line| {
                let (address, name) = line.trim().split_once(char::is_whitespace)?;
                let address = u64::from_str_radix(address.strip_prefix("0x")?, 16).ok()?;
                Some((address as u32, name.trim())).filter(|(_, name)| is_behavior_name(name))
            })
            .collect();
        let mut banks = SegmentBanks::for_rom_bytes(&rom, RomRegion::NorthAmerica).unwrap();
        load_startup_script(&rom, &mut banks).unwrap();
        let symbols = SymbolMap::find(&rom);
        let format = banks.dialect().behavior_format();
        let found: Vec<KnownBehavior> = find_behaviors(&banks)
            .iter()
            .filter_map(|b| {
                Some(KnownBehavior {
                    name: linked.get(&b.address)?.to_string(),
                    script: Script::new(b, format, symbols.as_ref()),
                })
            })
            .collect();
        assert_eq!(found.len(), linked.len());
        if std::env::var_os("QUAD64_BLESS").is_some() {
            let lines: Vec<String> = found
                .iter()
                .map(|k| serde_json::to_string(k).unwrap())
                .collect();
            let json = format!("[\n{}\n]\n", lines.join(",\n"));
            std::fs::write(root.join("data/DecompBehaviors.json"), json).unwrap();
            return;
        }
        assert_eq!(found, *KNOWN_BEHAVIORS);
    }
}
