use quad64_sm64::{GeoSource, LEVEL_IDS, RomSession, TextureCategory};

const CASTLE_GROUNDS: u16 = 0x10;
const ENDING: u16 = 0x19;
const LEVELS_WITH_MATCHING_COLLISION: [u16; 9] =
    [0x09, 0x04, 0x16, 0x08, 0x0A, 0x0D, 0x06, 0x13, 0x15];

fn bounds(points: impl Iterator<Item = [f32; 3]>) -> [[i32; 3]; 2] {
    points.fold([[i32::MAX; 3], [i32::MIN; 3]], |[lo, hi], p| {
        let p = p.map(|c| c.round() as i32);
        [0, 1].map(|side| {
            [0, 1, 2].map(|i| {
                if side == 0 {
                    lo[i].min(p[i])
                } else {
                    hi[i].max(p[i])
                }
            })
        })
    })
}

#[test]
fn green_stars_levels_are_rotated_and_textured() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../_testing/GreenStars/build/us_n64/sm64.z64"
    );
    if !std::path::Path::new(path).exists() {
        eprintln!("skipping: no GreenStars ROM");
        return;
    }
    let mut session = RomSession::open(path).unwrap();
    for id in LEVELS_WITH_MATCHING_COLLISION {
        let level = session.load_level(id).unwrap();
        let visual = &level.model(GeoSource::Area(1)).unwrap().model;
        let collision = &level.level.areas[0].collision;
        assert_eq!(
            bounds(
                visual
                    .meshes
                    .iter()
                    .flat_map(|m| m.positions.iter().copied())
            ),
            bounds(collision.vertices.iter().map(|v| v.map(f32::from))),
            "level {id:02X}"
        );
    }
    for (name, id) in LEVEL_IDS {
        if let Err(e) = session.load_level(id) {
            panic!("{name} ({id:02X}): {e}");
        }
        assert!(!session.textures(TextureCategory::All).unwrap().is_empty() || id == ENDING);
    }
    let level = session.load_level(CASTLE_GROUNDS).unwrap();
    for model in &level.models {
        assert_eq!(model.error, None, "{:?}", model.source);
        for list in &model.display_lists {
            assert!(list.display_list.stops().is_empty(), "{:?}", model.source);
        }
    }
    let area = &level.model(GeoSource::Area(1)).unwrap().model;
    for texture in area.textures() {
        assert!(
            [texture.width, texture.height]
                .iter()
                .all(|s| s.is_power_of_two()),
            "{:08X} {}x{}",
            texture.address,
            texture.width,
            texture.height
        );
    }
}
