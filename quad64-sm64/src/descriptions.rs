use crate::dialect::Dialect;
use crate::fast3d::{Fast3DCommand, Fast3DCommandKind};
use crate::geolayout::{GeoCommand, GeoCommandKind};
use crate::levelscript::CommandKind;
use crate::listing::Field::{Byte as B, Pair12 as P};
use crate::listing::{Layout, WORD};
use crate::texture::format_to_string;
use std::fmt::Write as _;

pub(crate) const UNKNOWN: &str = "Unknown command";
const NORMAL_LIGHT: u8 = 0x86;
const NORMAL_DARK: u8 = 0x88;

pub(crate) fn byte(c: &[u8], o: usize) -> Option<u8> {
    c.get(o).copied()
}

pub(crate) fn half(c: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_be_bytes([byte(c, o)?, byte(c, o + 1)?]))
}

pub(crate) fn short(c: &[u8], o: usize) -> Option<i16> {
    half(c, o).map(|v| v as i16)
}

pub(crate) fn word(c: &[u8], o: usize) -> Option<u32> {
    Some((half(c, o)? as u32) << 16 | half(c, o + 2)? as u32)
}

pub(crate) fn float_g7(v: f32) -> String {
    if v == 0.0 || !v.is_finite() {
        return v.to_string();
    }
    let digits = format!("{v:.6e}");
    let exponent: i32 = digits
        .split_once('e')
        .and_then(|(_, e)| e.parse().ok())
        .unwrap_or(0);
    let text = format!("{v:.*}", (6 - exponent).max(0) as usize);
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').into()
    } else {
        text
    }
}

pub(crate) fn condition(operation: u8, argument: u32, inverse: bool) -> String {
    let not = if inverse { "!" } else { "" };
    let compare = |op: &str| format!("if ({not}script_accum {op} 0x{argument:02X})");
    match operation {
        0 => format!("if ({not} script_accum & 0x{argument:02X})"),
        1 => format!("if ({not}!(script_accum & 0x{argument:02X}))"),
        2 => compare("=="),
        3 => compare("!="),
        4 => compare("<"),
        5 => compare("<="),
        6 => compare(">"),
        7 => compare(">="),
        _ => String::new(),
    }
}

#[derive(Debug, Clone)]
pub struct LevelScriptDescriber {
    level_id: u16,
    dialect: &'static dyn Dialect,
    pub(crate) current_area: u16,
    areas: Vec<u16>,
}

impl LevelScriptDescriber {
    pub fn new(level_id: u16, dialect: &'static dyn Dialect) -> Self {
        Self {
            level_id,
            dialect,
            current_area: 1,
            areas: Vec::new(),
        }
    }

    pub(crate) fn placement_area(&self) -> u16 {
        if self.areas.contains(&self.current_area) {
            self.current_area
        } else {
            self.areas.first().copied().unwrap_or(self.current_area)
        }
    }

    pub fn describe(&mut self, command: &[u8]) -> String {
        let format = self.dialect.level_format();
        let opcode = command.first().copied().unwrap_or_default();
        let parser = format.parser(opcode);
        let text = parser.and_then(|p| p.text?(self, command));
        if let Some(CommandKind::Area { area, .. }) = parser.and_then(|p| p.decode(command)) {
            self.current_area = area as u16;
            self.areas.push(area as u16);
        }
        text.unwrap_or_else(|| {
            let command = format.commands.get(opcode as usize);
            unknown_text(command.map(|c| c.name.as_str()))
        })
    }

    pub(crate) fn warp(&self, c: &[u8], name: &str) -> Option<String> {
        let (level, area) = (byte(c, 3)?, byte(c, 4)?);
        let mut text = format!("Define {name} (0x{:02X} -> 0x{:02X}", c[2], byte(c, 5)?);
        if level as u16 != self.level_id {
            let _ = write!(text, " at level 0x{level:02X} in area {area}");
        } else if area as u16 != self.placement_area() {
            let _ = write!(text, " in area {area}");
        }
        Some(text + ")")
    }
}

pub(crate) fn unknown_text(name: Option<&str>) -> String {
    match name {
        Some(name) if !name.is_empty() => format!("{UNKNOWN} ({name})"),
        _ => UNKNOWN.into(),
    }
}

