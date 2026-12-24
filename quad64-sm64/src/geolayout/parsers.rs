use super::{GeoCommand, GeoCommandKind, ma2, trailing_address};
use crate::descriptions::{byte, custom_geo_text, float_g7, half, short, word};
use crate::handlers::CommandLengths;
use crate::listing::Field::{Byte as B, Half as H, Word as W};
use crate::listing::{HALF, HALF_AND_WORD, Layout, Listing, WORD};
use GeoCommandKind as K;

const ATTACHMENT_FLAG: u8 = 0x80;
const ATTACHMENT_SIZE: usize = 4;
const LAYER_MASK: u8 = 0x7F;
const COMPACT_LAYER_MASK: u8 = 0x0F;

pub(super) type Decode = fn(&Args) -> GeoCommandKind;
type HasAttachment = fn(u8) -> bool;
type Text = fn(&GeoCommand, &[u8]) -> Option<String>;

#[derive(Debug, Clone, Copy)]
enum Length {
    Fixed(usize),
    Variable(fn(&[u8]) -> usize),
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Attachment {
    None,
    DisplayList(HasAttachment),
    Batches(HasAttachment),
}

/// How one command is read. Geo commands do not store their length, so the parser has to know it.
#[derive(Debug)]
pub struct GeoParser {
    pub(super) handler: &'static str,
    length: Length,
    pub(super) attachment: Attachment,
    decode: Option<Decode>,
    has_operands: bool,
    pub(super) text: Option<Text>,
    pub(super) listing: Listing,
}

impl PartialEq for GeoParser {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl Eq for GeoParser {}

pub(super) struct Args<'a>(&'a [u8]);

impl Args<'_> {
    pub(super) fn u8(&self, at: usize) -> u8 {
        self.0[at]
    }

    pub(super) fn u16(&self, at: usize) -> u16 {
        u16::from_be_bytes([self.0[at], self.0[at + 1]])
    }

    pub(super) fn i16(&self, at: usize) -> i16 {
        self.u16(at) as i16
    }

    pub(super) fn u32(&self, at: usize) -> u32 {
        (self.u16(at) as u32) << 16 | self.u16(at + 2) as u32
    }

    pub(super) fn vec3(&self, at: usize) -> [i16; 3] {
        [0, 2, 4].map(|o| self.i16(at + o))
    }

    pub(super) fn wide_vec3(&self, at: usize) -> [i32; 3] {
        [0, 4, 8].map(|o| self.u32(at + o) as i32)
    }

    pub(super) fn layer(&self) -> u8 {
        self.u8(1) & LAYER_MASK
    }
}

pub(super) fn when_flagged(params: u8) -> bool {
    params & ATTACHMENT_FLAG != 0
}

impl GeoParser {
    const fn opaque(handler: &'static str, length: usize) -> Self {
        Self {
            handler,
            length: Length::Fixed(length),
            attachment: Attachment::None,
            decode: None,
            has_operands: true,
            text: None,
            listing: Listing::PLAIN,
        }
    }

    const fn new(handler: &'static str, length: usize, decode: Decode) -> Self {
        Self {
            decode: Some(decode),
            ..Self::opaque(handler, length)
        }
    }

    const fn bare(handler: &'static str, length: usize, decode: Decode) -> Self {
        Self {
            has_operands: false,
            ..Self::new(handler, length, decode)
        }
    }

    pub(super) const fn custom(
        handler: &'static str,
        length: usize,
        attachment: Attachment,
        decode: Decode,
    ) -> Self {
        Self::new(handler, length, decode)
            .attaching(attachment)
            .text(custom_geo_text)
    }

    const fn measured(mut self, length: fn(&[u8]) -> usize) -> Self {
        self.length = Length::Variable(length);
        self
    }

    const fn attaching(mut self, attachment: Attachment) -> Self {
        self.attachment = attachment;
        self
    }

    const fn text(mut self, text: Text) -> Self {
        self.text = Some(text);
        self
    }

