use crate::format::{Failure, Rows, Sections, hex2, row};
use crate::levels::RETAIL_LEVELS;
use crate::rom;
use quad64_sm64::{FloorEffect, RomSession, Steepness};
use std::collections::BTreeMap;

const ACT: u8 = 1;

pub fn floors(rom: &[u8]) -> Sections {
    let mut session = RomSession::from_bytes(rom.to_vec())?;
    let mut rows = Rows::new();
    for level in RETAIL_LEVELS {
        session.load_level(level)?;
        for area in &session.level()?.level.areas {
            let id = area.area_id;
            for act in [None, Some(ACT)] {
                let mut counts: BTreeMap<FloorEffect, [usize; 3]> = BTreeMap::new();
                for floor in session.wall_scene(id, act)?.floors() {
                    counts.entry(floor.effect).or_default()[floor.steepness as usize] += 1;
                }
                let counts: BTreeMap<_, _> = counts.iter().map(|(e, c)| (e.label(), c)).collect();
                rows.push(row! {
                    "id": format!("{level:02X}:{id:02X}:{}", act.map_or("level".into(), |a| format!("act{a}"))),
                    "terrain": hex2(area.terrain_type as u8),
                    "stand_steep_slide": counts,
                });
            }
        }
    }
    Ok(vec![("floors", rows)])
}

#[test]
fn steepness_follows_the_angles_in_the_adr() -> Result<(), Failure> {
    let Some(rom) = rom() else { return Ok(()) };
    let mut session = RomSession::from_bytes(rom.to_vec())?;
    let mut checked = 0;
    for level in RETAIL_LEVELS {
        session.load_level(level)?;
        for area in &session.level()?.level.areas {
            for floor in session.wall_scene(area.area_id, None)?.floors() {
                let [a, b, c] = floor.corners.map(|p| p.map(f64::from));
                let edge = |to: [f64; 3]| [0, 1, 2].map(|i| to[i] - a[i]);
                let ([ux, uy, uz], [vx, vy, vz]) = (edge(b), edge(c));
                let up = uz * vx - ux * vz;
                let across = f64::hypot(uy * vz - uz * vy, ux * vy - uy * vx);
                let degrees = across.atan2(up).to_degrees();
                assert!((degrees - f64::from(floor.degrees)).abs() < 0.05);
                let [steep, slide] = match floor.kind {
                    0x13 | 0x2E | 0x36 | 0x73 | 0x74 | 0x75 | 0x78 => [15.0, 10.0],
                    0x14 | 0x2A | 0x35 | 0x79 => [20.0, 20.0],
                    0x15 | 0x37 | 0x7A => [30.0, 90.0],
                    _ => [30.0, 38.0],
                };
                let slide = if area.terrain_type == 6 { 1.0 } else { slide };
                if [steep, slide].iter().any(|l| (degrees - l).abs() < 0.01) {
                    continue;
                }
                let want = match degrees {
                    d if d > slide => Steepness::Slide,
                    d if d > steep => Steepness::SteepJump,
                    _ => Steepness::Stand,
                };
                assert_eq!(floor.steepness, want, "{level:02X}: {floor:?}");
                checked += 1;
            }
        }
    }
    assert!(checked > 10_000, "{checked}");
    Ok(())
}
