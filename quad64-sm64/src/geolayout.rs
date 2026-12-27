use crate::descriptions::{UNKNOWN, unknown_text};
pub use crate::handlers::CommandLengths;
use crate::levelscript::{CommandKind, LevelScript, LevelScriptNode, parse_level_script_with};
use crate::listing::Listing;
use crate::moving_texture::MovingSurface;
use crate::segments::{SegmentBank, SegmentBanks, Segments, split_segmented};
use crate::transform::Transform;
use quad64_core::{Quad64CoreError, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::sync::LazyLock;

mod ma2;
mod parsers;

pub use parsers::GeoParser;
use parsers::{Attachment, VANILLA, find_parser};

const MAX_GEO_DEPTH: usize = 256;
const DEFAULT_SCALE: u32 = 0x10000;
const PER_AREA_BANK_MAGIC: u32 = 0x4BC9_189A;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum GeoCommandKind {
    BranchAndStore {
        target: u32,
    },
    End,
    Branch {
        store_return: u8,
        target: u32,
    },
    Return,
    OpenNode,
    CloseNode,
    ScreenArea {
        entries: u16,
        center: [i16; 2],
        half_size: [i16; 2],
    },
    CameraFrustum {
        fov: i16,
        near: i16,
        far: i16,
        function: u32,
    },
    Start,
    ZBuffer {
        enabled: u8,
    },
    RenderRange {
        min: i16,
        max: i16,
    },
    Switch {
        param: u16,
        function: u32,
    },
    TranslateRotate {
        layer: u8,
        translation: [i16; 3],
        rotation: [i16; 3],
    },
    Translate {
        layer: u8,
        translation: [i16; 3],
    },
    Rotate {
        layer: u8,
        rotation: [i16; 3],
    },
    DisplayListWithOffset {
        layer: u8,
        translation: [i16; 3],
        display_list: u32,
    },
    Billboard {
        layer: u8,
        translation: [i16; 3],
    },
    DisplayList {
        layer: u8,
        display_list: u32,
    },
    Shadow {
        shadow_type: u16,
        solidity: u16,
        scale: u16,
    },
    ObjectList,
    AsmCall {
        param: u16,
        function: u32,
    },
    Background {
        id_or_color: u16,
        function: u32,
    },
    Nop1A,
    Scale {
        layer: u8,
        scale: u32,
    },
    Nop1E,
    Nop1F,
    CullingRadius {
        radius: i16,
    },
    CullingBox {
        x: [i16; 2],
        y: [i16; 2],
        z: [i16; 2],
    },
    Coin {
        layer: u8,
        front: u32,
        back: u32,
    },
    LevelTransform {
        layer: u8,
        translation: [i32; 3],
        angles: [i16; 3],
    },
    BatchDisplayList {
        layer: u8,
        batch: u16,
        display_list: u32,
    },
    BatchSet {
        layer: u8,
    },
    BatchStart {
        lists: u32,
    },
    Unknown {
        opcode: u8,
        data: Vec<u8>,
    },
}

pub(crate) const GEO_HANDLER_PREFIX: &str = "geo_layout_cmd_";
const NOP_3: usize = 0x1F;
const SCENE_LIGHT_LENGTH: usize = 8;
const UNKNOWN_LENGTH: usize = 4;
const LEVEL_UNITS: f32 = 0.000_124_931_34;
const RENDER_OFFSET_SCALE: f32 = 10.0;
const OFFSET_ROUNDING: f32 = 0.1;
const NO_BATCHES: u32 = 0x8000_0000;
const BATCH_COMMAND_SIZE: u32 = 8;
const LAYER_BATCHES_SIZE: u32 = 8;
const BATCH_MATERIAL_SIZE: u32 = 12;

/// The parser of every opcode in a game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeoFormat {
    pub commands: Vec<GeoHandler>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeoHandler {
    pub name: String,
    pub parser: Option<&'static GeoParser>,
    pub lengths: CommandLengths,
}

static VANILLA_FORMAT: LazyLock<GeoFormat> = LazyLock::new(|| GeoFormat {
    commands: VANILLA
        .iter()
        .map(|parser| GeoHandler {
            name: parser.handler.into(),
            parser: Some(parser),
            lengths: CommandLengths::default(),
        })
        .collect(),
});

fn known_handlers(lengths: &[CommandLengths]) -> Vec<&'static str> {
    let count = lengths.len();
    let mut handlers: Vec<_> = VANILLA.iter().map(|p| p.handler).collect();
    let has_scene_light = count == 0x22 && lengths[count - 1].get(0) == Some(SCENE_LIGHT_LENGTH);
    match count {
        0x22 if has_scene_light => handlers.push("scene_light"),
        0x22 => handlers.push("coin"),
        0x23 => handlers.extend(["cull", "coin"]),
        0x25 => handlers.extend([
            "coin",
            "node_batch_display_list",
            "node_batch_generated",
            "node_batch_display_list_anim",
        ]),
        _ => {}
    }
    if matches!(count, 0x22 | 0x25) && !has_scene_light {
        handlers[NOP_3] = "node_cull";
    }
    handlers.resize(count.max(VANILLA.len()), "");
    handlers
}

