use crate::dialogs::level_label;
use crate::selection::ItemRef;
use crate::state::AppState;
use crate::viewer::CameraMode;
use quad64_sm64::{
    BehaviorNames, EditPlace, LevelObject, LevelWarp, ObjectData, ObjectFlags, ObjectKind,
    ObjectRef, ParameterField, PresetChoice, RomSession, ServiceError, ServiceResult,
};

pub const PARAM_FLAGS: [ObjectFlags; 4] = [
    ObjectFlags::BPARAM_1,
    ObjectFlags::BPARAM_2,
    ObjectFlags::BPARAM_3,
    ObjectFlags::BPARAM_4,
];

pub const ROTATION_FLAGS: [ObjectFlags; 3] = [
    ObjectFlags::ROTATION_X,
    ObjectFlags::ROTATION_Y,
    ObjectFlags::ROTATION_Z,
];

pub fn merge_object(
    before: &ObjectData,
    after: &ObjectData,
    target: &mut ObjectData,
    hidden: ObjectFlags,
) {
    for (i, flag) in ROTATION_FLAGS.into_iter().enumerate() {
        if before.position[i] != after.position[i] {
            target.position[i] = after.position[i];
        }
        if before.rotation[i] != after.rotation[i] && !hidden.contains(flag) {
            target.rotation[i] = after.rotation[i];
        }
    }
    for (i, flag) in PARAM_FLAGS.into_iter().enumerate() {
        if before.behavior_params[i] != after.behavior_params[i] && !hidden.contains(flag) {
            target.behavior_params[i] = after.behavior_params[i];
        }
    }
    if before.model_id != after.model_id {
        target.model_id = after.model_id;
    }
    if before.behavior != after.behavior {
        target.behavior = after.behavior;
    }
    if hidden.contains(ObjectFlags::ALL_ACTS) {
        return;
    }
    if before.all_acts != after.all_acts {
        target.set_all_acts(after.all_acts);
    } else {
        for i in 0..6 {
            if before.acts[i] != after.acts[i] {
                target.acts[i] = after.acts[i];
            }
        }
    }
}

pub fn merge_warp(before: &LevelWarp, after: &LevelWarp, target: &mut LevelWarp) {
    fn field<T: PartialEq + Copy>(before: T, after: T, target: &mut T) {
        if before != after {
            *target = after;
        }
    }
    macro_rules! shared {
        ($b:ident, $a:ident, $t:ident) => {{
            field($b.from_id, $a.from_id, &mut $t.from_id);
            field($b.to_level, $a.to_level, &mut $t.to_level);
            field($b.to_area, $a.to_area, &mut $t.to_area);
            field($b.to_warp_id, $a.to_warp_id, &mut $t.to_warp_id);
        }};
    }
    use LevelWarp::{Instant, Normal, Painting};
    match (before, after, target) {
        (Normal(b), Normal(a), Normal(t)) => shared!(b, a, t),
        (Normal(b), Normal(a), Painting(t)) => shared!(b, a, t),
        (Painting(b), Painting(a), Normal(t)) => shared!(b, a, t),
        (Painting(b), Painting(a), Painting(t)) => shared!(b, a, t),
        (Instant(b), Instant(a), Instant(t)) => {
            field(b.trigger_id, a.trigger_id, &mut t.trigger_id);
            field(b.to_area, a.to_area, &mut t.to_area);
            for i in 0..3 {
                field(b.teleport[i], a.teleport[i], &mut t.teleport[i]);
            }
        }
        _ => {}
    }
}

pub fn behavior_choices(names: &BehaviorNames) -> Vec<(String, u32)> {
    names
        .entries()
        .iter()
        .map(|e| (format!("({:08X}) {}", e.behavior, e.name), e.behavior))
        .collect()
}

impl AppState {
    pub fn object(&self, id: ObjectRef) -> Option<LevelObject> {
        self.service.session()?.object(id).ok()
    }

    pub fn primary_object(&self) -> Option<(ObjectRef, LevelObject)> {
        match self.selection.primary()? {
            ItemRef::Object(id) => Some((id, self.object(id)?)),
            ItemRef::Warp(_) => None,
        }
    }

    fn report(&mut self, result: ServiceResult<()>) -> bool {
        match result {
            Ok(()) => true,
            Err(e) => {
                self.fail(format!("Edit failed: {e}"));
                false
            }
        }
    }

    pub fn update_objects(
        &mut self,
        mut change: impl FnMut(ObjectRef, &mut LevelObject) -> bool,
    ) -> bool {
        let ids: Vec<ObjectRef> = self.selection.objects().collect();
        let result = self
            .service
            .session_mut()
            .ok_or(ServiceError::NoLevelLoaded)
            .and_then(|session| {
                for id in ids {
                    let current = session.object(id)?;
                    let mut object = current;
                    if current.is_read_only() || !change(id, &mut object) || object == current {
                        continue;
                    }
                    session.edit_object(id, object)?;
                }
                Ok(())
            });
        self.report(result)
    }

