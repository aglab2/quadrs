use crate::format::{Rows, Sections, hex2, hex8, row};
use crate::levels::RETAIL_LEVELS;
use quad64_sm64::{Pose, RomSession};
use serde_json::json;
use std::collections::BTreeSet;

pub fn looks(rom: &[u8]) -> Sections {
    let mut session = RomSession::from_bytes(rom.to_vec())?;
    let (mut objects, mut models) = (Rows::new(), Rows::new());
    for id in RETAIL_LEVELS {
        session.load_level(id)?;
        let level = session.level()?;
        let mut poses = BTreeSet::<(u16, Pose)>::new();
        for area in level.area_ids() {
            for entry in session.list_objects(area)? {
                let data = entry.object.data();
                let look = session.object_look(data);
                poses.insert((data.model_id, look.pose));
                let scale = match look.scale {
                    [x, y, z] if x == y && y == z => json!(x),
                    axes => json!(axes),
                };
                objects.push(row! {
                    "id": format!("{id:02X}:{area:02X}:{}:{:03}", entry.id.kind, entry.id.index),
                    "scale": scale,
                    "faces_camera": look.faces_camera,
                    "state": look.pose.state,
                    "animation": look.pose.animation.map(hex8),
                });
            }
        }
        for (model_id, pose) in poses {
            let Some(model) = session.object_model(model_id, pose) else {
                continue;
            };
            let rounded = |corner: [f32; 3]| corner.map(|c| c.round() as i32);
            let corners = model.visible_bounds();
            let billboards = model.billboards.iter();
            models.push(row! {
                "id": format!("{id:02X}:{}:{}:{}", hex2(model_id as u8), pose.state, hex8(pose.animation.unwrap_or(0))),
                "triangles": model.body.triangle_count,
                "billboards": billboards
                    .map(|b| (rounded(b.pivot), b.model.triangle_count))
                    .collect::<Vec<_>>(),
                "low": corners.map(|[low, _]| rounded(low)),
                "high": corners.map(|[_, high]| rounded(high)),
            });
        }
    }
    Ok(vec![("object_looks", objects), ("object_models", models)])
}
