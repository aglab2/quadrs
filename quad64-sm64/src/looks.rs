use crate::animation::word;
use crate::behavior::{BehaviorCommandKind, parse_behavior_script};
use crate::level::ObjectData;
use crate::segments::Segments;
use crate::service::RomSession;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::LazyLock;

const ANIMATIONS_FIELD: u8 = 0x26;
const OBJECT_LOOKS_JSON: &str = include_str!("../data/ObjectLooks.json");

static NATIVE_LOOKS: LazyLock<HashMap<String, NativeLook>> = LazyLock::new(|| {
    let looks: Vec<NativeLook> =
        serde_json::from_str(OBJECT_LOOKS_JSON).expect("bundled ObjectLooks.json is valid");
    looks.into_iter().map(|l| (l.name.clone(), l)).collect()
});

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(untagged)]
enum NativeScale {
    Uniform(f32),
    Axes([f32; 3]),
}

impl From<NativeScale> for [f32; 3] {
    fn from(scale: NativeScale) -> Self {
        match scale {
            NativeScale::Uniform(scale) => [scale; 3],
            NativeScale::Axes(axes) => axes,
        }
    }
}

/// What the native code of a behavior sets, by the second parameter of the object. The last entry is for all higher ones.
#[derive(Debug, Deserialize)]
struct NativeLook {
    name: String,
    #[serde(default)]
    scale: Vec<Option<NativeScale>>,
    #[serde(default)]
    state: Vec<u16>,
    #[serde(default)]
    animation: Option<u8>,
}

fn for_parameter<T: Copy>(values: &[T], parameter: u8) -> Option<T> {
    values
        .get(usize::from(parameter))
        .or(values.last())
        .copied()
}

/// What a model is built from besides its geo layout.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Pose {
    pub state: u16,
    pub animation: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ObjectLook {
    pub scale: [f32; 3],
    pub faces_camera: bool,
    pub pose: Pose,
}

impl Default for ObjectLook {
    fn default() -> Self {
        Self {
            scale: [1.0; 3],
            faces_camera: false,
            pose: Pose::default(),
        }
    }
}

impl ObjectLook {
    fn from_script(banks: Segments, behavior: u32, native: Option<u8>) -> Self {
        use BehaviorCommandKind as K;
        let mut look = Self::default();
        let Ok(script) = parse_behavior_script(banks, behavior) else {
            return look;
        };
        let (mut animations, mut started) = (None, None);
        for command in &script.commands {
            match command.kind {
                K::BeginLoop => break,
                K::ScaleUniform { percent } if percent != 0 => {
                    look.scale = [f32::from(percent) / 100.0; 3];
                }
                K::Billboard => look.faces_camera = true,
                K::SetWord {
                    field: ANIMATIONS_FIELD,
                    value,
                } => animations = Some(value),
                K::Animate { index } => started = Some(index),
                _ => {}
            }
        }
        look.pose.animation = animations.and_then(|table| {
            let index = started.or(native).unwrap_or_default();
            word(banks, table + u32::from(index) * 4, None).ok()
        });
        look
    }
}

impl RomSession {
    pub fn object_look(&self, data: &ObjectData) -> ObjectLook {
        let Ok(segments) = self.segments() else {
            return ObjectLook::default();
        };
        let native = self
            .known_object(data.behavior)
            .and_then(|known| NATIVE_LOOKS.get(known.name.as_deref()?));
        let animation = native.and_then(|n| n.animation);
        let mut look = ObjectLook::from_script(segments, data.behavior, animation);
        if let Some(native) = native.filter(|_| !self.is_decomp()) {
            let parameter = data.behavior_params[1];
            if let Some(Some(scale)) = for_parameter(&native.scale, parameter) {
                look.scale = scale.into();
            }
            look.pose.state = for_parameter(&native.state, parameter).unwrap_or_default();
        }
        look
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object_table::KnownObject;

    #[test]
    fn native_looks_are_of_known_behaviors() {
        for name in NATIVE_LOOKS.keys() {
            assert!(KnownObject::named(name).is_some(), "{name}");
        }
    }

    #[test]
    fn the_last_value_is_for_all_higher_parameters() {
        let scales = &NATIVE_LOOKS["bhvFirePiranhaPlant"].scale;
        let of = |parameter| for_parameter(scales, parameter).unwrap();
        let want = [0.5, 2.0, 2.0, 2.0].map(|scale| Some(NativeScale::Uniform(scale)));
        assert_eq!([0, 1, 2, 255].map(of), want);
        assert_eq!(for_parameter::<u16>(&[], 1), None);
    }
}