pub(crate) fn custom_geo_text(command: &GeoCommand, _: &[u8]) -> Option<String> {
    use GeoCommandKind as K;
    let text = match &command.kind {
        K::LevelTransform { .. } => {
            let transform = command.kind.transform();
            let [x, y, z] = transform.translation;
            format!("Move a piece of the level to ({x:.1},{y:.1},{z:.1})")
        }
        K::TranslateRotate {
            translation: [x, y, z],
            rotation: [rx, ry, rz],
            ..
        } => format!("Translate by ({x},{y},{z}) and rotate by ({rx},{ry},{rz})"),
        K::Translate {
            translation: [x, y, z],
            ..
        } => format!("Translate by ({x},{y},{z})"),
        K::Coin { layer, front, back } => {
            format!("Draw coin with display lists 0x{front:08X} and 0x{back:08X} in layer {layer}")
        }
        K::CullingBox { x, y, z } => format!(
            "Cull outside the box ({},{},{}) to ({},{},{})",
            x[0], y[0], z[0], x[1], y[1], z[1]
        ),
        K::BatchSet { .. } => "Draw batches".into(),
        K::BatchDisplayList {
            layer,
            batch,
            display_list,
            ..
        } => format!("Load display list 0x{display_list:08X} into batch {batch} of layer {layer}"),
        K::BatchStart { lists, .. } => format!("Use the materials at 0x{lists:08X}"),
        K::AsmCall { param, function } => {
            format!("Draw a batch with ASM function 0x{function:08X} (parameter = {param})")
        }
        _ => return None,
    };
    Some(match (command.attached_batches, command.display_list()) {
        (Some(batches), _) => format!("{text}; draw the batches at 0x{batches:08X}"),
        (None, Some((layer, address))) if command.attached_display_list.is_some() => {
            format!("{text}; load display list 0x{address:08X} into layer {layer}")
        }
        _ => text,
    })
}

pub fn describe_fast3d_command(command: &[u8]) -> String {
    fast3d_text(command).unwrap_or_else(|| UNKNOWN.into())
}

pub fn describe_f3dex2_command(command: &Fast3DCommand) -> String {
    use Fast3DCommandKind as K;
    let triangle = |t: [u8; 3]| format!("({},{},{})", t[0], t[1], t[2]);
    match command.kind {
        K::IndexedVertex {
            count,
            first,
            address,
        } => format!("Load {count} vertices from address 0x{address:08X} into slot {first}"),
        K::IndexedTriangles {
            first,
            second: None,
        } => format!("Draw triangle {}", triangle(first)),
        K::IndexedTriangles {
            first,
            second: Some(second),
        } => format!(
            "Draw triangles {} and {}",
            triangle(first),
            triangle(second)
        ),
        K::DisplayList { mode, address } => {
            let link = if mode == 0 { " and link" } else { "" };
            format!("Jump{link} to display list at 0x{address:08X}")
        }
        K::EndDisplayList => "End display list".into(),
        K::GeometryMode { keep, set } => format!(
            "Clear geometry mode bits 0x{:06X} and set 0x{set:06X}",
            !keep & 0x00FF_FFFF
        ),
        K::MoveWord {
            offset,
            index: 0x0A,
            data,
        } => format!("Set light {} color to #{:06X}", offset / 24 + 1, data >> 8),
        K::MoveWord { .. } => "G_MOVEWORD".into(),
        K::MoveMemOffset {
            index: 0x0A,
            offset,
            address,
            ..
        } if offset >= 0x30 => format!(
            "Load light {} from address 0x{address:08X}",
            offset / 24 - 1
        ),
        K::MoveMemOffset { .. } => "G_MOVEMEM".into(),
        K::ModifyVertex { .. } => "G_MODIFYVTX".into(),
        K::BranchLessZ { .. } => "G_BRANCH_Z".into(),
        K::Line3D { .. } => "G_LINE3D".into(),
        K::CullDisplayList { first, last } => {
            format!("End display list if vertices {first} to {last} are off screen")
        }
        K::Special { .. } => "G_SPECIAL".into(),
        K::LoadUcode { .. } => "G_LOAD_UCODE".into(),
        K::RdpHalf1 { .. } => "G_RDPHALF_1".into(),
        K::RdpHalf2 { .. } => "G_RDPHALF_2".into(),
        K::SpNoop => "Do nothing".into(),
        K::Matrix { .. } => "G_MTX".into(),
        K::PopMatrix { .. } => "G_POPMTX".into(),
        K::Texture { .. } => "G_TEXTURE".into(),
        K::SetOtherModeL { .. } => "G_SETOTHERMODE_L".into(),
        K::SetOtherModeH { .. } => "G_SETOTHERMODE_H".into(),
        K::Unknown { .. } => UNKNOWN.into(),
        _ => describe_fast3d_command(command.raw()),
    }
}

