use crate::dialect::Dialect;
use crate::fast3d::{Fast3DCommand, Fast3DCommandKind};
use crate::geolayout::{GeoCommand, GeoCommandKind, GeoCommandSet, compact_layout};
use crate::levelscript::{
    LEVEL_CONFIG, OBJECT_IN_NONSTOP_MODE, OBJECT_OUTSIDE_NONSTOP_MODE, PUPPYLIGHT_ENVIRONMENT,
    PUPPYLIGHT_NODE,
};
use crate::service::ScriptKind;
use crate::texture::format_to_string;
use std::fmt::Write as _;

pub(crate) const UNKNOWN: &str = "Unknown command";
const LAST_SHARED_GEO_COMMAND: u8 = 0x21;
const NORMAL_LIGHT: u8 = 0x86;
const NORMAL_DARK: u8 = 0x88;

fn byte(c: &[u8], o: usize) -> Option<u8> {
    c.get(o).copied()
}

fn half(c: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_be_bytes([byte(c, o)?, byte(c, o + 1)?]))
}

fn short(c: &[u8], o: usize) -> Option<i16> {
    half(c, o).map(|v| v as i16)
}

fn word(c: &[u8], o: usize) -> Option<u32> {
    Some((half(c, o)? as u32) << 16 | half(c, o + 2)? as u32)
}

