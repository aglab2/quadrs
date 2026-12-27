use crate::format::{Failure, Rows, Sections, row};
use crate::levels::RETAIL_LEVELS;
use crate::rom;
use quad64_sm64::export::object_kind;
use quad64_sm64::{ACT_COUNT, CoinReport, CoinTotal, RomSession};

pub fn coins(rom: &[u8]) -> Sections {
    let mut session = RomSession::from_bytes(rom.to_vec())?;
    let (mut rows, mut formations) = (Rows::new(), Rows::new());
    for level in RETAIL_LEVELS {
        session.load_level(level)?;
        let report = session.coin_report()?;
        for &area in &report.areas {
            let acts: Vec<CoinTotal> = (1..=ACT_COUNT)
                .map(|act| report.total(Some(area), act))
                .collect();
            rows.push(row! {
                "id": format!("{level:02X}:{area:02X}"),
                "acts": acts.iter().map(|t| t.value).collect::<Vec<_>>(),
                "not_counted": acts.iter().map(|t| t.not_counted).collect::<Vec<_>>(),
            });
            let places = session.formation_coins(area, Some(1))?;
            for entry in session.list_objects(area)? {
                let Some(coins) = places.get(&entry.id) else {
                    continue;
                };
                let kind = object_kind(entry.id.kind);
                let data = entry.object.data();
                formations.push(row! {
                    "id": format!("{level:02X}:{area:02X}:{kind}:{:03}", entry.id.index),
                    "position": data.position,
                    "rotation": data.rotation,
                    "shape": data.behavior_params[1],
                    "coins": coins.iter().map(|c| c.map(f32::round)).collect::<Vec<_>>(),
                });
            }
        }
    }
    Ok(vec![("coins", rows), ("formation_coins", formations)])
}

#[test]
fn courses_have_the_published_number_of_coins() -> Result<(), Failure> {
    let Some(rom) = rom() else { return Ok(()) };
    let published = [
        (0x09, 146),
        (0x18, 141),
        (0x0C, 104),
        (0x05, 154),
        (0x04, 151),
        (0x07, 139),
        (0x16, 133),
        (0x08, 136),
        (0x17, 106),
        (0x0A, 126 + 1),
        (0x0B, 152),
        (0x24, 137),
        (0x0D, 191 + 2),
        (0x0E, 128),
        (0x0F, 146),
    ];
    let mut session = RomSession::from_bytes(rom.to_vec())?;
    let best = |report: &CoinReport| (1..=ACT_COUNT).map(|a| report.total(None, a).value).max();
    for (level, coins) in published {
        session.load_level(level)?;
        let report = session.coin_report()?;
        assert_eq!(best(&report), Some(coins), "{level:02X}");
    }
    Ok(())
}
