//! Commands that only the MA2 hack has: level pieces with wide coordinates, and sets of batches.

use super::GeoCommandKind as K;
use super::parsers::{Attachment, GeoParser, translate, translate_rotate, when_flagged};

const DISPLAY_LIST: Attachment = Attachment::DisplayList(when_flagged);
const BATCHES: Attachment = Attachment::Batches(when_flagged);

/// The handlers after the shared ones, by opcode. MA2 always has symbols, so only tests need to know them.
#[cfg(test)]
pub(super) const HANDLERS: [&str; 15] = [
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
];

pub(super) static PARSERS: [GeoParser; 11] = {
    use GeoParser as P;
    [
        P::custom(
            "lvl_translation_rotation",
            0x14,
            Attachment::Batches(|params| !when_flagged(params)),
            |a| K::LevelTransform {
                layer: a.layer(),
                translation: a.wide_vec3(8),
                angles: a.vec3(2),
            },
        ),
        P::custom("lvl_translation", 0x10, BATCHES, |a| K::LevelTransform {
            layer: a.layer(),
            translation: a.wide_vec3(4),
            angles: [0; 3],
        }),
        P::custom(
            "break_translation",
            0x08,
            Attachment::DisplayList(|_| true),
            translate,
        ),
        P::custom(
            "obj_node_translation_rotation",
            0x10,
            DISPLAY_LIST,
            translate_rotate,
        ),
        P::custom("obj_rocket_node_translation", 0x08, DISPLAY_LIST, translate),
        P::custom("obj_node_translation", 0x08, DISPLAY_LIST, translate),
        P::custom(
            "break_translation_rotation",
            0x10,
            DISPLAY_LIST,
            translate_rotate,
        ),
        P::custom("batchset_node", 0x04, Attachment::Batches(|_| true), |a| {
            K::BatchSet { layer: a.layer() }
        }),
        P::custom("node_batch_start", 0x0C, Attachment::None, |a| {
            K::BatchStart { lists: a.u32(4) }
        }),
        P::custom("batchset_node_translation", 0x08, BATCHES, translate),
        P::custom(
            "batchset_node_translation_rotation",
            0x10,
            BATCHES,
            translate_rotate,
        ),
    ]
};