    const fn grouped(mut self, layouts: &'static [Layout]) -> Self {
        self.listing.layouts = layouts;
        self
    }

    const fn indented(mut self, change: i8) -> Self {
        self.listing.indent = change;
        self
    }

    pub(super) fn is_truncated(&self, bytes: &[u8]) -> bool {
        self.decode.is_some() && self.has_operands && bytes.len() < self.length(bytes)
    }

    fn base_length(&self, bytes: &[u8]) -> usize {
        match self.length {
            Length::Fixed(length) => length,
            Length::Variable(length) => length(bytes),
        }
    }

    fn has_attachment(&self, bytes: &[u8]) -> bool {
        match self.attachment {
            Attachment::None => false,
            Attachment::DisplayList(has) | Attachment::Batches(has) => has(params(bytes)),
        }
    }

    pub(super) fn length(&self, bytes: &[u8]) -> usize {
        self.base_length(bytes) + ATTACHMENT_SIZE * usize::from(self.has_attachment(bytes))
    }

    pub(super) fn attached_address(&self, bytes: &[u8]) -> Option<u32> {
        self.has_attachment(bytes)
            .then(|| trailing_address(bytes, self.base_length(bytes)))
            .flatten()
    }

    pub(super) fn decode(&self, bytes: &[u8]) -> Option<GeoCommandKind> {
        let decode = self.decode.filter(|_| !self.is_truncated(bytes))?;
        Some(decode(&Args(bytes)))
    }

    /// For how many values of the second byte the handler agrees, if it does for plain commands and flagged ones.
    fn agreement(&self, lengths: &CommandLengths) -> Option<usize> {
        let agrees = |params: u8| {
            let length = lengths.get(params)?;
            Some(length == self.length(&[0, params]))
        };
        let is_contradicted = [0, ATTACHMENT_FLAG]
            .into_iter()
            .any(|params| agrees(params) == Some(false));
        (!is_contradicted).then(|| (0..=u8::MAX).filter(|p| agrees(*p) == Some(true)).count())
    }
}

fn params(bytes: &[u8]) -> u8 {
    bytes.get(1).copied().unwrap_or(0)
}

fn compact_layout(bytes: &[u8]) -> u8 {
    (params(bytes) & 0x70) >> 4
}

fn compact_length(bytes: &[u8]) -> usize {
    match compact_layout(bytes) {
        0 => 0x10,
        1 | 2 => 0x08,
        _ => 0x04,
    }
}

fn compact_transform(a: &Args) -> GeoCommandKind {
    let layer = a.u8(1) & COMPACT_LAYER_MASK;
    match compact_layout(a.0) {
        0 => translate_rotate(a),
        1 => K::Translate {
            layer,
            translation: a.vec3(2),
        },
        2 => K::Rotate {
            layer,
            rotation: a.vec3(2),
        },
        _ => K::Rotate {
            layer,
            rotation: [0, a.i16(2), 0],
        },
    }
}

pub(super) fn translate_rotate(a: &Args) -> GeoCommandKind {
    K::TranslateRotate {
        layer: a.layer(),
        translation: a.vec3(4),
        rotation: a.vec3(10),
    }
}

pub(super) fn translate(a: &Args) -> GeoCommandKind {
    K::Translate {
        layer: a.layer(),
        translation: a.vec3(2),
    }
}

fn billboard(a: &Args, translation: usize) -> GeoCommandKind {
    K::Billboard {
        layer: a.layer(),
        translation: a.vec3(translation),
    }
}

fn perspective(a: &Args, function: u32) -> GeoCommandKind {
    K::CameraFrustum {
        fov: a.i16(2),
        near: a.i16(4),
        far: a.i16(6),
        function,
    }
}

fn culling_box(a: &Args) -> GeoCommandKind {
    K::CullingBox {
        x: [a.i16(4), a.i16(6)],
        y: [a.i16(8), a.i16(10)],
        z: [a.i16(12), a.i16(14)],
    }
}