impl GeoFormat {
    pub fn vanilla() -> &'static Self {
        &VANILLA_FORMAT
    }

    pub fn from_handlers<'a>(
        handlers: impl IntoIterator<Item = &'a str>,
        lengths: Vec<CommandLengths>,
    ) -> Self {
        let lengths = lengths
            .into_iter()
            .chain(std::iter::repeat_with(CommandLengths::default));
        let commands = std::iter::zip(handlers, lengths).map(|(name, lengths)| GeoHandler {
            name: name.into(),
            parser: find_parser(name, &lengths),
            lengths,
        });
        Self {
            commands: commands.collect(),
        }
    }

    pub fn from_lengths(lengths: Vec<CommandLengths>) -> Self {
        Self::from_handlers(known_handlers(&lengths), lengths)
    }

    #[cfg(test)]
    pub(crate) fn ma2_for_tests() -> Self {
        let shared = VANILLA.iter().map(|p| match p.handler {
            "nop3" => "node_cull",
            handler => handler,
        });
        Self::from_handlers(shared.chain(ma2::HANDLERS), Vec::new())
    }

    pub(crate) fn has_command(&self, name: &str) -> bool {
        self.commands.iter().any(|c| c.name == name)
    }

    fn parser(&self, opcode: u8) -> Option<&'static GeoParser> {
        self.commands.get(opcode as usize)?.parser
    }

    pub(crate) fn listing(&self, opcode: u8) -> Listing {
        self.parser(opcode).map_or(Listing::PLAIN, |p| p.listing)
    }

    fn is_truncated(&self, bytes: &[u8]) -> bool {
        self.parser(bytes[0]).is_some_and(|p| p.is_truncated(bytes))
    }

    fn traced_length(&self, bytes: &[u8]) -> Option<usize> {
        let command = self.commands.get(bytes[0] as usize)?;
        command.lengths.get(bytes.get(1).copied().unwrap_or(0))
    }

    fn agreeing_parser(&self, bytes: &[u8]) -> Option<&'static GeoParser> {
        let length = self.traced_length(bytes);
        self.parser(bytes[0])
            .filter(|p| length.is_none_or(|length| length == p.length(bytes)))
    }

    pub fn command_length(&self, bytes: &[u8]) -> usize {
        self.traced_length(bytes)
            .or_else(|| Some(self.parser(bytes[0])?.length(bytes)))
            .unwrap_or(UNKNOWN_LENGTH)
    }

    pub fn describe(&self, command: &GeoCommand) -> String {
        let opcode = command.opcode();
        match self.agreeing_parser(&command.raw) {
            Some(parser) => parser
                .text
                .and_then(|text| text(command, &command.raw))
                .unwrap_or_else(|| UNKNOWN.into()),
            None => {
                let command = self.commands.get(opcode as usize);
                unknown_text(command.map(|c| c.name.as_str()))
            }
        }
    }
}

impl GeoCommandKind {
    pub fn layer(&self) -> Option<u8> {
        use GeoCommandKind::*;
        match self {
            TranslateRotate { layer, .. }
            | Translate { layer, .. }
            | Rotate { layer, .. }
            | DisplayListWithOffset { layer, .. }
            | Billboard { layer, .. }
            | DisplayList { layer, .. }
            | Scale { layer, .. }
            | Coin { layer, .. }
            | LevelTransform { layer, .. }
            | BatchDisplayList { layer, .. }
            | BatchSet { layer } => Some(*layer),
            _ => None,
        }
    }

    pub fn display_list(&self) -> Option<(u8, u32)> {
        match self {
            GeoCommandKind::DisplayListWithOffset {
                layer,
                display_list,
                ..
            }
            | GeoCommandKind::DisplayList {
                layer,
                display_list,
            }
            | GeoCommandKind::Coin {
                layer,
                front: display_list,
                ..
            }
            | GeoCommandKind::BatchDisplayList {
                layer,
                display_list,
                ..
            } => Some((*layer, *display_list)),
            _ => None,
        }
    }

    pub(crate) fn transform(&self) -> Transform {
        match self {
            Self::TranslateRotate {
                translation,
                rotation,
                ..
            } => Transform::rotate_translate(*rotation, *translation),
            Self::Rotate { rotation, .. } => Transform::rotate_translate(*rotation, [0; 3]),
            Self::Translate { translation, .. }
            | Self::Billboard { translation, .. }
            | Self::DisplayListWithOffset { translation, .. } => Transform::translate(*translation),
            Self::LevelTransform {
                translation,
                angles,
                ..
            } => Transform::from_angles(*angles, translation.map(|v| v as f32 * LEVEL_UNITS)),
            Self::Scale { scale, .. } => Transform::scale(*scale as f32 / DEFAULT_SCALE as f32),
            _ => Transform::default(),
        }
    }
}

