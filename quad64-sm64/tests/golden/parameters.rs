use crate::format::{Failure, Rows, Sections, hex_bytes, hex8, row};
use crate::levels::RETAIL_LEVELS;
use crate::rom;
use quad64_sm64::{LevelObject, ObjectKind, ObjectRef, RomSession};
use std::collections::{BTreeMap, BTreeSet};

pub fn parameters(rom: &[u8]) -> Sections {
    let mut session = RomSession::from_bytes(rom.to_vec())?;
    let mut meanings = BTreeMap::<_, (usize, BTreeSet<Vec<String>>)>::new();
    let mut without = BTreeMap::<_, BTreeMap<u8, usize>>::new();
    for level in RETAIL_LEVELS {
        session.load_level(level)?;
        for area in session.level()?.area_ids() {
            for entry in session.list_objects(area)? {
                let params = entry.object.game_params();
                let behavior = entry.object.data().behavior;
                let found = session.parameter_meanings(&entry.object, area);
                for (i, (value, meaning)) in params.into_iter().zip(&found).enumerate() {
                    if value != 0 && meaning.as_ref().is_none_or(|m| !m.is_known) {
                        let values = without.entry((behavior, i + 1)).or_default();
                        *values.entry(value).or_default() += 1;
                    }
                }
                let texts: Vec<_> = (1..)
                    .zip(found)
                    .filter_map(|(i, m)| m.map(|m| format!("{i} {}: {}", m.name, m.text)))
                    .collect();
                if !texts.is_empty() {
                    let (objects, known) = meanings.entry((behavior, params)).or_default();
                    *objects += 1;
                    known.insert(texts);
                }
            }
        }
    }
    let name = |behavior| {
        let known = session.known_object(behavior);
        known.and_then(|known| known.name.as_deref())
    };
    let mut rows = Rows::new();
    for ((behavior, params), (objects, texts)) in meanings {
        rows.push(row! {
            "id": format!("{}:{}", hex8(behavior), hex_bytes(&params)),
            "behavior": name(behavior),
            "objects": objects,
            "meanings": texts,
        });
    }
    let mut unknown = Rows::new();
    for ((behavior, parameter), values) in without {
        unknown.push(row! {
            "id": format!("{}:{parameter}", hex8(behavior)),
            "behavior": name(behavior),
            "values": values,
        });
    }
    Ok(vec![
        ("parameter_meanings", rows),
        ("parameters_without_meaning", unknown),
    ])
}

#[test]
fn special_objects_have_the_parameters_of_the_game() -> Result<(), Failure> {
    let Some(rom) = rom() else { return Ok(()) };
    let mut session = RomSession::from_bytes(rom.to_vec())?;
    let castle = session.load_level(0x06)?.area_ids();
    let mut stars = BTreeMap::<String, usize>::new();
    for area in castle {
        for entry in session.list_objects(area)? {
            let [first, ..] = session.parameter_meanings(&entry.object, area);
            if entry.id.kind == ObjectKind::Special
                && let Some(meaning) = first.filter(|m| m.name == "Stars")
            {
                *stars.entry(meaning.text).or_default() += 1;
            }
        }
    }
    let one_and_three = ["Needs 1 star", "Needs 3 stars"].map(|text| stars.get(text));
    assert_eq!(one_and_three, [Some(&2), Some(&2)]);

    session.load_level(0x09)?;
    let id = ObjectRef {
        area_id: 1,
        kind: ObjectKind::Regular,
        index: 0,
    };
    let LevelObject::Regular(mut object) = session.object(id)? else {
        panic!("{id}");
    };
    let mut texts = |behavior, params| {
        object.data.behavior = behavior;
        object.data.behavior_params = params;
        session
            .parameter_meanings(&LevelObject::Regular(object), 1)
            .map(|m| m.map_or_else(String::new, |m| m.text))
    };
    assert_eq!(
        texts(0x1300_08EC, [0, 0x13, 0b1000_0001, 0]),
        ["", "Vertical ring, flying", "Coins 1, 8 collected", ""]
    );
    assert_eq!(texts(0x1300_08EC, [0, 5, 0, 0])[1], "Unknown value");
    assert_eq!(
        texts(0x1300_2250, [2, 8, 0, 0])[..2],
        ["Star 3", "Star of parameter 1"]
    );
    assert_eq!(texts(0x1300_2250, [0, 5, 0, 0])[..2], ["", "3 coins"]);
    assert_eq!(
        texts(0x1300_4770, [0, 5, 0, 0])[1],
        "4 Goombas, huge, 5 coins each"
    );
    assert_eq!(texts(0x1300_4370, [4, 0, 0, 0])[0], "Star 5");
    Ok(())
}
