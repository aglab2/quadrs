use crate::format::{Sections, lines_sha1, row};
use crate::levels::RETAIL_LEVELS;
use quad64_sm64::{InvisibleWall, RomSession, WallFinder, WallKind};
use std::sync::atomic::AtomicBool;

const ACT: u8 = 1;

fn described(wall: &InvisibleWall) -> String {
    let columns: Vec<_> = wall
        .columns
        .iter()
        .map(|c| format!("{},{},{:.3},{:.3}", c.x, c.z, c.range[0], c.range[1]))
        .collect();
    let leak = wall.leak.as_ref().map_or(String::new(), |l| {
        format!("{:.3} {:.3?} {:.3?}", l.share, l.lift, l.triangles)
    });
    let blocker = wall.blocker.map_or("none".into(), |b| b.to_string());
    format!("{:?} {blocker} {} {leak}", wall.kind, columns.join(" "))
}

pub fn invisible_walls(rom: &[u8]) -> Sections {
    let mut session = RomSession::from_bytes(rom.to_vec())?;
    let mut finder = WallFinder::default();
    let mut rows = Vec::new();
    for level in RETAIL_LEVELS {
        session.load_level(level)?;
        for area in session.level()?.area_ids() {
            for act in [None, Some(ACT)] {
                let scene = session.wall_scene(area, act)?;
                let walls = finder.find(&scene, &AtomicBool::new(false)).unwrap();
                let count = |kind| walls.iter().filter(|w| w.kind == kind).count();
                let lines: Vec<_> = walls.iter().map(described).collect();
                rows.push(row! {
                    "id": format!("{level:02X}:{area:02X}:{}", act.map_or("level".into(), |a| format!("act{a}"))),
                    "object_surfaces": scene.object_surface_count(),
                    "exposed_ceilings": count(WallKind::ExposedCeiling),
                    "out_of_bounds": count(WallKind::OutOfBounds),
                    "leaky_walls": count(WallKind::LeakyWall),
                    "mild": walls.iter().filter(|w| w.is_mild()).count(),
                    "columns": walls.iter().map(|w| w.columns.len()).sum::<usize>(),
                    "sha1": lines_sha1(&lines),
                });
            }
        }
    }
    Ok(vec![("invisible_walls", rows)])
}