fn float_g7(v: f32) -> String {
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

fn condition(operation: u8, argument: u32, inverse: bool) -> String {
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
    current_area: u16,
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

    fn placement_area(&self) -> u16 {
        if self.areas.contains(&self.current_area) {
            self.current_area
        } else {
            self.areas.first().copied().unwrap_or(self.current_area)
        }
    }

    pub fn describe(&mut self, command: &[u8]) -> String {
        let kind = ScriptKind::LevelScript;
        let opcode = command.first().copied().unwrap_or_default();
        let standard = self.dialect.standard_opcode(kind, opcode);
        let text = standard.and_then(|standard| {
            let mut command = command.to_vec();
            *command.first_mut()? = standard;
            self.dialect
                .level_command_text(&command)
                .or_else(|| self.text(&command))
        });
        if let (Some(0x1F), Some(area)) = (standard, byte(command, 2)) {
            self.current_area = area as u16;
            self.areas.push(area as u16);
        }
        text.unwrap_or_else(|| self.dialect.unknown_command_text(kind, opcode))
    }

    fn warp(&self, c: &[u8], name: &str) -> Option<String> {
        let (level, area) = (byte(c, 3)?, byte(c, 4)?);
        let mut text = format!("Define {name} (0x{:02X} -> 0x{:02X}", c[2], byte(c, 5)?);
        if level as u16 != self.level_id {
            let _ = write!(text, " at level 0x{level:02X} in area {area}");
        } else if area as u16 != self.placement_area() {
            let _ = write!(text, " in area {area}");
        }
        Some(text + ")")
    }

    fn text(&self, c: &[u8]) -> Option<String> {
        let check = |inverse| Some(condition(byte(c, 2)?, word(c, 4)?, inverse));
        let fixed = |s: &str| Some(s.to_string());
        match byte(c, 0)? {
            0x00 | 0x01 => {
                let segment = byte(c, 3)?;
                let skipped = if segment == 0x14 {
                    " (This gets skipped in Quad64, since it's just the star select screen data)"
                } else {
                    ""
                };
                Some(format!(
                    "Load segment 0x{segment:02X} and jump to 0x{segment:02X}{:06X}{skipped}",
                    word(c, 12)? & 0x00FF_FFFF
                ))
            }
            0x02 => fixed("End level script"),
            0x03 | 0x04 => fixed("Delay frames"),
            0x05 => Some(format!("Jump to segment address 0x{:08X}", word(c, 4)?)),
            0x06 => Some(format!(
                "Push script stack and jump to address 0x{:08X}",
                word(c, 4)?
            )),
            0x07 => fixed("Pop script stack and return back"),
            0x08 => fixed("Push script stack and a 16-bit parameter onto stack"),
            0x09 => fixed("Pops script stack and parameter"),
            0x0A => {
                fixed("Push next level command on script stack and param 0x00000000 onto stack")
            }
            0x0B => Some(format!("Pop stack  {}", check(false)?)),
            0x0C => Some(format!(
                "Jump to address 0x{:08X} {}",
                word(c, 8)?,
                check(false)?
            )),
            0x0D => Some(format!(
                "Push next command to stack and jump  {}",
                check(false)?
            )),
            0x0E => Some(format!(
                "Skip following 0x10 and 0x0F levelscript commands if  {}",
                check(true)?
            )),
            0x0F => fixed("Skip following 0x10 (Do nothing) commands"),
            0x10 | 0x32 => fixed("Do nothing"),
            0x11 => fixed("Call ASM function and set level accumulator (script_accum)"),
            0x12 => fixed("Call ASM function loop and set level accumulator (script_accum)"),
            0x13 => Some(format!(
                "Set level accumulator (script_accum) as 0x{:04X}",
                half(c, 2)?
            )),
            0x14 => fixed("Call PushPoolState() function"),
            0x15 => fixed("Call PopPoolState() function"),
            0x16 => Some(format!(
                "Copy bytes from ROM (0x{:08X} to 0x{:08X}) to RAM address 0x{:08X}",
                word(c, 8)?,
                word(c, 12)?,
                word(c, 4)?
            )),
            0x17 => Some(format!(
                "Load Segment 0x{:02X} from ROM 0x{:08X} to 0x{:08X}",
                byte(c, 3)?,
                word(c, 4)?,
                word(c, 8)?
            )),
            0x18 | 0x1A => Some(format!(
                "Load Segment 0x{:02X} from compressed MIO0 at ROM addr 0x{:08X} to 0x{:08X}",
                byte(c, 3)?,
                word(c, 4)?,
                word(c, 8)?
            )),
            0x19 => {
                let face = match byte(c, 3)? {
                    1 => "No face",
                    2 => "Regular face",
                    3 => "Game over face",
                    _ => "",
                };
                Some(format!("Create Mario head demo ({face})"))
            }
            0x1B => fixed("Start loading sequence"),
            0x1C => fixed("Level & Memory cleanup"),
            0x1D => fixed("End loading sequence"),
            0x1E => fixed("Allocate space for level data from pool"),
            0x1F => Some(format!(
                "Start area {}; Load area geo layout from 0x{:08X}",
                byte(c, 2)?,
                word(c, 4)?
            )),
            0x20 => Some(format!("End of area {}", self.current_area)),
            0x21 => Some(format!(
                "Define Model ID 0x{:02X}; Load Fast3D from 0x{:08X}",
                byte(c, 3)?,
                word(c, 4)?
            )),
            0x22 => Some(format!(
                "Define Model ID 0x{:02X}; Load Geometry layout from 0x{:08X}",
                byte(c, 3)?,
                word(c, 4)?
            )),
            0x24 => Some(format!(
                "Place Object at pos ({},{},{})",
                short(c, 4)?,
                short(c, 6)?,
                short(c, 8)?
            )),
            0x25 => fixed("Setup Mario object"),
            0x26 => self.warp(c, "warp"),
            0x27 => self.warp(c, "painting warp"),
            0x28 => {
                let (trigger, area) = (byte(c, 2)?, byte(c, 3)?);
                let destination = if area as u16 == self.placement_area() {
                    String::new()
                } else {
                    format!("To area {area},")
                };
                Some(format!(
                    "Define Instant warp ({destination}Teleport ({},{},{}), Trigger = collision id 0x{:02X})",
                    short(c, 4)?,
                    short(c, 6)?,
                    short(c, 8)?,
                    trigger as u32 + 0x1B
                ))
            }
            0x2B => Some(format!(
                "Mario's default pos = ({},{},{}), Y-Rot = {}, start in area {}",
                short(c, 6)?,
                short(c, 8)?,
                short(c, 10)?,
                short(c, 4)?,
                c[2]
            )),
            0x2E => Some(format!(
                "Load collision, and place special objects from address 0x{:08X}",
                word(c, 4)?
            )),
            0x30 => Some(format!(
                "Show dialog message when level starts; dialog ID = 0x{:02X}",
                byte(c, 3)?
            )),
            0x31 => {
                let terrain = match byte(c, 3)? {
                    0 => "Normal",
                    1 => "Normal B",
                    2 => "Snow",
                    3 => "Sand",
                    4 => "Haunted House",
                    5 => "Water levels",
                    6 => "Slippery Slide",
                    _ => return None,
                };
                Some(format!("Set default terrain to \"{terrain}\""))
            }
            0x33 if byte(c, 2)? == 0x01 => Some(format!(
                "Fade screen with color (R = {}, G = {}, B = {}, duration = {} frames)",
                byte(c, 4)?,
                byte(c, 5)?,
                byte(c, 6)?,
                c[3]
            )),
            0x33 => fixed("Disable screen fade"),
            0x34 if byte(c, 2)? == 0x00 => fixed("Cancel blackout"),
            0x34 => fixed("Blackout screen"),
            0x36 => Some(format!("Set music (Seq = 0x{:02X})", byte(c, 5)?)),
            0x37 => Some(format!("Set music (Seq = 0x{:02X})", byte(c, 3)?)),
            0x39 => Some(format!(
                "Place macro objects loaded from address 0x{:08X}",
                word(c, 4)?
            )),
            0x3B => Some(format!(
                "Add jet stream; Position = ({},{},{}), Intensity = {}",
                short(c, 4)?,
                short(c, 6)?,
                short(c, 8)?,
                short(c, 10)?
            )),
            _ => None,
        }
    }
}

pub(crate) fn decomp_level_text(c: &[u8]) -> Option<String> {
    let variable = |id| match id {
        0 => "save file",
        1 => "course",
        2 => "act",
        3 => "level",
        4 => "area",
        _ => "unknown variable",
    };
    Some(match byte(c, 0)? {
        0x18 | 0x1A => format!(
            "Load Segment 0x{:02X} from compressed data at ROM addr 0x{:08X} to 0x{:08X}",
            byte(c, 3)?,
            word(c, 4)?,
            word(c, 8)?
        ),
        0x21 => format!(
            "Define Model ID 0x{:02X}; Load Fast3D from 0x{:08X}",
            half(c, 10)?,
            word(c, 4)?
        ),
        0x22 => format!(
            "Define Model ID 0x{:02X}; Load Geometry layout from 0x{:08X}",
            half(c, 2)? & 0x0FFF,
            word(c, 4)?
        ),
        0x28 => format!(
            "Define Instant warp (To area {},Teleport ({},{},{}), Trigger = collision id 0x{:02X})",
            byte(c, 3)?,
            word(c, 4)? as i32,
            word(c, 8)? as i32,
            word(c, 12)? as i32,
            byte(c, 2)? as u32 + 0x1B
        ),
        0x36 => format!("Set music (Seq = 0x{:02X})", half(c, 6)?),
        0x3C if byte(c, 2)? == 0 => {
            format!("Set the current {} to script_accum", variable(byte(c, 3)?))
        }
        0x3C => format!("Set script_accum to the current {}", variable(byte(c, 3)?)),
        0x3D => "Define a lighting volume".into(),
        0x3E => format!(
            "Use the sky background at ROM addr 0x{:08X} to 0x{:08X} in area {}",
            word(c, 4)?,
            word(c, 8)?,
            half(c, 2)?
        ),
        LEVEL_CONFIG => format!("Use the level settings at 0x{:08X}", word(c, 4)?),
        OBJECT_IN_NONSTOP_MODE | OBJECT_OUTSIDE_NONSTOP_MODE => {
            let mode = if c[0] == OBJECT_IN_NONSTOP_MODE {
                "in"
            } else {
                "outside of"
            };
            format!(
                "Place Object at pos ({},{},{}) (only {mode} nonstop mode)",
                short(c, 4)?,
                short(c, 6)?,
                short(c, 8)?
            )
        }
        PUPPYLIGHT_ENVIRONMENT | PUPPYLIGHT_NODE => "Set up dynamic lighting".into(),
        0x3F if c.len() != 4 => "Set up dynamic lighting".into(),
        0x3F => format!(
            "Set echo (console = {}, emulator = {})",
            byte(c, 2)?,
            byte(c, 3)?
        ),
        _ => return None,
    })
}

pub fn describe_geo_command(command: &[u8]) -> String {
    geo_text(command).unwrap_or_else(|| UNKNOWN.into())
}

pub(crate) fn describe_fork_geo_command(
    command: &GeoCommand,
    set: GeoCommandSet,
) -> Option<String> {
    use GeoCommandKind as K;
    if set == GeoCommandSet::Standard || command.opcode() <= LAST_SHARED_GEO_COMMAND {
        return None;
    }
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

pub fn describe_decomp_geo_command(command: &[u8]) -> String {
    decomp_geo_text(command)
        .or_else(|| geo_text(command))
        .unwrap_or_else(|| UNKNOWN.into())
}

fn decomp_geo_text(c: &[u8]) -> Option<String> {
    let opcode = byte(c, 0)?;
    let vec3 = |o| {
        Some(format!(
            "({},{},{})",
            short(c, o)?,
            short(c, o + 2)?,
            short(c, o + 4)?
        ))
    };
    let text = match opcode {
        0x06 => format!("Use as view {}", half(c, 2)?),
        0x07 => format!(
            "Update node flags (operation = {}, bits = 0x{:04X})",
            byte(c, 1)?,
            half(c, 2)?
        ),
        0x09 => format!("Set orthographic projection (scale = {}%)", short(c, 2)?),
        0x0F => format!(
            "Set camera (type = {}, position = {}, focus = {}, calls ASM function 0x{:08X})",
            half(c, 2)?,
            vec3(4)?,
            vec3(10)?,
            word(c, 16)?
        ),
        0x10 => match compact_layout(c) {
            0 => format!("Translate by {} and rotate by {}", vec3(4)?, vec3(10)?),
            1 => format!("Translate by {}", vec3(2)?),
            2 => format!("Rotate by {}", vec3(2)?),
            _ => format!("Rotate by (0,{},0)", short(c, 2)?),
        },
        0x11 => format!("Translate by {}", vec3(2)?),
        0x12 => format!("Rotate by {}", vec3(2)?),
        0x13 => format!(
            "Load display list 0x{:08X} into layer {} and offset position by {}",
            word(c, 8)?,
            byte(c, 1)?,
            vec3(2)?
        ),
        0x14 => format!(
            "Billboard model offset by {}",
            vec3(if c.len() < 0x10 { 2 } else { 4 })?
        ),
        0x21 | 0x22 if c.len() == 0x0C => format!(
            "Draw coin with display lists 0x{:08X} and 0x{:08X} in layer {}",
            word(c, 4)?,
            word(c, 8)?,
            byte(c, 1)?
        ),
        0x21 | 0x22 => format!(
            "Cull outside the box {} to ({},{},{})",
            format_args!("({},{},{})", short(c, 4)?, short(c, 8)?, short(c, 12)?),
            short(c, 6)?,
            short(c, 10)?,
            short(c, 14)?
        ),
        0x1B => format!("Copy view {}", half(c, 2)?),
        0x1C => format!(
            "Draw held object offset by {}, calls ASM function 0x{:08X}",
            vec3(2)?,
            word(c, 8)?
        ),
        0x1D => geo_text(c)?,
        _ => return None,
    };
    let attached = matches!(opcode, 0x10 | 0x11 | 0x12 | 0x14 | 0x1D) && byte(c, 1)? & 0x80 != 0;
    Some(if attached {
        format!(
            "{text}; load display list 0x{:08X} into layer {}",
            word(c, c.len() - 4)?,
            c[1] & 0xF
        )
    } else {
        text
    })
}

fn geo_text(c: &[u8]) -> Option<String> {
    let fixed = |s: &str| Some(s.to_string());
    let doubled = |o| half(c, o).map(|v| v.wrapping_mul(2) as i16);
    match byte(c, 0)? {
        0x00 | 0x02 => Some(format!(
            "Branch geometry layout to address 0x{:08X}",
            word(c, 4)?
        )),
        0x01 => fixed("End geometry layout"),
        0x03 => fixed("Return from branch"),
        0x04 => fixed("Open New Node"),
        0x05 => fixed("Close Node"),
        0x08 => Some(format!(
            "Set screen rendering area (center X = {}, center Y = {}, Width = {}, Height = {})",
            short(c, 4)?,
            short(c, 6)?,
            doubled(8)?,
            doubled(10)?
        )),
        0x0A => Some(format!(
            "Set camera frustum (FOV = {}, Near = {}, Far = {})",
            short(c, 2)?,
            short(c, 4)?,
            short(c, 6)?
        )),
        0x0B => fixed("Start geometry layout"),
        0x0C if byte(c, 1)? == 0x00 => fixed("Disable Z-Buffer"),
        0x0C => fixed("Enable Z-Buffer"),
        0x0D => Some(format!(
            "Set render range from camera (min = {}, max = {})",
            short(c, 4)?,
            short(c, 6)?
        )),
        0x0E => Some(format!(
            "Switch case with following display lists using ASM function 0x{:08X}",
            word(c, 4)?
        )),
        0x10 => fixed("Translate and rotate"),
        0x11 => fixed("Translate Node"),
        0x13 => {
            let x = short(c, 2)?;
            Some(format!(
                "Load display list 0x{:08X} into layer {} and offset position by ({x},{x},{x})",
                word(c, 8)?,
                c[1]
            ))
        }
        0x14 => fixed("Billboard Model"),
        0x15 => Some(format!(
            "Load display list 0x{:08X} into layer {}",
            word(c, 4)?,
            c[1]
        )),
        0x16 => Some(format!(
            "Start geometry layout with a shadow. (type = {}, solidity = {}, scale = {})",
            byte(c, 3)?,
            byte(c, 5)?,
            half(c, 6)?
        )),
        0x17 => fixed("Setup display lists for level objects"),
        0x18 => Some(format!(
            "Create display list(s) from the ASM function 0x{:08X} (a0 = {})",
            word(c, 4)?,
            half(c, 2)?
        )),
        0x19 => {
            let (id, function) = (half(c, 2)?, word(c, 4)?);
            let channel = |shift: u32| ((id >> shift) & 0x1F) * 8;
            Some(if function == 0 {
                format!(
                    "Draw solid color background. Color = ({},{},{})",
                    channel(11),
                    channel(6),
                    channel(1)
                )
            } else {
                format!("Draw background image. bgID = {id}, calls ASM function 0x{function:08X}")
            })
        }
        0x1D => Some(format!(
            "Scale following node by {}%",
            float_g7(word(c, 4)? as f32 / 65536.0 * 100.0)
        )),
        0x1A | 0x1E | 0x1F => fixed("Do nothing"),
        0x20 => Some(format!(
            "Start geometry layout with render area of {}",
            half(c, 2)?
        )),
        _ => None,
    }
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

#[derive(Debug, Clone, Copy)]
enum Field {
    Byte,
    Half,
    Word,
    Pair12,
}

use Field::{Byte as B, Half as H, Pair12 as P, Word as W};

fn level_script_fields(opcode: u8) -> Option<&'static [Field]> {
    Some(match opcode {
        0x00 | 0x01 | 0x0C | 0x17 | 0x18 | 0x1A | 0x23 | 0x25 => &[B, B, B, B, W, W],
        0x03 | 0x04 | 0x08 | 0x13 | 0x38 => &[B, B, H],
        0x05 | 0x06 | 0x0B | 0x0D | 0x0E | 0x1F | 0x21 | 0x22 | 0x2E | 0x2F | 0x39 => {
            &[B, B, B, B, W]
        }
        0x11 | 0x12 => &[B, B, H, W],
        0x16 => &[B, B, B, B, W, W, W],
        0x2B | 0x3B => &[B, B, B, B, H, H, H, H],
        0x24 => &[B, B, B, B, H, H, H, H, H, H, B, B, B, B, W],
        _ => return None,
    })
}

fn geo_fields(opcode: u8, len: usize) -> Option<&'static [Field]> {
    Some(match opcode {
        0x00 | 0x02 | 0x0E | 0x15 => &[B, B, B, B, W],
        0x08 => &[B, B, B, B, H, H, H, H],
        0x0A if len == 12 => &[B, B, H, H, H, W],
        0x0A => &[B, B, H, H, H],
        0x0D => &[B, B, B, B, H, H],
        0x0F => &[B, B, H, H, H, H, H, H, H, W],
        0x10 => &[B, B, H, H, H, H, H, H, H],
        0x13 => &[B, B, H, H, H, W],
        0x16 => &[B, B, B, B, B, B, H],
        0x18 | 0x19 => &[B, B, H, W],
        0x1D if len == 12 => &[B, B, B, B, W, W],
        0x1D => &[B, B, B, B, W],
        0x20 => &[B, B, H],
        _ => return None,
    })
}

fn fast3d_fields(opcode: u8) -> Option<&'static [Field]> {
    Some(match opcode {
        0x01 | 0x03 | 0x06 | 0xB6 | 0xB7 | 0xFD | 0xFE => &[B, B, B, B, W],
        0xF0 | 0xF2 | 0xF3 => &[B, B, B, B, B, P],
        _ => return None,
    })
}

