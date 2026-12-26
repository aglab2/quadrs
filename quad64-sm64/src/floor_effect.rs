use serde::{Deserialize, Serialize};

const TERRAIN_KIND: u16 = 7;
const SLIDE_TERRAIN: u16 = 6;

const COS_1: f32 = 0.999_847_7;
const COS_10: f32 = 0.984_807_7;
const COS_15: f32 = 0.965_925_8;
const COS_20: f32 = 0.939_692_6;
const COS_30: f32 = 0.866_025_4;
const COS_38: f32 = 0.788_010_8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum FloorEffect {
    Default,
    NotSlippery,
    Slippery,
    VerySlippery,
    SuperSlippery,
    Burning,
    Quicksand,
    Death,
    Warp,
    HorizontalWind,
    VerticalWind,
    FlowingWater,
    Slow,
    Hard,
}

impl FloorEffect {
    pub const ALL: [Self; 14] = [
        Self::Default,
        Self::NotSlippery,
        Self::Slippery,
        Self::VerySlippery,
        Self::SuperSlippery,
        Self::Burning,
        Self::Quicksand,
        Self::Death,
        Self::Warp,
        Self::HorizontalWind,
        Self::VerticalWind,
        Self::FlowingWater,
        Self::Slow,
        Self::Hard,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::NotSlippery => "Not slippery",
            Self::Slippery => "Slippery",
            Self::VerySlippery => "Very slippery",
            Self::SuperSlippery => "Super slippery",
            Self::Burning => "Burning",
            Self::Quicksand => "Quicksand",
            Self::Death => "Death",
            Self::Warp => "Warp",
            Self::HorizontalWind => "Horizontal wind",
            Self::VerticalWind => "Vertical wind",
            Self::FlowingWater => "Flowing water",
            Self::Slow => "Slow",
            Self::Hard => "Hard",
        }
    }

    pub fn is_walkable(self) -> bool {
        match self {
            Self::Default
            | Self::NotSlippery
            | Self::Slippery
            | Self::VerySlippery
            | Self::SuperSlippery
            | Self::HorizontalWind
            | Self::FlowingWater
            | Self::Slow
            | Self::Hard => true,
            Self::Burning | Self::Quicksand | Self::Death | Self::Warp | Self::VerticalWind => {
                false
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Steepness {
    Stand,
    SteepJump,
    Slide,
}

impl Steepness {
    pub const ALL: [Self; 3] = [Self::Stand, Self::SteepJump, Self::Slide];

    pub fn label(self) -> &'static str {
        match self {
            Self::Stand => "Stand",
            Self::SteepJump => "Steep jump",
            Self::Slide => "Slide",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Grip {
    Default,
    Not,
    Slippery,
    Very,
    Super,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FloorRules {
    pub super_slippery: Option<u16>,
    pub without_steep_jumps: Option<u16>,
}

impl FloorRules {
    pub const RETAIL: Self = Self {
        super_slippery: None,
        without_steep_jumps: None,
    };
    pub const HACKERSM64: Self = Self {
        super_slippery: Some(0x07),
        without_steep_jumps: Some(0x15),
    };

    fn grip(&self, kind: u16, terrain: u16) -> Grip {
        match kind {
            _ if self.super_slippery == Some(kind) => Grip::Super,
            0x13 | 0x2E | 0x36 | 0x73..=0x75 | 0x78 => Grip::Very,
            0x14 | 0x2A | 0x35 | 0x79 => Grip::Slippery,
            0x15 | 0x37 | 0x7A => Grip::Not,
            _ if is_slide(terrain) => Grip::Very,
            _ => Grip::Default,
        }
    }

    pub fn effects(&self, kind: u16, terrain: u16) -> (FloorEffect, Option<FloorEffect>) {
        use FloorEffect as E;
        let own = match kind {
            0x01 => (E::Burning, None),
            0x09 => (E::Slow, None),
            0x0A => (E::Death, None),
            0x0E => (E::FlowingWater, None),
            0x1B..=0x1E | 0x2F | 0x32 | 0xD3..=0xFD => (E::Warp, None),
            0x21 | 0x25..=0x27 => (E::Quicksand, None),
            0x22..=0x24 | 0x2D => (E::Quicksand, Some(E::Death)),
            0x2C => (E::HorizontalWind, None),
            0x30 => (E::Hard, None),
            0x38 => (E::VerticalWind, Some(E::Death)),
            _ => (E::Default, None),
        };
        if own.0 != E::Default {
            return own;
        }
        let effect = match self.grip(kind, terrain) {
            Grip::Default => E::Default,
            Grip::Not => E::NotSlippery,
            Grip::Slippery => E::Slippery,
            Grip::Very => E::VerySlippery,
            Grip::Super => E::SuperSlippery,
        };
        let hard = matches!(kind, 0x35..=0x37).then_some(E::Hard);
        (effect, hard)
    }

    pub fn slides(&self, kind: u16, terrain: u16, normal_y: f32) -> bool {
        (is_slide(terrain) && normal_y < COS_1)
            || match self.grip(kind, terrain) {
                Grip::Super => true,
                Grip::Very => normal_y <= COS_10,
                Grip::Slippery => normal_y <= COS_20,
                Grip::Default => normal_y <= COS_38,
                Grip::Not => normal_y <= 0.0,
            }
    }

    pub fn makes_steep_jumps(&self, kind: u16, terrain: u16, normal_y: f32) -> bool {
        match self.grip(kind, terrain) {
            Grip::Super => true,
            _ if self.without_steep_jumps == Some(kind) => false,
            Grip::Very => normal_y <= COS_15,
            Grip::Slippery => normal_y <= COS_20,
            Grip::Default | Grip::Not => normal_y <= COS_30,
        }
    }

    pub fn floor(&self, corners: [[i16; 3]; 3], kind: u16, terrain: u16, normal_y: f32) -> Floor {
        let (effect, second_effect) = self.effects(kind, terrain);
        let steep_jump = self.makes_steep_jumps(kind, terrain, normal_y);
        let steepness = if self.slides(kind, terrain, normal_y) {
            Steepness::Slide
        } else if steep_jump {
            Steepness::SteepJump
        } else {
            Steepness::Stand
        };
        Floor {
            corners,
            kind,
            effect,
            second_effect,
            steepness,
            steep_jump,
            degrees: normal_y.clamp(-1.0, 1.0).acos().to_degrees(),
        }
    }
}

fn is_slide(terrain: u16) -> bool {
    terrain & TERRAIN_KIND == SLIDE_TERRAIN
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Floor {
    pub corners: [[i16; 3]; 3],
    pub kind: u16,
    pub effect: FloorEffect,
    pub second_effect: Option<FloorEffect>,
    pub steepness: Steepness,
    pub steep_jump: bool,
    pub degrees: f32,
}

pub fn surface_name(kind: u16, rules: FloorRules) -> Option<&'static str> {
    Some(match kind {
        0x00 => "Default",
        0x01 => "Lava or frostbite",
        0x05 => "Hangable ceiling",
        _ if rules.super_slippery == Some(kind) => "Super slippery",
        0x07 => "Unused",
        0x09 => "Slow",
        0x0A => "Death plane",
        0x0B => "Close camera",
        0x0D => "Water",
        0x0E => "Flowing water",
        0x12 => "Intangible",
        0x13 => "Very slippery",
        0x14 => "Slippery",
        0x15 => "Not slippery",
        0x16 => "Vines",
        0x1A => "Merry-go-round music",
        0x1B..=0x1E => "Instant warp",
        0x21 => "Shallow quicksand",
        0x22 => "Deep quicksand",
        0x23 => "Instant quicksand",
        0x24 => "Deep moving quicksand",
        0x25 => "Shallow moving quicksand",
        0x26 => "Quicksand",
        0x27 => "Moving quicksand",
        0x28 => "Wall or cannon",
        0x29 => "Default with noise",
        0x2A => "Slippery with noise",
        0x2C => "Horizontal wind",
        0x2D => "Instant moving quicksand",
        0x2E => "Ice",
        0x2F => "Warp when looking up",
        0x30 => "Hard",
        0x32 => "Warp",
        0x33 => "Timer start",
        0x34 => "Timer stop",
        0x35 => "Hard, slippery",
        0x36 => "Hard, very slippery",
        0x37 => "Hard, not slippery",
        0x38 => "Vertical wind",
        0x65 => "Boss fight camera",
        0x66 => "Free roam camera",
        0x68 => "Wall kicks",
        0x69 => "8 direction camera",
        0x6E => "Camera to the middle",
        0x6F => "Camera to the right",
        0x70 => "Camera to the left",
        0x72 => "Camera boundary",
        0x73..=0x75 => "Very slippery with noise",
        0x76 | 0x77 => "No camera collision",
        0x78 => "Very slippery, no camera collision",
        0x79 => "Slippery, no camera collision",
        0x7A => "Switch",
        0x7B => "Vanish cap wall",
        0xA6..=0xD2 => "Painting wobble",
        0xD3..=0xFC => "Painting warp",
        0xFD => "Pool warp",
        0xFF => "Trapdoor",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const GRASS: u16 = 0;

    fn steepness(rules: FloorRules, kind: u16, terrain: u16, degrees: f32) -> Steepness {
        let normal = degrees.to_radians().cos();
        rules.floor([[0; 3]; 3], kind, terrain, normal).steepness
    }

    #[test]
    fn limits_depend_on_how_slippery_a_floor_is() {
        use Steepness::{Slide, Stand, SteepJump};
        for (kind, limits) in [
            (0x15, [(29.5, Stand), (30.5, SteepJump), (85.0, SteepJump)]),
            (0x00, [(29.5, Stand), (30.5, SteepJump), (38.5, Slide)]),
            (0x14, [(19.5, Stand), (20.5, Slide), (85.0, Slide)]),
            (0x13, [(9.5, Stand), (10.5, Slide), (15.5, Slide)]),
        ] {
            for (degrees, want) in limits {
                let got = steepness(FloorRules::RETAIL, kind, GRASS, degrees);
                assert_eq!(got, want, "{kind:02X} at {degrees}");
            }
        }
    }

    #[test]
    fn slide_terrain_makes_every_floor_slide() {
        let rules = FloorRules::RETAIL;
        for kind in [0x00, 0x14, 0x15] {
            assert_eq!(steepness(rules, kind, 6, 0.5), Steepness::Stand);
            assert_eq!(steepness(rules, kind, 6, 1.5), Steepness::Slide);
        }
        assert_eq!(rules.effects(0x00, 6).0, FloorEffect::VerySlippery);
        assert_eq!(rules.effects(0x15, 6).0, FloorEffect::NotSlippery);
        assert_eq!(rules.effects(0x01, 6).0, FloorEffect::Burning);
    }

    #[test]
    fn hackersm64_has_its_own_rules() {
        let (retail, hacker) = (FloorRules::RETAIL, FloorRules::HACKERSM64);
        assert_eq!(steepness(retail, 0x07, GRASS, 0.0), Steepness::Stand);
        assert_eq!(steepness(hacker, 0x07, GRASS, 0.0), Steepness::Slide);
        assert_eq!(retail.effects(0x07, GRASS).0, FloorEffect::Default);
        assert_eq!(hacker.effects(0x07, GRASS).0, FloorEffect::SuperSlippery);
        assert_eq!(steepness(retail, 0x15, GRASS, 50.0), Steepness::SteepJump);
        assert_eq!(steepness(hacker, 0x15, GRASS, 50.0), Steepness::Stand);
    }

    #[test]
    fn floors_with_two_effects_name_both() {
        let effects = |kind| FloorRules::RETAIL.effects(kind, GRASS);
        for (kind, first) in [
            (0x35, FloorEffect::Slippery),
            (0x36, FloorEffect::VerySlippery),
            (0x37, FloorEffect::NotSlippery),
        ] {
            assert_eq!(effects(kind), (first, Some(FloorEffect::Hard)));
        }
        let deadly = Some(FloorEffect::Death);
        assert_eq!(effects(0x38), (FloorEffect::VerticalWind, deadly));
        assert_eq!(effects(0x23), (FloorEffect::Quicksand, deadly));
        assert_eq!(effects(0x30), (FloorEffect::Hard, None));
    }

    #[test]
    fn type_7_is_named_after_the_rules_of_the_game() {
        assert_eq!(surface_name(0x07, FloorRules::RETAIL), Some("Unused"));
        assert_eq!(
            surface_name(0x07, FloorRules::HACKERSM64),
            Some("Super slippery")
        );
    }
}
