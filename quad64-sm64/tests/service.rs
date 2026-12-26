use quad64_sm64::{
    GeoSource, LevelObject, LevelWarp, ObjectKind, ObjectRef, RomFormat, RomRegion, RomSession,
    ServiceError, TextureFormat, WarpKind, WarpRef, open_rom,
};
use std::path::PathBuf;

fn fixture() -> Option<PathBuf> {
    let path = std::env::var_os("QUAD64_ROM")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../ROMs/baserom.us.z64"
            ))
        });
    if path.exists() {
        Some(path)
    } else {
        eprintln!("skipping: no fixture ROM (set QUAD64_ROM)");
        None
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("quad64-service-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

const BOB: u16 = 0x09;

#[test]
fn open_edit_save_reopen_cycle() {
    let Some(rom) = fixture() else { return };
    let mut s = open_rom(&rom).unwrap();
    let meta = s.metadata();
    assert_eq!(meta.format, RomFormat::Z64);
    assert_eq!(meta.region, RomRegion::NorthAmerica);
    assert_eq!(meta.internal_name, "SUPER MARIO 64      ");
    assert_eq!(meta.crc1, 0x635A_2BFF);
    assert!(!s.is_dirty());

    s.load_level(BOB).unwrap();
    assert_eq!(s.current_area_id().unwrap(), 1);
    let objects = s.list_objects(1).unwrap();
    let entry = objects
        .iter()
        .find(|e| e.id.kind == ObjectKind::Regular && !e.object.is_read_only())
        .copied()
        .unwrap();
    let mut edited = entry.object;
    edited.data_mut().position = [100, -200, 300];
    edited.data_mut().behavior_params = [1, 2, 3, 4];
    s.edit_object(entry.id, edited).unwrap();
    assert!(s.is_dirty());
    assert_eq!(s.object(entry.id).unwrap(), edited);

    let warp_entry = s.list_warps(1).unwrap()[0];
    let LevelWarp::Normal(mut w) = warp_entry.warp else {
        panic!("first warp of BoB area 1 is a normal warp")
    };
    w.to_warp_id ^= 0x7F;
    s.edit_warp(warp_entry.id, LevelWarp::Normal(w)).unwrap();

    let z64 = scratch("cycle.z64");
    s.save_as(&z64, RomFormat::Z64).unwrap();
    assert!(!s.is_dirty());
    let v64 = scratch("cycle.v64");
    s.save_as(&v64, RomFormat::V64).unwrap();

    for path in [&z64, &v64] {
        let mut r = RomSession::open(path).unwrap();
        r.load_level(BOB).unwrap();
        assert_eq!(r.object(entry.id).unwrap(), edited);
        assert_eq!(r.warp(warp_entry.id).unwrap(), LevelWarp::Normal(w));
        assert_eq!(r.data(), s.data());
    }
    assert_eq!(
        RomSession::open(&v64).unwrap().metadata().format,
        RomFormat::V64
    );

    let mut in_place = RomSession::open(&v64).unwrap();
    in_place.load_level(BOB).unwrap();
    let mut again = edited;
    again.data_mut().position = [7, 8, 9];
    in_place.edit_object(entry.id, again).unwrap();
    in_place.save().unwrap();
    let mut reopened = RomSession::open(&v64).unwrap();
    assert_eq!(reopened.metadata().format, RomFormat::V64);
    reopened.load_level(BOB).unwrap();
    assert_eq!(reopened.object(entry.id).unwrap(), again);
    assert_eq!(reopened.data(), in_place.data());
}

#[test]
fn invalid_operations_return_typed_errors() {
    let Some(rom) = fixture() else { return };
    let mut s = RomSession::from_bytes(std::fs::read(rom).unwrap()).unwrap();
    assert!(matches!(
        s.list_objects(1),
        Err(ServiceError::NoLevelLoaded)
    ));
    assert!(matches!(
        s.dump_levelscript(),
        Err(ServiceError::NoLevelLoaded)
    ));
    assert!(matches!(s.save(), Err(ServiceError::NoPath)));
    s.load_level(BOB).unwrap();
    assert!(matches!(
        s.load_area(9),
        Err(ServiceError::UnknownArea(BOB, 9))
    ));
    assert!(matches!(
        s.list_objects(9),
        Err(ServiceError::UnknownArea(..))
    ));
    let missing = ObjectRef {
        area_id: 1,
        kind: ObjectKind::Regular,
        index: 10_000,
    };
    let any = s.list_objects(1).unwrap()[0].object;
    assert!(matches!(
        s.edit_object(missing, any),
        Err(ServiceError::ObjectNotFound(_))
    ));
    let macro_ref = s
        .list_objects(1)
        .unwrap()
        .into_iter()
        .find(|e| e.id.kind == ObjectKind::Macro)
        .unwrap();
    assert!(matches!(
        s.edit_object(macro_ref.id, any),
        Err(ServiceError::KindMismatch { .. })
    ));
    assert!(matches!(
        s.edit_object(macro_ref.id, macro_ref.object),
        Err(ServiceError::ReadOnly)
    ));
    assert!(matches!(
        s.edit_warp(
            WarpRef {
                area_id: 1,
                kind: WarpKind::Instant,
                index: 99
            },
            s.list_warps(1).unwrap()[0].warp
        ),
        Err(ServiceError::WarpNotFound(_))
    ));
    let _ = s.load_level(0xFFFF);
    s.load_level(BOB).unwrap();
    assert!(!s.is_dirty());

    let tex = s.level_textures().unwrap();
    let t = tex.iter().find(|t| t.rom_address.is_none()).unwrap();
    let rgba = s
        .texture_decode(
            t.address,
            t.format,
            t.width as usize,
            t.height as usize,
            &[],
        )
        .unwrap();
    assert!(matches!(
        s.texture_encode(
            t.address,
            t.format,
            t.width as usize,
            t.height as usize,
            &rgba
        ),
        Err(ServiceError::CompressedTexture(_))
    ));
    assert!(matches!(
        s.texture_encode(t.address, TextureFormat::Ci4, 4, 4, &[0; 64]),
        Err(ServiceError::UnsupportedTextureFormat(_))
    ));
    assert!(matches!(
        s.texture_encode(t.address, TextureFormat::Rgba16, 4, 4, &[0; 3]),
        Err(ServiceError::TextureSize { .. })
    ));
    assert!(
        s.texture_decode(0x7F00_0000, TextureFormat::Rgba16, 32, 32, &[])
            .is_err()
    );
    assert!(matches!(
        s.dump_geolayout(GeoSource::Model(0xEE)),
        Err(ServiceError::ScriptNotFound(_))
    ));
    assert!(s.dump_fast3d(GeoSource::Area(1), 10_000).is_err());
    assert!(s.dump_behavior(0x7F00_0000).is_err());
}

#[test]
fn script_dumps_and_textures_come_from_the_loaded_level() {
    let Some(rom) = fixture() else { return };
    let mut s = open_rom(rom).unwrap();
    s.load_level(BOB).unwrap();
    let ls = s.dump_levelscript().unwrap();
    assert_eq!(ls.entries[0].seg_address, 0x1500_0000);
    assert!(
        !s.dump_geolayout(GeoSource::Area(1))
            .unwrap()
            .entries
            .is_empty()
    );
    assert!(s.fast3d_display_list_count(GeoSource::Area(1)).unwrap() > 0);
    assert!(
        !s.dump_fast3d(GeoSource::Area(1), 0)
            .unwrap()
            .entries
            .is_empty()
    );
    let beh = s.dump_behavior(0x1300_4868).unwrap();
    assert!(!beh.entries.is_empty());
    assert!(beh.render(&Default::default()).contains("// "));
    assert!(!s.level_textures().unwrap().is_empty());
    let LevelObject::Regular(_) = s.list_objects(1).unwrap()[0].object else {
        panic!("regular objects come first")
    };
}

#[test]
fn texture_encode_writes_raw_segments() {
    let Some(rom) = fixture() else { return };
    let mut s = open_rom(rom).unwrap();
    let addr = 0x1500_0000;
    let rgba = s
        .texture_decode(addr, TextureFormat::Rgba16, 4, 4, &[])
        .unwrap();
    let mut changed = rgba.clone();
    changed[..4].copy_from_slice(&[0xF8, 0x00, 0x00, 0xFF]);
    s.texture_encode(addr, TextureFormat::Rgba16, 4, 4, &changed)
        .unwrap();
    assert!(s.is_dirty());
    assert_eq!(
        s.texture_decode(addr, TextureFormat::Rgba16, 4, 4, &[])
            .unwrap(),
        changed
    );
    assert_eq!(&s.data()[0x2ABCA0..0x2ABCA2], &[0xF8, 0x01]);
}

#[test]
fn texture_edits_in_global_segments_survive_the_level_reload() {
    let Some(rom) = fixture() else { return };
    let mut s = open_rom(rom).unwrap();
    s.load_level(BOB).unwrap();
    let revision = s.level().unwrap().revision;
    let address = 0x1500_0A00;
    let white = [0xFF; 16];
    s.texture_encode(address, TextureFormat::Rgba16, 4, 1, &white)
        .unwrap();
    assert!(s.level().unwrap().revision > revision);
    let expected = [0xF8, 0xF8, 0xF8, 0xFF].repeat(4);
    let read = |s: &RomSession| {
        s.texture_decode(address, TextureFormat::Rgba16, 4, 1, &[])
            .unwrap()
    };
    assert_eq!(read(&s), expected);
    s.load_level(BOB).unwrap();
    assert_eq!(read(&s), expected);
}

#[test]
fn models_do_not_inherit_the_texture_scale_of_the_ones_before() {
    const YELLOW_COIN: u16 = 0x74;
    const WINGED_METAL_CAP: u16 = 0x85;
    let Some(rom) = fixture() else { return };
    let mut s = open_rom(&rom).unwrap();
    s.load_level(BOB).unwrap();
    let extent = |model| {
        let model = s.level().unwrap().model(GeoSource::Model(model)).unwrap();
        let coordinates = model.model.meshes.iter().flat_map(|m| &m.tex_coords);
        coordinates.flatten().fold(0f32, |a, b| a.max(b.abs()))
    };
    assert_eq!(extent(YELLOW_COIN), 31.0 / 32.0);
    assert!(extent(WINGED_METAL_CAP) > 0.1);
}

#[test]
fn levels_do_not_depend_on_the_levels_loaded_before() {
    let Some(rom) = fixture() else { return };
    let mut touring = open_rom(&rom).unwrap();
    let levels: Vec<u16> = touring.list_levels().iter().map(|l| l.level_id).collect();
    std::thread::scope(|scope| {
        for &id in &levels {
            let level = touring.load_level(id).unwrap();
            let (models, banks) = (level.models.clone(), level.banks.clone());
            let rom = &rom;
            scope.spawn(move || {
                let mut fresh = open_rom(rom).unwrap();
                let expected = fresh.load_level(id).unwrap();
                assert!(models == expected.models, "{id:02X}");
                assert!(banks == expected.banks, "{id:02X}");
            });
        }
    });
}