fn behavior_fields(opcode: u8) -> Option<&'static [Field]> {
    Some(match opcode {
        0x00 | 0x01 | 0x05 | 0x0D..=0x12 | 0x1B | 0x24 | 0x32 => &[B, B, H],
        0x02 | 0x04 | 0x0C | 0x27 | 0x2A | 0x2F | 0x31 | 0x33 | 0x36 | 0x37 => &[B, B, B, B, W],
        0x13..=0x17 => &[B, B, H, H, B, B],
        0x1C | 0x2C => &[B, B, B, B, W, W],
        0x23 | 0x2E => &[B, B, B, B, H, H],
        0x29 => &[B, B, H, W, W],
        0x2B => &[B, B, B, B, H, H, H, B, B],
        0x30 => &[B, B, B, B, H, H, H, H, H, H, H, H],
        _ => return None,
    })
}

fn grouped_bytes(kind: ScriptKind, c: &[u8]) -> Option<String> {
    let opcode = byte(c, 0)?;
    let fields = match kind {
        ScriptKind::LevelScript => level_script_fields(opcode),
        ScriptKind::GeoLayout => geo_fields(opcode, c.len()),
        ScriptKind::Fast3D => fast3d_fields(opcode),
        ScriptKind::Behavior => behavior_fields(opcode),
    }?;
    let mut out = String::new();
    let mut o = 0;
    for field in fields {
        let _ = match field {
            Field::Byte => write!(out, "{:02X} ", byte(c, o)?),
            Field::Half => write!(out, "{:04X} ", half(c, o)?),
            Field::Word => write!(out, "{:08X} ", word(c, o)?),
            Field::Pair12 => {
                let v = word(c, o - 1)?;
                write!(out, "{:03X} {:03X} ", (v >> 12) & 0xFFF, v & 0xFFF)
            }
        };
        o += match field {
            Field::Byte => 1,
            Field::Half => 2,
            Field::Pair12 => 3,
            Field::Word => 4,
        };
    }
    Some(out)
}

