use crate::collision::CollisionMap;
use crate::courses::LevelInfo;
use crate::fast3d::{LevelModel, Mesh, ModelSource};
use crate::service::{
    LevelObject, LevelWarp, LoadedLevel, ObjectKind, RomSession, ServiceError, ServiceResult,
    WarpKind,
};
use serde::Serialize;
use serde_json::ser::Formatter;
use sha1::{Digest, Sha1};
use std::io::{self, Write};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExportOptions {
    pub objects: bool,
    pub warps: bool,
    pub levels: bool,
    pub areas: bool,
    pub collision: bool,
    pub models: bool,
    pub addresses: bool,
    pub whole_rom: bool,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            objects: true,
            warps: false,
            levels: false,
            areas: false,
            collision: false,
            models: false,
            addresses: false,
            whole_rom: false,
        }
    }
}

impl ExportOptions {
    pub fn is_empty(&self) -> bool {
        ![
            self.objects,
            self.warps,
            self.levels,
            self.areas,
            self.collision,
            self.models,
        ]
        .contains(&true)
    }
}

#[derive(Serialize)]
pub struct LevelRow {
    pub id: String,
    pub areas: usize,
    pub current_area: String,
    pub course: Option<u8>,
    pub label: String,
}

#[derive(Serialize)]
pub struct AreaRow {
    pub id: String,
    pub geo_layout: String,
    pub regular: usize,
    #[serde(rename = "macro")]
    pub macros: usize,
    pub special: usize,
}

#[derive(Clone, Serialize)]
pub struct ObjectRow {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rom: Option<Option<String>>,
    pub model: String,
    pub behavior: String,
    pub params: String,
    pub pos: [i16; 3],
    pub rot: [i16; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub acts: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub all_acts: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub length: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ground: Option<i16>,
    pub name: String,
}

#[derive(Clone, Serialize)]
pub struct WarpRow {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rom: Option<Option<String>>,
    pub from: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to_level: Option<String>,
    pub to_area: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to_warp: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub teleport: Option<[i32; 3]>,
    pub name: String,
}

#[derive(Serialize)]
struct CollisionRow {
    id: String,
    vertices: usize,
    triangles: usize,
    sha1: String,
}

#[derive(Serialize)]
struct ModelRow {
    id: String,
    meshes: usize,
    triangles: u32,
    failed: bool,
    sha1: String,
}

struct Aligned;

impl Formatter for Aligned {
    fn write_i16<W: ?Sized + Write>(&mut self, w: &mut W, value: i16) -> io::Result<()> {
        write!(w, "{value:>6}")
    }

    fn write_i32<W: ?Sized + Write>(&mut self, w: &mut W, value: i32) -> io::Result<()> {
        write!(w, "{value:>6}")
    }

    fn begin_array_value<W: ?Sized + Write>(&mut self, w: &mut W, first: bool) -> io::Result<()> {
        w.write_all(if first { b"" } else { b", " })
    }

    fn begin_object_key<W: ?Sized + Write>(&mut self, w: &mut W, first: bool) -> io::Result<()> {
        w.write_all(if first { b"" } else { b", " })
    }

    fn begin_object_value<W: ?Sized + Write>(&mut self, w: &mut W) -> io::Result<()> {
        w.write_all(b": ")
    }
}

pub fn line(row: &impl Serialize) -> String {
    let mut out = Vec::new();
    row.serialize(&mut serde_json::Serializer::with_formatter(
        &mut out, Aligned,
    ))
    .expect("rows have text keys");
    String::from_utf8(out).expect("JSON is UTF-8")
}

pub fn render(sections: &[(&'static str, Vec<String>)]) -> String {
    let sections: Vec<String> = sections
        .iter()
        .map(|(name, rows)| format!("\"{name}\": [\n{}\n]", rows.join(",\n")))
        .collect();
    format!("{{\n{}\n}}\n", sections.join(",\n\n"))
}

pub fn hex8(value: u32) -> String {
    format!("{value:08X}")
}

pub fn hex_bytes(bytes: &[u8]) -> String {
    let parts: Vec<String> = bytes.iter().map(|b| format!("{b:02X}")).collect();
    parts.join(" ")
}

pub fn object_kind(kind: ObjectKind) -> &'static str {
    match kind {
        ObjectKind::Regular => "regular",
        ObjectKind::Macro => "macro",
        ObjectKind::Special => "special",
    }
}

pub fn warp_kind(kind: WarpKind) -> &'static str {
    match kind {
        WarpKind::Normal => "warp",
        WarpKind::Painting => "painting",
        WarpKind::Instant => "instant",
    }
}

impl LevelRow {
    pub fn new(info: &LevelInfo, loaded: &LoadedLevel) -> Self {
        Self {
            id: format!("{:02X}", info.level_id),
            areas: loaded.level.areas.len(),
            current_area: format!("{:02X}", loaded.current_area_id()),
            course: info.course,
            label: info.label(),
        }
    }
}

impl AreaRow {
    pub fn all(loaded: &LoadedLevel) -> impl Iterator<Item = Self> + '_ {
        loaded.level.areas.iter().map(|area| Self {
            id: format!("{:02X}:{:02X}", loaded.level_id(), area.area_id),
            geo_layout: hex8(area.geo_layout),
            regular: area.objects.len(),
            macros: area.macro_objects.len(),
            special: area.special_objects.len(),
        })
    }
}

