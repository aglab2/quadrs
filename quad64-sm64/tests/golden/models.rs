use crate::format::{Rows, Sections, hex, hex2, hex8, lines_sha1, row, sha1_hex};
use crate::levels::RETAIL_LEVELS;
use quad64_sm64::{
    CombinerTerms, Fast3DNode, GeoLayoutNode, GeoSource, LevelModel, Mesh, ModelSource,
    RomDescriptor, RomSession, SegmentBanks, Translucency, parse_display_list,
    parse_level_geo_layouts, parse_level_models,
};

const DETAILED_LEVEL: u16 = 0x09;

fn command_line(seg: u32, rom: Option<u32>, bytes: &[u8]) -> String {
    format!("{seg:08X}\t{:08X}\t{}", rom.unwrap_or(u32::MAX), hex(bytes))
}

pub fn geo_layouts(rom: &[u8]) -> Sections {
    let rom = RomDescriptor::from_bytes(rom.to_vec())?;
    let mut banks = SegmentBanks::for_rom(&rom)?;
    let (mut layouts, mut commands, mut lists) = (Rows::new(), Rows::new(), Rows::new());
    for id in RETAIL_LEVELS {
        banks.clear_level();
        let level = parse_level_geo_layouts(&rom.data, &mut banks, id)?;
        for (n, geo) in level.iter().enumerate() {
            let key = format!("{id:02X}:{n:03}");
            let nodes = geo.layout.flatten();
            let line =
                |n: &&GeoLayoutNode| command_line(n.seg_address, n.rom_address, n.command.raw());
            let command_lines: Vec<String> = nodes.iter().map(line).collect();
            let list_lines: Vec<String> = geo
                .layout
                .display_lists
                .iter()
                .map(|d| {
                    let [x, y, z] = d.offset;
                    let (layer, first) = (d.layer, u8::from(d.first_use));
                    format!(
                        "{layer}\t{:08X}\t{x}\t{y}\t{z}\t{:08X}\t{first}",
                        d.address, d.scale
                    )
                })
                .collect();
            layouts.push(row! {
                "id": key,
                "source": match geo.source {
                    GeoSource::Area(a) => format!("area:{a:02X}"),
                    GeoSource::Model(m) => format!("model:{m:02X}"),
                },
                "entry": hex8(geo.layout.entry),
                "area": geo.layout.area.map(hex2),
                "failed": geo.error.is_some(),
                "commands": command_lines.len(),
                "commands_sha1": lines_sha1(&command_lines),
                "display_lists": list_lines.len(),
                "display_lists_sha1": lines_sha1(&list_lines),
            });
            if id != DETAILED_LEVEL {
                continue;
            }
            for (i, n) in nodes.iter().enumerate() {
                commands.push(row! {
                    "id": format!("{key}:{i:04}"),
                    "seg": hex8(n.seg_address),
                    "rom": n.rom_address.map(hex8),
                    "bytes": hex(n.command.raw()),
                });
            }
            for (i, d) in geo.layout.display_lists.iter().enumerate() {
                lists.push(row! {
                    "id": format!("{key}:{i:04}"),
                    "layer": d.layer,
                    "address": hex8(d.address),
                    "offset": d.offset,
                    "scale": hex8(d.scale),
                    "first_use": d.first_use,
                });
            }
        }
    }
    Ok(vec![
        ("geo_layouts", layouts),
        ("geo_commands", commands),
        ("geo_display_lists", lists),
    ])
}

fn geometry(mesh: &Mesh) -> Vec<u8> {
    let vertices = mesh
        .positions
        .iter()
        .zip(&mesh.tex_coords)
        .zip(&mesh.colors);
    vertices
        .flat_map(|((p, t), c)| p.iter().chain(t).chain(c))
        .flat_map(|f| f.to_le_bytes())
        .chain(mesh.indices.iter().flat_map(|i| i.to_le_bytes()))
        .collect()
}

fn terms([a, b, c, d]: CombinerTerms) -> String {
    format!("({a:?} - {b:?}) * {c:?} + {d:?}")
}

