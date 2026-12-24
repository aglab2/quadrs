use crate::commands::CommandTable;
use crate::dialect::DisplayListKey;
use crate::levelscript::{CommandKind, LevelScript, LevelScriptNode, parse_level_script_with};
use crate::segments::{SegmentBanks, split_segmented};
use crate::transform::Transform;
use quad64_core::{Quad64CoreError, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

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
        opcode: u8,
        x: [i16; 2],
        y: [i16; 2],
        z: [i16; 2],
    },
    Coin {
        opcode: u8,
        layer: u8,
        front: u32,
        back: u32,
    },
    LevelTransform {
        opcode: u8,
        layer: u8,
        translation: [i32; 3],
        angles: [i16; 3],
    },
    BatchDisplayList {
        opcode: u8,
        layer: u8,
        batch: u16,
        display_list: u32,
    },
    BatchSet {
        opcode: u8,
        layer: u8,
    },
    BatchStart {
        opcode: u8,
        lists: u32,
    },
    Unknown {
        opcode: u8,
        data: Vec<u8>,
    },
}

pub fn geo_command_length(opcode: u8) -> usize {
    match opcode {
        0x00 | 0x02 | 0x0D | 0x0E | 0x11 | 0x12 | 0x14 | 0x15 | 0x16 | 0x18 | 0x19 | 0x1A
        | 0x1D | 0x1E => 0x08,
        0x08 | 0x0A | 0x13 | 0x1C => 0x0C,
        0x1F => 0x10,
        0x0F | 0x10 => 0x14,
        _ => 0x04,
    }
}

const ATTACHED_DISPLAY_LIST: u8 = 0x80;
const COMPACT_LAYER_MASK: u8 = 0x0F;
const LAYER_MASK: u8 = 0x7F;
const SHORT_BILLBOARD_LENGTH: usize = 0x08;
const LONG_BILLBOARD_LENGTH: usize = 0x10;
const UNKNOWN_LENGTH: usize = 4;
const LONGEST_HEADER: usize = 0x14;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BillboardFormat {
    Short,
    Long,
}

pub(crate) const GEO_HANDLER_PREFIX: &str = "geo_layout_cmd_";
const SHARED_COMMANDS: usize = 0x21;
const NOP_3: usize = 0x1F;
const BILLBOARD: u8 = 0x14;
pub(crate) const COIN: u8 = 0x21;
const BATCH_COMMANDS: std::ops::Range<usize> = 0x2A..0x2D;
pub(crate) const NODE_CULL: u8 = 0x30;
pub(crate) const CULL: u8 = 0x31;
pub(crate) const GEO_HANDLERS: [&str; 0x32] = [
    "branch_and_link",
    "end",
    "branch",
    "return",
    "open_node",
    "close_node",
    "assign_as_view",
    "update_node_flags",
    "node_root",
    "node_ortho_projection",
    "node_perspective",
    "node_start",
    "node_master_list",
    "node_level_of_detail",
    "node_switch_case",
    "node_camera",
    "node_translation_rotation",
    "node_translation",
    "node_rotation",
    "node_animated_part",
    "node_billboard",
    "node_display_list",
    "node_shadow",
    "node_object_parent",
    "node_generated",
    "node_background",
    "nop",
    "copy_view",
    "node_held_obj",
    "node_scale",
    "nop2",
    "nop3",
    "node_culling_radius",
    "coin",
    "lvl_translation_rotation",
    "lvl_translation",
    "break_translation",
    "obj_node_translation_rotation",
    "obj_rocket_node_translation",
    "obj_node_translation",
    "break_translation_rotation",
    "batchset_node",
    "node_batch_display_list",
    "node_batch_generated",
    "node_batch_display_list_anim",
    "node_batch_start",
    "batchset_node_translation",
    "batchset_node_translation_rotation",
    "node_cull",
    "cull",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeoFormat {
    pub billboard: BillboardFormat,
    pub commands: CommandTable,
    pub advances: Vec<BTreeSet<usize>>,
}

fn known_handlers(count: usize) -> Vec<&'static str> {
    let (shared, added) = GEO_HANDLERS.split_at(SHARED_COMMANDS);
    let mut handlers = shared.to_vec();
    match count {
        0x22 => handlers.push("coin"),
        0x23 => handlers.extend(["cull", "coin"]),
        0x25 => {
            handlers.push("coin");
            handlers.extend(&GEO_HANDLERS[BATCH_COMMANDS]);
        }
        0x30 => handlers.extend(&added[..count - SHARED_COMMANDS]),
        _ => {}
    }
    if matches!(count, 0x22 | 0x25 | 0x30) {
        handlers[NOP_3] = "node_cull";
    }
    handlers.resize(count.max(SHARED_COMMANDS), "");
    handlers
}