impl ObjectRow {
    pub fn new(id: String, object: &LevelObject, name: String) -> Self {
        let d = object.data();
        let regular = matches!(object, LevelObject::Regular(_));
        Self {
            id,
            rom: None,
            model: format!("{:02X}", d.model_id),
            behavior: hex8(d.behavior),
            params: hex_bytes(&d.behavior_params),
            pos: d.position,
            rot: d.rotation,
            acts: regular.then(|| format!("{:02X}", d.act_mask())),
            all_acts: regular.then_some(d.all_acts),
            preset: object.preset_id().map(|p| format!("{p:04X}")),
            length: match object {
                LevelObject::Special(o) => Some(o.length),
                _ => None,
            },
            ground: None,
            name,
        }
    }
}

impl WarpRow {
    pub fn new(id: String, warp: &LevelWarp, name: String) -> Self {
        let hex = |v: u8| format!("{v:02X}");
        let (from, to_level, to_area, to_warp, teleport) = match warp {
            LevelWarp::Normal(w) => (
                w.from_id,
                Some(w.to_level),
                w.to_area,
                Some(w.to_warp_id),
                None,
            ),
            LevelWarp::Painting(w) => (
                w.from_id,
                Some(w.to_level),
                w.to_area,
                Some(w.to_warp_id),
                None,
            ),
            LevelWarp::Instant(w) => (w.trigger_id, None, w.to_area, None, Some(w.teleport)),
        };
        Self {
            id,
            rom: None,
            from: hex(from),
            to_level: to_level.map(hex),
            to_area: hex(to_area),
            to_warp: to_warp.map(hex),
            teleport,
            name,
        }
    }
}

