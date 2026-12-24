use super::{GeoCommandKind, ma2, trailing_address};
use GeoCommandKind as K;

const ATTACHMENT_FLAG: u8 = 0x80;
const ATTACHMENT_SIZE: usize = 4;
const LAYER_MASK: u8 = 0x7F;
const COMPACT_LAYER_MASK: u8 = 0x0F;

pub(super) type Decode = fn(&Args) -> GeoCommandKind;
type HasAttachment = fn(u8) -> bool;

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

#[derive(Debug, Clone, Copy)]
pub(super) enum Text {
    Vanilla(u8),
    HackerSm64(u8),
    Kind,
}

/// How one command is read. Geo commands do not store their length, so the parser has to know it.
#[derive(Debug)]
pub struct GeoParser {
    pub(super) handler: &'static str,
    length: Length,
    pub(super) attachment: Attachment,
    decode: Option<Decode>,
    pub(super) text: Text,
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
    const fn vanilla(
        opcode: u8,
        handler: &'static str,
        length: usize,
        decode: Option<Decode>,
    ) -> Self {
        Self {
            handler,
            length: Length::Fixed(length),
            attachment: Attachment::None,
            decode,
            text: Text::Vanilla(opcode),
        }
    }

    const fn hackersm64(
        opcode: u8,
        handler: &'static str,
        length: Length,
        attachment: Attachment,
        decode: Option<Decode>,
    ) -> Self {
        Self {
            handler,
            length,
            attachment,
            decode,
            text: Text::HackerSm64(opcode),
        }
    }

    pub(super) const fn custom(
        handler: &'static str,
        length: usize,
        attachment: Attachment,
        decode: Decode,
    ) -> Self {
        Self {
            handler,
            length: Length::Fixed(length),
            attachment,
            decode: Some(decode),
            text: Text::Kind,
        }
    }

    pub(super) fn vanilla_opcode(&self) -> Option<u8> {
        match self.text {
            Text::Vanilla(opcode) | Text::HackerSm64(opcode) => Some(opcode),
            Text::Kind => None,
        }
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
        let decode = self.decode.filter(|_| bytes.len() >= self.length(bytes))?;
        Some(decode(&Args(bytes)))
    }

    pub(super) fn fits(&self, advances: &std::collections::BTreeSet<usize>) -> bool {
        advances.is_empty()
            || (0..=u8::MAX)
                .step_by(0x10)
                .any(|params| advances.contains(&self.length(&[0, params])))
    }
}

fn params(bytes: &[u8]) -> u8 {
    bytes.get(1).copied().unwrap_or(0)
}

fn is_segmented_at(bytes: &[u8], at: usize) -> bool {
    trailing_address(bytes, at).is_some_and(|a| (0x01..0x20).contains(&(a >> 24)))
}