impl GeoFormat {
    pub fn from_handlers<'a>(
        handlers: impl IntoIterator<Item = &'a str>,
        advances: Vec<BTreeSet<usize>>,
    ) -> Self {
        let commands = CommandTable::new(handlers, &GEO_HANDLERS);
        let billboard = commands
            .names()
            .position(|name| name == GEO_HANDLERS[BILLBOARD as usize])
            .and_then(|opcode| advances.get(opcode)?.first());
        let mut format = Self {
            billboard: match billboard {
                Some(&SHORT_BILLBOARD_LENGTH) => BillboardFormat::Short,
                _ => BillboardFormat::Long,
            },
            commands,
            advances,
        };
        for opcode in 0..format.advances.len() {
            if format.is_contradicted(opcode) {
                format.commands.forget(opcode);
            }
        }
        format
    }

    pub fn from_advances(advances: Vec<BTreeSet<usize>>) -> Self {
        Self::from_handlers(known_handlers(advances.len()), advances)
    }

    fn is_contradicted(&self, opcode: usize) -> bool {
        let advances = &self.advances[opcode];
        let Some(standard) = self.commands.standard_opcode(opcode as u8) else {
            return false;
        };
        let is_possible = (0..=u8::MAX)
            .step_by(0x10)
            .any(|params| advances.contains(&standard_length(&[standard, params], self.billboard)));
        !advances.is_empty() && !is_possible
    }

    pub(crate) fn has_command(&self, name: &str) -> bool {
        self.commands.names().any(|n| n == name)
    }

    pub(crate) fn to_standard(&self, bytes: &[u8]) -> Option<Vec<u8>> {
        let mut standard = bytes.to_vec();
        let opcode = standard.first_mut()?;
        *opcode = self.commands.standard_opcode(*opcode)?;
        Some(standard)
    }

    pub fn command_length(&self, bytes: &[u8]) -> usize {
        let header = &bytes[..bytes.len().min(LONGEST_HEADER)];
        if let Some(standard) = self.to_standard(header) {
            return standard_length(&standard, self.billboard);
        }
        let advances = self.advances.get(bytes[0] as usize);
        let has_attachment = bytes.get(1).is_some_and(|p| p & ATTACHED_DISPLAY_LIST != 0);
        advances
            .and_then(|a| if has_attachment { a.last() } else { a.first() })
            .copied()
            .unwrap_or(UNKNOWN_LENGTH)
    }
}

fn fork_command(standard: u8) -> Option<ForkCommand> {
    use ForkCommand::*;
    Some(match standard {
        COIN => Coin,
        0x22 => LevelTranslateRotate,
        0x23 => LevelTranslate,
        0x25 | 0x28 => TranslateRotate,
        0x24 | 0x26 | 0x27 => Translate,
        0x29 => BatchSet,
        0x2A => BatchDisplayList,
        0x2B => BatchAsmCall,
        0x2C => BatchAnimation,
        0x2D => BatchStart,
        0x2E => BatchTranslate,
        0x2F => BatchTranslateRotate,
        NODE_CULL | CULL => Cull,
        _ => return None,
    })
}

