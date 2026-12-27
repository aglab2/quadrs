use crate::combiner::{CombinedMaterial, CombinerInput, CombinerState};
use crate::geolayout::{GeoDisplayList, GeoLayout, LevelContext, parse_geo_layout_partial};
use crate::levelscript::{CommandKind, LevelScript, LevelScriptNode, parse_level_script_with};
use crate::moving_texture::{MovingSurface, TileFormat, load_texture};
use crate::segments::{SegmentBank, SegmentBanks, Segments, split_segmented};
use crate::texture::{TextureFormat, format_to_string};
use crate::tmem::{Image, TextureKey, Tile, Tmem};
use crate::transform::Transform;
use quad64_core::{Quad64CoreError, Result};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

pub const MAX_DISPLAY_LIST_DEPTH: usize = 300;
pub const MAX_DISPLAY_LIST_COMMANDS: usize = 1 << 20;
const DEFAULT_LAYER: u8 = 1;
const PER_AREA_BANK_MAGIC: u32 = 0x4BC9_189A;
const EMPTY_MATRIX: u64 = 0x0101_0101_0101_0101;
const UV_UNITS_PER_TEXEL: f32 = 32.0;
const PALETTE_COLORS: u16 = 256;
const G_FOG: u32 = 0x10000;
const G_LIGHTING: u32 = 0x20000;
const G_SHADING_SMOOTH: u32 = 0x200;
const F3DEX2_SHADING_SMOOTH: u32 = 0x20_0000;
const G_TEXTURE_GEN: u32 = 0x40000;

const FAST3D_VERTEX_LIMIT: usize = 16;
const F3DEX2_VERTEX_LIMIT: usize = 32;
const F3DEX3_VERTEX_LIMIT: usize = 64;
const F3DEX2_LIGHT_COLOR: u8 = 0x0A;
const F3DEX2_LIGHT: u8 = 0x0A;
const F3DEX2_LIGHT_1_OFFSET: u16 = 0x30;
const F3DEX3_LIGHT_1_OFFSET: u16 = 0x10;
const F3DEX3_SNAKE: u8 = 0x08;
const SNAKE_LEFT: u8 = 1;
const SNAKE_LAST: u8 = 0x80;
const FAST3D_LIGHT_1: u8 = 0x86;
const NUM_LIGHTS: u8 = 2;
pub const MAX_LIGHTS: usize = 9;
const LIGHT_DIRECTION_OFFSET: usize = 8;
const HACKERSM64_AMBIENT: [u8; 3] = [0x3F; 3];
const HACKERSM64_LIGHT: Light = Light {
    color: [0xFF; 3],
    direction: [0x28; 3],
};
const TILES: usize = 8;
pub(crate) const VERTEX_SIZE: usize = 0x10;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Microcode {
    #[default]
    Fast3D,
    F3dex,
    F3dex2,
    F3dex3,
}

impl Microcode {
    fn vertex_limit(self) -> usize {
        match self {
            Self::Fast3D => FAST3D_VERTEX_LIMIT,
            Self::F3dex | Self::F3dex2 => F3DEX2_VERTEX_LIMIT,
            Self::F3dex3 => F3DEX3_VERTEX_LIMIT,
        }
    }

    fn culled_face_bits(self) -> [u32; 2] {
        match self {
            Self::Fast3D | Self::F3dex => [0x2000, 0x1000],
            Self::F3dex2 | Self::F3dex3 => [0x400, 0x200],
        }
    }

    fn smooth_bit(self) -> u32 {
        match self {
            Self::Fast3D | Self::F3dex => G_SHADING_SMOOTH,
            Self::F3dex2 | Self::F3dex3 => F3DEX2_SHADING_SMOOTH,
        }
    }

    fn light_stride(self) -> usize {
        match self {
            Self::Fast3D | Self::F3dex => 0x20,
            Self::F3dex2 => 0x18,
            Self::F3dex3 => 0x10,
        }
    }

    fn light_count(self, data: u32) -> usize {
        let count = match self {
            Self::Fast3D | Self::F3dex => ((data & 0xFFFF) as usize / 0x20).saturating_sub(1),
            Self::F3dex2 | Self::F3dex3 => (data & 0xFFFF) as usize / self.light_stride(),
        };
        count.min(MAX_LIGHTS)
    }