pub fn describe_f3dex3_command(command: &Fast3DCommand) -> String {
    use Fast3DCommandKind as K;
    let turns = |turns: &[u8]| {
        let end = turns.iter().position(|t| t & 0x80 != 0);
        let used = &turns[..end.map_or(turns.len(), |i| i + 1)];
        used.iter()
            .map(|t| {
                let side = if t & 1 != 0 { "left" } else { "right" };
                format!(", {side} {}", (t & 0x7F) / 2)
            })
            .collect::<String>()
    };
    match command.kind {
        K::TriangleSnake { first, turns: rest } => {
            let [a, b, c] = first.map(|v| (v & 0x7F) / 2);
            let rest = if first[2] & 0x80 != 0 {
                String::new()
            } else {
                turns(&rest)
            };
            format!("Draw triangle snake ({a},{b},{c}){rest}")
        }
        K::ContinueSnake { turns: rest } => format!("Continue triangle snake{}", turns(&rest)),
        K::MoveWord {
            offset,
            index: 0x0A,
            data,
        } => format!("Set light {} color to #{:06X}", offset / 16 + 1, data >> 8),
        K::MoveMemOffset {
            index: 0x0A,
            offset,
            address,
            ..
        } if offset >= 0x10 => format!("Load light {} from address 0x{address:08X}", offset / 16),
        K::Special { opcode, .. } => match opcode {
            0x09 => "G_ALIGHT",
            0x0A => "G_LIGHTTORDP",
            0x0B => "G_RELSEGMENT",
            0xD4 => "G_FLUSH",
            0xD5 => "G_MEMSET",
            0xD6 => "G_DMA_IO",
            _ => UNKNOWN,
        }
        .into(),
        _ => describe_f3dex2_command(command),
    }
}

fn fast3d_text(c: &[u8]) -> Option<String> {
    let name = match byte(c, 0)? {
        0x00 => "Do nothing",
        0x01 => "G_MTX",
        0x03 => match byte(c, 1)? {
            NORMAL_LIGHT => {
                return Some(format!(
                    "Load light values for normal shading from address 0x{:08X}",
                    word(c, 4)?
                ));
            }
            NORMAL_DARK => {
                return Some(format!(
                    "Load dark values for normal shading from address 0x{:08X}",
                    word(c, 4)?
                ));
            }
            _ => "F3D_MOVEMEM",
        },
        0x04 => {
            return Some(format!(
                "Load {} vertices from address 0x{:08X}",
                half(c, 2)? / 0x10,
                word(c, 4)?
            ));
        }
        0x06 => {
            let link = if byte(c, 1)? == 0x00 { " and link" } else { "" };
            return Some(format!(
                "Jump{link} to display list at 0x{:08X}",
                word(c, 4)?
            ));
        }
        0xB6 => "F3D_CLEARGEOMETRYMODE",
        0xB7 => "F3D_SETGEOMETRYMODE",
        0xB8 => "End of display list",
        0xB9 => "F3D_SETOTHERMODE_L",
        0xBA => "F3D_SETOTHERMODE_H",
        0xBB => "F3D_TEXTURE",
        0xBC => "F3D_MOVEWORD",
        0xBD => "F3D_POPMTX",
        0xBE => "F3D_CULLDL",
        0xBF => {
            return Some(format!(
                "Draw triangle using vertices ({},{},{})",
                byte(c, 5)? / 0x0A,
                byte(c, 6)? / 0x0A,
                byte(c, 7)? / 0x0A
            ));
        }
        0xE4 => "G_TEXRECT",
        0xE5 => "G_TEXRECTFLIP",
        0xE6 => "RDP Load sync",
        0xE7 => "RDP Pipe sync",
        0xE8 => "RDP Tile sync",
        0xE9 => "RDP Full sync",
        0xEA => "G_SETKEYGB",
        0xEB => "G_SETKEYR",
        0xEC => "G_SETCONVERT",
        0xED => "G_SETSCISSOR",
        0xEE => "G_SETPRIMDEPTH",
        0xEF => "G_RDPSETOTHERMODE",
        0xF0 => {
            return Some(format!(
                "Load {} colors into texture memory cache",
                (half(c, 5)? >> 6) + 1
            ));
        }
        0xF2 => {
            let size = word(c, 4)?;
            return Some(format!(
                "Set texture size (width = {}, height = {})",
                ((size >> 14) & 0x3FF) + 1,
                ((size >> 2) & 0x3FF) + 1
            ));
        }
        0xF3 => {
            return Some(format!(
                "Load {} texels into texture memory cache",
                ((word(c, 4)? >> 12) & 0xFFF) + 1
            ));
        }
        0xF4 => {
            let (start, end) = (word(c, 0)?, word(c, 4)?);
            let texels = |v: u32| ((v >> 14) & 0x3FF, (v >> 2) & 0x3FF);
            let ((left, top), (right, bottom)) = (texels(start), texels(end));
            return Some(format!(
                "Load the part ({left},{top}) to ({right},{bottom}) of the texture into texture memory cache"
            ));
        }
        0xF5 => "G_SETTILE",
        0xF6 => "G_FILLRECT",
        0xF7 => "G_SETFILLCOLOR",
        0xF8 => "G_SETFOGCOLOR",
        0xF9 => "G_SETBLENDCOLOR",
        0xFA => "G_SETPRIMCOLOR",
        0xFB => "G_SETENVCOLOR",
        0xFC => "G_SETCOMBINE",
        0xFD => {
            let format = byte(c, 1)?;
            return Some(format!(
                "Set load format to {} & address to 0x{:08X}",
                format_to_string(format >> 5, format >> 3),
                word(c, 4)?
            ));
        }
        0xFE => "G_SETZIMG",
        0xFF => "G_SETCIMG",
        _ => return None,
    };
    Some(name.into())
}