fn batch_display_list(a: &Args) -> GeoCommandKind {
    K::BatchDisplayList {
        layer: a.layer(),
        batch: a.u16(2),
        display_list: a.u32(4),
    }
}

fn generated(a: &Args) -> GeoCommandKind {
    K::AsmCall {
        param: a.u16(2),
        function: a.u32(4),
    }
}

const FLAGGED: Attachment = Attachment::DisplayList(when_flagged);
const NOTHING: Attachment = Attachment::None;
const PERSPECTIVE: &[Layout] = &[&[B, B, H, H, H], &[B, B, H, H, H, W]];
const CAMERA: &[Layout] = &[&[B, B, H, H, H, H, H, H, H, W]];
const TRANSFORM: &[Layout] = &[&[B, B, H, H, H, H, H, H, H]];
const ANIMATED_PART: &[Layout] = &[&[B, B, H, H, H, W]];

fn animated_part(a: &Args) -> GeoCommandKind {
    K::DisplayListWithOffset {
        layer: a.u8(1),
        translation: a.vec3(2),
        display_list: a.u32(8),
    }
}

fn vector(c: &[u8], at: usize) -> Option<String> {
    let (x, y, z) = (short(c, at)?, short(c, at + 2)?, short(c, at + 4)?);
    Some(format!("({x},{y},{z})"))
}

fn with_attachment(c: &[u8], text: String) -> Option<String> {
    if !when_flagged(byte(c, 1)?) {
        return Some(text);
    }
    Some(format!(
        "{text}; load display list 0x{:08X} into layer {}",
        word(c, c.len() - 4)?,
        c[1] & COMPACT_LAYER_MASK
    ))
}

fn transform_text(_: &GeoCommand, c: &[u8]) -> Option<String> {
    let text = format!(
        "Translate by {} and rotate by {}",
        vector(c, 4)?,
        vector(c, 10)?
    );
    with_attachment(c, text)
}

fn compact_transform_text(command: &GeoCommand, c: &[u8]) -> Option<String> {
    let text = match compact_layout(c) {
        0 => return transform_text(command, c),
        1 => format!("Translate by {}", vector(c, 2)?),
        2 => format!("Rotate by {}", vector(c, 2)?),
        _ => format!("Rotate by (0,{},0)", short(c, 2)?),
    };
    with_attachment(c, text)
}

fn scale_text(c: &[u8]) -> Option<String> {
    Some(format!(
        "Scale following node by {}%",
        float_g7(word(c, 4)? as f32 / 65536.0 * 100.0)
    ))
}

fn frustum_text(_: &GeoCommand, c: &[u8]) -> Option<String> {
    Some(format!(
        "Set camera frustum (FOV = {}, Near = {}, Far = {})",
        short(c, 2)?,
        short(c, 4)?,
        short(c, 6)?
    ))
}

fn screen_area_text(_: &GeoCommand, c: &[u8]) -> Option<String> {
    let doubled = |o| half(c, o).map(|v| v.wrapping_mul(2) as i16);
    Some(format!(
        "Set screen rendering area (center X = {}, center Y = {}, Width = {}, Height = {})",
        short(c, 4)?,
        short(c, 6)?,
        doubled(8)?,
        doubled(10)?
    ))
}

