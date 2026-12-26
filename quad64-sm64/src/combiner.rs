use crate::fast3d::TextureFilter;
use crate::render_mode::{AlphaMode, LayerModes, RenderMode};
use serde::{Deserialize, Serialize};

const CYCLE_TYPE_SHIFT: u32 = 20;
const PALETTE_TYPE_SHIFT: u32 = 14;
const FILTER_SHIFT: u32 = 12;
const POINT_FILTER: u32 = 0;
const BILINEAR_FILTER: u32 = 2;
const IA_PALETTE: u32 = 3;
const ONE_CYCLE: u32 = 0;
const TWO_CYCLE: u32 = 1;
const RENDER_MODE_SHIFT: u8 = 3;
const SHADE_MUX: u64 = 0xFF_FFFF_FFFE_793C;

#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CombinerInput {
    Combined,
    Texel0,
    Texel1,
    Primitive,
    Shade,
    Environment,
    One,
    Zero,
    CombinedAlpha,
    Texel0Alpha,
    Texel1Alpha,
    PrimitiveAlpha,
    ShadeAlpha,
    EnvironmentAlpha,
    PrimitiveLod,
    Noise,
}

use CombinerInput as I;

impl CombinerInput {
    fn common(selector: u32) -> Self {
        match selector {
            0 => I::Combined,
            1 => I::Texel0,
            2 => I::Texel1,
            3 => I::Primitive,
            4 => I::Shade,
            5 => I::Environment,
            _ => I::Zero,
        }
    }

    fn color_a(selector: u32) -> Self {
        match selector {
            6 => I::One,
            7 => I::Noise,
            s => Self::common(s),
        }
    }

    fn color_c(selector: u32) -> Self {
        match selector {
            7 => I::CombinedAlpha,
            8 => I::Texel0Alpha,
            9 => I::Texel1Alpha,
            10 => I::PrimitiveAlpha,
            11 => I::ShadeAlpha,
            12 => I::EnvironmentAlpha,
            14 => I::PrimitiveLod,
            s => Self::common(s),
        }
    }

    fn one_or_common(selector: u32) -> Self {
        match selector {
            6 => I::One,
            s => Self::common(s),
        }
    }

    fn alpha_c(selector: u32) -> Self {
        match selector {
            0 => I::Zero,
            6 => I::PrimitiveLod,
            s => Self::common(s),
        }
    }

    // The RDP pipelines texels: its second cycle sees the other tile under each name.
    fn in_second_cycle(self) -> Self {
        match self {
            I::Texel0 => I::Texel1,
            I::Texel1 => I::Texel0,
            I::Texel0Alpha => I::Texel1Alpha,
            I::Texel1Alpha => I::Texel0Alpha,
            input => input,
        }
    }
}