fn translucency(t: Translucency) -> String {
    let culled = t.culled.map_or("None".into(), |face| format!("{face:?}"));
    let depth = if t.writes_depth { ", writes depth" } else { "" };
    let decal = if t.is_decal { ", decal" } else { "" };
    format!("layer {}, culled {culled}{depth}{decal}", t.layer)
}

fn combined_row(id: String, mesh: &Mesh) -> Option<String> {
    let material = mesh.combined.as_ref()?;
    let second = mesh.second_texture.as_ref();
    let cycles = material.combiner.cycles;
    Some(row! {
        "id": id,
        "colors": cycles.map(|c| terms(c.color)),
        "alphas": cycles.map(|c| terms(c.alpha)),
        "environment": hex(&material.environment),
        "primitive": hex(&material.primitive),
        "primitive_lod": material.primitive_lod,
        "alpha_mode": format!("{:?}", material.alpha),
        "translucency": material.translucency.map(translucency),
        "second_texture": second.map(|s| hex8(s.texture.address)),
        "second_texture_sha1": second.map(|s| sha1_hex(&s.texture.rgba)),
    })
}

fn lit_row(id: String, mesh: &Mesh) -> Option<String> {
    let set = mesh.lights.as_ref()?;
    let lights = set.lights.iter();
    let lights = lights.map(|l| format!("{} from {:?}", hex(&l.color), l.direction));
    let normals: Vec<u8> = mesh.normals.iter().flatten().map(|c| *c as u8).collect();
    Some(row! {
        "id": id,
        "ambient": hex(&set.ambient),
        "lights": lights.collect::<Vec<_>>(),
        "normals_sha1": sha1_hex(&normals),
    })
}

fn model_row(id: String, lm: &LevelModel) -> String {
    let commands: Vec<String> = lm
        .display_lists
        .iter()
        .flat_map(|d| d.display_list.flatten())
        .map(|n| command_line(n.seg_address, n.rom_address, n.command.raw()))
        .collect();
    let fog = lm.model.fog.as_ref();
    row! {
        "id": id,
        "source": match lm.source {
            ModelSource::Area(a) => format!("area:{a:02X}"),
            ModelSource::GeoModel(m) => format!("model:{m:02X}"),
            ModelSource::DisplayListModel(m) => format!("list_model:{m:02X}"),
        },
        "entry": hex8(lm.entry),
        "area": lm.area.map(hex2),
        "failed": lm.error.is_some(),
        "commands": commands.len(),
        "commands_sha1": lines_sha1(&commands),
        "meshes": lm.model.meshes.len(),
        "triangles": lm.model.triangle_count,
        "fog_color": fog.map(|f| hex(&f.color)),
        "fog_rom": fog.map(|f| f.rom_locations.iter().map(|l| hex8(*l)).collect::<Vec<_>>()),
    }
}

pub fn models(rom: &[u8]) -> Sections {
    let rom = RomDescriptor::from_bytes(rom.to_vec())?;
    let mut banks = SegmentBanks::for_rom(&rom)?;
    let (mut models, mut meshes, mut combined) = (Rows::new(), Rows::new(), Rows::new());
    let (mut bounds, mut lit) = (Rows::new(), Rows::new());
    for id in RETAIL_LEVELS {
        banks.clear_level();
        for (n, lm) in parse_level_models(&rom.data, &mut banks, id)?
            .iter()
            .enumerate()
        {
            let key = format!("{id:02X}:{n:03}");
            for (i, m) in lm.model.meshes.iter().enumerate() {
                combined.extend(combined_row(format!("{key}:{i:03}"), m));
                lit.extend(lit_row(format!("{key}:{i:03}"), m));
                let t = &m.texture;
                let wrap = [t.wrap_s, t.wrap_t].map(|w| format!("{:04X}", w.gl_enum()));
                meshes.push(row! {
                    "id": format!("{key}:{i:03}"),
                    "texture": hex8(t.address),
                    "wrap": wrap,
                    "filter": format!("{:?}", t.filter),
                    "size": format!("{}x{}", t.width, t.height),
                    "texture_sha1": sha1_hex(&t.rgba),
                    "vertices": m.positions.len(),
                    "indices": m.indices.len(),
                    "sha1": sha1_hex(&geometry(m)),
                });
            }
            if !matches!(lm.source, ModelSource::Area(_)) {
                let corners = lm.model.visible_bounds();
                let rounded = |corner: [f32; 3]| corner.map(|c| c.round() as i32);
                bounds.push(row! {
                    "id": key,
                    "low": corners.map(|[low, _]| rounded(low)),
                    "high": corners.map(|[_, high]| rounded(high)),
                });
            }
            models.push(model_row(key, lm));
        }
    }
    Ok(vec![
        ("models", models),
        ("meshes", meshes),
        ("combined_meshes", combined),
        ("lit_meshes", lit),
        ("visible_bounds", bounds),
    ])
}

