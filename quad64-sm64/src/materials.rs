use crate::decomp::{word, words};
use crate::fast3d::{DisplayList, Fast3DCommandKind, parse_display_list};
use crate::geolayout::GeoCommandSet;
use crate::segments::{SegmentBanks, split_segmented};
use std::collections::BTreeSet;

const MAX_CODE_END: usize = 0x20_0000;
const LINK_SIZE: usize = 12;
const MIN_LINKS: usize = 20;
const OPAQUE_LINKS: usize = 1;
const ALPHA_LINKS: usize = 6;
const SHADOW_LINKS: usize = 2;
const FRAME_SIZE: u32 = 0x18;
const FLAME_FRAMES: usize = 8;
const COIN_FRAMES: usize = 5;
const MAX_DISTANCE: u32 = 0x400;
const OPAQUE_LAYER: u8 = 1;
const ALPHA_LAYERS: std::ops::RangeInclusive<u8> = 4..=5;

/// Forks draw sprites with one shared material per batch or per layer, so their display lists hold only triangles.
/// These are the display lists of the materials.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MaterialTables {
    pub opaque: Vec<u32>,
    pub alpha: Vec<u32>,
    pub transparent: Vec<u32>,
    pub layered: Option<LayeredMaterials>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayeredMaterials {
    pub red_flame: u32,
    pub blue_flame: u32,
    pub others: Vec<u32>,
}

fn is_segmented(address: u32) -> bool {
    (0x02..0x20).contains(&(address >> 24)) && address & 7 == 0
}

fn find_links(rom: &[u8]) -> Vec<u32> {
    let is_link = |at: usize| {
        let link = [word(rom, at), word(rom, at + 4), word(rom, at + 8)];
        matches!(link, [Some(start), Some(end), Some(0)]
            if is_segmented(start) && start != end && start >> 24 == end >> 24)
    };
    let count_from = |at: usize| {
        (at..MAX_CODE_END.min(rom.len()))
            .step_by(LINK_SIZE)
            .take_while(|at| is_link(*at))
            .count()
    };
    (0..MAX_CODE_END.min(rom.len()))
        .step_by(4)
        .filter(|at| is_link(*at))
        .find_map(|at| {
            let count = count_from(at);
            (count >= MIN_LINKS).then(|| {
                (0..count)
                    .filter_map(|i| word(rom, at + i * LINK_SIZE))
                    .collect()
            })
        })
        .unwrap_or_default()
}

fn find_frames(rom: &[u8]) -> Option<[u32; 3]> {
    let table = words(&rom[..rom.len().min(MAX_CODE_END)], 0)
        .map(|(_, w)| w)
        .collect::<Vec<_>>();
    let is_animation = |frames: &[u32]| {
        is_segmented(frames[0])
            && frames
                .windows(2)
                .all(|w| w[0].checked_sub(w[1]) == Some(FRAME_SIZE))
    };
    table
        .windows(2 * FLAME_FRAMES + COIN_FRAMES)
        .find(|w| {
            let (blue, rest) = w.split_at(FLAME_FRAMES);
            let (red, coin) = rest.split_at(FLAME_FRAMES);
            [blue, red, coin].into_iter().all(is_animation)
        })
        .map(|w| [w[0], w[FLAME_FRAMES], w[2 * FLAME_FRAMES]])
}

fn loaded_addresses(rom: &[u8]) -> BTreeSet<u32> {
    let mut high = [0u32; 32];
    let mut found = BTreeSet::new();
    for (_, w) in words(&rom[..rom.len().min(MAX_CODE_END)], 0) {
        let (rs, rt) = ((w >> 21) as usize & 0x1F, (w >> 16) as usize & 0x1F);
        match w >> 26 {
            0x0F => high[rt] = w << 16,
            0x09 => {
                let address = high[rs].wrapping_add(w as u16 as i16 as u32);
                if is_segmented(address) {
                    found.insert(address);
                }
            }
            _ => {}
        }
    }
    found
}

pub(crate) fn find_material_tables(rom: &[u8], geo: GeoCommandSet) -> MaterialTables {
    if geo == GeoCommandSet::Standard {
        return MaterialTables {
            layered: find_frames(rom).map(|[blue_flame, red_flame, coin]| LayeredMaterials {
                red_flame,
                blue_flame,
                others: loaded_addresses(rom).into_iter().chain([coin]).collect(),
            }),
            ..MaterialTables::default()
        };
    }
    let links = find_links(rom);
    let Some(alpha_start) = links.len().checked_sub(OPAQUE_LINKS + ALPHA_LINKS) else {
        return MaterialTables::default();
    };
    let (rest, opaque) = links.split_at(links.len() - OPAQUE_LINKS);
    MaterialTables {
        opaque: opaque.to_vec(),
        alpha: rest[alpha_start..].to_vec(),
        transparent: rest[SHADOW_LINKS..alpha_start].to_vec(),
        layered: None,
    }
}

impl MaterialTables {
    pub fn batch(&self, layer: u8, batch: u16) -> Option<u32> {
        let links = match layer {
            OPAQUE_LAYER => &self.opaque,
            layer if ALPHA_LAYERS.contains(&layer) => &self.alpha,
            _ => &self.transparent,
        };
        links.get(batch as usize).copied()
    }

    pub fn for_layer(&self, banks: &SegmentBanks, layer: u8, list: &DisplayList) -> Option<u32> {
        let layered = self.layered.as_ref()?;
        if !has_only_triangles(list) {
            return None;
        }
        let distance = |material: u32| {
            let (near, far) = (split_segmented(material), split_segmented(list.address));
            (near.0 == far.0)
                .then(|| near.1.abs_diff(far.1))
                .filter(|d| *d < MAX_DISTANCE)
        };
        if distance(layered.red_flame).is_some() {
            let is_blue = layer.is_multiple_of(2);
            return Some(if is_blue {
                layered.blue_flame
            } else {
                layered.red_flame
            });
        }
        layered
            .others
            .iter()
            .filter_map(|m| Some((distance(*m)?, *m)))
            .filter(|(_, m)| is_material(&parse_display_list(banks, *m, list.area)))
            .min()
            .map(|(_, m)| m)
    }
}

fn is_material(list: &DisplayList) -> bool {
    use Fast3DCommandKind as K;
    let commands = list.flatten();
    list.stops().is_empty()
        && commands
            .iter()
            .any(|n| matches!(n.command.kind, K::SetTextureImage { .. }))
        && !commands
            .iter()
            .any(|n| matches!(n.command.kind, K::Vertex { .. } | K::IndexedVertex { .. }))
}

fn has_only_triangles(list: &DisplayList) -> bool {
    use Fast3DCommandKind as K;
    let commands = list.flatten();
    !commands.is_empty()
        && commands.iter().all(|n| {
            matches!(
                n.command.kind,
                K::Vertex { .. }
                    | K::IndexedVertex { .. }
                    | K::Triangle1 { .. }
                    | K::IndexedTriangles { .. }
                    | K::TriangleSnake { .. }
                    | K::ContinueSnake { .. }
                    | K::PipeSync
                    | K::DisplayList { .. }
                    | K::EndDisplayList
            )
        })
}
