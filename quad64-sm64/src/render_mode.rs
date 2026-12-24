use crate::decomp::words;
use serde::{Deserialize, Serialize};

const MAX_CODE_END: usize = 0x20_0000;
const ALPHA_COMPARE: u32 = 0x0003;
const DITHERED_ALPHA: u32 = 0x0003;
const Z_COMPARE: u32 = 0x0010;
const Z_UPDATE: u32 = 0x0020;
const Z_MODE: u32 = 0x0C00;
const Z_MODE_DECAL: u32 = 0x0C00;
const CVG_X_ALPHA: u32 = 0x1000;
const FORCE_BLEND: u32 = 0x4000;
const SECOND_CYCLE_BLENDER: u32 = 0x3333_0000;
const FIRST_LAYER_WITHOUT_Z: u32 = 0x0C08_4000;
const BLEND_MEMORY: u32 = 1;
const BLEND_ONE_MINUS_ALPHA: u32 = 0;
const BLEND_ONE: u32 = 2;
const MIN_LAYERS: usize = 8;
const RETAIL_LAYERS: [u32; MIN_LAYERS] = [
    0x0044_2230,
    0x0044_2078,
    0x0044_2D58,
    0x0044_2478,
    0x0044_3078,
    0x0040_49D8,
    0x0040_4DD8,
    0x0040_45D8,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AlphaMode {
    Opaque,
    Cutout,
    Translucent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RenderMode {
    pub alpha: AlphaMode,
    pub writes_depth: bool,
    pub is_decal: bool,
}

impl RenderMode {
    pub fn decode(mode: u32, is_two_cycle: bool) -> Self {
        let last_cycle = if is_two_cycle { mode } else { mode >> 2 };
        let [color, factor] = [20, 16].map(|shift| (last_cycle >> shift) & 3);
        let has_blender =
            color == BLEND_MEMORY && matches!(factor, BLEND_ONE_MINUS_ALPHA | BLEND_ONE);
        let is_blended = mode & FORCE_BLEND != 0 || mode & ALPHA_COMPARE == DITHERED_ALPHA;
        Self {
            alpha: if has_blender && is_blended {
                AlphaMode::Translucent
            } else if mode & CVG_X_ALPHA != 0 {
                AlphaMode::Cutout
            } else {
                AlphaMode::Opaque
            },
            writes_depth: mode & Z_UPDATE != 0,
            is_decal: mode & Z_MODE == Z_MODE_DECAL,
        }
    }
}

/// The modes that the game sets for each layer before it draws the display lists of the layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayerModes(Vec<u32>);

impl Default for LayerModes {
    fn default() -> Self {
        Self(RETAIL_LAYERS.to_vec())
    }
}

impl LayerModes {
    pub fn find(rom: &[u8]) -> Option<Self> {
        let code: Vec<u32> = words(&rom[..rom.len().min(MAX_CODE_END)], 0)
            .map(|(_, w)| w)
            .collect();
        let is_mode = |w: u32| w & SECOND_CYCLE_BLENDER == 0 && w >> 16 != 0 && w & 0xFFF8 != 0;
        (0..code.len())
            .filter(|at| code[*at] == FIRST_LAYER_WITHOUT_Z)
            .find_map(|at| {
                let modes = code[at..].iter().take_while(|w| is_mode(**w));
                let count = modes.take_while(|w| **w & Z_COMPARE == 0).count();
                let with_z = code.get(at + count..at + 2 * count)?;
                let is_table =
                    count >= MIN_LAYERS && with_z.iter().all(|w| is_mode(*w) && w & Z_COMPARE != 0);
                is_table.then(|| Self(with_z.to_vec()))
            })
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn mode(&self, layer: u8) -> RenderMode {
        let last = self.0.len().saturating_sub(1);
        let mode = self.0.get(usize::from(layer).min(last));
        RenderMode::decode(mode.copied().unwrap_or(RETAIL_LAYERS[1]), false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forced_blending_alone_is_not_translucent() {
        let alpha = |mode, two| RenderMode::decode(mode, two).alpha;
        assert_eq!(alpha(0x0F0A_4000, false), AlphaMode::Opaque);
        assert_eq!(alpha(0x0F0A_4000, true), AlphaMode::Opaque);
        assert_eq!(alpha(0x0055_2230, false), AlphaMode::Opaque);
        assert_eq!(alpha(0x0055_3078, false), AlphaMode::Cutout);
        assert_eq!(alpha(0x0050_49D8, false), AlphaMode::Translucent);
        assert_eq!(alpha(0xC810_49D8, true), AlphaMode::Translucent);
        assert_eq!(alpha(0x0C18_4A50, true), AlphaMode::Translucent);
        assert_eq!(alpha(0x0040_0073, false), AlphaMode::Translucent);
    }

    #[test]
    fn retail_layers() {
        let layers = LayerModes::default();
        let flags = |layer| {
            let mode = layers.mode(layer);
            (mode.alpha, mode.writes_depth, mode.is_decal)
        };
        assert_eq!(flags(1), (AlphaMode::Opaque, true, false));
        assert_eq!(flags(4), (AlphaMode::Cutout, true, false));
        assert_eq!(flags(5), (AlphaMode::Translucent, false, false));
        assert_eq!(flags(6), (AlphaMode::Translucent, false, true));
        assert_eq!(flags(7), (AlphaMode::Translucent, false, false));
        assert_eq!(flags(200), flags(7));
    }

    #[test]
    fn layer_tables_of_any_length_are_found() {
        let without_z = [0x0C08_4000, 0x0C08_4000]
            .into_iter()
            .chain([0x0040_4240; 8]);
        let with_z = [0x0044_2230; 5].into_iter().chain([0x0040_4A50; 5]);
        let rom: Vec<u8> = [0x8000_0000u32]
            .into_iter()
            .chain(without_z)
            .chain(with_z)
            .chain([0x8000_0000])
            .flat_map(u32::to_be_bytes)
            .collect();
        let layers = LayerModes::find(&rom).unwrap();
        assert_eq!(layers.len(), 10);
        assert_eq!(layers.mode(4).alpha, AlphaMode::Opaque);
        assert_eq!(layers.mode(5).alpha, AlphaMode::Translucent);
        assert_eq!(LayerModes::find(&rom[..40]), None);
    }
}