pub fn moving_surfaces(rom: &[u8]) -> Sections {
    let rom = RomDescriptor::from_bytes(rom.to_vec())?;
    let mut banks = SegmentBanks::for_rom(&rom)?;
    let mut rows = Rows::new();
    for id in RETAIL_LEVELS {
        banks.clear_level();
        for model in parse_level_models(&rom.data, &mut banks, id)? {
            let source = match model.source {
                ModelSource::Area(a) => format!("area:{a:02X}"),
                ModelSource::GeoModel(m) | ModelSource::DisplayListModel(m) => {
                    format!("model:{m:02X}")
                }
            };
            let lists = model.geo_layout.iter().flat_map(|g| &g.display_lists);
            for surface in lists.filter_map(|d| d.moving) {
                let list =
                    parse_display_list(banks.with_rom(&rom.data), surface.triangles, model.area);
                let triangles = |n: &Fast3DNode| {
                    let both = [
                        n.command.triangle_indices(),
                        n.command.second_triangle_indices(),
                    ];
                    both.iter().flatten().count()
                };
                rows.push(row! {
                    "id": format!("{id:02X}:{source}:{:04X}", surface.id),
                    "texture": hex8(surface.texture),
                    "layer": surface.layer,
                    "color": hex(&surface.color),
                    "vertices": hex8(surface.vertices),
                    "vertex_count": surface.vertex_count,
                    "triangles": list.nodes.iter().map(triangles).sum::<usize>(),
                });
            }
        }
    }
    Ok(vec![("moving_surfaces", rows)])
}

pub fn water(rom: &[u8]) -> Sections {
    let mut session = RomSession::from_bytes(rom.to_vec())?;
    let (mut boxes, mut surfaces) = (Rows::new(), Rows::new());
    for id in RETAIL_LEVELS {
        session.load_level(id)?;
        for area in &session.level()?.level.areas {
            let key = format!("{id:02X}:{:02X}", area.area_id);
            for (i, water) in area.water_boxes.iter().enumerate() {
                boxes.push(row! {
                    "id": format!("{key}:{i}"),
                    "number": water.id,
                    "corners": water.corners,
                    "height": water.height,
                });
            }
            let found = session.water_surfaces(area.area_id)?;
            for (i, surface) in found.iter().enumerate() {
                let model = session.water_model(area.area_id, &found[i..=i])?;
                let combined = model.meshes[0].combined.unwrap();
                surfaces.push(row! {
                    "id": format!("{key}:{:04X}:{i}", surface.number),
                    "kind": format!("{:?}", surface.kind),
                    "only_act": surface.only_act,
                    "water_box": surface.water_box,
                    "height": surface.height,
                    "corners": surface.corners,
                    "texture_coordinates": surface.texture_coordinates,
                    "texture": hex8(surface.texture),
                    "color": hex(&surface.color),
                    "layer": surface.layer,
                    "triangles": model.triangle_count,
                    "alpha_mode": format!("{:?}", combined.alpha),
                    "pixels_sha1": sha1_hex(&model.meshes[0].texture.rgba),
                });
            }
        }
    }
    Ok(vec![("water_boxes", boxes), ("water_surfaces", surfaces)])
}
