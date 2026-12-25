use crate::viewer::floors::{effect_color, hard_color};
use glam::{Quat, Vec3};
use quad64_sm64::{CollisionMap, FloorEffect};
use std::collections::BTreeSet;

pub fn surface_kinds(map: &CollisionMap) -> BTreeSet<u16> {
    map.surfaces.iter().map(|s| s.kind).collect()
}

fn turned(effect: FloorEffect, degrees: f32) -> [u8; 3] {
    let color = Vec3::from(effect_color(effect).map(f32::from));
    let turn = Quat::from_axis_angle(Vec3::ONE.normalize(), degrees.to_radians());
    (turn * color)
        .to_array()
        .map(|c| c.round().clamp(0.0, 255.0) as u8)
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
        0x00 => effect_color(E::Default),
        0x29 => [0xC4, 0xB4, 0x9E],
        0x01 => effect_color(E::Burning),
        0x0A => [0x8C, 0x0F, 0x1E],
        0x09 => effect_color(E::Slow),
        0x07 => effect_color(E::SuperSlippery),

        0x15 => effect_color(E::NotSlippery),
        0x37 => hard_color(effect_color(E::NotSlippery)),
        0x7A => turned(E::NotSlippery, 25.0),
        0x14 => effect_color(E::Slippery),
        0x2A => turned(E::Slippery, -12.0),
        0x35 => hard_color(effect_color(E::Slippery)),
        0x79 => turned(E::Slippery, 12.0),
        0x2E => [0xD2, 0xF4, 0xFF],
        0x13 => effect_color(E::VerySlippery),
        0x36 => hard_color(effect_color(E::VerySlippery)),
        0x73..=0x75 => turned(E::VerySlippery, 5.0 * f32::from(kind - 0x72)),
        0x78 => turned(E::VerySlippery, -10.0),
        0x30 => effect_color(E::Hard),

        0x0D => [0x14, 0x46, 0xB4],
        0x0E => effect_color(E::FlowingWater),
        0x21 => effect_color(E::Quicksand),
        0x25 => turned(E::Quicksand, 6.0),
        0x26 => turned(E::Quicksand, 12.0),
        0x27 => turned(E::Quicksand, 18.0),
        0x22 => turned(E::Quicksand, -4.0),
        0x24 => turned(E::Quicksand, -7.0),
        0x23 => turned(E::Quicksand, -10.0),
        0x2D => turned(E::Quicksand, -13.0),
        0x2C => effect_color(E::HorizontalWind),
        0x38 => effect_color(E::VerticalWind),

        0x32 => effect_color(E::Warp),
        0x2F => turned(E::Warp, 5.0),
        0x1B..=0x1E => turned(E::Warp, 5.0 * f32::from(kind - 0x19)),
        0xFD => turned(E::Warp, 40.0),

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

    #[test]
    fn hard_types_are_paler_but_not_darker() {
        let luma =
            |[r, g, b]: [u8; 3]| 0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b);
        let spread = |c: [u8; 3]| c.iter().max().unwrap() - c.iter().min().unwrap();
        for (hard, soft) in [(0x35, 0x14), (0x36, 0x13), (0x37, 0x15)] {
            let (hard, soft) = (surface_color(hard), surface_color(soft));
            assert!((luma(hard) - luma(soft)).abs() < 2.0);
            assert!(spread(hard).abs_diff(spread(soft) / 2) < 3);
        }
    }
}