const LEVEL_UNITS: f32 = 0.000_124_931_34;
const RENDER_OFFSET_SCALE: f32 = 10.0;
const NO_BATCHES: u32 = 0x8000_0000;
const BATCH_COMMAND_SIZE: u32 = 8;
const LAYER_BATCHES_SIZE: u32 = 8;
const BATCH_MATERIAL_SIZE: u32 = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ForkCommand {
    Coin,
    Cull,
    LevelTranslateRotate,
    LevelTranslate,
    TranslateRotate,
    Translate,
    BatchSet,
    BatchDisplayList,
    BatchAsmCall,
    BatchAnimation,
    BatchStart,
    BatchTranslate,
    BatchTranslateRotate,
}

impl ForkCommand {
    fn has_batches(self) -> bool {
        use ForkCommand::*;
        matches!(
            self,
            LevelTranslateRotate
                | LevelTranslate
                | BatchSet
                | BatchTranslate
                | BatchTranslateRotate
        )
    }

    fn base_length(self) -> usize {
        use ForkCommand::*;
        match self {
            BatchSet => 0x04,
            Translate | BatchTranslate | BatchDisplayList | BatchAsmCall => 0x08,
            Coin | BatchAnimation | BatchStart => 0x0C,
            Cull | TranslateRotate | BatchTranslateRotate | LevelTranslate => 0x10,
            LevelTranslateRotate => 0x14,
        }
    }

    fn has_attachment(self, params: u8) -> bool {
        use ForkCommand::*;
        let flag = params & ATTACHED_DISPLAY_LIST != 0;
        match self {
            LevelTranslateRotate => !flag,
            BatchSet => true,
            Coin | Cull | BatchDisplayList | BatchAsmCall | BatchAnimation | BatchStart => false,
            _ => flag,
        }
    }

    fn length(self, params: u8) -> usize {
        self.base_length() + 4 * usize::from(self.has_attachment(params))
    }

    fn decode(self, opcode: u8, cmd: &[u8]) -> GeoCommandKind {
        use GeoCommandKind as K;
        let layer = cmd[1] & LAYER_MASK;
        let i16_at = |o: usize| i16::from_be_bytes([cmd[o], cmd[o + 1]]);
        let u32_at = |o: usize| u32::from_be_bytes([cmd[o], cmd[o + 1], cmd[o + 2], cmd[o + 3]]);
        let vec3 = |o: usize| [i16_at(o), i16_at(o + 2), i16_at(o + 4)];
        let wide3 = |o: usize| [u32_at(o), u32_at(o + 4), u32_at(o + 8)].map(|v| v as i32);
        match self {
            Self::Coin => K::Coin {
                opcode,
                layer,
                front: u32_at(4),
                back: u32_at(8),
            },
            Self::Cull => K::CullingBox {
                opcode,
                x: [i16_at(4), i16_at(6)],
                y: [i16_at(8), i16_at(10)],
                z: [i16_at(12), i16_at(14)],
            },
            Self::LevelTranslateRotate => K::LevelTransform {
                opcode,
                layer,
                translation: wide3(8),
                angles: vec3(2),
            },
            Self::LevelTranslate => K::LevelTransform {
                opcode,
                layer,
                translation: wide3(4),
                angles: [0; 3],
            },
            Self::TranslateRotate | Self::BatchTranslateRotate => K::TranslateRotate {
                layer,
                translation: vec3(4),
                rotation: vec3(10),
            },
            Self::Translate | Self::BatchTranslate => K::Translate {
                layer,
                translation: vec3(2),
            },
            Self::BatchSet => K::BatchSet { opcode, layer },
            Self::BatchDisplayList | Self::BatchAnimation => K::BatchDisplayList {
                opcode,
                layer,
                batch: i16_at(2) as u16,
                display_list: u32_at(4),
            },
            Self::BatchAsmCall => K::AsmCall {
                param: i16_at(2) as u16,
                function: u32_at(4),
            },
            Self::BatchStart => K::BatchStart {
                opcode,
                lists: u32_at(4),
            },
        }
    }
}

