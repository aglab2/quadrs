use crate::format::{Failure, Rows, Sections, row};
use crate::levels::RETAIL_LEVELS;
use crate::rom;
use quad64_sm64::{ACT_COUNT, CoinReport, CoinTotal, RomSession};

pub fn coins(rom: &[u8]) -> Sections {
    let mut session = RomSession::from_bytes(rom.to_vec())?;
    let mut rows = Rows::new();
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
        }
    }
    Ok(vec![("coins", rows)])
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