    pub fn undo(&mut self) {
        self.step_history("Undid", RomSession::undo);
    }

    pub fn redo(&mut self) {
        self.step_history("Redid", RomSession::redo);
    }

    fn step_history(
        &mut self,
        done: &str,
        step: impl FnOnce(&mut RomSession) -> ServiceResult<Option<EditPlace>>,
    ) {
        let level = self.service.current_level_id();
        let area = self.service.current_area_id();
        let Some(session) = self.service.session_mut() else {
            return;
        };
        match step(session) {
            Ok(None) => {}
            Ok(Some(place)) => {
                if level != Some(place.level_id) {
                    self.viewport.camera.set_mode(CameraMode::Fly, None);
                }
                if (level, area) != (Some(place.level_id), Some(place.area_id)) {
                    self.reset_editing();
                }
                let label = level_label(self.service.levels(), place.level_id);
                self.status = format!("{done} an edit in {label}, area {}", place.area_id);
            }
            Err(e) => self.fail(format!("The edit history failed: {e}")),
        }
    }

    fn place(
        &mut self,
        start: &[(ObjectRef, ObjectData)],
        mut change: impl FnMut(&ObjectData, &mut ObjectData, ObjectFlags),
    ) {
        self.update_objects(|id, object| {
            let Some((_, from)) = start.iter().find(|(s, _)| *s == id) else {
                return false;
            };
            let hidden = object.hidden_flags();
            change(from, object.data_mut(), hidden);
            true
        });
    }

    pub fn move_objects(&mut self, start: &[(ObjectRef, ObjectData)], amount: [f32; 3]) {
        self.place(start, |from, data, _| {
            for (i, d) in amount.into_iter().enumerate() {
                data.position[i] = from.position[i].wrapping_add(d as i32 as i16);
            }
        });
    }

    pub fn slide_objects(&mut self, start: &[(ObjectRef, ObjectData)], [x, z]: [f32; 2]) {
        self.place(start, |from, data, _| {
            for (i, d) in [(0, x), (2, z)] {
                data.position[i] = from.position[i].wrapping_add(d as i32 as i16);
            }
        });
        if self.viewport.keep_on_ground {
            self.drop_to_ground();
        }
    }

    pub fn rotate_objects(&mut self, start: &[(ObjectRef, ObjectData)], amount: [f32; 3]) {
        self.place(start, |from, data, hidden| {
            for (i, d) in amount.into_iter().enumerate() {
                let turned = i32::from(from.rotation[i]) + d as i32;
                if d as i32 != 0 && !hidden.contains(ROTATION_FLAGS[i]) {
                    data.rotation[i] = turned.rem_euclid(360) as i16;
                } else {
                    data.rotation[i] = from.rotation[i];
                }
            }
        });
    }

    pub fn drop_to_ground(&mut self) {
        let Some(map) = self.service.session().and_then(|s| {
            let level = s.level().ok()?;
            Some(level.area(level.current_area_id())?.collision.clone())
        }) else {
            return;
        };
        self.update_objects(|_, object| {
            let data = object.data_mut();
            data.position[1] = map.drop_to_ground(data.position);
            true
        });
    }

    pub fn commit_object(&mut self, before: &ObjectData, after: &ObjectData) -> bool {
        self.update_objects(|id, object| {
            let mut after = *after;
            if id.kind != ObjectKind::Regular {
                after.model_id = before.model_id;
                after.behavior = before.behavior;
            }
            let hidden = object.hidden_flags();
            merge_object(before, &after, object.data_mut(), hidden);
            true
        })
    }

    /// Other selected objects change only if the parameter means the same for them.
    pub fn commit_parameter(&mut self, behavior: u32, field: &ParameterField, value: u16) -> bool {
        self.update_objects(|_, object| {
            let hidden = object.hidden_flags();
            let data = object.data_mut();
            let is_same = data.behavior == behavior
                && field
                    .parameters()
                    .all(|p| !hidden.contains(PARAM_FLAGS[p - 1]));
            if is_same {
                field.set(&mut data.behavior_params, value);
            }
            is_same
        })
    }