fn is_segmented_at(bytes: &[u8], at: usize) -> bool {
    trailing_address(bytes, at).is_some_and(|a| (0x01..0x20).contains(&(a >> 24)))
}

pub(crate) fn compact_layout(bytes: &[u8]) -> u8 {
    let params = bytes.get(1).copied().unwrap_or(0);
    let layout = (params & 0x70) >> 4;
    let compact_end = if layout < 3 { 8 } else { 4 };
    let is_large_layer = params & ATTACHED_DISPLAY_LIST != 0
        && !is_segmented_at(bytes, compact_end)
        && is_segmented_at(bytes, 16);
    if is_large_layer { 0 } else { layout }
}

fn decomp_layer(bytes: &[u8]) -> u8 {
    let mask = if bytes[0] == 0x10 && compact_layout(bytes) != 0 {
        COMPACT_LAYER_MASK
    } else {
        LAYER_MASK
    };
    bytes.get(1).copied().unwrap_or(0) & mask
}

fn standard_length(bytes: &[u8], billboard: BillboardFormat) -> usize {
    let (opcode, params) = (bytes[0], bytes.get(1).copied().unwrap_or(0));
    if let Some(command) = fork_command(opcode) {
        return command.length(params);
    }
    let base = match opcode {
        0x0A => return if params == 0 { 0x08 } else { 0x0C },
        0x10 => match compact_layout(bytes) {
            0 => 0x10,
            1 | 2 => 0x08,
            _ => 0x04,
        },
        0x11 | 0x12 | 0x1D => 0x08,
        BILLBOARD => match billboard {
            BillboardFormat::Short => SHORT_BILLBOARD_LENGTH,
            BillboardFormat::Long => LONG_BILLBOARD_LENGTH,
        },
        _ => return geo_command_length(opcode),
    };
    if params & ATTACHED_DISPLAY_LIST != 0 {
        base + 4
    } else {
        base
    }
}

fn is_typed(opcode: u8) -> bool {
    matches!(
        opcode,
        0x00..=0x05 | 0x08 | 0x0A..=0x0E | 0x10 | 0x11 | 0x13..=0x1A | 0x1D..=0x20
    )
}