pub(crate) fn compact_layout(bytes: &[u8]) -> u8 {
    let params = params(bytes);
    let layout = (params & 0x70) >> 4;
    let compact_end = if layout < 3 { 8 } else { 4 };
    let is_large_layer =
        when_flagged(params) && !is_segmented_at(bytes, compact_end) && is_segmented_at(bytes, 16);
    if is_large_layer { 0 } else { layout }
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

/// The commands of the retail game, by opcode. The original editor does not decode the ones without a decoder.
pub(super) static VANILLA: [GeoParser; 0x21] = {
    const fn p(o: u8, handler: &'static str, length: usize, decode: Decode) -> GeoParser {
        GeoParser::vanilla(o, handler, length, Some(decode))
    }
    const fn opaque(o: u8, handler: &'static str, length: usize) -> GeoParser {
        GeoParser::vanilla(o, handler, length, None)
    }
    [
        p(0x00, "branch_and_link", 0x08, |a| K::BranchAndStore {
            target: a.u32(4),
        }),
        p(0x01, "end", 0x04, |_| K::End),
        p(0x02, "branch", 0x08, |a| K::Branch {
            store_return: a.u8(1),
            target: a.u32(4),
        }),
        p(0x03, "return", 0x04, |_| K::Return),
        p(0x04, "open_node", 0x04, |_| K::OpenNode),
        p(0x05, "close_node", 0x04, |_| K::CloseNode),
        opaque(0x06, "assign_as_view", 0x04),
        opaque(0x07, "update_node_flags", 0x04),
        p(0x08, "node_root", 0x0C, |a| K::ScreenArea {
            entries: a.u16(2),
            center: [a.i16(4), a.i16(6)],
            half_size: [a.i16(8), a.i16(10)],
        }),
        opaque(0x09, "node_ortho_projection", 0x04),
        p(0x0A, "node_perspective", 0x0C, |a| perspective(a, a.u32(8))),
        p(0x0B, "node_start", 0x04, |_| K::Start),
        p(0x0C, "node_master_list", 0x04, |a| K::ZBuffer {
            enabled: a.u8(1),
        }),
        p(0x0D, "node_level_of_detail", 0x08, |a| K::RenderRange {
            min: a.i16(4),
            max: a.i16(6),
        }),
        p(0x0E, "node_switch_case", 0x08, |a| K::Switch {
            param: a.u16(2),
            function: a.u32(4),
        }),
        opaque(0x0F, "node_camera", 0x14),
        p(0x10, "node_translation_rotation", 0x14, |a| {
            K::TranslateRotate {
                layer: a.u8(1),
                translation: a.vec3(4),
                rotation: a.vec3(10),
            }
        }),
        p(0x11, "node_translation", 0x08, |a| K::Translate {
            layer: a.u8(1),
            translation: a.vec3(2),
        }),
        opaque(0x12, "node_rotation", 0x08),
        p(0x13, "node_animated_part", 0x0C, |a| {
            K::DisplayListWithOffset {
                layer: a.u8(1),
                translation: a.vec3(2),
                display_list: a.u32(8),
            }
        }),
        p(0x14, "node_billboard", 0x08, |a| K::Billboard {
            layer: a.u8(1),
            translation: a.vec3(2),
        }),
        p(0x15, "node_display_list", 0x08, |a| K::DisplayList {
            layer: a.u8(1),
            display_list: a.u32(4),
        }),
        p(0x16, "node_shadow", 0x08, |a| K::Shadow {
            shadow_type: a.u16(2),
            solidity: a.u16(4),
            scale: a.u16(6),
        }),
        p(0x17, "node_object_parent", 0x04, |_| K::ObjectList),
        p(0x18, "node_generated", 0x08, generated),
        p(0x19, "node_background", 0x08, |a| K::Background {
            id_or_color: a.u16(2),
            function: a.u32(4),
        }),
        p(0x1A, "nop", 0x08, |_| K::Nop1A),
        opaque(0x1B, "copy_view", 0x04),
        opaque(0x1C, "node_held_obj", 0x0C),
        p(0x1D, "node_scale", 0x08, |a| K::Scale {
            layer: a.u8(1),
            scale: a.u32(4),
        }),
        p(0x1E, "nop2", 0x08, |_| K::Nop1E),
        p(0x1F, "nop3", 0x10, |_| K::Nop1F),
        p(0x20, "node_culling_radius", 0x04, |a| K::CullingRadius {
            radius: a.i16(2),
        }),
    ]
};

/// What HackerSM64 reads or describes differently from the retail game.
pub(super) static HACKERSM64: [GeoParser; 14] = {
    use GeoParser as P;
    use Length::{Fixed, Variable};
    [
        P::hackersm64(0x06, "assign_as_view", Fixed(0x04), NOTHING, None),
        P::hackersm64(0x07, "update_node_flags", Fixed(0x04), NOTHING, None),
        P::hackersm64(0x09, "node_ortho_projection", Fixed(0x04), NOTHING, None),
        P::hackersm64(
            0x0A,
            "node_perspective",
            Variable(|bytes| if params(bytes) == 0 { 0x08 } else { 0x0C }),
            NOTHING,
            Some(|a| perspective(a, trailing_address(a.0, 8).unwrap_or(0))),
        ),
        P::hackersm64(0x0F, "node_camera", Fixed(0x14), NOTHING, None),
        P::hackersm64(
            0x10,
            "node_translation_rotation",
            Variable(compact_length),
            FLAGGED,
            Some(compact_transform),
        ),
        P::hackersm64(
            0x11,
            "node_translation",
            Fixed(0x08),
            FLAGGED,
            Some(translate),
        ),
        P::hackersm64(
            0x12,
            "node_rotation",
            Fixed(0x08),
            FLAGGED,
            Some(|a| K::Rotate {
                layer: a.layer(),
                rotation: a.vec3(2),
            }),
        ),
        P::hackersm64(
            0x13,
            "node_animated_part",
            Fixed(0x0C),
            NOTHING,
            VANILLA[0x13].decode,
        ),
        P::hackersm64(
            0x14,
            "node_billboard",
            Fixed(0x10),
            FLAGGED,
            Some(|a| billboard(a, 4)),
        ),
        P::hackersm64(
            0x14,
            "node_billboard",
            Fixed(0x08),
            FLAGGED,
            Some(|a| billboard(a, 2)),
        ),
        P::hackersm64(0x1B, "copy_view", Fixed(0x04), NOTHING, None),
        P::hackersm64(0x1C, "node_held_obj", Fixed(0x0C), NOTHING, None),
        P::hackersm64(
            0x1D,
            "node_scale",
            Fixed(0x08),
            FLAGGED,
            Some(|a| K::Scale {
                layer: a.layer(),
                scale: a.u32(4),
            }),
        ),
    ]
};

/// Commands that several forks add.
pub(super) static ADDITIONS: [GeoParser; 6] = {
    use GeoParser as P;
    [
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

/// Every parser for a handler of a fork, the most likely one first.
pub(super) fn parsers_of<'a>(handler: &'a str) -> impl Iterator<Item = &'static GeoParser> + 'a {
    HACKERSM64
        .iter()
        .chain(&VANILLA)
        .chain(&ADDITIONS)
        .chain(&ma2::PARSERS)
        .filter(move |p| p.handler == handler)
}
