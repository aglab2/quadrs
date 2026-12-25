use crate::format::Failure;
use crate::levels::RETAIL_LEVELS;
use crate::{GOLDEN, rom};
use quad64_sm64::{ExportOptions, ObjectKind, ObjectRef, RomSession};
use serde_json::Value;

const EVERYTHING: ExportOptions = ExportOptions {
    objects: true,
    warps: true,
    levels: true,
    areas: true,
    collision: true,
    models: true,
    addresses: false,
    whole_rom: true,
};

fn expected(section: &str, level: Option<u16>, addresses: bool) -> Vec<String> {
    let rows = GOLDEN[section].as_array().unwrap().iter().cloned();
    let mut rows: Vec<String> = rows
        .filter_map(|mut row| {
            let id = row["id"].as_str().unwrap().to_string();
            if level.is_some_and(|l| !id.starts_with(&format!("{l:02X}"))) {
                return None;
            }
            let fields = row.as_object_mut().unwrap();
            if ["objects", "warps"].contains(&section) {
                fields.insert("id".into(), id.rsplit_once(':').unwrap().0.into());
                fields.remove("ground");
                if !addresses {
                    fields.remove("rom");
                }
            }
            Some(row.to_string())
        })
        .collect();
    rows.sort();
    rows
}

fn exported(text: &str, section: &str) -> Vec<String> {
    let json: Value = serde_json::from_str(text).unwrap();
    let rows = json[section].as_array().unwrap().iter();
    let mut rows: Vec<String> = rows.map(Value::to_string).collect();
    rows.sort();
    rows
}

#[test]
fn exports_have_the_rows_of_the_golden_file() -> Result<(), Failure> {
    let Some(rom) = rom() else { return Ok(()) };
    let mut session = RomSession::from_bytes(rom.to_vec())?;
    for level in RETAIL_LEVELS {
        session.load_level(level)?;
        let text = session.export_json(&ExportOptions::default())?;
        assert!(text.len() < 100 << 10, "{level:02X}: {} bytes", text.len());
        assert_eq!(
            exported(&text, "objects"),
            expected("objects", Some(level), false)
        );
        assert!(!text.contains("\"warps\""));
    }

    let start = std::time::Instant::now();
    let text = session.export_json(&EVERYTHING)?;
    eprintln!("whole ROM: {} bytes in {:?}", text.len(), start.elapsed());
    for section in ["objects", "warps", "areas", "levels"] {
        assert_eq!(exported(&text, section), expected(section, None, false));
    }
    let areas = exported(&text, "areas").len();
    assert_eq!(exported(&text, "collision").len(), areas);
    assert!(exported(&text, "models").len() > areas);
    assert_eq!(text, session.export_json(&EVERYTHING)?);

    let with_addresses = session.export_json(&ExportOptions {
        addresses: true,
        ..EVERYTHING
    })?;
    for section in ["objects", "warps"] {
        assert_eq!(
            exported(&with_addresses, section),
            expected(section, None, true)
        );
    }
    Ok(())
}

#[test]
fn a_moved_object_changes_only_its_own_line() -> Result<(), Failure> {
    let Some(rom) = rom() else { return Ok(()) };
    let mut session = RomSession::from_bytes(rom.to_vec())?;
    session.load_level(0x0D)?;
    session.load_area(2)?;
    let before = session.export_json(&EVERYTHING)?;
    let id = ObjectRef {
        area_id: 1,
        kind: ObjectKind::Regular,
        index: 3,
    };
    let mut object = session.object(id)?;
    object.data_mut().position[0] += 500;
    session.edit_object(id, object)?;
    let after = session.export_json(&EVERYTHING)?;
    assert_eq!(session.current_area_id()?, 2);
    assert!(session.is_dirty());
    assert_eq!(session.object(id)?, object);
    let lines = |text: &str| -> Vec<String> {
        let mut lines: Vec<_> = text
            .lines()
            .map(|l| l.trim_end_matches(',').to_string())
            .collect();
        lines.sort();
        lines
    };
    let (before, after) = (lines(&before), lines(&after));
    let only = |a: &[String], b: &[String]| a.iter().filter(|l| !b.contains(l)).count();
    assert_eq!((only(&before, &after), only(&after, &before)), (1, 1));
    Ok(())
}
