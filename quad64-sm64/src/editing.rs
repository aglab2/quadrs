use crate::combos::{ObjectCombo, ObjectCombos, undefined_combo_name};
use crate::fast3d::ModelSource;
use crate::level::{MacroObject, Object3D, ObjectData, PresetMacroEntry, SpecialObject};
use crate::service::{LevelObject, LoadedLevel};
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresetChoice {
    pub label: String,
    pub preset: PresetMacroEntry,
}

fn model_id_of(source: ModelSource) -> Option<u16> {
    match source {
        ModelSource::Area(_) => None,
        ModelSource::GeoModel(id) | ModelSource::DisplayListModel(id) => Some(id),
    }
}

impl LoadedLevel {
    pub fn model_address(&self, model_id: u16) -> Option<u32> {
        self.models
            .iter()
            .rev()
            .find(|m| model_id_of(m.source) == Some(model_id))
            .map(|m| m.entry)
    }

    pub fn find_combo<'a>(
        &self,
        combos: &'a ObjectCombos,
        model_id: u16,
        behavior: u32,
    ) -> Option<&'a ObjectCombo> {
        combos.find(
            model_id,
            self.model_address(model_id).unwrap_or(0),
            behavior,
        )
    }

    pub fn object_name(&self, combos: &ObjectCombos, data: &ObjectData) -> String {
        self.find_combo(combos, data.model_id, data.behavior)
            .map_or_else(
                || undefined_combo_name(data.model_id, data.behavior),
                |c| c.name.clone(),
            )
    }

    pub fn available_combos<'a>(&self, combos: &'a ObjectCombos) -> Vec<&'a ObjectCombo> {
        let mut out: Vec<&ObjectCombo> = self
            .models
            .iter()
            .filter_map(|m| Some((model_id_of(m.source)?, m.entry)))
            .flat_map(|(id, address)| combos.by_model(id, address))
            .chain(combos.without_model())
            .collect();
        out.sort_by(|a, b| {
            let key = |c: &ObjectCombo| (c.model_id, c.model_address, c.behavior);
            a.name.cmp(&b.name).then_with(|| key(a).cmp(&key(b)))
        });
        out
    }

    fn preset_name<'a>(
        &self,
        available: &[&'a ObjectCombo],
        p: &PresetMacroEntry,
    ) -> Option<&'a str> {
        let address = self.model_address(p.model_id)?;
        available
            .iter()
            .find(|c| {
                c.model_id == p.model_id && c.model_address == address && c.behavior == p.behavior
            })
            .map(|c| c.name.as_str())
    }

    pub fn macro_preset_choices(&self, combos: &ObjectCombos) -> Vec<PresetChoice> {
        let available = self.available_combos(combos);
        self.level
            .macro_object_presets
            .iter()
            .filter_map(|p| {
                let name = self.preset_name(&available, p)?;
                Some(PresetChoice {
                    label: format!(
                        "({}) {name} {{{}, {}}}",
                        p.preset_id, p.behavior_param1, p.behavior_param2
                    ),
                    preset: *p,
                })
            })
            .collect()
    }

    pub fn special_preset_choices(&self, combos: &ObjectCombos, length: u8) -> Vec<PresetChoice> {
        let available = self.available_combos(combos);
        let mut seen = BTreeSet::new();
        let presets = match length {
            12 => &self.level.special_object_presets_12,
            10 => &self.level.special_object_presets_10,
            _ => &self.level.special_object_presets_8,
        };
        presets
            .iter()
            .filter(|p| seen.insert(p.preset_id))
            .filter_map(|p| {
                Some(PresetChoice {
                    label: format!("({}) {}", p.preset_id, self.preset_name(&available, p)?),
                    preset: *p,
                })
            })
            .collect()
    }
}

fn apply_preset(preset_id: &mut u16, data: &mut ObjectData, preset: &PresetMacroEntry) {
    *preset_id = preset.preset_id;
    data.model_id = preset.model_id;
    data.behavior = preset.behavior;
    data.behavior_params[0] = preset.behavior_param1;
    data.behavior_params[1] = preset.behavior_param2;
}

impl Object3D {
    pub fn apply_combo(&mut self, combo: &ObjectCombo) {
        self.data.model_id = combo.model_id;
        self.data.behavior = combo.behavior;
        self.data.behavior_params = [0; 4];
        self.data.set_all_acts(true);
    }
}

impl MacroObject {
    pub fn apply_preset(&mut self, preset: &PresetMacroEntry) {
        apply_preset(&mut self.preset_id, &mut self.data, preset);
    }
}

impl SpecialObject {
    pub fn apply_preset(&mut self, preset: &PresetMacroEntry) {
        apply_preset(&mut self.preset_id, &mut self.data, preset);
    }
}

impl LevelObject {
    pub fn preset_id(&self) -> Option<u16> {
        match self {
            LevelObject::Regular(_) => None,
            LevelObject::Macro(o) => Some(o.preset_id),
            LevelObject::Special(o) => Some(o.preset_id),
        }
    }

    pub fn apply_preset(&mut self, preset: &PresetMacroEntry) -> bool {
        match self {
            LevelObject::Regular(_) => return false,
            LevelObject::Macro(o) => o.apply_preset(preset),
            LevelObject::Special(o) => o.apply_preset(preset),
        }
        true
    }

    pub fn hidden_flags(&self) -> crate::level::ObjectFlags {
        match self {
            LevelObject::Regular(o) => o.hidden_flags(),
            LevelObject::Macro(o) => o.hidden_flags(),
            LevelObject::Special(o) => o.hidden_flags(),
        }
    }
}