impl GeoCommandKind {
    pub fn opcode(&self) -> u8 {
        use GeoCommandKind::*;
        match self {
            BranchAndStore { .. } => 0x00,
            End => 0x01,
            Branch { .. } => 0x02,
            Return => 0x03,
            OpenNode => 0x04,
            CloseNode => 0x05,
            ScreenArea { .. } => 0x08,
            CameraFrustum { .. } => 0x0A,
            Start => 0x0B,
            ZBuffer { .. } => 0x0C,
            RenderRange { .. } => 0x0D,
            Switch { .. } => 0x0E,
            TranslateRotate { .. } => 0x10,
            Translate { .. } => 0x11,
            Rotate { .. } => 0x12,
            DisplayListWithOffset { .. } => 0x13,
            Billboard { .. } => 0x14,
            DisplayList { .. } => 0x15,
            Shadow { .. } => 0x16,
            ObjectList => 0x17,
            AsmCall { .. } => 0x18,
            Background { .. } => 0x19,
            Nop1A => 0x1A,
            Scale { .. } => 0x1D,
            Nop1E => 0x1E,
            Nop1F => 0x1F,
            CullingRadius { .. } => 0x20,
            CullingBox { opcode, .. }
            | Coin { opcode, .. }
            | LevelTransform { opcode, .. }
            | BatchDisplayList { opcode, .. }
            | BatchSet { opcode, .. }
            | BatchStart { opcode, .. }
            | Unknown { opcode, .. } => *opcode,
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

    fn decode_standard(raw_opcode: u8, cmd: &[u8]) -> Self {
        use GeoCommandKind::*;
        let opcode = cmd[0];
        let billboard = if cmd.len() < LONG_BILLBOARD_LENGTH {
            BillboardFormat::Short
        } else {
            BillboardFormat::Long
        };
        if cmd.len() < standard_length(cmd, billboard) {
            return Unknown {
                opcode: raw_opcode,
                data: cmd[1..].to_vec(),
            };
        }
        if let Some(command) = fork_command(opcode) {
            return command.decode(raw_opcode, cmd);
        }
        let layer = decomp_layer(cmd);
        let i16_at = |o: usize| i16::from_be_bytes([cmd[o], cmd[o + 1]]);
        let vec3 = |o: usize| [i16_at(o), i16_at(o + 2), i16_at(o + 4)];
        match opcode {
            0x0A => CameraFrustum {
                fov: i16_at(2),
                near: i16_at(4),
                far: i16_at(6),
                function: trailing_address(cmd, 8).unwrap_or(0),
            },
            0x10 => match compact_layout(cmd) {
                0 => TranslateRotate {
                    layer,
                    translation: vec3(4),
                    rotation: vec3(10),
                },
                1 => Translate {
                    layer,
                    translation: vec3(2),
                },
                2 => Rotate {
                    layer,
                    rotation: vec3(2),
                },
                _ => Rotate {
                    layer,
                    rotation: [0, i16_at(2), 0],
                },
            },
            0x11 => Translate {
                layer,
                translation: vec3(2),
            },
            0x12 => Rotate {
                layer,
                rotation: vec3(2),
            },
            0x14 => Billboard {
                layer,
                translation: match billboard {
                    BillboardFormat::Short => vec3(2),
                    BillboardFormat::Long => vec3(4),
                },
            },
            _ => match Self::decode(cmd) {
                Unknown { data, .. } => Unknown {
                    opcode: raw_opcode,
                    data,
                },
                kind => kind,
            },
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

    fn decode(cmd: &[u8]) -> Self {
        use GeoCommandKind::*;
        let opcode = cmd[0];
        if !is_typed(opcode) || cmd.len() < geo_command_length(opcode) {
            return Unknown {
                opcode,
                data: cmd[1..].to_vec(),
            };
        }
        let u16_at = |o: usize| u16::from_be_bytes([cmd[o], cmd[o + 1]]);
        let i16_at = |o: usize| u16_at(o) as i16;
        let u32_at = |o: usize| u32::from_be_bytes([cmd[o], cmd[o + 1], cmd[o + 2], cmd[o + 3]]);
        let vec3 = |o: usize| [i16_at(o), i16_at(o + 2), i16_at(o + 4)];
        match opcode {
            0x00 => BranchAndStore { target: u32_at(4) },
            0x01 => End,
            0x02 => Branch {
                store_return: cmd[1],
                target: u32_at(4),
            },
            0x03 => Return,
            0x04 => OpenNode,
            0x05 => CloseNode,
            0x08 => ScreenArea {
                entries: u16_at(2),
                center: [i16_at(4), i16_at(6)],
                half_size: [i16_at(8), i16_at(10)],
            },
            0x0A => CameraFrustum {
                fov: i16_at(2),
                near: i16_at(4),
                far: i16_at(6),
                function: u32_at(8),
            },
            0x0B => Start,
            0x0C => ZBuffer { enabled: cmd[1] },
            0x0D => RenderRange {
                min: i16_at(4),
                max: i16_at(6),
            },
            0x0E => Switch {
                param: u16_at(2),
                function: u32_at(4),
            },
            0x10 => TranslateRotate {
                layer: cmd[1],
                translation: vec3(4),
                rotation: vec3(10),
            },
            0x11 => Translate {
                layer: cmd[1],
                translation: vec3(2),
            },
            0x13 => DisplayListWithOffset {
                layer: cmd[1],
                translation: vec3(2),
                display_list: u32_at(8),
            },
            0x14 => Billboard {
                layer: cmd[1],
                translation: vec3(2),
            },
            0x15 => DisplayList {
                layer: cmd[1],
                display_list: u32_at(4),
            },
            0x16 => Shadow {
                shadow_type: u16_at(2),
                solidity: u16_at(4),
                scale: u16_at(6),
            },
            0x17 => ObjectList,
            0x18 => AsmCall {
                param: u16_at(2),
                function: u32_at(4),
            },
            0x19 => Background {
                id_or_color: u16_at(2),
                function: u32_at(4),
            },
            0x1A => Nop1A,
            0x1D => Scale {
                layer: cmd[1],
                scale: u32_at(4),
            },
            0x1E => Nop1E,
            0x1F => Nop1F,
            0x20 => CullingRadius { radius: i16_at(2) },
            _ => unreachable!(),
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
    #[serde(default)]
    attached_layer: u8,
    raw: Vec<u8>,
}

impl GeoCommand {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.is_empty() {
            return Err(Quad64CoreError::InvalidData(
                "geo layout command needs at least 1 byte".into(),
            ));
        }
        Ok(Self {
            kind: GeoCommandKind::decode(bytes),
            attached_display_list: None,
            attached_batches: None,
            attached_layer: 0,
            raw: bytes.to_vec(),
        })
    }

    pub fn parse_decomp(raw: &[u8], format: &GeoFormat) -> Result<Self> {
        let mut command = Self::parse(raw)?;
        let Some(standard) = format.to_standard(raw) else {
            command.kind = GeoCommandKind::Unknown {
                opcode: raw[0],
                data: raw[1..].to_vec(),
            };
            return Ok(command);
        };
        let bytes = standard.as_slice();
        command.kind = GeoCommandKind::decode_standard(raw[0], bytes);
        command.attached_layer = decomp_layer(bytes);
        if let Some(fork) = fork_command(bytes[0]) {
            let attached = Some(fork)
                .filter(|f| bytes.get(1).is_some_and(|p| f.has_attachment(*p)))
                .and_then(|f| trailing_address(bytes, f.base_length()));
            if fork.has_batches() {
                command.attached_batches = attached.filter(|a| *a != NO_BATCHES);
            } else {
                command.attached_display_list = attached;
            }
            return Ok(command);
        }
        let has_display_list = matches!(bytes[0], 0x10 | 0x11 | 0x12 | 0x14 | 0x1D)
            && bytes.len() > 4
            && bytes[1] & ATTACHED_DISPLAY_LIST != 0;
        if has_display_list {
            command.attached_display_list = trailing_address(bytes, bytes.len() - 4);
        }
        Ok(command)
    }

    pub fn opcode(&self) -> u8 {
        self.raw[0]
    }

    pub fn display_list(&self) -> Option<(u8, u32)> {
        self.attached_display_list
            .map(|address| (self.attached_layer, address))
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

pub fn parse_geo_layout(banks: &SegmentBanks, entry: u32, area: Option<u8>) -> Result<GeoLayout> {
    let (layout, err) = parse_geo_layout_partial(banks, entry, area);
    match err {
        Some(e) => Err(e),
        None => Ok(layout),
    }
}

pub fn parse_geo_layout_partial(
    banks: &SegmentBanks,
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
        seen: Vec::new(),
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
    banks: &'a SegmentBanks,
    area: Option<u8>,
    stack: Vec<NodeState>,
    builder_offset: [i32; 3],
    node_transform: Option<Transform>,
    scale: u32,
    seen: Vec<DisplayListKey>,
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
        let key = self
            .banks
            .dialect()
            .display_list_key(address, self.node_transform);
        if self.seen.contains(&key) {
            false
        } else {
            self.seen.push(key);
            true
        }
    }

    fn record(&mut self, layer: u8, address: u32, command_address: u32) {
        self.record_with(layer, address, command_address, None);
    }

    fn record_batches(&mut self, layer: u8, mut commands: u32, command_address: u32) -> Result<()> {
        let word = |banks: &SegmentBanks, address: u32| {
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
        });
    }

    fn parse(&mut self, seg: u8, mut off: u32, out: &mut Vec<GeoLayoutNode>) -> Result<()> {
        if seg == 0 {
            return Ok(());
        }
        if self.depth >= MAX_GEO_DEPTH {
            return Err(Quad64CoreError::InvalidData(format!(
                "geo layout nesting exceeds {MAX_GEO_DEPTH} at 0x{seg:02X}{off:06X}"
            )));
        }
        let data: Arc<Vec<u8>> = self
            .banks
            .data(seg, self.area)
            .cloned()
            .ok_or(Quad64CoreError::UnmappedSegment { segment: seg })?;
        self.depth += 1;
        let result = self.parse_frame(seg, &mut off, &data, out);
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
        loop {
            let o = *off as usize;
            data.get(o).ok_or(Quad64CoreError::OutOfBounds {
                offset: o,
                len: data.len(),
            })?;
            let len = dialect.geo_command_length(&data[o..]);
            let bytes = &data[o..(o + len).min(data.len())];
            let command = dialect.parse_geo_command(bytes)?;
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
            let seg_address = (seg as u32) << 24 | *off;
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
                GeoCommandKind::Unknown { opcode, .. } => match opcode {
                    0x01 | 0x03 => end = true,
                    0x04 => self.stack.push(NodeState::default()),
                    0x05 => {
                        if self.stack.len() > 1 {
                            self.stack.pop();
                        }
                    }
                    0x00 | 0x02 | 0x08 | 0x0A | 0x0C | 0x0D | 0x0E | 0x11 | 0x13 | 0x15 | 0x16
                    | 0x18 | 0x19 | 0x1D | 0x20 => {
                        return Err(Quad64CoreError::InvalidData(format!(
                            "truncated geo layout command 0x{opcode:02X} at 0x{seg_address:08X}"
                        )));
                    }
                    _ => {}
                },
                _ => {}
            }
            if let Some(address) = command.attached_display_list {
                self.builder_offset = self.total_offset();
                self.record(command.attached_layer, address, seg_address);
            }
            if let Some(address) = command.attached_batches {
                self.builder_offset = self.total_offset();
                self.record_batches(command.attached_layer, address, seg_address)?;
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
    pub(crate) fn find(loaded: &SegmentBanks, script: &LevelScript) -> Self {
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
            let (layout, _) = parse_geo_layout_partial(loaded, geo_layout, Some(area));
            let start = layout
                .flatten()
                .into_iter()
                .find_map(|n| match n.command.kind {
                    GeoCommandKind::BatchStart { lists, .. } => Some(lists),
                    _ => None,
                });
            context.batches = context.batches.or(start);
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
    banks.set_level_context(LevelContext::find(&scratch, &script));
    let mut replay = Replay {
        rom,
        banks,
        out: Vec::new(),
    };
    let data = replay.banks.data(0x15, None).cloned();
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
    fn frame(&mut self, nodes: &[LevelScriptNode], data: Option<Arc<Vec<u8>>>) -> Result<()> {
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
                        self.set_area_bank_0e(*id, d)?;
                    }
                    let (layout, err) = parse_geo_layout_partial(self.banks, *geo_layout, area);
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
                    let (layout, err) = if self.banks.data(seg, area).is_some() {
                        parse_geo_layout_partial(self.banks, *geo_layout, area)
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
                let child_data = self.banks.data(seg, None).cloned();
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
    use crate::levelscript::standard_level_commands;
    use crate::segments::SegmentBank;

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
                data: Arc::new(data),
            },
            None,
        );
        banks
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
        let layout = parse_geo_layout(&fixture(), 0x0E00_0000, None).unwrap();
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
        let layout = parse_geo_layout(&fixture(), 0x0E00_0000, None).unwrap();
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
        let layout = parse_geo_layout(&fixture(), 0x0E00_0000, None).unwrap();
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
        let layout = parse_geo_layout(&banks_with(0x0E, 0, script), 0x0E00_0000, None).unwrap();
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
        let layout = parse_geo_layout(&banks_with(0x0E, 0, script), 0x0E00_0000, None).unwrap();
        assert!(layout.display_lists.is_empty());
        assert_eq!(layout.nodes.len(), 2);
    }

    #[test]
    fn unmapped_segment_and_running_off_the_end_are_errors() {
        assert!(parse_geo_layout(&SegmentBanks::new(), 0x0E00_0000, None).is_err());
        let banks = banks_with(0x0E, 0, bytes("04000000 15010000 07000000"));
        let (partial, err) = parse_geo_layout_partial(&banks, 0x0E00_0000, None);
        assert!(err.is_some());
        assert_eq!(partial.nodes.len(), 2);
    }

    #[test]
    fn segment_zero_entry_is_empty() {
        let layout = parse_geo_layout(&SegmentBanks::new(), 0x0000_1234, None).unwrap();
        assert!(layout.nodes.is_empty());
    }

    fn standard() -> GeoFormat {
        GeoFormat::from_advances(Vec::new())
    }

    fn short(count: usize) -> GeoFormat {
        let mut advances = vec![BTreeSet::new(); count];
        advances[BILLBOARD as usize] = BTreeSet::from([8, 12]);
        GeoFormat::from_advances(advances)
    }

    fn decomp_banks(geo: GeoFormat, script: &str) -> SegmentBanks {
        let mut banks = banks_with(0x0E, 0, bytes(script));
        banks.set_decomp_for_tests(ForkFormat {
            geo,
            level: standard_level_commands(),
            behavior: BehaviorFormat::from_lengths(Vec::new()),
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
        let layout = parse_geo_layout(&banks, 0x0E00_0000, None).unwrap();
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
        let layout = parse_geo_layout(&banks, 0x0E00_0000, None).unwrap();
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
                GeoCommand::parse_decomp(raw, &standard())
                    .unwrap()
                    .display_list(),
                display_list
            );
        }
    }

    #[test]
    fn batch_forks_have_their_own_lengths() {
        for count in [0x25, 0x30] {
            let format = short(count);
            for opcode in 0..=0x2F {
                for params in [0, ATTACHED_DISPLAY_LIST] {
                    let mut raw = vec![opcode, params];
                    raw.resize(0x20, 0);
                    let length = format.command_length(&raw);
                    assert!(length.is_multiple_of(4), "{count:02X} {opcode:02X}");
                    if let Ok(command) = GeoCommand::parse_decomp(&raw[..length], &format) {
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
                BTreeSet::new(),
                BTreeSet::from([0x10]),
                BTreeSet::from([4, 8]),
                BTreeSet::from([0x0C, 0x18]),
                BTreeSet::new(),
                BTreeSet::from([0x0C]),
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
            let command = GeoCommand::parse_decomp(&raw, &format).unwrap();
            assert_eq!(command.opcode(), raw[0]);
            use GeoCommandKind as K;
            match raw[0] {
                0 => assert_eq!(command.display_list(), Some((5, 0x0700_0100))),
                1 => assert!(matches!(command.kind, K::CullingBox { opcode: 1, .. })),
                2 => assert_eq!(command.display_list(), Some((4, 0x0700_0100))),
                4 => assert_eq!(command.kind, K::End),
                opcode => {
                    assert!(matches!(command.kind, K::Unknown { opcode: o, .. } if o == opcode))
                }
            }
        }
        assert_eq!(format.command_length(&[3, 0x80]), 0x18);
    }
}
