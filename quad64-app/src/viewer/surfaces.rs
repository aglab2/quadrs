use crate::viewer::floors::effect_color;
use quad64_sm64::{CollisionMap, FloorEffect};
use std::collections::BTreeSet;

const SHADE_STEP: f32 = 0.09;

pub fn surface_kinds(map: &CollisionMap) -> BTreeSet<u16> {
    map.surfaces.iter().map(|s| s.kind).collect()
}

fn shade(effect: FloorEffect, step: u16) -> [u8; 3] {
    let brightness = 1.0 - SHADE_STEP * f32::from(step);
    effect_color(effect).map(|c| (f32::from(c) * brightness) as u8)
}

fn generated_color(kind: u16) -> [u8; 3] {
    let hue = (f32::from(kind) * 0.618_034).fract() * 6.0;
    let level = [0.95, 0.75, 0.55][usize::from(kind % 3)];
    [2.0, 0.0, 4.0].map(|offset| {
        let h = (hue + offset) % 6.0;
        let ramp = (2.0 - (h - 2.0f32).abs()).clamp(0.0, 1.0);
        (level * (0.35 + 0.65 * ramp) * 255.0).round() as u8
    })
}

pub fn surface_color(kind: u16) -> [u8; 3] {
    use FloorEffect as E;
    match kind {
        0x00 => shade(E::Default, 0),
        0x29 => shade(E::Default, 2),
        0x01 => shade(E::Burning, 0),
        0x0A => [0x8C, 0x0F, 0x1E],
        0x09 => shade(E::Slow, 0),
        0x07 => shade(E::SuperSlippery, 0),

        0x15 => shade(E::NotSlippery, 0),
        0x37 => shade(E::NotSlippery, 2),
        0x7A => shade(E::NotSlippery, 4),
        0x14 => shade(E::Slippery, 0),
        0x2A => shade(E::Slippery, 1),
        0x35 => shade(E::Slippery, 2),
        0x79 => shade(E::Slippery, 3),
        0x2E => [0xD2, 0xF4, 0xFF],
        0x13 => shade(E::VerySlippery, 0),
        0x36 => shade(E::VerySlippery, 1),
        0x73..=0x75 => shade(E::VerySlippery, kind - 0x73 + 2),
        0x78 => shade(E::VerySlippery, 5),
        0x30 => shade(E::Hard, 0),

        0x0D => [0x14, 0x46, 0xB4],
        0x0E => shade(E::FlowingWater, 0),
        0x21 => shade(E::Quicksand, 0),
        0x25 => shade(E::Quicksand, 1),
        0x26 => shade(E::Quicksand, 2),
        0x27 => shade(E::Quicksand, 3),
        0x22 => shade(E::Quicksand, 4),
        0x24 => shade(E::Quicksand, 5),
        0x23 => shade(E::Quicksand, 6),
        0x2D => shade(E::Quicksand, 7),
        0x2C => shade(E::HorizontalWind, 0),
        0x38 => shade(E::VerticalWind, 0),

        0x32 => shade(E::Warp, 0),
        0x2F => shade(E::Warp, 1),
        0x1B..=0x1E => shade(E::Warp, kind - 0x1B + 2),
        0xFD => shade(E::Warp, 6),

        0x05 => [0xF0, 0x8C, 0x3C],
        0x12 => [0x50, 0x50, 0x50],
        0x16 => [0x2F, 0x7D, 0x32],
        0x28 => [0x7A, 0x5C, 0x46],
        0x68 => [0xA0, 0x78, 0x5A],
        0x7B => [0x5F, 0xD7, 0xB4],
        0xFF => [0x5A, 0x32, 0x14],
        0x76 => [0x8C, 0xA0, 0xB4],
        0x77 => [0x78, 0x8C, 0xA0],
        _ => generated_color(kind),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_type_has_its_own_color() {
        let colors: BTreeSet<[u8; 3]> = (0..=0xFF).map(surface_color).collect();
        assert_eq!(colors.len(), 0x100);
    }

    #[test]
    fn grip_has_the_colors_of_the_floor_effects() {
        for (kind, effect) in [
            (0x00, FloorEffect::Default),
            (0x13, FloorEffect::VerySlippery),
            (0x14, FloorEffect::Slippery),
            (0x15, FloorEffect::NotSlippery),
        ] {
            assert_eq!(surface_color(kind), effect_color(effect));
        }
    }
}