fn background_text(_: &GeoCommand, c: &[u8]) -> Option<String> {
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

fn node_flags_text(_: &GeoCommand, c: &[u8]) -> Option<String> {
    Some(format!(
        "Update node flags (operation = {}, bits = 0x{:04X})",
        byte(c, 1)?,
        half(c, 2)?
    ))
}

fn camera_text(_: &GeoCommand, c: &[u8]) -> Option<String> {
    Some(format!(
        "Set camera (type = {}, position = {}, focus = {}, calls ASM function 0x{:08X})",
        half(c, 2)?,
        vector(c, 4)?,
        vector(c, 10)?,
        word(c, 16)?
    ))
}

fn animated_part_text(_: &GeoCommand, c: &[u8]) -> Option<String> {
    Some(format!(
        "Load display list 0x{:08X} into layer {} and offset position by {}",
        word(c, 8)?,
        byte(c, 1)?,
        vector(c, 2)?
    ))
}

fn held_object_text(_: &GeoCommand, c: &[u8]) -> Option<String> {
    Some(format!(
        "Draw held object offset by {}, calls ASM function 0x{:08X}",
        vector(c, 2)?,
        word(c, 8)?
    ))
}

/// The commands of the retail game, by opcode. The original editor does not decode the ones without a decoder.
pub(super) static VANILLA: [GeoParser; 0x21] = {
    use GeoParser as P;
    [
        P::new("branch_and_link", 0x08, |a| K::BranchAndStore {
            target: a.u32(4),
        })
        .text(|_, c| {
            Some(format!(
                "Branch geometry layout to address 0x{:08X}",
                word(c, 4)?
            ))
        })
        .grouped(WORD),
        P::bare("end", 0x04, |_| K::End).text(|_, _| Some("End geometry layout".into())),
        P::new("branch", 0x08, |a| K::Branch {
            store_return: a.u8(1),
            target: a.u32(4),
        })
        .text(|_, c| {
            Some(format!(
                "Branch geometry layout to address 0x{:08X}",
                word(c, 4)?
            ))
        })
        .grouped(WORD)
        .indented(1),
        P::bare("return", 0x04, |_| K::Return)
            .text(|_, _| Some("Return from branch".into()))
            .indented(-1),
        P::bare("open_node", 0x04, |_| K::OpenNode)
            .text(|_, _| Some("Open New Node".into()))
            .indented(1),
        P::bare("close_node", 0x04, |_| K::CloseNode)
            .text(|_, _| Some("Close Node".into()))
            .indented(-1),
        P::opaque("assign_as_view", 0x04),
        P::opaque("update_node_flags", 0x04),
        P::new("node_root", 0x0C, |a| K::ScreenArea {
            entries: a.u16(2),
            center: [a.i16(4), a.i16(6)],
            half_size: [a.i16(8), a.i16(10)],
        })
        .text(screen_area_text)
        .grouped(&[&[B, B, B, B, H, H, H, H]]),
        P::opaque("node_ortho_projection", 0x04),
        P::new("node_perspective", 0x0C, |a| perspective(a, a.u32(8)))
            .text(frustum_text)
            .grouped(PERSPECTIVE),
        P::bare("node_start", 0x04, |_| K::Start).text(|_, _| Some("Start geometry layout".into())),
        P::new("node_master_list", 0x04, |a| K::ZBuffer {
            enabled: a.u8(1),
        })
        .text(|_, c| {
            let text = if byte(c, 1)? == 0 {
                "Disable Z-Buffer"
            } else {
                "Enable Z-Buffer"
            };
            Some(text.into())
        }),
        P::new("node_level_of_detail", 0x08, |a| K::RenderRange {
            min: a.i16(4),
            max: a.i16(6),
        })
        .text(|_, c| {
            Some(format!(
                "Set render range from camera (min = {}, max = {})",
                short(c, 4)?,
                short(c, 6)?
            ))
        })
        .grouped(&[&[B, B, B, B, H, H]]),
        P::new("node_switch_case", 0x08, |a| K::Switch {
            param: a.u16(2),
            function: a.u32(4),
        })
        .text(|_, c| {
            Some(format!(
                "Switch case with following display lists using ASM function 0x{:08X}",
                word(c, 4)?
            ))
        })
        .grouped(WORD),
        P::opaque("node_camera", 0x14).grouped(CAMERA),
        P::new("node_translation_rotation", 0x14, |a| K::TranslateRotate {
            layer: a.u8(1),
            translation: a.vec3(4),
            rotation: a.vec3(10),
        })
        .text(|_, _| Some("Translate and rotate".into()))
        .grouped(TRANSFORM),
        P::new("node_translation", 0x08, |a| K::Translate {
            layer: a.u8(1),
            translation: a.vec3(2),
        })
        .text(|_, _| Some("Translate Node".into())),
        P::opaque("node_rotation", 0x08),
        P::new("node_animated_part", 0x0C, animated_part)
            .text(|_, c| {
                let x = short(c, 2)?;
                Some(format!(
                    "Load display list 0x{:08X} into layer {} and offset position by ({x},{x},{x})",
                    word(c, 8)?,
                    c[1]
                ))
            })
            .grouped(ANIMATED_PART),
        P::new("node_billboard", 0x08, |a| K::Billboard {
            layer: a.u8(1),
            translation: a.vec3(2),
        })
        .text(|_, _| Some("Billboard Model".into())),
        P::new("node_display_list", 0x08, |a| K::DisplayList {
            layer: a.u8(1),
            display_list: a.u32(4),
        })
        .text(|_, c| {
            Some(format!(
                "Load display list 0x{:08X} into layer {}",
                word(c, 4)?,
                c[1]
            ))
        })
        .grouped(WORD),
        P::new("node_shadow", 0x08, |a| K::Shadow {
            shadow_type: a.u16(2),
            solidity: a.u16(4),
            scale: a.u16(6),
        })
        .text(|_, c| {
            Some(format!(
                "Start geometry layout with a shadow. (type = {}, solidity = {}, scale = {})",
                byte(c, 3)?,
                byte(c, 5)?,
                half(c, 6)?
            ))
        })
        .grouped(&[&[B, B, B, B, B, B, H]]),
        P::bare("node_object_parent", 0x04, |_| K::ObjectList)
            .text(|_, _| Some("Setup display lists for level objects".into())),
        P::new("node_generated", 0x08, generated)
            .text(|_, c| {
                Some(format!(
                    "Create display list(s) from the ASM function 0x{:08X} (a0 = {})",
                    word(c, 4)?,
                    half(c, 2)?
                ))
            })
            .grouped(HALF_AND_WORD),
        P::new("node_background", 0x08, |a| K::Background {
            id_or_color: a.u16(2),
            function: a.u32(4),
        })
        .text(background_text)
        .grouped(HALF_AND_WORD),
        P::bare("nop", 0x08, |_| K::Nop1A).text(|_, _| Some("Do nothing".into())),
        P::opaque("copy_view", 0x04),
        P::opaque("node_held_obj", 0x0C),
        P::new("node_scale", 0x08, |a| K::Scale {
            layer: a.u8(1),
            scale: a.u32(4),
        })
        .text(|_, c| scale_text(c))
        .grouped(WORD),
        P::bare("nop2", 0x08, |_| K::Nop1E).text(|_, _| Some("Do nothing".into())),
        P::bare("nop3", 0x10, |_| K::Nop1F).text(|_, _| Some("Do nothing".into())),
        P::new("node_culling_radius", 0x04, |a| K::CullingRadius {
            radius: a.i16(2),
        })
        .text(|_, c| {
            Some(format!(
                "Start geometry layout with render area of {}",
                half(c, 2)?
            ))
        })
        .grouped(HALF),
    ]
};

/// What HackerSM64 reads or describes differently from `VANILLA`, which knows only what the original editor does.
pub(super) static HACKERSM64: [GeoParser; 15] = {
    use GeoParser as P;
    [
        P::opaque("assign_as_view", 0x04).text(|_, c| Some(format!("Use as view {}", half(c, 2)?))),
        P::opaque("update_node_flags", 0x04).text(node_flags_text),
        P::opaque("node_ortho_projection", 0x04).text(|_, c| {
            Some(format!(
                "Set orthographic projection (scale = {}%)",
                short(c, 2)?
            ))
        }),
        P::new("node_perspective", 0, |a| {
            perspective(a, trailing_address(a.0, 8).unwrap_or(0))
        })
        .measured(|bytes| if params(bytes) == 0 { 0x08 } else { 0x0C })
        .text(frustum_text)
        .grouped(PERSPECTIVE),
        P::opaque("node_camera", 0x14)
            .text(camera_text)
            .grouped(CAMERA),
        P::new("node_translation_rotation", 0, compact_transform)
            .measured(compact_length)
            .attaching(FLAGGED)
            .text(compact_transform_text)
            .grouped(TRANSFORM),
        P::new("node_translation_rotation", 0x10, translate_rotate)
            .attaching(FLAGGED)
            .text(transform_text)
            .grouped(TRANSFORM),
        P::new("node_translation", 0x08, translate)
            .attaching(FLAGGED)
            .text(|_, c| with_attachment(c, format!("Translate by {}", vector(c, 2)?))),
        P::new("node_rotation", 0x08, |a| K::Rotate {
            layer: a.layer(),
            rotation: a.vec3(2),
        })
        .attaching(FLAGGED)
        .text(|_, c| with_attachment(c, format!("Rotate by {}", vector(c, 2)?))),
        P::new("node_animated_part", 0x0C, animated_part)
            .text(animated_part_text)
            .grouped(ANIMATED_PART),
        P::new("node_billboard", 0x10, |a| billboard(a, 4))
            .attaching(FLAGGED)
            .text(|_, c| {
                with_attachment(c, format!("Billboard model offset by {}", vector(c, 4)?))
            }),
        P::new("node_billboard", 0x08, |a| billboard(a, 2))
            .attaching(FLAGGED)
            .text(|_, c| {
                with_attachment(c, format!("Billboard model offset by {}", vector(c, 2)?))
            }),
        P::opaque("copy_view", 0x04).text(|_, c| Some(format!("Copy view {}", half(c, 2)?))),
        P::opaque("node_held_obj", 0x0C).text(held_object_text),
        P::new("node_scale", 0x08, |a| K::Scale {
            layer: a.layer(),
            scale: a.u32(4),
        })
        .attaching(FLAGGED)
        .text(|_, c| with_attachment(c, scale_text(c)?))
        .grouped(&[&[B, B, B, B, W], &[B, B, B, B, W, W]]),
    ]
};

fn scene_light_text(_: &GeoCommand, c: &[u8]) -> Option<String> {
    let light = match byte(c, 1)? {
        0 => "ambient",
        1 => "directional",
        2 => "point",
        3 => "occluded point",
        _ => return None,
    };
    let [red, green, blue] = [byte(c, 2)?, byte(c, 3)?, byte(c, 4)?];
    Some(format!(
        "Add {light} light (R = {red}, G = {green}, B = {blue})"
    ))
}

/// Commands that forks add.
pub(super) static ADDITIONS: [GeoParser; 7] = {
    use GeoParser as P;
    [
        P::opaque("scene_light", 0x08).text(scene_light_text),
        P::custom("coin", 0x0C, NOTHING, |a| K::Coin {
            layer: a.layer(),
            front: a.u32(4),
            back: a.u32(8),
        }),
        P::custom("node_cull", 0x10, NOTHING, culling_box),
        P::custom("cull", 0x10, NOTHING, culling_box),
        P::custom("node_batch_display_list", 0x08, NOTHING, batch_display_list),
        P::custom("node_batch_generated", 0x08, NOTHING, generated),
        P::custom(
            "node_batch_display_list_anim",
            0x0C,
            NOTHING,
            batch_display_list,
        ),
    ]
};

/// The parser that agrees with the code of a handler for the most commands, the first one if there are several.
pub(super) fn find_parser(handler: &str, lengths: &CommandLengths) -> Option<&'static GeoParser> {
    HACKERSM64
        .iter()
        .chain(&VANILLA)
        .chain(&ADDITIONS)
        .chain(&ma2::PARSERS)
        .filter(|p| p.handler == handler)
        .filter_map(|p| Some((p.agreement(lengths)?, p)))
        .reduce(|best, next| if next.0 > best.0 { next } else { best })
        .map(|(_, parser)| parser)
}