/// `(a - b) * c + d`
pub type CombinerTerms = [CombinerInput; 4];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CombinerCycle {
    pub color: CombinerTerms,
    pub alpha: CombinerTerms,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Combiner {
    pub cycles: [CombinerCycle; 2],
}

impl CombinerCycle {
    const PASS: Self = Self {
        color: [I::Zero, I::Zero, I::Zero, I::Combined],
        alpha: [I::Zero, I::Zero, I::Zero, I::Combined],
    };

    fn decode(mux: u64) -> [Self; 2] {
        let bits = |shift: u32, length: u32| (mux >> shift) as u32 & ((1 << length) - 1);
        let first = CombinerCycle {
            color: [
                I::color_a(bits(52, 4)),
                I::common(bits(28, 4)),
                I::color_c(bits(47, 5)),
                I::one_or_common(bits(15, 3)),
            ],
            alpha: [
                I::one_or_common(bits(44, 3)),
                I::one_or_common(bits(12, 3)),
                I::alpha_c(bits(41, 3)),
                I::one_or_common(bits(9, 3)),
            ],
        };
        let second = CombinerCycle {
            color: [
                I::color_a(bits(37, 4)),
                I::common(bits(24, 4)),
                I::color_c(bits(32, 5)),
                I::one_or_common(bits(6, 3)),
            ],
            alpha: [
                I::one_or_common(bits(21, 3)),
                I::one_or_common(bits(3, 3)),
                I::alpha_c(bits(18, 3)),
                I::one_or_common(bits(0, 3)),
            ],
        };
        [first, second]
    }
}

impl Combiner {
    pub fn one_cycle(mux: u64) -> Self {
        let [_, cycle] = CombinerCycle::decode(mux);
        Self {
            cycles: [cycle, CombinerCycle::PASS],
        }
    }

    /// What old plugins drew, unlike the console, for lists that forget to turn on the second cycle.
    pub fn first_cycle(mux: u64) -> Self {
        let [cycle, _] = CombinerCycle::decode(mux);
        Self {
            cycles: [cycle, CombinerCycle::PASS],
        }
    }

    pub fn two_cycle(mux: u64) -> Self {
        let [first, second] = CombinerCycle::decode(mux);
        Self {
            cycles: [
                first,
                CombinerCycle {
                    color: second.color.map(I::in_second_cycle),
                    alpha: second.alpha.map(I::in_second_cycle),
                },
            ],
        }
    }

    fn is_texture_and_shade(&self) -> bool {
        let mut colors = self.cycles.iter().flat_map(|c| c.color);
        let is_plain = colors.clone().all(|input| {
            matches!(
                input,
                I::Combined | I::Texel0 | I::Texel0Alpha | I::Shade | I::Zero | I::One
            )
        });
        is_plain && colors.any(|input| matches!(input, I::Texel0 | I::Texel0Alpha | I::Shade))
    }

    pub fn uses(&self, inputs: &[CombinerInput]) -> bool {
        self.cycles
            .iter()
            .flat_map(|c| c.color.iter().chain(&c.alpha))
            .any(|i| inputs.contains(i))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CulledFace {
    Back,
    Front,
}

/// Translucent surfaces show what is behind them, so the way they are drawn matters more.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Translucency {
    pub layer: u8,
    pub culled: Option<CulledFace>,
    pub writes_depth: bool,
    pub is_decal: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CombinedMaterial {
    pub combiner: Combiner,
    pub environment: [u8; 4],
    pub primitive: [u8; 4],
    pub primitive_lod: u8,
    pub alpha: AlphaMode,
    pub translucency: Option<Translucency>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct CombinerState {
    pub mux: Option<u64>,
    pub environment: [u8; 4],
    pub primitive: [u8; 4],
    pub primitive_lod: u8,
    pub culled: [bool; 2],
    pub is_legacy: bool,
    other_mode_h: u32,
    render_mode: Option<u32>,
    layer: u8,
    layer_mode: RenderMode,
}

impl Default for CombinerState {
    fn default() -> Self {
        Self {
            mux: None,
            environment: [0xFF; 4],
            primitive: [0xFF; 4],
            primitive_lod: 0,
            culled: [true, false],
            is_legacy: false,
            other_mode_h: BILINEAR_FILTER << FILTER_SHIFT,
            render_mode: None,
            layer: 1,
            layer_mode: LayerModes::default().mode(1),
        }
    }
}

impl CombinerState {
    pub fn set_other_mode_h(&mut self, shift: u8, length: u8, data: u32) {
        let mask = 1u64
            .checked_shl(length.into())
            .and_then(|bit| (bit - 1).checked_shl(shift.into()))
            .unwrap_or_default() as u32;
        self.other_mode_h = (self.other_mode_h & !mask) | data;
    }

    pub fn set_other_mode_l(&mut self, shift: u8, data: u32) {
        if shift == RENDER_MODE_SHIFT {
            self.render_mode = Some(data);
        }
    }

    pub fn set_other_modes(&mut self, high: u32, low: u32) {
        self.other_mode_h = high & 0xFF_FFFF;
        self.render_mode = Some(low);
    }

    pub fn start_layer(&mut self, layer: u8, modes: &LayerModes) {
        self.render_mode = None;
        self.layer = layer;
        self.layer_mode = modes.mode(layer);
    }

    pub fn turn_texture_off(&mut self) {
        if self.is_legacy {
            self.mux = Some(SHADE_MUX);
        }
    }

    fn one_cycle(&self, mux: u64) -> Combiner {
        if self.is_legacy {
            Combiner::first_cycle(mux)
        } else {
            Combiner::one_cycle(mux)
        }
    }

    pub fn change_culling(&mut self, face_bits: [u32; 2], keep: u32, set: u32) {
        for (is_culled, bit) in self.culled.iter_mut().zip(face_bits) {
            *is_culled = (*is_culled && keep & bit != 0) || set & bit != 0;
        }
    }

    pub fn filter(&self) -> TextureFilter {
        match (self.other_mode_h >> FILTER_SHIFT) & 3 {
            POINT_FILTER => TextureFilter::Point,
            _ => TextureFilter::Linear,
        }
    }

    pub fn has_ia_palette(&self) -> bool {
        (self.other_mode_h >> PALETTE_TYPE_SHIFT) & 3 == IA_PALETTE
    }

    /// Lists that set no combiner get the texture of the game's default one.
    pub fn uses(&self, inputs: &[CombinerInput]) -> bool {
        let Some(mux) = self.mux else {
            return inputs.contains(&I::Texel0);
        };
        match (self.other_mode_h >> CYCLE_TYPE_SHIFT) & 3 {
            TWO_CYCLE => Combiner::two_cycle(mux).uses(inputs),
            _ => self.one_cycle(mux).uses(inputs),
        }
    }

    fn translucency(&self, mode: RenderMode) -> Option<Translucency> {
        (mode.alpha == AlphaMode::Translucent).then_some(Translucency {
            layer: self.layer,
            culled: match self.culled {
                [true, _] => Some(CulledFace::Back),
                [false, true] => Some(CulledFace::Front),
                [false, false] => None,
            },
            writes_depth: mode.writes_depth,
            is_decal: mode.is_decal,
        })
    }

    pub fn material(&self) -> Option<CombinedMaterial> {
        let cycle_type = (self.other_mode_h >> CYCLE_TYPE_SHIFT) & 3;
        let mode = self.render_mode.map_or(self.layer_mode, |mode| {
            RenderMode::decode(mode, cycle_type == TWO_CYCLE)
        });
        let combiner = match cycle_type {
            ONE_CYCLE => Some(self.one_cycle(self.mux?))
                .filter(|c| mode.alpha != AlphaMode::Cutout || !c.is_texture_and_shade()),
            TWO_CYCLE => Some(Combiner::two_cycle(self.mux?)),
            _ => None,
        }?;
        let used = |inputs: &[I], color| {
            if combiner.uses(inputs) { color } else { [0; 4] }
        };
        Some(CombinedMaterial {
            combiner,
            environment: used(&[I::Environment, I::EnvironmentAlpha], self.environment),
            primitive: used(&[I::Primitive, I::PrimitiveAlpha], self.primitive),
            primitive_lod: if combiner.uses(&[I::PrimitiveLod]) {
                self.primitive_lod
            } else {
                0
            },
            alpha: mode.alpha,
            translucency: self.translucency(mode),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surfaces_without_texture_or_shade_need_a_combiner() {
        let black = Combiner::one_cycle(0xFF_FFFF_FFFF_FDFE);
        assert_eq!(black.cycles[0].color, [I::Zero; 4]);
        assert!(!black.is_texture_and_shade());
        assert!(Combiner::one_cycle(0xFF_FFFF_FFFE_793C).is_texture_and_shade());
    }

    #[test]
    fn second_cycle_reads_the_other_texel() {
        let fade = Combiner::two_cycle(0x15_FE04_5FFE_FFFE);
        assert_eq!(
            fade.cycles[0].color,
            [I::Texel0, I::Environment, I::ShadeAlpha, I::Environment]
        );
        assert_eq!(
            fade.cycles[1].color,
            [I::Combined, I::Zero, I::Shade, I::Zero]
        );
        assert_eq!(fade.cycles[1].alpha, [I::Zero, I::Zero, I::Zero, I::One]);
        assert!(!fade.uses(&[I::Texel1, I::Texel1Alpha]));

        let late_texel = Combiner::two_cycle(0x12_FE24_F0FF_FFFE);
        assert_eq!(
            late_texel.cycles[1].color,
            [I::Texel1, I::Combined, I::Shade, I::Zero]
        );
    }

    #[test]
    fn textures_are_filtered_unless_a_list_turns_it_off() {
        let mut state = CombinerState::default();
        assert_eq!(state.filter(), TextureFilter::Linear);
        state.set_other_mode_h(20, 2, 0x10_0000);
        assert_eq!(state.filter(), TextureFilter::Linear);
        state.set_other_mode_h(12, 2, 0);
        assert_eq!(state.filter(), TextureFilter::Point);
        state.set_other_modes(0x2000, 0);
        assert_eq!(state.filter(), TextureFilter::Linear);
    }

    #[test]
    fn legacy_lists_may_forget_the_second_cycle_or_the_combiner() {
        const FOG: u64 = 0x12_7FFF_FFFF_F838;
        let state = |is_legacy| CombinerState {
            mux: Some(FOG),
            is_legacy,
            ..CombinerState::default()
        };
        let texel = [I::Texel0];
        let mut legacy = state(true);
        assert!(legacy.uses(&texel));
        assert_eq!(
            legacy.material().unwrap().combiner,
            Combiner::first_cycle(FOG)
        );
        assert!(!state(false).uses(&texel));

        legacy.set_other_mode_h(20, 2, 0x10_0000);
        assert_eq!(
            legacy.material().unwrap().combiner,
            Combiner::two_cycle(FOG)
        );

        legacy.turn_texture_off();
        assert!(!legacy.uses(&texel));
        let mut accurate = state(false);
        accurate.turn_texture_off();
        assert_eq!(accurate.mux, Some(FOG));
    }

    #[test]
    fn only_cut_out_texture_times_shade_needs_no_material() {
        let mut state = CombinerState {
            mux: Some(0x12_7E24_FFFF_FBFD),
            environment: [0x86, 0xC1, 0xCB, 0xFF],
            ..CombinerState::default()
        };
        assert_eq!(state.material().unwrap().alpha, AlphaMode::Opaque);
        state.start_layer(4, &LayerModes::default());
        assert_eq!(state.material(), None);
        state.set_other_mode_h(20, 2, 0x10_0000);
        state.mux = Some(0x15_FE04_5FFE_FFFE);
        state.start_layer(4, &LayerModes::default());
        let material = state.material().unwrap();
        assert_eq!(material.environment, [0x86, 0xC1, 0xCB, 0xFF]);
        assert_eq!(material.primitive, [0; 4]);
        assert_eq!(material.alpha, AlphaMode::Cutout);
        state.set_other_mode_l(3, 0x0C19_2230);
        assert_eq!(state.material().unwrap().alpha, AlphaMode::Opaque);
        state.set_other_mode_l(3, 0x0050_4A50);
        assert_eq!(state.material().unwrap().alpha, AlphaMode::Translucent);
        state.set_other_mode_h(20, 2, 0);
        state.mux = Some(0xFF_FFFF_FFFE_FB7D);
        let flat = state.material().unwrap();
        assert_eq!(
            flat.combiner.cycles[0].color,
            [I::Zero, I::Zero, I::Zero, I::Environment]
        );
        assert_eq!(flat.combiner.cycles[1], CombinerCycle::PASS);
        assert_eq!(flat.environment, [0x86, 0xC1, 0xCB, 0xFF]);
    }

    #[test]
    fn translucent_texture_times_shade_keeps_its_alpha_and_culling() {
        let mut state = CombinerState {
            mux: Some(0x12_7E24_FFFF_FBFD),
            environment: [0xFE, 0xFE, 0xFE, 0x6F],
            ..CombinerState::default()
        };
        assert_eq!(state.material().unwrap().translucency, None);
        state.start_layer(5, &LayerModes::default());
        let water = state.material().unwrap();
        assert_eq!(water.environment[3], 0x6F);
        let translucency = water.translucency.unwrap();
        assert_eq!(translucency.layer, 5);
        assert_eq!(translucency.culled, Some(CulledFace::Back));
        assert!(!translucency.writes_depth);
        state.change_culling([0x400, 0x200], !0x400, 0);
        let culled = |state: &CombinerState| state.material().unwrap().translucency.unwrap().culled;
        assert_eq!(culled(&state), None);
        state.change_culling([0x400, 0x200], !0, 0x200);
        assert_eq!(culled(&state), Some(CulledFace::Front));
    }
}