    fn light_1_offset(self) -> Option<u16> {
        match self {
            Self::Fast3D | Self::F3dex => None,
            Self::F3dex2 => Some(F3DEX2_LIGHT_1_OFFSET),
            Self::F3dex3 => Some(F3DEX3_LIGHT_1_OFFSET),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fast3DCommandKind {
    Noop {
        word: u32,
    },
    Matrix {
        params: u8,
        size: u16,
        address: u32,
    },
    MoveMem {
        index: u8,
        size: u16,
        address: u32,
    },
    Vertex {
        packed: u8,
        length: u16,
        address: u32,
    },
    DisplayList {
        mode: u8,
        address: u32,
    },
    ClearGeometryMode {
        mode: u32,
    },
    SetGeometryMode {
        mode: u32,
    },
    EndDisplayList,
    SetOtherModeL {
        shift: u8,
        length: u8,
        data: u32,
    },
    SetOtherModeH {
        shift: u8,
        length: u8,
        data: u32,
    },
    Texture {
        params: u16,
        scale_s: u16,
        scale_t: u16,
    },
    MoveWord {
        offset: u16,
        index: u8,
        data: u32,
    },
    PopMatrix {
        params: u32,
    },
    CullDisplayList {
        first: u16,
        last: u16,
    },
    Triangle1 {
        flag: u8,
        v0: u8,
        v1: u8,
        v2: u8,
    },
    TextureRectangle {
        w0: u32,
        w1: u32,
    },
    TextureRectangleFlip {
        w0: u32,
        w1: u32,
    },
    LoadSync,
    PipeSync,
    TileSync,
    FullSync,
    SetKeyGb {
        w0: u32,
        w1: u32,
    },
    SetKeyR {
        w0: u32,
        w1: u32,
    },
    SetConvert {
        w0: u32,
        w1: u32,
    },
    SetScissor {
        w0: u32,
        w1: u32,
    },
    SetPrimDepth {
        z: u16,
        dz: u16,
    },
    RdpSetOtherMode {
        w0: u32,
        w1: u32,
    },
    LoadTlut {
        tile: u8,
        colors: u16,
    },
    SetTileSize {
        uls: u16,
        ult: u16,
        tile: u8,
        lrs: u16,
        lrt: u16,
    },
    LoadBlock {
        uls: u16,
        ult: u16,
        tile: u8,
        texels: u16,
        dxt: u16,
    },
    LoadTile {
        uls: u16,
        ult: u16,
        tile: u8,
        lrs: u16,
        lrt: u16,
    },
    SetTile {
        format: u8,
        line_tmem: u16,
        params: u32,
    },
    FillRect {
        w0: u32,
        w1: u32,
    },
    SetFillColor {
        color: u32,
    },
    SetFogColor {
        rgba: [u8; 4],
    },
    SetBlendColor {
        rgba: [u8; 4],
    },
    SetPrimColor {
        min_level: u8,
        lod_fraction: u8,
        rgba: [u8; 4],
    },
    SetEnvColor {
        rgba: [u8; 4],
    },
    SetCombine {
        mux: u64,
    },
    SetTextureImage {
        format: u8,
        width: u16,
        address: u32,
    },
    SetDepthImage {
        address: u32,
    },
    SetColorImage {
        format: u8,
        width: u16,
        address: u32,
    },
    IndexedVertex {
        count: u8,
        first: u8,
        address: u32,
    },
    IndexedTriangles {
        first: [u8; 3],
        second: Option<[u8; 3]>,
    },
    TriangleSnake {
        first: [u8; 3],
        turns: [u8; 4],
    },
    ContinueSnake {
        turns: [u8; 8],
    },
    GeometryMode {
        keep: u32,
        set: u32,
    },
    MoveMemOffset {
        index: u8,
        offset: u16,
        size: u16,
        address: u32,
    },
    ModifyVertex {
        field: u8,
        vertex: u16,
        value: u32,
    },
    BranchLessZ {
        vertex: u16,
        depth: u32,
    },
    Line3D {
        w0: u32,
    },
    Special {
        opcode: u8,
        w0: u32,
        w1: u32,
    },
    LoadUcode {
        size: u16,
        address: u32,
    },
    RdpHalf1 {
        data: u32,
    },
    RdpHalf2 {
        data: u32,
    },
    SpNoop,
    Unknown {
        opcode: u8,
    },
}

fn be16(b: &[u8; 8], o: usize) -> u16 {
    u16::from_be_bytes([b[o], b[o + 1]])
}

fn be32(b: &[u8; 8], o: usize) -> u32 {
    u32::from_be_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn rgba(b: &[u8; 8]) -> [u8; 4] {
    [b[4], b[5], b[6], b[7]]
}

impl Fast3DCommandKind {
    pub fn decode(b: &[u8; 8]) -> Self {
        use Fast3DCommandKind::*;
        let w0 = be32(b, 0);
        let w1 = be32(b, 4);
        match b[0] {
            0x00 => Noop { word: w0 },
            0x01 => Matrix {
                params: b[1],
                size: be16(b, 2),
                address: w1,
            },
            0x03 => MoveMem {
                index: b[1],
                size: be16(b, 2),
                address: w1,
            },
            0x04 => Vertex {
                packed: b[1],
                length: be16(b, 2),
                address: w1,
            },
            0x06 => DisplayList {
                mode: b[1],
                address: w1,
            },
            0xB6 => ClearGeometryMode { mode: w1 },
            0xB7 => SetGeometryMode { mode: w1 },
            0xB8 => EndDisplayList,
            0xB9 => SetOtherModeL {
                shift: b[2],
                length: b[3],
                data: w1,
            },
            0xBA => SetOtherModeH {
                shift: b[2],
                length: b[3],
                data: w1,
            },
            0xBB => Texture {
                params: be16(b, 2),
                scale_s: be16(b, 4),
                scale_t: be16(b, 6),
            },
            0xBC => MoveWord {
                offset: be16(b, 1),
                index: b[3],
                data: w1,
            },
            0xBD => PopMatrix { params: w1 },
            0xBE => CullDisplayList {
                first: be16(b, 2),
                last: be16(b, 6),
            },
            0xBF => Triangle1 {
                flag: b[4],
                v0: b[5],
                v1: b[6],
                v2: b[7],
            },
            0xE4 => TextureRectangle { w0, w1 },
            0xE5 => TextureRectangleFlip { w0, w1 },
            0xE6 => LoadSync,
            0xE7 => PipeSync,
            0xE8 => TileSync,
            0xE9 => FullSync,
            0xEA => SetKeyGb { w0, w1 },
            0xEB => SetKeyR { w0, w1 },
            0xEC => SetConvert { w0, w1 },
            0xED => SetScissor { w0, w1 },
            0xEE => SetPrimDepth {
                z: be16(b, 4),
                dz: be16(b, 6),
            },
            0xEF => RdpSetOtherMode { w0, w1 },
            0xF0 => LoadTlut {
                tile: b[4],
                colors: (be16(b, 5) >> 6) + 1,
            },
            0xF2 => SetTileSize {
                uls: ((w0 >> 12) & 0xFFF) as u16,
                ult: (w0 & 0xFFF) as u16,
                tile: b[4],
                lrs: ((w1 >> 12) & 0xFFF) as u16,
                lrt: (w1 & 0xFFF) as u16,
            },
            0xF3 => LoadBlock {
                uls: ((w0 >> 12) & 0xFFF) as u16,
                ult: (w0 & 0xFFF) as u16,
                tile: b[4],
                texels: ((w1 >> 12) & 0xFFF) as u16,
                dxt: (w1 & 0xFFF) as u16,
            },
            0xF4 => LoadTile {
                uls: ((w0 >> 12) & 0xFFF) as u16,
                ult: (w0 & 0xFFF) as u16,
                tile: b[4],
                lrs: ((w1 >> 12) & 0xFFF) as u16,
                lrt: (w1 & 0xFFF) as u16,
            },
            0xF5 => SetTile {
                format: b[1],
                line_tmem: be16(b, 2),
                params: w1,
            },
            0xF6 => FillRect { w0, w1 },
            0xF7 => SetFillColor { color: w1 },
            0xF8 => SetFogColor { rgba: rgba(b) },
            0xF9 => SetBlendColor { rgba: rgba(b) },
            0xFA => SetPrimColor {
                min_level: b[2],
                lod_fraction: b[3],
                rgba: rgba(b),
            },
            0xFB => SetEnvColor { rgba: rgba(b) },
            0xFC => SetCombine {
                mux: u64::from_be_bytes(*b) & 0x00FF_FFFF_FFFF_FFFF,
            },
            0xFD => SetTextureImage {
                format: b[1],
                width: be16(b, 2),
                address: w1,
            },
            0xFE => SetDepthImage { address: w1 },
            0xFF => SetColorImage {
                format: b[1],
                width: be16(b, 2),
                address: w1,
            },
            opcode => Unknown { opcode },
        }
    }

    pub fn decode_f3dex(b: &[u8; 8]) -> Self {
        use Fast3DCommandKind::*;
        let (w0, w1) = (be32(b, 0), be32(b, 4));
        let halved = |o: usize| [b[o] / 2, b[o + 1] / 2, b[o + 2] / 2];
        match b[0] {
            0x04 => IndexedVertex {
                count: b[2] >> 2,
                first: b[1] / 2,
                address: w1,
            },
            0xAF => LoadUcode {
                size: be16(b, 2),
                address: w1,
            },
            0xB0 => BranchLessZ {
                vertex: ((w0 & 0xFFF) / 2) as u16,
                depth: w1,
            },
            0xB1 => IndexedTriangles {
                first: halved(1),
                second: Some(halved(5)),
            },
            0xB2 => ModifyVertex {
                field: b[1],
                vertex: be16(b, 2) / 2,
                value: w1,
            },
            0xB3 => RdpHalf2 { data: w1 },
            0xB4 => RdpHalf1 { data: w1 },
            0xB5 => Line3D { w0 },
            0xBE => CullDisplayList {
                first: be16(b, 2) / 2,
                last: be16(b, 6) / 2,
            },
            0xBF => IndexedTriangles {
                first: halved(5),
                second: None,
            },
            _ => Self::decode(b),
        }
    }

    pub fn decode_f3dex2(b: &[u8; 8]) -> Self {
        use Fast3DCommandKind::*;
        let (w0, w1) = (be32(b, 0), be32(b, 4));
        let halved = |o: usize| [b[o] / 2, b[o + 1] / 2, b[o + 2] / 2];
        match b[0] {
            0x01 => {
                let count = (w0 >> 12) as u8;
                IndexedVertex {
                    count,
                    first: (b[3] >> 1).wrapping_sub(count),
                    address: w1,
                }
            }
            0x02 => ModifyVertex {
                field: b[1],
                vertex: be16(b, 2) / 2,
                value: w1,
            },
            0x03 => CullDisplayList {
                first: be16(b, 2) / 2,
                last: be16(b, 6) / 2,
            },
            0x04 => BranchLessZ {
                vertex: ((w0 & 0xFFF) / 2) as u16,
                depth: w1,
            },
            0x05 => IndexedTriangles {
                first: halved(1),
                second: None,
            },
            0x06 | 0x07 => IndexedTriangles {
                first: halved(1),
                second: Some(halved(5)),
            },
            0x08 => Line3D { w0 },
            opcode @ 0xD3..=0xD6 => Special { opcode, w0, w1 },
            0xD7 => Texture {
                params: be16(b, 2),
                scale_s: be16(b, 4),
                scale_t: be16(b, 6),
            },
            0xD8 => PopMatrix { params: w1 },
            0xD9 => GeometryMode {
                keep: w0 & 0x00FF_FFFF,
                set: w1,
            },
            0xDA => Matrix {
                params: b[3],
                size: be16(b, 1),
                address: w1,
            },
            0xDB => MoveWord {
                offset: be16(b, 2),
                index: b[1],
                data: w1,
            },
            0xDC => MoveMemOffset {
                index: b[3],
                offset: b[2] as u16 * 8,
                size: ((b[1] >> 3) as u16 + 1) * 8,
                address: w1,
            },
            0xDD => LoadUcode {
                size: be16(b, 2),
                address: w1,
            },
            0xDE => DisplayList {
                mode: b[1],
                address: w1,
            },
            0xDF => EndDisplayList,
            0xE0 => SpNoop,
            0xE1 => RdpHalf1 { data: w1 },
            0xE2 | 0xE3 => {
                let length = b[3].wrapping_add(1);
                let shift = 32u8.wrapping_sub(length).wrapping_sub(b[2]);
                if b[0] == 0xE2 {
                    SetOtherModeL {
                        shift,
                        length,
                        data: w1,
                    }
                } else {
                    SetOtherModeH {
                        shift,
                        length,
                        data: w1,
                    }
                }
            }
            0xF1 => RdpHalf2 { data: w1 },
            0x00 | 0xE4..=0xFF => Self::decode(b),
            opcode => Unknown { opcode },
        }
    }

    pub fn decode_f3dex3(b: &[u8; 8]) -> Self {
        match b[0] {
            F3DEX3_SNAKE => Self::TriangleSnake {
                first: [b[2], b[1], b[3]],
                turns: [b[4], b[5], b[6], b[7]],
            },
            opcode @ 0x09..=0x0B => Self::Special {
                opcode,
                w0: be32(b, 0),
                w1: be32(b, 4),
            },
            _ => Self::decode_f3dex2(b),
        }
    }

    pub fn snake_continues(&self) -> bool {
        match self {
            Self::TriangleSnake { first, turns } => {
                first[2] & SNAKE_LAST == 0 && turns.iter().all(|t| t & SNAKE_LAST == 0)
            }
            Self::ContinueSnake { turns } => turns.iter().all(|t| t & SNAKE_LAST == 0),
            _ => false,
        }
    }

    pub fn is_known(&self) -> bool {
        !matches!(self, Fast3DCommandKind::Unknown { .. })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fast3DCommand {
    pub kind: Fast3DCommandKind,
    raw: [u8; 8],
}

impl Fast3DCommand {
    pub fn parse(raw: [u8; 8]) -> Self {
        Self {
            kind: Fast3DCommandKind::decode(&raw),
            raw,
        }
    }

    pub fn parse_with(raw: [u8; 8], microcode: Microcode) -> Self {
        match microcode {
            Microcode::Fast3D => Self::parse(raw),
            Microcode::F3dex => Self {
                kind: Fast3DCommandKind::decode_f3dex(&raw),
                raw,
            },
            Microcode::F3dex2 => Self {
                kind: Fast3DCommandKind::decode_f3dex2(&raw),
                raw,
            },
            Microcode::F3dex3 => Self {
                kind: Fast3DCommandKind::decode_f3dex3(&raw),
                raw,
            },
        }
    }

    pub fn parse_after(raw: [u8; 8], microcode: Microcode, previous: Option<&Self>) -> Self {
        if previous.is_some_and(|p| p.kind.snake_continues()) {
            return Self {
                kind: Fast3DCommandKind::ContinueSnake { turns: raw },
                raw,
            };
        }
        Self::parse_with(raw, microcode)
    }

    pub fn opcode(&self) -> u8 {
        self.raw[0]
    }

    pub fn raw(&self) -> &[u8; 8] {
        &self.raw
    }

    pub fn word0(&self) -> u32 {
        be32(&self.raw, 0)
    }

    pub fn word1(&self) -> u32 {
        be32(&self.raw, 4)
    }

    pub fn vertex_count(&self) -> Option<usize> {
        match self.kind {
            Fast3DCommandKind::Vertex { length, .. } => Some(length as usize / 0x10),
            Fast3DCommandKind::IndexedVertex { count, .. } => Some(count as usize),
            _ => None,
        }
    }

    pub fn triangle_indices(&self) -> Option<[usize; 3]> {
        match self.kind {
            Fast3DCommandKind::Triangle1 { v0, v1, v2, .. } => {
                Some([v0, v1, v2].map(|v| v as usize / 0x0A))
            }
            Fast3DCommandKind::IndexedTriangles { first, .. } => Some(first.map(usize::from)),
            _ => None,
        }
    }

    pub fn second_triangle_indices(&self) -> Option<[usize; 3]> {
        match self.kind {
            Fast3DCommandKind::IndexedTriangles { second, .. } => {
                second.map(|t| t.map(usize::from))
            }
            _ => None,
        }
    }

    pub fn tile_size(&self) -> Option<(u16, u16)> {
        match self.kind {
            Fast3DCommandKind::SetTileSize { .. } => {
                let b = &self.raw;
                let w = ((((b[5] as u16) << 8) | (b[6] as u16 & 0xF0)) >> 6) + 1;
                let h = ((((b[6] as u16 & 0x0F) << 8) | b[7] as u16) >> 2) + 1;
                Some((w, h))
            }
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fast3DEnd {
    EndDisplayList,
    Branch,
    OutOfData,
    UnknownCommand,
    NonZeroNoop,
    EmptyMatrix,
    MissingVertexSegment,
    UnmappedSegment,
    NullSegment,
    DepthLimit,
    CommandLimit,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fast3DNode {
    pub seg_address: u32,
    pub rom_address: Option<u32>,
    pub command: Fast3DCommand,
    pub call: Option<DisplayList>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayList {
    pub address: u32,
    #[serde(default)]
    pub microcode: Microcode,
    pub area: Option<u8>,
    pub nodes: Vec<Fast3DNode>,
    pub end: Fast3DEnd,
    pub stop: Option<Box<Fast3DNode>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextureReference {
    pub command_address: u32,
    pub address: u32,
    pub format: u8,
    pub width: u16,
}

impl TextureReference {
    pub fn format_name(&self) -> String {
        let f = self.format & 0xF8;
        format_to_string(f >> 5, f >> 3)
    }
}

impl DisplayList {
    pub fn flatten(&self) -> Vec<&Fast3DNode> {
        fn walk<'a>(dl: &'a DisplayList, out: &mut Vec<&'a Fast3DNode>) {
            for n in &dl.nodes {
                out.push(n);
                if let Some(child) = &n.call {
                    walk(child, out);
                }
            }
        }
        let mut out = Vec::new();
        walk(self, &mut out);
        out
    }

    pub fn texture_references(&self) -> Vec<TextureReference> {
        self.flatten()
            .into_iter()
            .filter_map(|n| match n.command.kind {
                Fast3DCommandKind::SetTextureImage {
                    format,
                    width,
                    address,
                } => Some(TextureReference {
                    command_address: n.seg_address,
                    address,
                    format,
                    width,
                }),
                _ => None,
            })
            .collect()
    }

    pub fn stops(&self) -> Vec<&Fast3DNode> {
        fn walk<'a>(dl: &'a DisplayList, out: &mut Vec<&'a Fast3DNode>) {
            for n in &dl.nodes {
                if let Some(child) = &n.call {
                    walk(child, out);
                }
            }
            if let Some(s) = &dl.stop {
                out.push(s);
            }
        }
        let mut out = Vec::new();
        walk(self, &mut out);
        out
    }
}

pub fn parse_display_list(banks: Segments, address: u32, area: Option<u8>) -> DisplayList {
    let mut parser = Parser {
        banks,
        area,
        commands: 0,
    };
    let (seg, off) = split_segmented(address);
    parser.parse(seg, off, 0)
}

struct Parser<'a> {
    banks: Segments<'a>,
    area: Option<u8>,
    commands: usize,
}

impl Parser<'_> {
    fn list(&self, seg: u8, off: u32, nodes: Vec<Fast3DNode>, end: Fast3DEnd) -> DisplayList {
        DisplayList {
            address: ((seg as u32) << 24) | off,
            microcode: self.banks.microcode(),
            area: self.area,
            nodes,
            end,
            stop: None,
        }
    }

    /// The console skips no-ops whatever their payload is, but other data can look like them too. After a real one
    /// the list goes on up to its end.
    fn continues(&self, data: &[u8], at: usize) -> bool {
        use Fast3DCommandKind::*;
        let rest = data.get(at..).unwrap_or_default().as_chunks::<8>().0;
        let commands = rest.iter().take(MAX_DISPLAY_LIST_COMMANDS);
        let microcode = self.banks.microcode();
        commands
            .map(|raw| Fast3DCommand::parse_with(*raw, microcode).kind)
            .find_map(|kind| match kind {
                EndDisplayList | DisplayList { mode: 1, .. } => Some(true),
                Unknown { .. } => Some(false),
                Noop { word } if word != 0 => Some(false),
                _ => None,
            })
            .unwrap_or(false)
    }

    fn parse(&mut self, seg: u8, start: u32, depth: usize) -> DisplayList {
        if seg != 0 {
            return self.parse_loaded(seg, start, depth);
        }
        if self.banks.is_mapped_ram(seg, start) {
            let list = self.parse_loaded(seg, start, depth);
            let is_whole = matches!(list.end, Fast3DEnd::EndDisplayList | Fast3DEnd::Branch);
            if is_whole && list.stops().is_empty() {
                return list;
            }
        }
        self.list(seg, start, Vec::new(), Fast3DEnd::NullSegment)
    }

    fn parse_loaded(&mut self, seg: u8, start: u32, depth: usize) -> DisplayList {
        if depth >= MAX_DISPLAY_LIST_DEPTH {
            return self.list(seg, start, Vec::new(), Fast3DEnd::DepthLimit);
        }
        let Some(data) = self.banks.data(seg, self.area) else {
            return self.list(seg, start, Vec::new(), Fast3DEnd::UnmappedSegment);
        };
        let mut nodes = Vec::new();
        let mut off = start;
        loop {
            if off as u64 + 8 > data.len() as u64 {
                return self.list(seg, start, nodes, Fast3DEnd::OutOfData);
            }
            if self.commands >= MAX_DISPLAY_LIST_COMMANDS {
                return self.list(seg, start, nodes, Fast3DEnd::CommandLimit);
            }
            self.commands += 1;
            let o = off as usize;
            let mut raw = [0u8; 8];
            raw.copy_from_slice(&data[o..o + 8]);
            let command = Fast3DCommand::parse_after(
                raw,
                self.banks.microcode(),
                nodes.last().map(|n: &Fast3DNode| &n.command),
            );
            let mut node = Fast3DNode {
                seg_address: ((seg as u32) << 24) | off,
                rom_address: self.banks.resolve_parts(seg, off, self.area).ok(),
                command,
                call: None,
            };
            let stop = match command.kind {
                Fast3DCommandKind::Unknown { .. } => Some(Fast3DEnd::UnknownCommand),
                Fast3DCommandKind::Noop { word } if word != 0 && !self.continues(data, o + 8) => {
                    Some(Fast3DEnd::NonZeroNoop)
                }
                Fast3DCommandKind::Matrix { .. } if u64::from_be_bytes(raw) == EMPTY_MATRIX => {
                    Some(Fast3DEnd::EmptyMatrix)
                }
                Fast3DCommandKind::Vertex { address, .. }
                | Fast3DCommandKind::IndexedVertex { address, .. }
                    if !self.banks.is_loaded((address >> 24) as u8, self.area)
                        || !self
                            .banks
                            .is_mapped_ram((address >> 24) as u8, address & 0xFF_FFFF) =>
                {
                    Some(Fast3DEnd::MissingVertexSegment)
                }
                _ => None,
            };
            if let Some(end) = stop {
                let mut dl = self.list(seg, start, nodes, end);
                dl.stop = Some(Box::new(node));
                return dl;
            }
            match command.kind {
                Fast3DCommandKind::DisplayList { mode, address } => {
                    let (cs, co) = split_segmented(address);
                    node.call = Some(self.parse(cs, co, depth + 1));
                    nodes.push(node);
                    if mode == 1 {
                        return self.list(seg, start, nodes, Fast3DEnd::Branch);
                    }
                }
                Fast3DCommandKind::EndDisplayList => {
                    nodes.push(node);
                    return self.list(seg, start, nodes, Fast3DEnd::EndDisplayList);
                }
                _ => nodes.push(node),
            }
            off = off.wrapping_add(8);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TextureWrap {
    Repeat,
    MirroredRepeat,
    ClampToEdge,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TextureFilter {
    Point,
    #[default]
    Linear,
}

impl TextureWrap {
    pub fn gl_enum(self) -> u32 {
        match self {
            Self::Repeat => 0x2901,
            Self::MirroredRepeat => 0x8370,
            Self::ClampToEdge => 0x812F,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelTexture {
    pub address: u32,
    pub format: Option<u8>,
    pub width: u32,
    pub height: u32,
    pub stored: [u32; 2],
    pub tile: [u32; 2],
    pub is_partial: bool,
    pub is_mirrored: [bool; 2],
    pub rgba: Arc<[u8]>,
    pub wrap_s: TextureWrap,
    pub wrap_t: TextureWrap,
    #[serde(default)]
    pub filter: TextureFilter,
}

impl ModelTexture {
    pub fn texture_format(&self) -> Option<TextureFormat> {
        self.format.map(TextureFormat::from_byte)
    }

    fn blank() -> Self {
        Self {
            address: 0,
            format: None,
            width: 1,
            height: 1,
            stored: [1, 1],
            tile: [1, 1],
            is_partial: false,
            is_mirrored: [false; 2],
            rgba: [0xFF; 4].into(),
            wrap_s: TextureWrap::Repeat,
            wrap_t: TextureWrap::Repeat,
            filter: TextureFilter::Linear,
        }
    }
}

/// Its coordinates in texels are those of the first texture times `scale` plus `offset`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SecondTexture {
    pub texture: ModelTexture,
    pub scale: [f32; 2],
    pub offset: [f32; 2],
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Light {
    pub color: [u8; 3],
    pub direction: [i8; 3],
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LightSet {
    pub ambient: [u8; 3],
    pub lights: Vec<Light>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mesh {
    pub texture: ModelTexture,
    #[serde(default)]
    pub second_texture: Option<SecondTexture>,
    #[serde(default)]
    pub combined: Option<CombinedMaterial>,
    pub positions: Vec<[f32; 3]>,
    pub tex_coords: Vec<[f32; 2]>,
    pub colors: Vec<[f32; 4]>,
    /// Empty in unlit meshes.
    #[serde(default)]
    pub normals: Vec<[i8; 3]>,
    #[serde(default)]
    pub lights: Option<LightSet>,
    pub indices: Vec<u32>,
    pub triangle_layers: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fog {
    pub color: [u8; 3],
    pub rom_locations: Vec<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Fast3DModel {
    pub meshes: Vec<Mesh>,
    pub triangle_count: usize,
    pub fog: Option<Fog>,
}

impl Fast3DModel {
    pub fn textures(&self) -> impl Iterator<Item = &ModelTexture> {
        self.meshes
            .iter()
            .flat_map(|m| {
                std::iter::once(&m.texture).chain(m.second_texture.as_ref().map(|s| &s.texture))
            })
            .filter(|t| t.address != 0)
    }

    pub fn meshes_for_layer(&self, layer: u8) -> impl Iterator<Item = (&Mesh, Vec<u32>)> {
        self.meshes.iter().filter_map(move |m| {
            let idx: Vec<u32> = m
                .indices
                .as_chunks::<3>()
                .0
                .iter()
                .zip(&m.triangle_layers)
                .filter(|(_, l)| **l == layer)
                .flat_map(|(t, _)| t.iter().copied())
                .collect();
            (!idx.is_empty()).then_some((m, idx))
        })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct RawVertex {
    x: i16,
    y: i16,
    z: i16,
    f: i16,
    u: i16,
    v: i16,
    r: u8,
    g: u8,
    b: u8,
    a: u8,
}

#[derive(Debug, Clone, PartialEq)]
struct Lights {
    slots: [Light; MAX_LIGHTS + 1],
    count: usize,
    is_loaded: bool,
}

impl Default for Lights {
    fn default() -> Self {
        Self {
            slots: [Light::default(); MAX_LIGHTS + 1],
            count: 1,
            is_loaded: false,
        }
    }
}

impl Lights {
    fn new(microcode: Microcode) -> Self {
        let mut lights = Self::default();
        if microcode != Microcode::Fast3D {
            lights.slots[0] = HACKERSM64_LIGHT;
            lights.slots[1].color = HACKERSM64_AMBIENT;
            lights.is_loaded = true;
        }
        lights
    }

    fn load(&mut self, stride: usize, start: usize, data: &[u8]) {
        self.is_loaded |= start == 0;
        for (at, byte) in (start..).zip(data) {
            let Some(light) = self.slots.get_mut(at / stride) else {
                return;
            };
            match at % stride {
                i @ 0..3 => light.color[i] = *byte,
                i @ LIGHT_DIRECTION_OFFSET..11 => {
                    light.direction[i - LIGHT_DIRECTION_OFFSET] = *byte as i8;
                }
                _ => {}
            }
        }
    }

    fn set(&self) -> LightSet {
        LightSet {
            ambient: self.slots[self.count].color,
            lights: self.slots[..self.count].to_vec(),
        }
    }
}

#[derive(Debug, Clone)]
struct TempMaterial {
    lights: Lights,
    geometry_mode: u32,
    tex_scale: [f32; 2],
    combiner: CombinerState,
    image: Image,
    tmem: Tmem,
    tiles: [Tile; TILES],
    first_tile: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct SecondKey {
    texture: TextureKey,
    scale: [f32; 2],
    offset: [f32; 2],
}

#[derive(Debug, Clone, Default, PartialEq)]
struct MeshKey {
    texture: Option<TextureKey>,
    second: Option<SecondKey>,
    combined: Option<CombinedMaterial>,
    lights: Option<LightSet>,
    filter: TextureFilter,
}

impl TempMaterial {
    fn new(microcode: Microcode) -> Self {
        let mut material = Self::default();
        material.combiner.is_legacy = microcode == Microcode::Fast3D;
        material.geometry_mode |= microcode.smooth_bit();
        material.lights = Lights::new(microcode);
        material
    }

    fn change_geometry_mode(&mut self, microcode: Microcode, keep: u32, set: u32) {
        self.geometry_mode = (self.geometry_mode & keep) | set;
        self.combiner
            .change_culling(microcode.culled_face_bits(), keep, set);
    }

    fn tile(&self) -> &Tile {
        &self.tiles[self.first_tile]
    }

    fn second_tile(&self) -> &Tile {
        &self.tiles[(self.first_tile + 1) % TILES]
    }

    fn texture_key(&self, tile: &Tile) -> Option<TextureKey> {
        self.tmem.key(tile, self.combiner.has_ia_palette())
    }

    fn second_key(&self) -> Option<SecondKey> {
        let (first, second) = (self.tile(), self.second_tile());
        let (from, to) = (first.coordinate_scale(), second.coordinate_scale());
        let scale = [0, 1].map(|i| to[i] / from[i]);
        let (start, end) = (first.coordinate_offset(), second.coordinate_offset());
        Some(SecondKey {
            texture: self.texture_key(second)?,
            scale,
            offset: [0, 1].map(|i| (start[i] * scale[i] - end[i]) / UV_UNITS_PER_TEXEL),
        })
    }

    fn light_set(&self) -> Option<LightSet> {
        let is_lit = self.geometry_mode & G_LIGHTING != 0 && self.lights.is_loaded;
        is_lit.then(|| self.lights.set())
    }

    fn key(&self) -> MeshKey {
        let is_textured = self.image.address != 0;
        let uses = |inputs: &[CombinerInput]| is_textured && self.combiner.uses(inputs);
        let uses_second = uses(&[CombinerInput::Texel1, CombinerInput::Texel1Alpha]);
        let uses_first = uses(&[CombinerInput::Texel0, CombinerInput::Texel0Alpha]);
        let texture = (uses_first || uses_second)
            .then(|| self.texture_key(self.tile()))
            .flatten();
        MeshKey {
            texture,
            second: uses_second.then(|| self.second_key()).flatten(),
            combined: self.combiner.material(),
            lights: self.light_set(),
            filter: texture.map_or_else(TextureFilter::default, |_| self.combiner.filter()),
        }
    }

    fn texture(&self, tile: &Tile) -> Option<ModelTexture> {
        let texture = self.tmem.texture(tile, self.combiner.has_ia_palette())?;
        Some(ModelTexture {
            address: texture.address,
            format: Some(texture.format),
            width: texture.size[0] as u32,
            height: texture.size[1] as u32,
            stored: texture.stored_size.map(|v| v as u32),
            tile: texture.tile_size.map(u32::from),
            is_partial: texture.is_partial,
            is_mirrored: texture.is_mirrored,
            rgba: texture.rgba.into(),
            wrap_s: texture.wrap[0],
            wrap_t: texture.wrap[1],
            filter: self.combiner.filter(),
        })
    }
}

impl Default for TempMaterial {
    fn default() -> Self {
        Self {
            lights: Lights::default(),
            geometry_mode: 0x22205,
            tex_scale: [1.0, 1.0],
            combiner: CombinerState::default(),
            image: Image::default(),
            tmem: Tmem::default(),
            tiles: [Tile::default(); TILES],
            first_tile: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Fast3DState {
    material: TempMaterial,
    vertices: [RawVertex; F3DEX3_VERTEX_LIMIT],
    snake: [u8; 3],
    loaded: u64,
    uses_previous_vertices: bool,
}

impl Default for Fast3DState {
    fn default() -> Self {
        Self {
            material: TempMaterial::default(),
            vertices: [RawVertex::default(); F3DEX3_VERTEX_LIMIT],
            snake: [0; 3],
            loaded: 0,
            uses_previous_vertices: false,
        }
    }
}

impl Fast3DState {
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn for_model(banks: Segments) -> Self {
        Self {
            material: TempMaterial::new(banks.microcode()),
            ..Self::default()
        }
    }

    fn set_vertices(&mut self, vertices: &[[u8; VERTEX_SIZE]]) {
        for (slot, bytes) in vertices.iter().enumerate() {
            self.vertices[slot] = RawVertex::parse(*bytes);
            self.loaded |= 1 << slot;
        }
    }

    fn keep_vertices_of(&mut self, later: &Self) {
        for (i, vertex) in later.vertices.iter().enumerate() {
            if later.loaded >> i & 1 != 0 {
                self.vertices[i] = *vertex;
            }
        }
    }
}

const _: () = assert!(F3DEX3_VERTEX_LIMIT <= u64::BITS as usize);

#[derive(Debug, Clone, Default)]
struct TempMesh {
    key: MeshKey,
    second_texture: Option<SecondTexture>,
    positions: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    colors: Vec<[f32; 4]>,
    normals: Vec<[i8; 3]>,
    layers: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct ModelBuilder {
    pub offset: [f32; 3],
    pub scale: f32,
    pub transform: Option<Transform>,
    pub layer: u8,
    processing_texture: bool,
    current_material: Option<usize>,
    triangle_count: usize,
    textures: Vec<ModelTexture>,
    meshes: Vec<TempMesh>,
    fog: Option<Fog>,
    combined: Option<(CombinerState, Option<CombinedMaterial>)>,
    parsed: HashMap<(u32, Option<u8>), Arc<DisplayList>>,
}

impl Default for ModelBuilder {
    fn default() -> Self {
        Self {
            offset: [0.0; 3],
            scale: 1.0,
            transform: None,
            layer: DEFAULT_LAYER,
            processing_texture: false,
            current_material: None,
            triangle_count: 0,
            textures: Vec::new(),
            meshes: Vec::new(),
            fog: None,
            combined: None,
            parsed: HashMap::new(),
        }
    }
}

fn invalid(msg: String) -> Quad64CoreError {
    Quad64CoreError::InvalidData(msg)
}

type VertexKey = ([u32; 9], [i8; 3]);

fn vertex_key(
    [x, y, z]: [f32; 3],
    [u, v]: [f32; 2],
    [r, g, b, a]: [f32; 4],
    normal: [i8; 3],
) -> VertexKey {
    let bits = [x, y, z, u, v, r, g, b, a].map(|f| (f + 0.0).to_bits());
    (bits, normal)
}

impl ModelBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn triangle_count(&self) -> usize {
        self.triangle_count
    }

    pub fn add_display_list(
        &mut self,
        banks: Segments,
        state: &mut Fast3DState,
        dl: &DisplayList,
    ) -> Result<()> {
        for node in &dl.nodes {
            self.command(banks, state, node, dl.area)?;
        }
        if dl.end == Fast3DEnd::MissingVertexSegment {
            self.select_mesh(&state.material);
        }
        Ok(())
    }

    fn add_with_material(
        &mut self,
        banks: Segments,
        state: &mut Fast3DState,
        material: &DisplayList,
        dl: &DisplayList,
    ) -> Result<()> {
        let previous = state.material.clone();
        state.material.image = Image::default();
        self.processing_texture = true;
        let result = self
            .add_display_list(banks, state, material)
            .and_then(|()| self.add_display_list(banks, state, dl));
        state.material = previous;
        self.processing_texture = true;
        result
    }

    fn command(
        &mut self,
        banks: Segments,
        st: &mut Fast3DState,
        node: &Fast3DNode,
        area: Option<u8>,
    ) -> Result<()> {
        use Fast3DCommandKind::*;
        let cmd = &node.command;
        let raw = cmd.raw();
        match cmd.kind {
            MoveMem { .. } | MoveMemOffset { .. } => {
                self.processing_texture = true;
                self.load_lights(banks, st, cmd.kind, area)?;
            }
            MoveWord {
                offset,
                index: F3DEX2_LIGHT_COLOR,
                data,
            } if banks.microcode() != Microcode::Fast3D => {
                self.processing_texture = true;
                let stride = banks.microcode().light_stride();
                if usize::from(offset) % stride == 0 {
                    let [color @ .., _] = data.to_be_bytes();
                    let lights = &mut st.material.lights;
                    lights.load(stride, usize::from(offset), &color);
                }
            }
            MoveWord {
                offset: 0,
                index: NUM_LIGHTS,
                data,
            } => {
                self.processing_texture = true;
                st.material.lights.count = banks.microcode().light_count(data);
            }
            Vertex {
                length, address, ..
            } => {
                load_vertices(banks, st, 0, length as usize / 0x10, address, area)?;
            }
            IndexedVertex {
                count,
                first,
                address,
            } => {
                load_vertices(banks, st, first as usize, count as usize, address, area)?;
            }
            GeometryMode { keep, set } => {
                self.change_geometry_mode(banks, st, keep, set);
            }
            DisplayList { .. } => {
                if let Some(child) = &node.call {
                    self.add_display_list(banks, st, child)?;
                }
            }
            ClearGeometryMode { mode } => {
                self.change_geometry_mode(banks, st, !mode, 0);
            }
            SetGeometryMode { mode } => {
                self.change_geometry_mode(banks, st, !0, mode);
            }
            Texture {
                scale_s, scale_t, ..
            } => {
                self.processing_texture = true;
                let m = &mut st.material;
                m.first_tile = usize::from(raw[2]) % TILES;
                if raw[3] == 0 {
                    m.combiner.turn_texture_off();
                }
                if m.geometry_mode & G_TEXTURE_GEN == 0 {
                    let s = |v: u16| {
                        if v != 0xFFFF { v as f32 / 65536.0 } else { 1.0 }
                    };
                    m.tex_scale = [s(scale_s), s(scale_t)];
                }
            }
            Triangle1 { .. } | IndexedTriangles { .. } => {
                self.select_mesh(&st.material);
                let flat_corner = match banks.microcode() {
                    Microcode::Fast3D => usize::from(raw[4]).min(2),
                    _ => 0,
                };
                let triangles = [cmd.triangle_indices(), cmd.second_triangle_indices()];
                for indices in triangles.into_iter().flatten() {
                    self.triangle(banks, st, indices, flat_corner)?;
                }
            }
            TriangleSnake { first, turns } => {
                self.select_mesh(&st.material);
                let [i1, i2, i3] = first;
                st.snake = [i2, i1, 0];
                self.snake(banks, st, &[i3 | SNAKE_LEFT])?;
                if i3 & SNAKE_LAST == 0 {
                    self.snake(banks, st, &turns)?;
                }
            }
            ContinueSnake { turns } => self.snake(banks, st, &turns)?,
            LoadTlut { tile, colors } => {
                self.processing_texture = true;
                if colors > PALETTE_COLORS {
                    return Err(invalid(format!(
                        "G_LOADTLUT loads {colors} colors (max {PALETTE_COLORS})"
                    )));
                }
                let m = &mut st.material;
                let (seg, off) = split_segmented(m.image.address);
                let data = banks
                    .data(seg, area)
                    .ok_or(Quad64CoreError::UnmappedSegment { segment: seg })?;
                let (offset, len) = (off as usize, usize::from(colors) * 2);
                let colors = data
                    .get(offset..offset + len)
                    .ok_or(Quad64CoreError::OutOfBounds { offset, len })?;
                m.tmem.load_palette(
                    &m.tiles[usize::from(tile) % TILES],
                    m.image.address,
                    colors.as_chunks().0,
                );
            }
            SetTileSize {
                uls,
                ult,
                tile,
                lrs,
                lrt,
            } => {
                self.processing_texture = true;
                let tile = &mut st.material.tiles[usize::from(tile) % TILES];
                tile.set_size([uls, ult], [lrs, lrt]);
                if banks.microcode() == Microcode::Fast3D {
                    tile.shrink_masks_of_solid_colors([lrs, lrt]);
                }
            }
            SetTile {
                format,
                line_tmem,
                params,
            } => {
                self.processing_texture = true;
                st.material.tiles[usize::from(raw[4]) % TILES].set(format, line_tmem, params);
            }
            SetFogColor { rgba } => {
                let (seg, off) = split_segmented(node.seg_address);
                let loc = banks.segment_start(seg, area).wrapping_add(off);
                let fog = self.fog.get_or_insert_with(|| Fog {
                    color: [0; 3],
                    rom_locations: Vec::new(),
                });
                fog.color = [rgba[0], rgba[1], rgba[2]];
                fog.rom_locations.push(loc);
            }
            SetOtherModeH {
                shift,
                length,
                data,
            } => {
                let filter = st.material.combiner.filter();
                st.material.combiner.set_other_mode_h(shift, length, data);
                self.processing_texture |= filter != st.material.combiner.filter();
            }
            SetOtherModeL { shift, data, .. } => {
                st.material.combiner.set_other_mode_l(shift, data);
            }
            RdpSetOtherMode { w0, w1 } => {
                let filter = st.material.combiner.filter();
                st.material.combiner.set_other_modes(w0, w1);
                self.processing_texture |= filter != st.material.combiner.filter();
            }
            SetEnvColor { rgba } => st.material.combiner.environment = rgba,
            SetPrimColor {
                lod_fraction, rgba, ..
            } => {
                st.material.combiner.primitive = rgba;
                st.material.combiner.primitive_lod = lod_fraction;
            }
            SetCombine { mux } => {
                self.processing_texture = true;
                st.material.combiner.mux = Some(mux);
            }
            SetTextureImage {
                format,
                width,
                address,
            } => {
                self.processing_texture = true;
                st.material.image = Image {
                    address,
                    format,
                    width: usize::from(width) + 1,
                };
            }
            LoadBlock {
                uls,
                ult,
                tile,
                texels,
                dxt,
            } => {
                self.processing_texture = true;
                let m = &mut st.material;
                let data = image_data(banks, &m.image, area);
                let tile = &m.tiles[usize::from(tile) % TILES];
                m.tmem
                    .load_block(tile, &m.image, data, [uls, ult], texels, dxt);
            }
            LoadTile {
                uls,
                ult,
                tile,
                lrs,
                lrt,
            } => {
                self.processing_texture = true;
                let m = &mut st.material;
                let data = image_data(banks, &m.image, area);
                let tile = &m.tiles[usize::from(tile) % TILES];
                m.tmem
                    .load_tile(tile, &m.image, data, [uls, ult], [lrs, lrt]);
            }
            _ => {}
        }
        Ok(())
    }

    fn snake(&mut self, banks: Segments, st: &mut Fast3DState, turns: &[u8]) -> Result<()> {
        for &turn in turns {
            let [a, b, c] = st.snake;
            st.snake = if turn & SNAKE_LEFT != 0 {
                [turn, b, a]
            } else {
                [turn, a, c]
            };
            let indices = st.snake.map(|i| (i & !SNAKE_LAST) as usize / 2);
            self.triangle(banks, st, indices, 0)?;
            if turn & SNAKE_LAST != 0 {
                break;
            }
        }
        Ok(())
    }

    fn change_geometry_mode(&mut self, banks: Segments, st: &mut Fast3DState, keep: u32, set: u32) {
        let before = st.material.geometry_mode;
        st.material
            .change_geometry_mode(banks.microcode(), keep, set);
        self.processing_texture |= (before ^ st.material.geometry_mode) & G_LIGHTING != 0;
    }

    fn load_lights(
        &mut self,
        banks: Segments,
        st: &mut Fast3DState,
        kind: Fast3DCommandKind,
        area: Option<u8>,
    ) -> Result<()> {
        use Fast3DCommandKind::*;
        let stride = banks.microcode().light_stride();
        let (start, size, address) = match kind {
            MoveMem {
                index,
                size,
                address,
            } => {
                let slot = index.checked_sub(FAST3D_LIGHT_1).filter(|i| i % 2 == 0);
                (
                    slot.map(|i| usize::from(i / 2) * stride),
                    size.min(0x10),
                    address,
                )
            }
            MoveMemOffset {
                index: F3DEX2_LIGHT,
                offset,
                size,
                address,
            } => {
                let first = banks.microcode().light_1_offset();
                let start = first.and_then(|first| offset.checked_sub(first));
                (start.map(usize::from), size, address)
            }
            _ => return Ok(()),
        };
        let Some(start) = start else { return Ok(()) };
        let (segment, offset) = split_segmented(address);
        let Some(data) = banks.data(segment, area) else {
            return if start == 0 {
                Err(Quad64CoreError::UnmappedSegment { segment })
            } else {
                Ok(())
            };
        };
        let stored = data.get(offset as usize..).unwrap_or_default();
        let mut light: Vec<u8> = stored.iter().copied().take(size.into()).collect();
        light.resize(size.into(), 0);
        st.material.lights.load(stride, start, &light);
        Ok(())
    }

    fn turned_normal(&self, normal: [i8; 3]) -> [i8; 3] {
        let Some(transform) = &self.transform else {
            return normal;
        };
        let length = |v: [f32; 3]| v.iter().map(|c| c * c).sum::<f32>().sqrt();
        let normal = normal.map(f32::from);
        let turned = transform.rotate(normal);
        let factor = length(normal) / length(turned).max(f32::MIN_POSITIVE);
        turned.map(|c| (c * factor).round() as i8)
    }

    fn triangle(
        &mut self,
        banks: Segments,
        st: &mut Fast3DState,
        idx: [usize; 3],
        flat_corner: usize,
    ) -> Result<()> {
        let limit = banks.microcode().vertex_limit();
        self.triangle_count += 1;
        let mut verts = [RawVertex::default(); 3];
        for (slot, i) in verts.iter_mut().zip(idx) {
            *slot = *st.vertices[..limit]
                .get(i)
                .ok_or_else(|| invalid(format!("triangle vertex index {i} out of range")))?;
            st.uses_previous_vertices |= st.loaded >> i & 1 == 0;
        }
        let m = &st.material;
        if m.geometry_mode & banks.microcode().smooth_bit() == 0 {
            let RawVertex { r, g, b, .. } = verts[flat_corner];
            verts = verts.map(|v| RawVertex { r, g, b, ..v });
        }
        let is_lit = m.geometry_mode & G_LIGHTING != 0;
        let (uv_scale, uv_offset) = (m.tile().coordinate_scale(), m.tile().coordinate_offset());
        let is_combined = self
            .current_material
            .is_some_and(|i| self.meshes[i].key.combined.is_some());
        for v in verts {
            let pos = [v.x as f32, v.y as f32, v.z as f32];
            let uv = [v.u, v.v];
            let uv = [0, 1].map(|i| uv[i] as f32 * m.tex_scale[i] * uv_scale[i] - uv_offset[i]);
            let [r, g, b, _] = if is_lit {
                [1.0; 4]
            } else {
                [
                    v.r as f32 / 255.0,
                    v.g as f32 / 255.0,
                    v.b as f32 / 255.0,
                    1.0,
                ]
            };
            let alpha = if is_combined && m.geometry_mode & G_FOG == 0 {
                v.a as f32 / 255.0
            } else {
                1.0
            };
            let normal = if is_lit {
                self.turned_normal([v.r, v.g, v.b].map(|c| c as i8))
            } else {
                [0; 3]
            };
            self.add_temp_vertex(pos, uv, [r, g, b, alpha], normal);
        }
        let layer = self.layer;
        if let Some(i) = self.current_material {
            self.meshes[i].layers.push(layer);
        }
        Ok(())
    }

    fn add_temp_vertex(&mut self, pos: [f32; 3], uv: [f32; 2], color: [f32; 4], normal: [i8; 3]) {
        let mut p = [
            pos[0] + self.offset[0],
            pos[1] + self.offset[1],
            pos[2] + self.offset[2],
        ];
        if self.scale != 1.0 {
            p = p.map(|c| c * self.scale);
        }
        if let Some(transform) = &self.transform {
            p = transform.apply(pos);
        }
        let i = match self.current_material {
            Some(i) => i,
            None => self.add_mesh(ModelTexture::blank(), TempMesh::default()),
        };
        let m = &mut self.meshes[i];
        m.positions.push(p);
        m.uvs.push(uv);
        m.colors.push(color);
        m.normals.push(normal);
    }

    fn add_mesh(&mut self, texture: ModelTexture, mesh: TempMesh) -> usize {
        let i = self.textures.len();
        self.current_material = Some(i);
        self.textures.push(texture);
        self.meshes.push(mesh);
        i
    }

    fn material_of(&mut self, combiner: &CombinerState) -> Option<CombinedMaterial> {
        match &self.combined {
            Some((known, material)) if known == combiner => *material,
            _ => {
                let material = combiner.material();
                self.combined = Some((*combiner, material));
                material
            }
        }
    }

    fn select_mesh(&mut self, m: &TempMaterial) {
        let current = self
            .current_material
            .and_then(|i| self.meshes[i].key.combined);
        if !self.processing_texture && self.material_of(&m.combiner) == current {
            return;
        }
        self.processing_texture = false;
        let key = m.key();
        if let Some(found) = self.meshes.iter().position(|mesh| mesh.key == key) {
            self.current_material = Some(found);
            return;
        }
        let texture = key.texture.and_then(|_| m.texture(m.tile()));
        let second_texture = key.second.and_then(|second| {
            Some(SecondTexture {
                texture: m.texture(m.second_tile())?,
                scale: second.scale,
                offset: second.offset,
            })
        });
        self.add_mesh(
            texture.unwrap_or_else(ModelTexture::blank),
            TempMesh {
                key,
                second_texture,
                ..TempMesh::default()
            },
        );
    }

    pub(crate) fn expect_other_material(&mut self) {
        self.processing_texture = true;
    }

    fn parsed(&mut self, banks: Segments, address: u32, area: Option<u8>) -> Arc<DisplayList> {
        self.parsed
            .entry((address, area))
            .or_insert_with(|| Arc::new(parse_display_list(banks, address, area)))
            .clone()
    }

    pub(crate) fn add_geo_display_list(
        &mut self,
        banks: Segments,
        state: &mut Fast3DState,
        list: &GeoDisplayList,
        area: Option<u8>,
    ) -> (Vec<Arc<DisplayList>>, Result<()>) {
        self.layer = list.layer;
        state
            .material
            .combiner
            .start_layer(list.layer, banks.layer_modes());
        if let Some(surface) = &list.moving {
            return self.add_moving_surface(banks, state, surface, area);
        }
        let parsed = self.parsed(banks, list.address, area);
        let material = list
            .material
            .or_else(|| banks.layer_material(list.layer, &parsed))
            .map(|address| self.parsed(banks, address, area));
        match material {
            Some(material) => {
                let res = self.add_with_material(banks, state, &material, &parsed);
                (vec![material, parsed], res)
            }
            None => {
                let res = self.add_display_list(banks, state, &parsed);
                (vec![parsed], res)
            }
        }
    }

    fn add_moving_surface(
        &mut self,
        banks: Segments,
        state: &mut Fast3DState,
        surface: &MovingSurface,
        area: Option<u8>,
    ) -> (Vec<Arc<DisplayList>>, Result<()>) {
        let lists = surface.lists(banks, area);
        let Some((lists, vertices)) = lists.zip(surface.vertex_data(banks, area)) else {
            return (Vec::new(), Ok(()));
        };
        let [start, triangles, end] = &lists;
        let texture = load_texture(banks, surface.texture, TileFormat::Rgba16);
        let mut result = self
            .add_display_list(banks, state, start)
            .and_then(|()| self.add_display_list(banks, state, &texture));
        state.set_vertices(&vertices);
        for list in [triangles, end] {
            result = result.and_then(|()| self.add_display_list(banks, state, list));
        }
        (lists.map(Arc::new).into(), result)
    }

    pub(crate) fn add_quad(
        &mut self,
        banks: Segments,
        state: &mut Fast3DState,
        layer: u8,
        materials: [&DisplayList; 2],
        vertices: &[[u8; VERTEX_SIZE]; 4],
    ) -> Result<()> {
        self.layer = layer;
        self.expect_other_material();
        state
            .material
            .combiner
            .start_layer(layer, banks.layer_modes());
        for material in materials {
            self.add_display_list(banks, state, material)?;
        }
        state.set_vertices(vertices);
        self.select_mesh(&state.material);
        self.triangle(banks, state, [0, 1, 2], 0)?;
        self.triangle(banks, state, [0, 2, 3], 0)
    }

    pub fn build(self) -> Fast3DModel {
        let meshes = self
            .textures
            .into_par_iter()
            .zip(self.meshes)
            .map(|(texture, temp)| build_mesh(texture, temp))
            .collect();
        Fast3DModel {
            meshes,
            triangle_count: self.triangle_count,
            fog: self.fog,
        }
    }
}

fn image_data<'a>(banks: Segments<'a>, image: &Image, area: Option<u8>) -> &'a [u8] {
    let (segment, offset) = split_segmented(image.address);
    banks
        .data(segment, area)
        .and_then(|data| data.get(offset as usize..))
        .unwrap_or_default()
}

impl RawVertex {
    fn parse(bytes: [u8; VERTEX_SIZE]) -> Self {
        let half = |at: usize| i16::from_be_bytes([bytes[at], bytes[at + 1]]);
        Self {
            x: half(0),
            y: half(2),
            z: half(4),
            f: i16::from_be_bytes([bytes[9], bytes[7]]),
            u: half(8),
            v: half(10),
            r: bytes[12],
            g: bytes[13],
            b: bytes[14],
            a: bytes[15],
        }
    }
}

fn load_vertices(
    banks: Segments,
    st: &mut Fast3DState,
    first: usize,
    amount: usize,
    address: u32,
    area: Option<u8>,
) -> Result<()> {
    let limit = banks.microcode().vertex_limit();
    let (seg, off) = split_segmented(address);
    let data = banks
        .data(seg, area)
        .ok_or(Quad64CoreError::UnmappedSegment { segment: seg })?;
    let stored = data.get(off as usize..).unwrap_or_default();
    let is_mapped = !stored.is_empty();
    for i in 0..amount {
        let slot = first + i;
        let vert = st.vertices[..limit]
            .get_mut(slot)
            .ok_or_else(|| invalid(format!("F3D_VTX loads {amount} vertices (max {limit})")))?;
        let bytes = match stored.get(i * VERTEX_SIZE..).and_then(|v| v.first_chunk()) {
            Some(bytes) => *bytes,
            None if !is_mapped => [0; VERTEX_SIZE],
            None => {
                return Err(Quad64CoreError::OutOfBounds {
                    offset: stored.len(),
                    len: 1,
                });
            }
        };
        *vert = RawVertex::parse(bytes);
        st.loaded |= 1 << slot;
    }
    Ok(())
}

fn build_mesh(texture: ModelTexture, temp: TempMesh) -> Mesh {
    let sx = texture.width as f32 * UV_UNITS_PER_TEXEL;
    let sy = texture.height as f32 * UV_UNITS_PER_TEXEL;
    let mut seen: HashMap<VertexKey, u32> = HashMap::with_capacity(temp.positions.len() / 2);
    let mut mesh = Mesh {
        texture,
        second_texture: temp.second_texture,
        combined: temp.key.combined,
        positions: Vec::new(),
        tex_coords: Vec::new(),
        colors: Vec::new(),
        normals: Vec::new(),
        lights: temp.key.lights,
        indices: Vec::with_capacity(temp.positions.len()),
        triangle_layers: temp.layers,
    };
    let vertices = temp.positions.iter().zip(&temp.uvs);
    for ((p, uv), (c, n)) in vertices.zip(temp.colors.iter().zip(&temp.normals)) {
        if let Some(&i) = seen.get(&vertex_key(*p, *uv, *c, *n)) {
            mesh.indices.push(i);
            continue;
        }
        let norm = [uv[0] / sx, uv[1] / sy];
        let i = mesh.positions.len() as u32;
        mesh.positions.push(*p);
        mesh.tex_coords.push(norm);
        mesh.colors.push(*c);
        if mesh.lights.is_some() {
            mesh.normals.push(*n);
        }
        mesh.indices.push(i);
        seen.entry(vertex_key(*p, norm, *c, *n)).or_insert(i);
    }
    mesh.positions.shrink_to_fit();
    mesh.tex_coords.shrink_to_fit();
    mesh.colors.shrink_to_fit();
    mesh.normals.shrink_to_fit();
    mesh.triangle_layers.shrink_to_fit();
    mesh
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelDisplayList {
    pub layer: u8,
    pub offset: [i32; 3],
    pub scale: u32,
    #[serde(default)]
    pub transform: Option<Transform>,
    pub display_list: Arc<DisplayList>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModelSource {
    Area(u8),
    GeoModel(u16),
    DisplayListModel(u16),
}

/// Areas with the same visuals share them, so the area of a layout or display list can be another one than `area`.
/// Everything in them is moved by `offset`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LevelModel {
    pub source: ModelSource,
    pub entry: u32,
    pub area: Option<u8>,
    #[serde(default)]
    pub offset: [f32; 3],
    pub geo_layout: Option<Arc<GeoLayout>>,
    pub display_lists: Arc<Vec<ModelDisplayList>>,
    pub model: Arc<Fast3DModel>,
    pub error: Option<String>,
}

impl LevelModel {
    pub fn texture_references(&self) -> Vec<TextureReference> {
        self.display_lists
            .iter()
            .flat_map(|d| d.display_list.texture_references())
            .collect()
    }
}

pub fn build_geo_model(
    banks: Segments,
    state: &mut Fast3DState,
    layout: &GeoLayout,
) -> (Fast3DModel, Vec<ModelDisplayList>, Option<Quad64CoreError>) {
    let mut builder = ModelBuilder::new();
    state.material = TempMaterial::new(banks.microcode());
    let mut lists = Vec::new();
    let mut err = None;
    let mut drawn: Vec<_> = layout
        .display_lists
        .iter()
        .filter(|d| d.first_use)
        .enumerate()
        .collect();
    drawn.sort_by_key(|(_, d)| d.layer);
    for (place, d) in drawn {
        builder.offset = d.offset.map(|c| c as f32);
        builder.scale = d.scale_factor();
        builder.transform = d.transform;
        let (parsed, res) = builder.add_geo_display_list(banks, state, d, layout.area);
        let entry = |display_list| ModelDisplayList {
            layer: d.layer,
            offset: d.offset,
            scale: d.scale,
            transform: d.transform,
            display_list,
        };
        lists.extend(parsed.into_iter().map(|list| (place, entry(list))));
        if let Err(e) = res {
            err = Some(e);
            break;
        }
    }
    lists.sort_by_key(|(place, _)| *place);
    let lists = lists.into_iter().map(|(_, list)| list).collect();
    (builder.build(), lists, err)
}

pub fn build_display_list_model(
    banks: Segments,
    state: &mut Fast3DState,
    address: u32,
    layer: u8,
    area: Option<u8>,
) -> (Fast3DModel, ModelDisplayList, Option<Quad64CoreError>) {
    let mut builder = ModelBuilder::new();
    builder.layer = layer;
    state.material = TempMaterial::new(banks.microcode());
    state
        .material
        .combiner
        .start_layer(layer, banks.layer_modes());
    let dl = parse_display_list(banks, address, area);
    let err = builder.add_display_list(banks, state, &dl).err();
    (
        builder.build(),
        ModelDisplayList {
            layer,
            offset: [0; 3],
            scale: 0x10000,
            transform: None,
            display_list: dl.into(),
        },
        err,
    )
}

pub fn parse_level_models(
    rom: &[u8],
    banks: &mut SegmentBanks,
    level_id: u16,
) -> Result<Vec<LevelModel>> {
    let mut scratch = banks.clone();
    let (segment, offset) = split_segmented(banks.script_entry());
    let script = parse_level_script_with(rom, &mut scratch, level_id, segment, offset)?;
    let built = parse_script_models(rom, banks, &script, scratch.with_rom(rom), &[])?;
    let owned = |b: BuiltModel| Arc::try_unwrap(b.model).unwrap_or_else(|m| (*m).clone());
    Ok(built.into_iter().map(owned).collect())
}

/// A model with all it was built from, to use it again in the next level.
#[derive(Debug, Clone)]
pub(crate) struct BuiltModel {
    pub model: Arc<LevelModel>,
    layer: u8,
    context: LevelContext,
    reads: Vec<(u8, [Option<SegmentBank>; 2])>,
    state: Box<Fast3DState>,
}

impl BuiltModel {
    pub fn is_from(&self, edited: &Range<usize>) -> bool {
        let mut banks = self.reads.iter().flat_map(|(_, banks)| banks).flatten();
        banks.any(|bank| bank.is_in_rom(edited))
    }
}

/// `loaded` are the banks after the whole script.
pub(crate) fn parse_script_models(
    rom: &[u8],
    banks: &mut SegmentBanks,
    script: &LevelScript,
    loaded: Segments,
    known: &[BuiltModel],
) -> Result<Vec<BuiltModel>> {
    banks.set_level_context(LevelContext::find(loaded, script));
    let mut replay = Replay {
        rom,
        banks,
        snapshot: None,
        requests: Vec::new(),
    };
    let data = replay.banks.bank(0x15, None).cloned();
    let replayed = replay.frame(&script.nodes, data);
    let requests = replay.requests;
    let mut distinct: Vec<&ModelRequest> = Vec::new();
    let mut layouts = HashMap::new();
    let mut places = Vec::with_capacity(requests.len());
    for request in &requests {
        let shared = distinct.iter().enumerate().find_map(|(place, other)| {
            let offset = request.offset_from(other, rom, &mut layouts)?;
            Some((place, offset))
        });
        places.push(shared.unwrap_or_else(|| {
            distinct.push(request);
            (distinct.len() - 1, [0.0; 3])
        }));
    }
    let built: Vec<_> = distinct
        .par_iter()
        .with_max_len(1)
        .map(|request| {
            let reusable = known.iter().find(|built| request.gives(built));
            reusable.map_or_else(
                || request.build(rom, Fast3DState::new()),
                |built| Ok(built.clone()),
            )
        })
        .collect();
    let mut previous = Fast3DState::new();
    let mut models = Vec::with_capacity(requests.len());
    let built = built.into_iter().collect::<Result<Vec<_>>>()?;
    for (request, (place, offset)) in requests.iter().zip(places) {
        let mut built = built[place].clone();
        if built.model.source != request.source {
            built.model = Arc::new(LevelModel {
                source: request.source,
                area: request.area,
                offset: [0, 1, 2].map(|i| built.model.offset[i] + offset[i]),
                ..(*built.model).clone()
            });
        }
        if built.state.uses_previous_vertices {
            built.model = request.build(rom, previous.clone())?.model;
        }
        previous.keep_vertices_of(&built.state);
        models.push(built);
    }
    replayed?;
    Ok(models)
}

type LayoutKey = (*const SegmentBanks, u32, Option<u8>);

struct ModelRequest {
    banks: Arc<SegmentBanks>,
    source: ModelSource,
    entry: u32,
    layer: u8,
    area: Option<u8>,
}

impl ModelRequest {
    fn build(&self, rom: &[u8], mut state: Fast3DState) -> Result<BuiltModel> {
        let banks = self.banks.tracked();
        let model = self.build_from(banks.with_rom(rom), &mut state)?;
        Ok(BuiltModel {
            model: Arc::new(model),
            layer: self.layer,
            context: banks.level_context().clone(),
            reads: banks
                .segments_read()
                .map(|segment| (segment, self.banks_of(segment).map(|b| b.cloned())))
                .collect(),
            state: Box::new(state),
        })
    }

    /// How far the visuals of this area are from the same visuals of another one.
    fn offset_from(
        &self,
        other: &Self,
        rom: &[u8],
        layouts: &mut HashMap<LayoutKey, GeoLayout>,
    ) -> Option<[f32; 3]> {
        let (ModelSource::Area(area), ModelSource::Area(other_area)) = (self.source, other.source)
        else {
            return None;
        };
        let is_same = (self.entry, self.layer) == (other.entry, other.layer)
            && Arc::ptr_eq(&self.banks, &other.banks)
            && !self.banks.has_area_banks(area)
            && !self.banks.has_area_banks(other_area);
        if !is_same {
            return None;
        }
        let [offset, other_offset] = [area, other_area].map(|a| self.banks.render_offset(a));
        if offset == other_offset {
            return Some([0.0; 3]);
        }
        let keys = [self, other].map(|request| {
            let key = (Arc::as_ptr(&request.banks), request.entry, request.area);
            layouts.entry(key).or_insert_with(|| {
                parse_geo_layout_partial(request.banks.with_rom(rom), request.entry, request.area).0
            });
            key
        });
        layouts[&keys[0]].offset_from(&layouts[&keys[1]])
    }

    fn banks_of(&self, segment: u8) -> [Option<&SegmentBank>; 2] {
        [self.area, None].map(|area| self.banks.bank(segment, area))
    }

    fn gives(&self, built: &BuiltModel) -> bool {
        let model = &built.model;
        let is_same = |(now, then): (Option<&SegmentBank>, &Option<SegmentBank>)| match (now, then)
        {
            (Some(now), Some(then)) => now.is_same(then),
            (None, None) => true,
            _ => false,
        };
        (model.source, model.entry, model.area) == (self.source, self.entry, self.area)
            && built.layer == self.layer
            && !built.state.uses_previous_vertices
            && built.context == *self.banks.level_context()
            && built.reads.iter().all(|(segment, then)| {
                let now = self.banks_of(*segment);
                now.into_iter().zip(then).all(is_same)
            })
    }

    fn build_from(&self, banks: Segments, state: &mut Fast3DState) -> Result<LevelModel> {
        let mut out = LevelModel {
            source: self.source,
            entry: self.entry,
            area: self.area,
            offset: [0.0; 3],
            geo_layout: None,
            display_lists: Arc::default(),
            model: Arc::default(),
            error: None,
        };
        let is_area = matches!(self.source, ModelSource::Area(_));
        let (segment, _) = split_segmented(self.entry);
        if !is_area && !banks.is_loaded(segment, self.area) {
            return Ok(out);
        }
        if let ModelSource::DisplayListModel(_) = self.source {
            let (model, list, error) =
                build_display_list_model(banks, state, self.entry, self.layer, self.area);
            if let Some(e) = error {
                return Err(e);
            }
            out.model = model.into();
            out.display_lists = vec![list].into();
            return Ok(out);
        }
        let (layout, geo_error) = parse_geo_layout_partial(banks, self.entry, self.area);
        if is_area && let Some(e) = geo_error {
            return Err(e);
        }
        let (model, lists, list_error) = build_geo_model(banks, state, &layout);
        if is_area && let Some(e) = list_error {
            return Err(e);
        }
        out.model = model.into();
        out.display_lists = lists.into();
        out.error = list_error.or(geo_error).map(|e| e.to_string());
        out.geo_layout = Some(layout.into());
        Ok(out)
    }
}

struct Replay<'a> {
    rom: &'a [u8],
    banks: &'a mut SegmentBanks,
    snapshot: Option<Arc<SegmentBanks>>,
    requests: Vec<ModelRequest>,
}

fn read_u32(data: &[u8], o: usize) -> Option<u32> {
    data.get(o..o + 4)
        .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

impl Replay<'_> {
    fn load_raw(&mut self, segment: u8, start: u32, end: u32, area: Option<u8>) -> Result<()> {
        self.snapshot = None;
        self.banks.load_raw(self.rom, segment, start, end, area)
    }

    fn request(&mut self, source: ModelSource, entry: u32, layer: u8, area: Option<u8>) {
        let banks = self
            .snapshot
            .get_or_insert_with(|| Arc::new(self.banks.clone()))
            .clone();
        self.requests.push(ModelRequest {
            banks,
            source,
            entry,
            layer,
            area,
        });
    }

    fn frame(&mut self, nodes: &[LevelScriptNode], data: Option<SegmentBank>) -> Result<()> {
        let mut area: Option<u8> = None;
        for node in nodes {
            match &node.command.kind {
                CommandKind::Execute { load, .. }
                | CommandKind::ExitAndExecute { load, .. }
                | CommandKind::LoadRaw(load) => {
                    self.load_raw(load.segment, load.rom_start, load.rom_end, None)?;
                }
                CommandKind::LoadMio0(load) | CommandKind::LoadMio0Texture(load) => {
                    self.snapshot = None;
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
                    self.request(ModelSource::Area(*id), *geo_layout, DEFAULT_LAYER, area);
                }
                CommandKind::EndArea => area = None,
                CommandKind::LoadModelFromDl {
                    model,
                    display_list,
                } => {
                    let source = ModelSource::DisplayListModel(self.banks.model_id(*model));
                    let layer = node.command.model_layer().unwrap_or(DEFAULT_LAYER);
                    self.request(source, *display_list, layer, area);
                }
                CommandKind::LoadModelFromGeo { model, geo_layout } => {
                    let source = ModelSource::GeoModel(self.banks.model_id(*model));
                    self.request(source, *geo_layout, DEFAULT_LAYER, area);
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
        self.load_raw(0x0E, start, end, Some(area))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rom::RomDescriptor;
    use crate::segments::SegmentData;

    fn bytes(hex: &str) -> Vec<u8> {
        let hex: String = hex.split_whitespace().collect();
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect()
    }

    fn cmd(hex: &str) -> Fast3DCommand {
        Fast3DCommand::parse(bytes(hex).try_into().unwrap())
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
    fn f3dex_commands_decode() {
        use Fast3DCommandKind::*;
        let kind =
            |hex| Fast3DCommand::parse_with(bytes(hex).try_into().unwrap(), Microcode::F3dex).kind;
        assert_eq!(
            kind("0406813F 07001000"),
            IndexedVertex {
                count: 32,
                first: 3,
                address: 0x0700_1000
            }
        );
        let first = [1, 2, 3];
        assert_eq!(
            kind("BF000000 00020406"),
            IndexedTriangles {
                first,
                second: None
            }
        );
        assert_eq!(
            kind("B1020406 00080A0C"),
            IndexedTriangles {
                first,
                second: Some([4, 5, 6])
            }
        );
        assert_eq!(
            kind("BE000004 0000000E"),
            CullDisplayList { first: 2, last: 7 }
        );
        assert_eq!(kind("B8000000 00000000"), EndDisplayList);
    }

    #[test]
    fn no_ops_with_a_payload_are_skipped_in_whole_lists() {
        for (list, end, nodes) in [
            (
                "0001000000000000 E700000000000000 B800000000000000",
                Fast3DEnd::EndDisplayList,
                3,
            ),
            (
                "0001000000000000 0002000000000000 B800000000000000",
                Fast3DEnd::NonZeroNoop,
                0,
            ),
            (
                "0001000000000000 E700000000000000 0843084300000000",
                Fast3DEnd::NonZeroNoop,
                0,
            ),
            (
                "0001000000000000 E700000000000000",
                Fast3DEnd::NonZeroNoop,
                0,
            ),
        ] {
            let banks = banks_with(0x07, 0, bytes(list));
            let list = parse_display_list(banks.with_rom(&[]), 0x0700_0000, None);
            assert_eq!((list.end, list.nodes.len()), (end, nodes));
        }
    }

    #[test]
    fn decodes_every_original_opcode_into_typed_variant() {
        let opcodes = [
            0x00, 0x01, 0x03, 0x04, 0x06, 0xB6, 0xB7, 0xB8, 0xB9, 0xBA, 0xBB, 0xBC, 0xBD, 0xBE,
            0xBF, 0xE4, 0xE5, 0xE6, 0xE7, 0xE8, 0xE9, 0xEA, 0xEB, 0xEC, 0xED, 0xEE, 0xEF, 0xF0,
            0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8, 0xF9, 0xFA, 0xFB, 0xFC, 0xFD, 0xFE, 0xFF,
        ];
        for op in 0..=255u8 {
            let c = Fast3DCommand::parse([op, 0, 0, 0, 0, 0, 0, 0]);
            assert_eq!(c.kind.is_known(), opcodes.contains(&op), "opcode {op:02X}");
            assert_eq!(c.opcode(), op);
        }
        assert_eq!(
            cmd("04F00100 07000000").kind,
            Fast3DCommandKind::Vertex {
                packed: 0xF0,
                length: 0x100,
                address: 0x0700_0000
            }
        );
        assert_eq!(cmd("04F00100 07000000").vertex_count(), Some(16));
        assert_eq!(cmd("BF000000 000A141E").triangle_indices(), Some([1, 2, 3]));
        assert_eq!(cmd("F2000000 0007C07C").tile_size(), Some((32, 32)));
        assert_eq!(
            cmd("F0000000 0703C000").kind,
            Fast3DCommandKind::LoadTlut {
                tile: 7,
                colors: 16
            }
        );
        assert_eq!(
            cmd("FD100000 09001000").kind,
            Fast3DCommandKind::SetTextureImage {
                format: 0x10,
                width: 0,
                address: 0x0900_1000
            }
        );
        assert_eq!(
            cmd("FCFFFFFF FFFE793C").kind,
            Fast3DCommandKind::SetCombine {
                mux: 0x00FF_FFFF_FFFE_793C
            }
        );
        assert_eq!(
            cmd("E1000000 00000000").kind,
            Fast3DCommandKind::Unknown { opcode: 0xE1 }
        );
    }

    fn fixture() -> SegmentBanks {
        let mut data = bytes(
            "FD100000 07000200
             F5100000 07000000
             B6000000 00020000
             F3000000 073FF100
             E7000000 00000000
             F5101000 00094250
             F2000000 0007C07C
             04300040 07000100
             BF000000 00000A14
             BF000000 000A141E
             06000000 07000060
             06010000 07000068
             B8000000 00000000
             00000000 00000000
             E7000000 00000000
             FB000000 FFFFFFFF
             E1000000 00000000",
        );
        data.resize(0x100, 0);
        data.extend_from_slice(&bytes(
            "0000 0000 0000 0000 0000 0000 FF0000FF
             0064 0000 0000 0000 0400 0000 00FF00FF
             0064 0064 0000 0000 0400 0400 0000FFFF
             0000 0064 0000 0000 0000 0400 FFFFFFFF",
        ));
        data.resize(0x200, 0);
        data.extend((0..32 * 32).flat_map(|i: u16| (i | 1).to_be_bytes()));
        banks_with(0x07, 0x1000, data)
    }

    #[test]
    fn parses_tree_with_calls_branches_and_preserved_stops() {
        let banks = fixture();
        let dl = parse_display_list(banks.with_rom(&[]), 0x0700_0000, None);
        assert_eq!(dl.end, Fast3DEnd::Branch);
        assert_eq!(dl.nodes.len(), 12);
        assert_eq!(dl.nodes[0].rom_address, Some(0x1000));
        let call = dl.nodes[10].call.as_ref().unwrap();
        assert_eq!(call.address, 0x0700_0060);
        assert_eq!(call.end, Fast3DEnd::EndDisplayList);
        assert_eq!(call.nodes.len(), 1);
        let branch = dl.nodes[11].call.as_ref().unwrap();
        assert_eq!(branch.end, Fast3DEnd::UnknownCommand);
        assert_eq!(branch.nodes.len(), 3);
        let stop = branch.stop.as_ref().unwrap();
        assert_eq!(
            stop.command.kind,
            Fast3DCommandKind::Unknown { opcode: 0xE1 }
        );
        assert_eq!(stop.seg_address, 0x0700_0080);
        assert_eq!(dl.flatten().len(), 16);
        assert_eq!(dl.stops().len(), 1);
        let refs = dl.texture_references();
        assert_eq!(refs.len(), 1);
        assert_eq!(refs[0].address, 0x0700_0200);
        assert_eq!(refs[0].command_address, 0x0700_0000);
        assert_eq!(refs[0].format_name(), "RGBA16");
    }

    #[test]
    fn terminators_match_original() {
        let banks = banks_with(0x07, 0, bytes("E7000000 00000000 00000001 00000000"));
        let dl = parse_display_list(banks.with_rom(&[]), 0x0700_0000, None);
        assert_eq!(dl.end, Fast3DEnd::NonZeroNoop);
        assert_eq!(dl.nodes.len(), 1);
        let banks = banks_with(0x07, 0, bytes("0101010101010101"));
        assert_eq!(
            parse_display_list(banks.with_rom(&[]), 0x0700_0000, None).end,
            Fast3DEnd::EmptyMatrix
        );
        let banks = banks_with(0x07, 0, bytes("04300040 09000000"));
        assert_eq!(
            parse_display_list(banks.with_rom(&[]), 0x0700_0000, None).end,
            Fast3DEnd::MissingVertexSegment
        );
        let banks = banks_with(0x07, 0, bytes("E7000000 00000000"));
        assert_eq!(
            parse_display_list(banks.with_rom(&[]), 0x0700_0000, None).end,
            Fast3DEnd::OutOfData
        );
        assert_eq!(
            parse_display_list(banks.with_rom(&[]), 0x0800_0000, None).end,
            Fast3DEnd::UnmappedSegment
        );
        let banks = banks_with(0x07, 0, bytes("06000000 07000000"));
        let mut depth = 0;
        let mut dl = parse_display_list(banks.with_rom(&[]), 0x0700_0000, None);
        while let Some(child) = dl.nodes.first().and_then(|n| n.call.clone()) {
            depth += 1;
            dl = child;
        }
        assert_eq!(depth, MAX_DISPLAY_LIST_DEPTH);
        assert_eq!(dl.end, Fast3DEnd::DepthLimit);
    }

    #[test]
    fn builds_textured_model_with_layers() {
        let banks = fixture();
        let dl = parse_display_list(banks.with_rom(&[]), 0x0700_0000, None);
        let mut state = Fast3DState::new();
        let mut builder = ModelBuilder::new();
        builder.layer = 4;
        builder.offset = [10.0, 0.0, 0.0];
        builder
            .add_display_list(banks.with_rom(&[]), &mut state, &dl)
            .unwrap();
        let model = builder.build();
        assert_eq!(model.triangle_count, 2);
        assert_eq!(model.meshes.len(), 1);
        let m = &model.meshes[0];
        assert_eq!(m.texture.address, 0x0700_0200);
        assert_eq!((m.texture.width, m.texture.height), (32, 32));
        assert_eq!(m.texture.wrap_s, TextureWrap::ClampToEdge);
        assert_eq!(m.texture.wrap_t, TextureWrap::ClampToEdge);
        assert_eq!(&m.texture.rgba[..4], &[0, 0, 0, 0xFF]);
        assert_eq!(m.triangle_layers, vec![4, 4]);
        assert_eq!(m.positions.len(), 6);
        assert_eq!(m.indices, vec![0, 1, 2, 3, 4, 5]);
        assert_eq!(m.positions[1], [110.0, 0.0, 0.0]);
        assert_eq!(m.tex_coords[1], [1.0, 0.0]);
        assert_eq!(m.colors[0], [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(model.meshes_for_layer(4).count(), 1);
        assert_eq!(model.meshes_for_layer(1).count(), 0);
        assert_eq!(model.textures().count(), 1);
    }

    #[test]
    fn lighting_colors_and_solid_material() {
        let mut data = bytes(
            "03860010 07000040
             B7000000 00020000
             04100010 07000050
             BF000000 00000000
             B8000000 00000000",
        );
        data.resize(0x40, 0);
        data.extend_from_slice(&bytes("80402000 00000000 00000000 00000000"));
        data.extend_from_slice(&bytes("0001 0002 0003 0000 0000 0000 00000000"));
        let banks = banks_with(0x07, 0, data);
        let dl = parse_display_list(banks.with_rom(&[]), 0x0700_0000, None);
        let mut builder = ModelBuilder::new();
        builder
            .add_display_list(banks.with_rom(&[]), &mut Fast3DState::new(), &dl)
            .unwrap();
        let model = builder.build();
        let m = &model.meshes[0];
        assert_eq!(m.texture.address, 0);
        assert_eq!(m.texture.rgba[..], [0xFF; 4]);
        assert_eq!(m.colors[0], [1.0; 4]);
        assert_eq!(
            m.lights.as_ref().unwrap().lights[0].color,
            [0x80, 0x40, 0x20]
        );
        assert_eq!(m.positions, vec![[1.0, 2.0, 3.0]]);
        assert_eq!(m.indices, vec![0, 0, 0]);
    }

    fn model_of(commands: &str, transform: Option<Transform>) -> Fast3DModel {
        let mut data = bytes(commands);
        data.resize(0x80, 0);
        data.extend_from_slice(&bytes("80402000 80402000 28D83000 00000000"));
        data.extend_from_slice(&bytes("20100800 20100800 00000000 00000000"));
        data.extend_from_slice(&bytes("0001 0002 0003 0000 0000 0000 7F0000FF"));
        data.extend_from_slice(&bytes("0004 0005 0006 0000 0000 0000 008100FF"));
        data.extend_from_slice(&bytes("0007 0008 0009 0000 0000 0000 00007FFF"));
        let banks = banks_with(0x07, 0, data);
        let dl = parse_display_list(banks.with_rom(&[]), 0x0700_0000, None);
        let mut builder = ModelBuilder::new();
        builder.transform = transform;
        builder
            .add_display_list(banks.with_rom(&[]), &mut Fast3DState::new(), &dl)
            .unwrap();
        builder.build()
    }

    const LIT: &str = "03860010 07000080
         03880010 07000090
         04200030 070000A0
         BF000000 00000A14
         B8000000 00000000";

    #[test]
    fn lit_vertices_keep_their_normals_and_lights() {
        let model = model_of(LIT, None);
        let mesh = &model.meshes[0];
        let normals = [[127, 0, 0], [0, -127, 0], [0, 0, 127]];
        assert_eq!(mesh.normals, normals);
        assert_eq!(mesh.colors, [[1.0; 4]; 3]);
        let set = LightSet {
            ambient: [0x20, 0x10, 0x08],
            lights: vec![Light {
                color: [0x80, 0x40, 0x20],
                direction: [0x28, -0x28, 0x30],
            }],
        };
        assert_eq!(mesh.lights, Some(set));
    }

    #[test]
    fn meshes_are_split_by_their_lights() {
        let list = "03860010 07000080
             03880010 07000090
             04200030 070000A0
             BF000000 00000A14
             BC000002 80000060
             BF000000 00000A14
             BC000002 80000040
             BF000000 00000A14
             B6000000 00020000
             BF000000 00000A14
             B8000000 00000000";
        let model = model_of(list, None);
        let meshes = model.meshes.iter().map(|mesh| {
            let lights = mesh.lights.as_ref().map(|set| set.lights.len());
            (lights, mesh.triangle_layers.len())
        });
        let meshes: Vec<_> = meshes.collect();
        assert_eq!(meshes, [(Some(1), 2), (Some(2), 1), (None, 1)]);
    }

    #[test]
    fn normals_turn_with_the_model_but_do_not_grow() {
        let mut turn = Transform::rotate_translate([0, 90, 0], [100, 0, 0]);
        turn.linear = turn.linear.map(|row| row.map(|c| c * 3.0));
        let model = model_of(LIT, Some(turn));
        let normals = &model.meshes[0].normals;
        assert_eq!(*normals, [[0, 0, -127], [0, -127, 0], [127, 0, 0]]);
    }

    #[test]
    fn flat_triangles_have_the_normal_or_color_of_one_corner() {
        let flat = LIT.replace("04200030", "B6000000 00000200 04200030");
        let normals = |list: &str| model_of(list, None).meshes.remove(0).normals;
        assert_eq!(normals(&flat), [[127, 0, 0]; 3]);
        let second = flat.replace("00000A14", "01000A14");
        assert_eq!(normals(&second), [[0, -127, 0]; 3]);

        let unlit = flat.replace("00000200", "00020200");
        let mesh = &model_of(&unlit, None).meshes[0];
        assert_eq!((&mesh.lights, mesh.normals.len()), (&None, 0));
        assert_eq!(mesh.colors, [[127.0 / 255.0, 0.0, 0.0, 1.0]; 3]);
    }

    #[test]
    fn lights_are_found_in_every_microcode() {
        let data: Vec<u8> = (1..=0x40).collect();
        for (microcode, count) in [
            (Microcode::Fast3D, 0x8000_0060),
            (Microcode::F3dex, 0x8000_0060),
            (Microcode::F3dex2, 0x30),
            (Microcode::F3dex3, 0x20),
        ] {
            assert_eq!(microcode.light_count(count), 2, "{microcode:?}");
            let stride = microcode.light_stride();
            let mut lights = Lights::new(microcode);
            lights.count = 2;
            lights.load(stride, 0, &data[..0x10]);
            lights.load(stride, 2 * stride, &data[0x20..0x28]);
            lights.load(stride, stride, &data[0x10..0x20]);
            let set = lights.set();
            let directions: Vec<_> = set.lights.iter().map(|l| l.direction).collect();
            assert_eq!(directions, [[9, 10, 11], [0x19, 0x1A, 0x1B]]);
            assert_eq!(set.ambient, [0x21, 0x22, 0x23]);
        }
        let mut whole = Lights::new(Microcode::F3dex3);
        whole.load(0x10, 0, &data[..0x18]);
        assert_eq!(whole.set().ambient, [0x11, 0x12, 0x13]);
    }

    #[test]
    fn too_many_vertices_is_an_error_like_original() {
        let mut data = bytes("04000110 07000010");
        data.resize(0x10 + 0x110, 0);
        let banks = banks_with(0x07, 0, data);
        let dl = parse_display_list(banks.with_rom(&[]), 0x0700_0000, None);
        let mut builder = ModelBuilder::new();
        assert!(
            builder
                .add_display_list(banks.with_rom(&[]), &mut Fast3DState::new(), &dl)
                .is_err()
        );
    }

    fn rom() -> Option<RomDescriptor> {
        let path = std::env::var_os("QUAD64_ROM")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                concat!(env!("CARGO_MANIFEST_DIR"), "/../ROMs/baserom.us.z64").into()
            });
        RomDescriptor::from_bytes(std::fs::read(path).ok()?).ok()
    }

    #[test]
    fn fixture_rom_display_lists() {
        let Some(rom) = rom() else {
            eprintln!("skipping: no fixture ROM (set QUAD64_ROM)");
            return;
        };
        let mut banks = SegmentBanks::for_rom(&rom).unwrap();
        let models = parse_level_models(&rom.data, &mut banks, 0x09).unwrap();
        let area = models
            .iter()
            .find(|m| m.source == ModelSource::Area(1))
            .unwrap();
        assert!(area.error.is_none());
        assert!(area.model.triangle_count > 1000);
        assert!(area.model.textures().count() > 10);
        for d in area.display_lists.iter() {
            assert!(d.display_list.stops().is_empty());
            for n in d.display_list.flatten() {
                assert!(n.command.kind.is_known());
                if let Some(a) = n.rom_address {
                    let a = a as usize;
                    assert_eq!(&rom.data[a..a + 8], n.command.raw());
                }
            }
        }
        let refs = area.texture_references();
        for t in area.model.textures() {
            assert!(refs.iter().any(|r| r.address == t.address));
            assert_eq!(t.rgba.len(), (t.width * t.height * 4) as usize);
        }
        for m in &area.model.meshes {
            assert_eq!(m.indices.len(), m.triangle_layers.len() * 3);
            assert!(m.indices.iter().all(|&i| (i as usize) < m.positions.len()));
        }
    }

    #[test]
    fn f3dex2_commands_decode() {
        use Fast3DCommandKind as K;
        let cmd =
            |hex| Fast3DCommand::parse_with(bytes(hex).try_into().unwrap(), Microcode::F3dex2);
        assert_eq!(
            cmd("01004010 07000000").kind,
            K::IndexedVertex {
                count: 4,
                first: 4,
                address: 0x0700_0000
            }
        );
        assert_eq!(
            cmd("01020040 07000000").kind,
            K::IndexedVertex {
                count: 32,
                first: 0,
                address: 0x0700_0000
            }
        );
        let two = cmd("0600023E 00040608");
        assert_eq!(two.triangle_indices(), Some([0, 1, 31]));
        assert_eq!(two.second_triangle_indices(), Some([2, 3, 4]));
        assert_eq!(cmd("05000204 00000000").second_triangle_indices(), None);
        assert_eq!(
            cmd("D9FDFFFF 00000200").kind,
            K::GeometryMode {
                keep: 0xFD_FFFF,
                set: 0x200
            }
        );
        assert_eq!(
            cmd("DC08060A 07000008").kind,
            K::MoveMemOffset {
                index: 10,
                offset: 0x30,
                size: 16,
                address: 0x0700_0008
            }
        );
        assert_eq!(
            cmd("E3000A01 00100000").kind,
            K::SetOtherModeH {
                shift: 20,
                length: 2,
                data: 0x10_0000
            }
        );
        assert_eq!(cmd("DF000000 00000000").kind, K::EndDisplayList);
        assert!(!cmd("B8000000 00000000").kind.is_known());
    }

    fn f3dex3(hex: &str) -> Fast3DCommandKind {
        Fast3DCommandKind::decode_f3dex3(&bytes(hex).try_into().unwrap())
    }

    #[test]
    fn f3dex3_snakes_reuse_the_previous_edge() {
        let snake = f3dex3("08020004 06098B00");
        assert_eq!(
            snake,
            Fast3DCommandKind::TriangleSnake {
                first: [0, 2, 4],
                turns: [6, 9, 0x8B, 0],
            }
        );
        assert!(!snake.snake_continues());
        assert!(f3dex3("08020004 06080A0C").snake_continues());

        let Fast3DCommandKind::TriangleSnake { first, turns } = snake else {
            unreachable!();
        };
        let banks = SegmentBanks::new();
        let mut builder = ModelBuilder::new();
        let mut state = Fast3DState::new();
        state.snake = [first[1], first[0], 0];
        let mut triangles = Vec::new();
        for turn in [first[2] | SNAKE_LEFT].into_iter().chain(turns) {
            let ended = turn & SNAKE_LAST != 0;
            builder
                .snake(banks.with_rom(&[]), &mut state, &[turn])
                .unwrap();
            triangles.push(state.snake.map(|i| (i & !SNAKE_LAST) / 2));
            if ended {
                break;
            }
        }
        assert_eq!(triangles, [[2, 0, 1], [3, 2, 1], [4, 2, 3], [5, 2, 4]]);
        assert_eq!(builder.triangle_count, 4);
    }
}
