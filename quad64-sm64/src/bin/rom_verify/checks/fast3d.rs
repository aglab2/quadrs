//! Fast3D: Rust parse_level_models vs the ORIGINAL C# Fast3DScripts + ModelBuilder (golden/fast3d.tsv, from tools/oracle/fast3d).

use crate::ctx::{Ctx, sha1_hex};
use quad64_sm64::{
    LEVEL_IDS, LevelModel, ModelSource, RomDescriptor, SegmentBanks, parse_level_models,
};
use std::collections::BTreeMap;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

fn lines_sha1(rows: &[String]) -> String {
    let text: String = rows.iter().map(|r| format!("{r}\n")).collect();
    sha1_hex(text.as_bytes())
}

struct Stats {
    typed: usize,
    texture_refs: usize,
}

fn rows(key: &str, lm: &LevelModel, stats: &mut Stats, got: &mut BTreeMap<String, Vec<String>>) {
    let mut cmds = Vec::new();
    for d in &lm.display_lists {
        for n in d.display_list.flatten() {
            if n.command.kind.is_known() {
                stats.typed += 1;
            }
            cmds.push(format!(
                "{:08X}\t{:08X}\t{}",
                n.seg_address,
                n.rom_address.unwrap_or(0xFFFF_FFFF),
                hex(n.command.raw())
            ));
        }
    }
    stats.texture_refs += lm.texture_references().len();
    let (kind, id) = match lm.source {
        ModelSource::Area(a) => ("A", a.into()),
        ModelSource::GeoModel(m) => ("M", m),
        ModelSource::DisplayListModel(m) => ("D", m),
    };
    let model = &lm.model;
    let fog = model.fog.as_ref().map_or("-".to_string(), |f| {
        let locs: Vec<String> = f.rom_locations.iter().map(|l| format!("{l:08X}")).collect();
        format!("{}:{}", hex(&f.color), locs.join(","))
    });
    got.insert(
        key.to_string(),
        vec![
            kind.into(),
            format!("{id:02X}"),
            format!("{:08X}", lm.entry),
            lm.area.map_or("-".into(), |a| format!("{a:02X}")),
            u8::from(lm.error.is_some()).to_string(),
            cmds.len().to_string(),
            lines_sha1(&cmds),
            model.meshes.len().to_string(),
            model.triangle_count.to_string(),
            fog,
        ],
    );
    for (i, m) in model.meshes.iter().enumerate() {
        let mut geom = Vec::new();
        for v in 0..m.positions.len() {
            let floats = m.positions[v]
                .iter()
                .chain(&m.tex_coords[v])
                .chain(&m.colors[v]);
            for f in floats {
                geom.extend_from_slice(&f.to_le_bytes());
            }
        }
        for idx in &m.indices {
            geom.extend_from_slice(&idx.to_le_bytes());
        }
        let t = &m.texture;
        got.insert(
            format!("{key}:m{i:03}"),
            vec![
                format!("{:08X}", t.address),
                format!("{:04X}", t.wrap_s.gl_enum()),
                format!("{:04X}", t.wrap_t.gl_enum()),
                t.width.to_string(),
                t.height.to_string(),
                sha1_hex(&t.rgba),
                m.positions.len().to_string(),
                m.indices.len().to_string(),
                sha1_hex(&geom),
            ],
        );
    }
}

pub fn run(r: &mut Ctx) {
    r.section("fast3d models vs original Quad64 Fast3DScripts/ModelBuilder");
    let Some(want) = r.golden("fast3d") else {
        return;
    };
    let rom = match RomDescriptor::from_bytes(r.rom.clone()) {
        Ok(d) => d,
        Err(e) => {
            r.check("RomDescriptor::from_bytes", false, || e.to_string());
            return;
        }
    };
    let mut banks = match SegmentBanks::for_rom(&rom) {
        Ok(b) => b,
        Err(e) => {
            r.check("SegmentBanks::for_rom", false, || e.to_string());
            return;
        }
    };

    let mut got: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut errors = Vec::new();
    let mut stats = Stats {
        typed: 0,
        texture_refs: 0,
    };
    for (name, id) in LEVEL_IDS {
        banks.clear_level();
        let models = match parse_level_models(&rom.data, &mut banks, id) {
            Ok(m) => m,
            Err(e) => {
                errors.push(format!("{name}: {e}"));
                got.insert(format!("{id:02X}:fail"), vec!["1".into()]);
                continue;
            }
        };
        for (inv, lm) in models.iter().enumerate() {
            rows(&format!("{id:02X}:{inv:03}"), lm, &mut stats, &mut got);
        }
    }
    r.check("every level's models build", errors.is_empty(), || {
        errors.join("; ")
    });
    r.eq("row count", got.len(), want.len());

    let mismatches: Vec<String> = want
        .iter()
        .filter(|(k, v)| got.get(*k) != Some(*v))
        .map(|(k, v)| format!("{k}: got {:?}, want {v:?}", got.get(k)))
        .chain(
            got.keys()
                .filter(|k| !want.contains_key(*k))
                .map(|k| format!("{k}: extra")),
        )
        .take(10)
        .collect();
    r.check(
        "every area/model matches original (Fast3D commands, rom addrs, textures, vertices, uvs, colors, indices, fog)",
        mismatches.is_empty(),
        || mismatches.join("; "),
    );
    r.check(
        "typed commands and texture references present",
        stats.typed > 0 && stats.texture_refs > 0,
        || format!("typed {}, texture refs {}", stats.typed, stats.texture_refs),
    );
}