fn trailing_address(cmd: &[u8], at: usize) -> Option<u32> {
    cmd.get(at..at + 4)
        .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeoCommand {
    pub kind: GeoCommandKind,
    #[serde(default)]
    pub attached_display_list: Option<u32>,
    #[serde(default)]
    pub attached_batches: Option<u32>,
    raw: Vec<u8>,
}

impl GeoCommand {
    pub fn parse(bytes: &[u8], format: &GeoFormat) -> Result<Self> {
        let Some((opcode, data)) = bytes.split_first() else {
            return Err(Quad64CoreError::InvalidData(
                "geo layout command needs at least 1 byte".into(),
            ));
        };
        let mut command = Self {
            kind: GeoCommandKind::Unknown {
                opcode: *opcode,
                data: data.to_vec(),
            },
            attached_display_list: None,
            attached_batches: None,
            raw: bytes.to_vec(),
        };
        let parser = format.agreeing_parser(bytes);
        if let Some((parser, kind)) = parser.and_then(|p| Some((p, p.decode(bytes)?))) {
            command.kind = kind;
            let attached = parser.attached_address(bytes);
            match parser.attachment {
                Attachment::None => {}
                Attachment::DisplayList(_) => command.attached_display_list = attached,
                Attachment::Batches(_) => {
                    command.attached_batches = attached.filter(|a| *a != NO_BATCHES);
                }
            }
        }
        Ok(command)
    }

    fn layer(&self) -> u8 {
        self.kind.layer().unwrap_or(0)
    }

    pub fn opcode(&self) -> u8 {
        self.raw[0]
    }

    pub fn display_list(&self) -> Option<(u8, u32)> {
        self.attached_display_list
            .map(|address| (self.layer(), address))
            .or_else(|| self.kind.display_list())
    }

    pub fn raw(&self) -> &[u8] {
        &self.raw
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeoLayoutNode {
    pub seg_address: u32,
    pub rom_address: Option<u32>,
    pub command: GeoCommand,
    pub children: Vec<GeoLayoutNode>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GeoDisplayList {
    pub address: u32,
    pub layer: u8,
    pub offset: [i32; 3],
    pub scale: u32,
    #[serde(default)]
    pub transform: Option<Transform>,
    pub first_use: bool,
    pub command_address: u32,
    #[serde(default)]
    pub material: Option<u32>,
    #[serde(default)]
    pub moving: Option<MovingSurface>,
}

impl GeoDisplayList {
    pub fn scale_factor(&self) -> f32 {
        self.scale as f32 / 65536.0
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GeoLayout {
    pub entry: u32,
    pub area: Option<u8>,
    pub nodes: Vec<GeoLayoutNode>,
    pub display_lists: Vec<GeoDisplayList>,
}

impl GeoLayout {
    /// How far all display lists are from those of `other`, if that is the only difference.
    pub(crate) fn offset_from(&self, other: &Self) -> Option<[f32; 3]> {
        if self.display_lists.len() != other.display_lists.len() {
            return None;
        }
        let mut offset = None;
        for (list, from) in self.display_lists.iter().zip(&other.display_lists) {
            let (Some(at), Some(from_at)) = (list.transform, from.transform) else {
                return None;
            };
            let moved = GeoDisplayList {
                transform: Some(Transform {
                    translation: from_at.translation,
                    ..at
                }),
                ..*list
            };
            let distance = [0, 1, 2].map(|i| at.translation[i] - from_at.translation[i]);
            let expected = *offset.get_or_insert(distance.map(f32::round));
            let is_near = |i: usize| (distance[i] - expected[i]).abs() < OFFSET_ROUNDING;
            if moved != *from || !(0..3).all(is_near) {
                return None;
            }
        }
        offset
    }

    pub fn flatten(&self) -> Vec<&GeoLayoutNode> {
        fn walk<'a>(nodes: &'a [GeoLayoutNode], out: &mut Vec<&'a GeoLayoutNode>) {
            for n in nodes {
                out.push(n);
                walk(&n.children, out);
            }
        }
        let mut out = Vec::new();
        walk(&self.nodes, &mut out);
        out
    }

    pub fn display_list_addresses(&self) -> impl Iterator<Item = u32> + '_ {
        self.display_lists
            .iter()
            .filter(|d| d.first_use)
            .map(|d| d.address)
    }
}

pub fn parse_geo_layout(banks: Segments, entry: u32, area: Option<u8>) -> Result<GeoLayout> {
    let (layout, err) = parse_geo_layout_partial(banks, entry, area);
    match err {
        Some(e) => Err(e),
        None => Ok(layout),
    }
}

pub fn parse_geo_layout_partial(
    banks: Segments,
    entry: u32,
    area: Option<u8>,
) -> (GeoLayout, Option<Quad64CoreError>) {
    let mut walker = GeoWalker {
        banks,
        area,
        stack: vec![NodeState::default()],
        builder_offset: [0; 3],
        node_transform: None,
        scale: DEFAULT_SCALE,
        seen: HashSet::new(),
        display_lists: Vec::new(),
        depth: 0,
    };
    let mut nodes = Vec::new();
    let (seg, off) = split_segmented(entry);
    let err = walker.parse(seg, off, &mut nodes).err();
    (
        GeoLayout {
            entry,
            area,
            nodes,
            display_lists: walker.display_lists,
        },
        err,
    )
}

#[derive(Default)]
struct NodeState {
    offset: [i32; 3],
    transform: Transform,
    call_switch: bool,
}

struct GeoWalker<'a> {
    banks: Segments<'a>,
    area: Option<u8>,
    stack: Vec<NodeState>,
    builder_offset: [i32; 3],
    node_transform: Option<Transform>,
    scale: u32,
    seen: HashSet<(u32, Option<[[u32; 3]; 4]>)>,
    display_lists: Vec<GeoDisplayList>,
    depth: usize,
}

fn add3(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn widen(v: [i16; 3]) -> [i32; 3] {
    v.map(i32::from)
}

impl GeoWalker<'_> {
    fn total_offset(&self) -> [i32; 3] {
        self.stack[1..]
            .iter()
            .fold([0; 3], |acc, n| add3(acc, n.offset))
    }

    fn first_use(&mut self, address: u32) -> bool {
        let (address, transform) = self
            .banks
            .dialect()
            .display_list_key(address, self.node_transform);
        let bits = |t: Transform| {
            let [x, y, z] = t.linear;
            [x, y, z, t.translation].map(|row| row.map(|c| (c + 0.0).to_bits()))
        };
        self.seen.insert((address, transform.map(bits)))
    }

    fn record(&mut self, layer: u8, address: u32, command_address: u32) {
        self.record_with(layer, address, command_address, None);
    }

    fn record_batches(&mut self, layer: u8, mut commands: u32, command_address: u32) -> Result<()> {
        let word = |banks: Segments, address: u32| {
            banks
                .read(address, 4, None)
                .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
        };
        let lists = self.banks.level_batches();
        loop {
            let id = (word(self.banks, commands)? >> 16) as i16;
            if id == 0 {
                return Ok(());
            }
            let batch = (-1 - i32::from(id)) as u32;
            let display_list = word(self.banks, commands + 4)?;
            let material = lists.and_then(|lists| {
                let of_layer = lists + u32::from(layer) * LAYER_BATCHES_SIZE;
                let count = word(self.banks, of_layer).ok()?;
                let materials = word(self.banks, of_layer + 4).ok()?;
                (batch < count)
                    .then(|| word(self.banks, materials + batch * BATCH_MATERIAL_SIZE).ok())?
            });
            self.record_with(layer, display_list, command_address, material);
            commands += BATCH_COMMAND_SIZE;
        }
    }

    fn record_with(
        &mut self,
        layer: u8,
        address: u32,
        command_address: u32,
        material: Option<u32>,
    ) {
        let first_use = self.first_use(address);
        self.display_lists.push(GeoDisplayList {
            address,
            layer,
            offset: self.builder_offset,
            scale: self.scale,
            transform: self.node_transform,
            first_use,
            command_address,
            material,
            moving: None,
        });
    }

    fn record_moving(&mut self, surface: MovingSurface, command_address: u32) {
        let first_use = self.first_use(surface.vertices);
        self.display_lists.push(GeoDisplayList {
            address: surface.triangles,
            layer: surface.layer,
            offset: self.builder_offset,
            scale: self.scale,
            transform: self.node_transform,
            first_use,
            command_address,
            material: None,
            moving: Some(surface),
        });
    }

    fn parse(&mut self, seg: u8, mut off: u32, out: &mut Vec<GeoLayoutNode>) -> Result<()> {
        if !self.banks.is_mapped_ram(seg, off) {
            return Ok(());
        }
        if self.depth >= MAX_GEO_DEPTH {
            return Err(Quad64CoreError::InvalidData(format!(
                "geo layout nesting exceeds {MAX_GEO_DEPTH} at 0x{seg:02X}{off:06X}"
            )));
        }
        let data = self
            .banks
            .data(seg, self.area)
            .ok_or(Quad64CoreError::UnmappedSegment { segment: seg })?;
        self.depth += 1;
        let result = self.parse_frame(seg, &mut off, data, out);
        self.depth -= 1;
        result
    }

    fn parse_frame(
        &mut self,
        seg: u8,
        off: &mut u32,
        data: &[u8],
        out: &mut Vec<GeoLayoutNode>,
    ) -> Result<()> {
        let dialect = self.banks.dialect();
        let format = dialect.geo_format();
        loop {
            let o = *off as usize;
            data.get(o).ok_or(Quad64CoreError::OutOfBounds {
                offset: o,
                len: data.len(),
            })?;
            let len = format.command_length(&data[o..]);
            let bytes = &data[o..(o + len).min(data.len())];
            let seg_address = (seg as u32) << 24 | *off;
            if format.is_truncated(bytes) {
                return Err(Quad64CoreError::InvalidData(format!(
                    "truncated geo layout command 0x{:02X} at 0x{seg_address:08X}",
                    bytes[0]
                )));
            }
            let command = GeoCommand::parse(bytes, format)?;
            let parent = self.stack.last().unwrap().transform;
            let previous = self.node_transform.unwrap_or(parent);
            self.node_transform = dialect
                .geo_transform(&command.kind)
                .map(|local| parent.then_local(&local));
            if let (GeoCommandKind::LevelTransform { .. }, Some(transform), Some(area)) =
                (&command.kind, &mut self.node_transform, self.area)
            {
                let origin = self.banks.render_offset(area);
                for (axis, offset) in transform.translation.iter_mut().zip(origin) {
                    *axis -= offset as f32 * RENDER_OFFSET_SCALE;
                }
            }
            let rom_address = self.banks.resolve_parts(seg, *off, self.area).ok();
            let mut children = Vec::new();
            let mut end = false;
            match &command.kind {
                GeoCommandKind::BranchAndStore { target } => {
                    let (s, t) = split_segmented(*target);
                    self.parse(s, t, &mut children)?;
                }
                GeoCommandKind::Branch {
                    store_return,
                    target,
                } => {
                    let (s, t) = split_segmented(*target);
                    self.parse(s, t, &mut children)?;
                    let parent_switch =
                        self.stack.len() > 1 && self.stack[self.stack.len() - 2].call_switch;
                    end = dialect.geo_branch_ends(*store_return, parent_switch, &|| {
                        data.get(o + len)
                            .copied()
                            .ok_or(Quad64CoreError::OutOfBounds {
                                offset: o + len,
                                len: data.len(),
                            })
                    })?;
                }
                GeoCommandKind::End | GeoCommandKind::Return => end = true,
                GeoCommandKind::OpenNode => self.stack.push(NodeState {
                    transform: previous,
                    ..NodeState::default()
                }),
                GeoCommandKind::CloseNode => {
                    if self.stack.len() > 1 {
                        self.stack.pop();
                    }
                }
                GeoCommandKind::Switch { .. } => {
                    self.stack.last_mut().unwrap().call_switch = true;
                }
                GeoCommandKind::DisplayListWithOffset {
                    layer,
                    translation,
                    display_list,
                } => {
                    if display_list >> 24 <= 0x20 {
                        let t = widen(*translation);
                        self.builder_offset = add3(t, self.total_offset());
                        if *display_list != 0 {
                            self.record(*layer, *display_list, seg_address);
                        } else {
                            let node = self.stack.last_mut().unwrap();
                            node.offset = add3(node.offset, t);
                        }
                    }
                }
                GeoCommandKind::DisplayList {
                    layer,
                    display_list,
                } => {
                    if display_list >> 24 <= 0x20 {
                        self.builder_offset = self.total_offset();
                        self.record(*layer, *display_list, seg_address);
                    }
                }
                GeoCommandKind::AsmCall { param, function } => {
                    let id = u32::from(*param);
                    if let Some(surface) = self.banks.moving_surface(*function, id) {
                        self.builder_offset = self.total_offset();
                        self.record_moving(surface, seg_address);
                    }
                }
                GeoCommandKind::Coin {
                    layer,
                    front: display_list,
                    ..
                } => {
                    self.builder_offset = self.total_offset();
                    let material = self.banks.coin_material();
                    self.record_with(*layer, *display_list, seg_address, material);
                }
                GeoCommandKind::BatchDisplayList {
                    layer,
                    batch,
                    display_list,
                    ..
                } => {
                    self.builder_offset = self.total_offset();
                    let material = self.banks.batch_material(*layer, *batch);
                    self.record_with(*layer, *display_list, seg_address, material);
                }
                GeoCommandKind::Background { .. } => {
                    self.banks.resolve_parts(seg, *off, self.area)?;
                }
                GeoCommandKind::Scale { scale, .. } => self.scale = *scale,
                _ => {}
            }
            if let Some(address) = command.attached_display_list {
                self.builder_offset = self.total_offset();
                self.record(command.layer(), address, seg_address);
            }
            if let Some(address) = command.attached_batches {
                self.builder_offset = self.total_offset();
                self.record_batches(command.layer(), address, seg_address)?;
            }
            out.push(GeoLayoutNode {
                seg_address,
                rom_address,
                command,
                children,
            });
            if end {
                return Ok(());
            }
            *off = off.wrapping_add(len as u32);
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LevelContext {
    pub batches: Option<u32>,
    pub render_offsets: BTreeMap<u8, [i32; 3]>,
}

impl LevelContext {
    pub(crate) fn find(loaded: Segments, script: &LevelScript) -> Self {
        let mut context = Self::default();
        if !loaded.has_geo_command("node_batch_start") {
            return context;
        }
        for node in script.flatten() {
            let CommandKind::Area { area, geo_layout } = node.command.kind else {
                continue;
            };
            if let Some(offset) = node.command.render_offset() {
                context.render_offsets.insert(area, offset);
            }
            if context.batches.is_some() {
                continue;
            }
            let (layout, _) = parse_geo_layout_partial(loaded, geo_layout, Some(area));
            context.batches = layout
                .flatten()
                .into_iter()
                .find_map(|n| match n.command.kind {
                    GeoCommandKind::BatchStart { lists, .. } => Some(lists),
                    _ => None,
                });
        }
        context
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GeoSource {
    Area(u8),
    Model(u16),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LevelGeoLayout {
    pub source: GeoSource,
    pub layout: GeoLayout,
    pub error: Option<String>,
}

pub fn parse_level_geo_layouts(
    rom: &[u8],
    banks: &mut SegmentBanks,
    level_id: u16,
) -> Result<Vec<LevelGeoLayout>> {
    let mut scratch = banks.clone();
    let (segment, offset) = split_segmented(banks.script_entry());
    let script = parse_level_script_with(rom, &mut scratch, level_id, segment, offset)?;
    banks.set_level_context(LevelContext::find(scratch.with_rom(rom), &script));
    let mut replay = Replay {
        rom,
        banks,
        out: Vec::new(),
    };
    let data = replay.banks.bank(0x15, None).cloned();
    replay.frame(&script.nodes, data)?;
    Ok(replay.out)
}

struct Replay<'a> {
    rom: &'a [u8],
    banks: &'a mut SegmentBanks,
    out: Vec<LevelGeoLayout>,
}

fn read_u32(data: &[u8], o: usize) -> Option<u32> {
    data.get(o..o + 4)
        .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

impl Replay<'_> {
    fn frame(&mut self, nodes: &[LevelScriptNode], data: Option<SegmentBank>) -> Result<()> {
        let mut area: Option<u8> = None;
        for node in nodes {
            match &node.command.kind {
                CommandKind::Execute { load, .. }
                | CommandKind::ExitAndExecute { load, .. }
                | CommandKind::LoadRaw(load) => {
                    self.banks.load_raw(
                        self.rom,
                        load.segment,
                        load.rom_start,
                        load.rom_end,
                        None,
                    )?;
                }
                CommandKind::LoadMio0(load) | CommandKind::LoadMio0Texture(load) => {
                    self.banks.load_compressed(
                        self.rom,
                        load.segment,
                        load.rom_start,
                        load.rom_end,
                    )?;
                }
                CommandKind::Area {
                    area: id,
                    geo_layout,
                } => {
                    area = Some(*id);
                    if let Some(d) = &data {
                        self.set_area_bank_0e(*id, d.bytes(self.rom))?;
                    }
                    let (layout, err) =
                        parse_geo_layout_partial(self.banks.with_rom(self.rom), *geo_layout, area);
                    if let Some(e) = err {
                        return Err(e);
                    }
                    self.out.push(LevelGeoLayout {
                        source: GeoSource::Area(*id),
                        layout,
                        error: None,
                    });
                }
                CommandKind::EndArea => area = None,
                CommandKind::LoadModelFromGeo { model, geo_layout } => {
                    let (seg, _) = split_segmented(*geo_layout);
                    let (layout, err) = if self.banks.is_loaded(seg, area) {
                        parse_geo_layout_partial(self.banks.with_rom(self.rom), *geo_layout, area)
                    } else {
                        (
                            GeoLayout {
                                entry: *geo_layout,
                                area,
                                nodes: Vec::new(),
                                display_lists: Vec::new(),
                            },
                            None,
                        )
                    };
                    self.out.push(LevelGeoLayout {
                        source: GeoSource::Model(self.banks.model_id(*model)),
                        layout,
                        error: err.map(|e| e.to_string()),
                    });
                }
                _ => {}
            }
            if let Some(first) = node.children.first() {
                let (seg, _) = split_segmented(first.seg_address);
                let child_data = self.banks.bank(seg, None).cloned();
                self.frame(&node.children, child_data)?;
            }
        }
        Ok(())
    }

    fn set_area_bank_0e(&mut self, area: u8, data: &[u8]) -> Result<()> {
        if data.len() < 0x6000 || read_u32(data, 0x5FFC) != Some(PER_AREA_BANK_MAGIC) {
            return Ok(());
        }
        let off = 0x5F00 + area as usize * 0x10;
        let (Some(start), Some(end)) = (read_u32(data, off), read_u32(data, off + 4)) else {
            return Ok(());
        };
        self.banks.load_raw(self.rom, 0x0E, start, end, Some(area))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::behavior::BehaviorFormat;
    use crate::decomp::ForkFormat;
    use crate::level::DECOMP_SPECIAL_PRESET_SIZE;
    use crate::levelscript::LevelFormat;
    use crate::segments::SegmentBank;
    use crate::segments::SegmentData;
    use std::sync::Arc;

    fn bytes(hex: &str) -> Vec<u8> {
        let hex: String = hex.split_whitespace().collect();
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect()
    }

    fn banks_with(segment: u8, rom_start: u32, data: Vec<u8>) -> SegmentBanks {
        let mut banks = SegmentBanks::new();
        banks.insert(
            segment,
            SegmentBank {
                rom_start,
                is_compressed: false,
                data: SegmentData::Unpacked(Arc::new(data)),
            },
            None,
        );
        banks
    }

    #[test]
    fn offset_is_only_found_when_nothing_else_differs() {
        let list = |address, x: f32| GeoDisplayList {
            address,
            layer: 1,
            offset: [0; 3],
            scale: DEFAULT_SCALE,
            transform: Some(Transform {
                translation: [x, 0.0, 0.0],
                ..Transform::default()
            }),
            first_use: true,
            command_address: 0,
            material: None,
            moving: None,
        };
        let layout = |display_lists: &[GeoDisplayList]| GeoLayout {
            entry: 0,
            area: None,
            nodes: Vec::new(),
            display_lists: display_lists.to_vec(),
        };
        let first = layout(&[list(1, 0.0), list(2, 5.5)]);
        let offset = |lists: &[GeoDisplayList]| layout(lists).offset_from(&first);
        assert_eq!(
            offset(&[list(1, 400.0), list(2, 405.516)]),
            Some([400.0, 0.0, 0.0])
        );
        assert_eq!(offset(&[list(1, 400.0), list(2, 5.5)]), None);
        assert_eq!(offset(&[list(1, 400.0), list(3, 405.5)]), None);
        assert_eq!(offset(&[list(1, 400.0)]), None);
    }

    fn fixture() -> SegmentBanks {
        let script = bytes(
            "20000BB8
             04000000
             1D000000 00008000
             04000000
             13010064 00000000 00000000
             15040000 07001000
             13060000 000A0000 07002000
             15010000 07001000
             0E000002 802761D0
             05000000
             3C000000
             00000000 0E00005C
             05000000
             01000000
             0F000000 00000000 00000000 00000000 00000000
             15050000 07003000
             03000000",
        );
        banks_with(0x0E, 0x40_0000, script)
    }

    #[test]
    fn parses_typed_tree_with_branch_children() {
        let layout = parse_geo_layout(fixture().with_rom(&[]), 0x0E00_0000, None).unwrap();
        let ops: Vec<u8> = layout
            .flatten()
            .iter()
            .map(|n| n.command.opcode())
            .collect();
        assert_eq!(
            ops,
            vec![
                0x20, 0x04, 0x1D, 0x04, 0x13, 0x15, 0x13, 0x15, 0x0E, 0x05, 0x3C, 0x00, 0x0F, 0x15,
                0x03, 0x05, 0x01
            ]
        );
        let branch = &layout.nodes[11];
        assert_eq!(
            branch.command.kind,
            GeoCommandKind::BranchAndStore {
                target: 0x0E00_005C
            }
        );
        assert_eq!(branch.children.len(), 3);
        assert_eq!(branch.rom_address, Some(0x40_004C));
        assert_eq!(
            layout.nodes[0].command.kind,
            GeoCommandKind::CullingRadius { radius: 3000 }
        );
        assert_eq!(
            layout.nodes[6].command.kind,
            GeoCommandKind::DisplayListWithOffset {
                layer: 6,
                translation: [0, 10, 0],
                display_list: 0x0700_2000
            }
        );
    }

    #[test]
    fn unknown_commands_are_opaque() {
        let layout = parse_geo_layout(fixture().with_rom(&[]), 0x0E00_0000, None).unwrap();
        let flat = layout.flatten();
        assert_eq!(
            flat[10].command.kind,
            GeoCommandKind::Unknown {
                opcode: 0x3C,
                data: bytes("000000")
            }
        );
        assert_eq!(flat[12].command.raw().len(), 0x14);
        assert!(matches!(
            flat[12].command.kind,
            GeoCommandKind::Unknown { opcode: 0x0F, .. }
        ));
    }

    #[test]
    fn enumerates_display_lists_with_offsets_scale_and_dedupe() {
        let layout = parse_geo_layout(fixture().with_rom(&[]), 0x0E00_0000, None).unwrap();
        let dls: Vec<(u32, u8, [i32; 3], u32, bool)> = layout
            .display_lists
            .iter()
            .map(|d| (d.address, d.layer, d.offset, d.scale, d.first_use))
            .collect();
        assert_eq!(
            dls,
            vec![
                (0x0700_1000, 4, [100, 0, 0], 0x8000, true),
                (0x0700_2000, 6, [100, 10, 0], 0x8000, true),
                (0x0700_1000, 1, [100, 0, 0], 0x8000, false),
                (0x0700_3000, 5, [0, 0, 0], 0x8000, true),
            ]
        );
        assert_eq!(
            layout.display_list_addresses().collect::<Vec<_>>(),
            vec![0x0700_1000, 0x0700_2000, 0x0700_3000]
        );
        assert_eq!(layout.display_lists[1].command_address, 0x0E00_0028);
    }

    #[test]
    fn branch_with_flag_ends_unless_followed_by_branch_or_close() {
        let script = bytes(
            "02010000 0E000018
             15010000 07000000
             01000000 00000000
             15010000 07000100
             03000000",
        );
        let layout =
            parse_geo_layout(banks_with(0x0E, 0, script).with_rom(&[]), 0x0E00_0000, None).unwrap();
        let ops: Vec<u8> = layout
            .flatten()
            .iter()
            .map(|n| n.command.opcode())
            .collect();
        assert_eq!(ops, vec![0x02, 0x15, 0x03]);
    }

    #[test]
    fn display_lists_above_segment_0x20_are_skipped() {
        let script = bytes("15010000 80001000 01000000");
        let layout =
            parse_geo_layout(banks_with(0x0E, 0, script).with_rom(&[]), 0x0E00_0000, None).unwrap();
        assert!(layout.display_lists.is_empty());
        assert_eq!(layout.nodes.len(), 2);
    }

    #[test]
    fn unmapped_segment_and_running_off_the_end_are_errors() {
        assert!(parse_geo_layout(SegmentBanks::new().with_rom(&[]), 0x0E00_0000, None).is_err());
        let banks = banks_with(0x0E, 0, bytes("04000000 15010000 07000000"));
        let (partial, err) = parse_geo_layout_partial(banks.with_rom(&[]), 0x0E00_0000, None);
        assert!(err.is_some());
        assert_eq!(partial.nodes.len(), 2);
    }

    #[test]
    fn only_commands_with_operands_can_be_truncated() {
        for (script, is_read) in [
            ("01", true),
            ("03", true),
            ("0400 0000 01", true),
            ("1501 0000 07", false),
            ("1001 0000 07", false),
        ] {
            let banks = banks_with(0x0E, 0, bytes(&script.replace(' ', "")));
            let layout = parse_geo_layout(banks.with_rom(&[]), 0x0E00_0000, None);
            assert_eq!(layout.is_ok(), is_read, "{script}");
        }
    }

    #[test]
    fn segment_zero_entry_is_empty() {
        let layout =
            parse_geo_layout(SegmentBanks::new().with_rom(&[]), 0x0000_1234, None).unwrap();
        assert!(layout.nodes.is_empty());
    }

    fn flagged(length: usize) -> CommandLengths {
        CommandLengths::from_fn(|params| Some(length + if params & 0x80 == 0 { 0 } else { 4 }))
    }

    fn standard() -> GeoFormat {
        GeoFormat::from_lengths(Vec::new())
    }

    fn short(count: usize) -> GeoFormat {
        let mut lengths = vec![CommandLengths::default(); count];
        lengths[0x10] = flagged(0x10);
        lengths[0x14] = flagged(0x08);
        GeoFormat::from_lengths(lengths)
    }

    fn decomp_banks(geo: GeoFormat, script: &str) -> SegmentBanks {
        let mut banks = banks_with(0x0E, 0, bytes(script));
        banks.set_decomp_for_tests(ForkFormat {
            geo,
            level: LevelFormat::hackersm64(None),
            behavior: BehaviorFormat::from_lengths(Vec::new()),
            special_preset_size: DECOMP_SPECIAL_PRESET_SIZE,
            five_acts_are_all: false,
        });
        banks
    }

    #[test]
    fn decomp_nodes_transform_their_children() {
        let banks = decomp_banks(
            short(0x21),
            "0B000000 04000000
             1281005A 00000000 07000000
             11000064 00000000
             04000000
             1200005A 00000000
             04000000
             15010000 07000100
             05000000
             05000000
             15010000 07000200
             05000000 01000000",
        );
        let layout = parse_geo_layout(banks.with_rom(&[]), 0x0E00_0000, None).unwrap();
        let points: Vec<[f32; 3]> = layout
            .display_lists
            .iter()
            .map(|d| d.transform.unwrap().apply([0.0, 0.0, 1.0]).map(f32::round))
            .collect();
        assert_eq!(
            points,
            [[0.0, -1.0, 0.0], [100.0, -1.0, 0.0], [0.0, 0.0, 1.0]]
        );
    }

    #[test]
    fn decomp_forks_have_short_billboards_large_layers_and_coins() {
        let banks = decomp_banks(
            short(0x23),
            "14000000 00000000 04000000
             10910000 00010002 0003005A 00000000 07000000
             05000000
             220C0000 07000100 07000200
             21000000 FFF60014 FFF60014 FFF60014
             01000000",
        );
        let layout = parse_geo_layout(banks.with_rom(&[]), 0x0E00_0000, None).unwrap();
        let ops: Vec<u8> = layout.nodes.iter().map(|n| n.command.opcode()).collect();
        assert_eq!(ops, [0x14, 0x04, 0x10, 0x05, 0x22, 0x21, 0x01]);
        let lists: Vec<_> = layout
            .display_lists
            .iter()
            .map(|d| (d.layer, d.address))
            .collect();
        assert_eq!(lists, [(0x11, 0x0700_0000), (0x0C, 0x0700_0100)]);
    }

    #[test]
    fn decomp_commands_carry_display_lists() {
        type Case<'a> = (&'a [u8], usize, Option<(u8, u32)>);
        let cases: [Case; 5] = [
            (
                &[
                    0x10, 0x81, 0, 0, 0, 1, 0, 2, 0, 3, 0, 4, 0, 5, 0, 6, 7, 0, 0, 8,
                ],
                20,
                Some((1, 0x0700_0008)),
            ),
            (&[0x10, 0xB4, 0, 9, 7, 0, 0, 8], 8, Some((4, 0x0700_0008))),
            (&[0x11, 0x01, 0, 1, 0, 2, 0, 3], 8, None),
            (
                &[
                    0x14, 0x81, 0, 0, 0, 1, 0, 2, 0, 3, 0, 0, 0, 0, 0, 0, 7, 0, 0, 8,
                ],
                20,
                Some((1, 0x0700_0008)),
            ),
            (&[0x0A, 0, 0, 45, 0, 1, 0, 2], 8, None),
        ];
        for (raw, len, display_list) in cases {
            assert_eq!(standard().command_length(raw), len);
            assert_eq!(
                GeoCommand::parse(raw, &standard()).unwrap().display_list(),
                display_list
            );
        }
    }

    #[test]
    fn batch_forks_have_their_own_lengths() {
        for format in [short(0x25), GeoFormat::ma2_for_tests()] {
            let count = format.commands.len();
            for opcode in 0..=0x2F {
                for params in [0, 0x80] {
                    let mut raw = vec![opcode, params];
                    raw.resize(0x20, 0);
                    let length = format.command_length(&raw);
                    assert!(length.is_multiple_of(4), "{count:02X} {opcode:02X}");
                    if let Ok(command) = GeoCommand::parse(&raw[..length], &format) {
                        assert_eq!(command.opcode(), opcode);
                    }
                }
            }
        }
    }

    #[test]
    fn commands_follow_their_handlers() {
        let format = GeoFormat::from_handlers(
            [
                "coin",
                "cull",
                "node_translation_rotation",
                "made_up",
                "end",
                "nop",
            ],
            vec![
                CommandLengths::default(),
                CommandLengths::from_fn(|_| Some(0x10)),
                CommandLengths::from_fn(|params| match params {
                    0xB4 => Some(8),
                    0xC0 => Some(4),
                    _ => None,
                }),
                CommandLengths::from_fn(|params| Some(if params == 0x80 { 0x18 } else { 0x0C })),
                CommandLengths::default(),
                CommandLengths::from_fn(|_| Some(0x0C)),
            ],
        );
        for (raw, length) in [
            ("00050000 07000100 07000200", 0x0C),
            ("01000000 07000100 07000200 00000000", 0x10),
            ("02B40000 07000100", 8),
            ("03000000 00000000 00000000", 0x0C),
            ("04000000", 4),
            ("05000000 00000000 00000000", 0x0C),
            ("06000000", 4),
        ] {
            let raw = bytes(raw);
            assert_eq!(format.command_length(&raw), length);
            let command = GeoCommand::parse(&raw, &format).unwrap();
            assert_eq!(command.opcode(), raw[0]);
            use GeoCommandKind as K;
            match raw[0] {
                0 => assert_eq!(command.display_list(), Some((5, 0x0700_0100))),
                1 => assert!(matches!(command.kind, K::CullingBox { .. })),
                2 => assert_eq!(command.display_list(), Some((4, 0x0700_0100))),
                4 => assert_eq!(command.kind, K::End),
                opcode => {
                    assert!(matches!(command.kind, K::Unknown { opcode: o, .. } if o == opcode))
                }
            }
        }
        assert_eq!(format.command_length(&[3, 0x80]), 0x18);
        let contradicted = GeoCommand::parse(&[2, 0xC0, 0, 0], &format).unwrap();
        assert!(matches!(contradicted.kind, GeoCommandKind::Unknown { .. }));
    }

    #[test]
    fn every_parser_can_be_reached() {
        for (opcode, handler) in [
            (0x0A, "node_perspective"),
            (0x15, "node_display_list"),
            (0x1A, "nop"),
            (0x20, "node_culling_radius"),
        ] {
            assert_eq!(VANILLA[opcode].handler, handler);
        }
        for command in GeoFormat::ma2_for_tests().commands {
            assert!(command.parser.is_some(), "{}", command.name);
        }
        for (raw, length) in [("10810000", 0x14), ("12810000", 8), ("14810000", 8)] {
            let raw = bytes(raw);
            assert_eq!(GeoFormat::vanilla().command_length(&raw), length);
        }
    }
}