fn hexadecimal(hash: Sha1) -> String {
    let digest = hash.finalize();
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn collision_sha1(map: &CollisionMap) -> String {
    let mut hash = Sha1::new();
    for v in map.vertices.iter().flatten() {
        hash.update(v.to_be_bytes());
    }
    for surface in &map.surfaces {
        hash.update(surface.kind.to_be_bytes());
        hash.update((surface.indices.len() as u32).to_be_bytes());
        for i in surface.indices.iter().flatten() {
            hash.update(i.to_be_bytes());
        }
    }
    hexadecimal(hash)
}

fn hash_mesh(hash: &mut Sha1, mesh: &Mesh, offset: [f32; 3]) {
    for ((p, t), c) in std::iter::zip(&mesh.positions, &mesh.tex_coords).zip(&mesh.colors) {
        let p = [0, 1, 2].map(|i| p[i] + offset[i]);
        for value in p.iter().chain(t).chain(c) {
            hash.update(value.to_be_bytes());
        }
    }
    if let Some(lights) = &mesh.lights {
        hash.update(format!("{lights:?}{:?}", mesh.normals));
    }
    for index in &mesh.indices {
        hash.update(index.to_be_bytes());
    }
    hash.update(&mesh.triangle_layers);
    hash.update(&mesh.texture.rgba);
    if let Some(second) = &mesh.second_texture {
        hash.update(&second.texture.rgba);
    }
    hash.update(format!("{:?}", mesh.combined));
}

fn model_row(level_id: u16, model: &LevelModel) -> ModelRow {
    let source = match model.source {
        ModelSource::Area(a) => format!("area:{a:02X}"),
        ModelSource::GeoModel(m) => format!("model:{m:02X}"),
        ModelSource::DisplayListModel(m) => format!("list_model:{m:02X}"),
    };
    let mut hash = Sha1::new();
    for mesh in &model.model.meshes {
        hash_mesh(&mut hash, mesh, model.offset);
    }
    ModelRow {
        id: format!("{level_id:02X}:{source}"),
        meshes: model.model.meshes.len(),
        triangles: model.model.triangle_count as u32,
        failed: model.error.is_some(),
        sha1: hexadecimal(hash),
    }
}

fn sorted<T: Clone + Serialize>(
    rows: Vec<(Option<u32>, T)>,
    addresses: bool,
    with_address: impl Fn(&mut T, Option<String>),
) -> Vec<String> {
    let mut lines: Vec<(String, String)> = rows
        .into_iter()
        .map(|(address, mut row)| {
            let content = line(&row);
            if addresses {
                with_address(&mut row, address.map(hex8));
            }
            (content, line(&row))
        })
        .collect();
    lines.sort();
    lines.into_iter().map(|(_, line)| line).collect()
}

impl RomSession {
    /// Reads levels from the ROM again, which holds all edits, so that the open one stays as it is.
    pub fn export_json(&self, options: &ExportOptions) -> ServiceResult<String> {
        let open = self.level()?.level_id();
        let mut levels: Vec<&LevelInfo> = self
            .list_levels()
            .iter()
            .filter(|l| options.whole_rom || l.level_id == open)
            .collect();
        levels.sort_by_key(|l| l.level_id);
        levels.dedup_by_key(|l| l.level_id);
        let mut sections = [
            ("levels", options.levels, Vec::new()),
            ("areas", options.areas, Vec::new()),
            ("objects", options.objects, Vec::new()),
            ("warps", options.warps, Vec::new()),
            ("collision", options.collision, Vec::new()),
            ("models", options.models, Vec::new()),
        ];
        for info in levels {
            let loaded = self
                .parse_level(info.level_id)
                .map_err(|e| ServiceError::Export(info.level_id, Box::new(e)))?;
            let [level_rows, areas, objects, warps, collision, models] = &mut sections;
            if options.levels {
                level_rows.2.push(line(&LevelRow::new(info, &loaded)));
            }
            if options.areas {
                areas.2.extend(AreaRow::all(&loaded).map(|r| line(&r)));
            }
            if options.models {
                let mut rows: Vec<_> = loaded
                    .models
                    .iter()
                    .map(|m| line(&model_row(info.level_id, m)))
                    .collect();
                rows.sort();
                models.2.extend(rows);
            }
            for area in &loaded.level.areas {
                let id = format!("{:02X}:{:02X}", info.level_id, area.area_id);
                if options.collision {
                    collision.2.push(line(&CollisionRow {
                        id: id.clone(),
                        vertices: area.collision.vertices.len(),
                        triangles: area.collision.triangle_count(),
                        sha1: collision_sha1(&area.collision),
                    }));
                }
                if options.objects {
                    let entries = loaded.objects(area.area_id)?;
                    for kind in [ObjectKind::Regular, ObjectKind::Macro, ObjectKind::Special] {
                        let rows = entries.iter().filter(|e| e.id.kind == kind).map(|e| {
                            let id = format!("{id}:{}", object_kind(kind));
                            let name = self.name_in(&loaded, e.object.data());
                            (e.object.address(), ObjectRow::new(id, &e.object, name))
                        });
                        objects
                            .2
                            .extend(sorted(rows.collect(), options.addresses, |row, rom| {
                                row.rom = Some(rom)
                            }));
                    }
                }
                if options.warps {
                    let entries = loaded.warps_in(area.area_id)?;
                    for kind in [WarpKind::Normal, WarpKind::Painting, WarpKind::Instant] {
                        let rows = entries.iter().filter(|e| e.id.kind == kind).map(|e| {
                            let id = format!("{id}:{}", warp_kind(kind));
                            let name = self.warp_name(&e.warp);
                            (e.warp.address(), WarpRow::new(id, &e.warp, name))
                        });
                        warps
                            .2
                            .extend(sorted(rows.collect(), options.addresses, |row, rom| {
                                row.rom = Some(rom)
                            }));
                    }
                }
            }
        }
        let sections: Vec<_> = sections
            .into_iter()
            .filter(|(_, wanted, _)| *wanted)
            .map(|(name, _, rows)| (name, rows))
            .collect();
        Ok(render(&sections))
    }

    pub fn export_json_to<P: AsRef<Path>>(
        &self,
        path: P,
        options: &ExportOptions,
    ) -> ServiceResult<()> {
        let path = path.as_ref();
        let text = self.export_json(options)?;
        let mut unfinished = path.as_os_str().to_owned();
        unfinished.push(".part");
        let written =
            std::fs::write(&unfinished, text).and_then(|()| std::fs::rename(&unfinished, path));
        if written.is_err() {
            let _ = std::fs::remove_file(&unfinished);
        }
        Ok(written?)
    }
}