    pub fn commit_warp(&mut self, before: &LevelWarp, after: &LevelWarp) -> bool {
        let ids: Vec<_> = self.selection.warps().collect();
        let result = self
            .service
            .session_mut()
            .ok_or(ServiceError::NoLevelLoaded)
            .and_then(|session| {
                for id in ids {
                    let current = session.warp(id)?;
                    let mut warp = current;
                    merge_warp(before, after, &mut warp);
                    if !current.is_read_only() && warp != current {
                        session.edit_warp(id, warp)?;
                    }
                }
                Ok(())
            });
        self.report(result)
    }

    pub fn replace_combo(&mut self, model_id: u16, model_address: u32, behavior: u32) -> bool {
        let Some(combo) = self.service.session().and_then(|s| {
            s.object_combos()
                .find(model_id, model_address, behavior)
                .cloned()
        }) else {
            return false;
        };
        self.update_objects(|_, object| match object {
            LevelObject::Regular(o) => {
                o.apply_combo(&combo);
                true
            }
            _ => false,
        })
    }

    pub fn preset_choices(&self) -> Vec<PresetChoice> {
        let Some((_, object)) = self.primary_object() else {
            return Vec::new();
        };
        let Some(session) = self.service.session() else {
            return Vec::new();
        };
        let Ok(level) = session.level() else {
            return Vec::new();
        };
        match object {
            LevelObject::Regular(_) => Vec::new(),
            LevelObject::Macro(_) => level.macro_preset_choices(session.object_combos()),
            LevelObject::Special(o) => {
                level.special_preset_choices(session.object_combos(), o.length)
            }
        }
    }

    pub fn replace_preset(&mut self, choice: &PresetChoice) -> bool {
        let Some((_, primary)) = self.primary_object() else {
            return false;
        };
        let length = |o: &LevelObject| match o {
            LevelObject::Special(o) => o.length,
            _ => 0,
        };
        self.update_objects(|_, object| {
            object.kind() == primary.kind()
                && length(object) == length(&primary)
                && object.apply_preset(&choice.preset)
        })
    }

    pub fn replace_behavior(&mut self, behavior: u32) -> bool {
        self.update_objects(|_, object| match object {
            LevelObject::Regular(o) => {
                o.data.behavior = behavior;
                true
            }
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use quad64_sm64::{InstantWarp, PaintingWarp, Warp};

    #[test]
    fn merge_touches_only_changed_and_visible_fields() {
        let before = ObjectData {
            position: [1, 2, 3],
            rotation: [0, 90, 0],
            behavior_params: [1, 2, 3, 4],
            ..Default::default()
        };
        let mut after = before;
        after.position[1] = 20;
        after.rotation = [5, 45, 0];
        after.behavior_params = [9, 2, 8, 4];
        let mut target = ObjectData {
            position: [7, 8, 9],
            rotation: [1, 2, 3],
            behavior_params: [5, 6, 7, 8],
            ..Default::default()
        };
        merge_object(
            &before,
            &after,
            &mut target,
            ObjectFlags::ROTATION_X | ObjectFlags::BPARAM_3,
        );
        assert_eq!(target.position, [7, 20, 9]);
        assert_eq!(target.rotation, [1, 45, 3]);
        assert_eq!(target.behavior_params, [9, 6, 7, 8]);
    }

    #[test]
    fn merging_all_acts_resets_the_individual_acts() {
        let before = ObjectData::default();
        let mut after = before;
        after.all_acts = true;
        let mut target = ObjectData {
            acts: [false, false, false, false, false, true],
            ..Default::default()
        };
        merge_object(&before, &after, &mut target, ObjectFlags::NONE);
        assert_eq!(target.act_mask(), 0x1F);
        let mut hidden = ObjectData::default();
        merge_object(&before, &after, &mut hidden, ObjectFlags::ALL_ACTS);
        assert!(!hidden.all_acts);
    }

    #[test]
    fn warp_edits_reach_painting_warps_but_not_instant_warps() {
        let warp = Warp {
            from_id: 1,
            to_level: 2,
            to_area: 3,
            to_warp_id: 4,
            rom_address: Some(0),
        };
        let before = LevelWarp::Normal(warp);
        let after = LevelWarp::Normal(Warp { to_area: 9, ..warp });
        let mut painting = LevelWarp::Painting(PaintingWarp {
            from_id: 10,
            to_level: 20,
            to_area: 30,
            to_warp_id: 40,
            rom_address: None,
        });
        merge_warp(&before, &after, &mut painting);
        assert!(matches!(
            painting,
            LevelWarp::Painting(PaintingWarp {
                from_id: 10,
                to_area: 9,
                ..
            })
        ));
        let instant = LevelWarp::Instant(InstantWarp {
            trigger_id: 0,
            to_area: 1,
            teleport: [0; 3],
            wide: false,
            rom_address: None,
        });
        let mut target = instant;
        merge_warp(&before, &after, &mut target);
        assert_eq!(target, instant);
    }
}