pub fn format_command_bytes(kind: ScriptKind, command: &[u8], grouped: bool) -> String {
    grouped
        .then(|| grouped_bytes(kind, command))
        .flatten()
        .unwrap_or_else(|| {
            command.iter().fold(String::new(), |mut out, b| {
                let _ = write!(out, "{b:02X} ");
                out
            })
        })
}

pub(crate) fn group_command_bytes_losslessly(kind: ScriptKind, command: &[u8]) -> String {
    let grouped = format_command_bytes(kind, command, true);
    let digits = grouped.bytes().filter(|b| *b != b' ').count();
    if digits == command.len() * 2 {
        grouped
    } else {
        format_command_bytes(kind, command, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::behavior::BehaviorFormat;
    use crate::decomp::ForkFormat;
    use crate::dialect::{HackerSm64, Vanilla};
    use crate::geolayout::BillboardFormat;
    use crate::levelscript::standard_level_commands;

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
        for opcode in 0..=u8::MAX {
            for len in 0..0x18 {
                let mut bytes = vec![0xFF; len];
                if let Some(b) = bytes.first_mut() {
                    *b = opcode;
                }
                LevelScriptDescriber::new(9, &Vanilla).describe(&bytes);
                LevelScriptDescriber::new(
                    9,
                    HackerSm64::with_format(&ForkFormat {
                        billboard: BillboardFormat::Long,
                        geo: GeoCommandSet::LevelBatches,
                        level: standard_level_commands(),
                        behavior: BehaviorFormat::from_lengths(Vec::new()),
                    }),
                )
                .describe(&bytes);
                describe_decomp_geo_command(&bytes);
                describe_geo_command(&bytes);
                describe_fast3d_command(&bytes);
                for kind in [
                    ScriptKind::LevelScript,
                    ScriptKind::GeoLayout,
                    ScriptKind::Fast3D,
                    ScriptKind::Behavior,
                ] {
                    for grouped in [true, false] {
                        format_command_bytes(kind, &bytes, grouped);
                    }
                }
            }
        }
        assert_eq!(
            format_command_bytes(ScriptKind::LevelScript, &[0x24, 4, 0, 0], true),
            "24 04 00 00 "
        );
    }
}