pub(crate) fn fast3d_layouts(command: &[u8]) -> &'static [Layout] {
    match command.first() {
        Some(0x01 | 0x03 | 0x06 | 0xB6 | 0xB7 | 0xFD | 0xFE) => WORD,
        Some(0xF0 | 0xF2 | 0xF3) => &[&[B, B, B, B, B, P]],
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::behavior::BehaviorFormat;
    use crate::decomp::ForkFormat;
    use crate::dialect::{HackerSm64, Vanilla};
    use crate::geolayout::GeoFormat;
    use crate::level::DECOMP_SPECIAL_PRESET_SIZE;
    use crate::levelscript::LevelFormat;

    #[test]
    fn floats_print_like_csharp_single() {
        for (v, want) in [
            (100.0, "100"),
            (25.0, "25"),
            (0.001_525_878_9, "0.001525879"),
            (199.998_47, "199.9985"),
            (6_553_600.0, "6553600"),
            (0.0, "0"),
        ] {
            assert_eq!(float_g7(v), want);
        }
    }

    #[test]
    fn truncated_commands_never_panic() {
        let fork = HackerSm64::with_format(&ForkFormat {
            geo: GeoFormat::ma2_for_tests(),
            level: LevelFormat::hackersm64(None),
            behavior: BehaviorFormat::from_lengths(Vec::new()),
            special_preset_size: DECOMP_SPECIAL_PRESET_SIZE,
            five_acts_are_all: false,
        });
        for opcode in 0..=u8::MAX {
            for len in 0..0x18 {
                let mut bytes = vec![0xFF; len];
                if let Some(b) = bytes.first_mut() {
                    *b = opcode;
                }
                describe_fast3d_command(&bytes);
                for dialect in [&Vanilla as &'static dyn Dialect, fork] {
                    LevelScriptDescriber::new(9, dialect).describe(&bytes);
                    let geo = dialect.geo_format();
                    if let Ok(command) = GeoCommand::parse(&bytes, geo) {
                        geo.describe(&command);
                    }
                    for listing in [
                        dialect.level_format().listing(opcode),
                        geo.listing(opcode),
                        dialect.behavior_format().listing(opcode),
                    ] {
                        dialect.group_bytes(listing.layouts, &bytes);
                    }
                }
            }
        }
    }
}
