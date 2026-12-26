//! Geo layouts and behavior scripts of the HackerSM64 decomp ROM vs its C sources
//! (golden/decomp.tsv, from tools/oracle/decomp).

use super::decomp_service::level_ids;
use crate::ctx::{Ctx, sha1_hex};
use quad64_sm64::{
    BehaviorCommandKind, GeoCommand, GeoCommandKind, GeoSource, RomSession, parse_behavior_script,
};
use std::collections::BTreeMap;

fn digest(rows: &[String]) -> Vec<String> {
    let text: String = rows.iter().map(|r| format!("{r}\n")).collect();
    vec![rows.len().to_string(), sha1_hex(text.as_bytes())]
}

fn geo_line(c: &GeoCommand) -> String {
    use GeoCommandKind as K;
    let mut line = format!("{:02X}", c.opcode());
    if let Some((layer, address)) = c.display_list() {
        line += &format!(" L{layer} {address:08X}");
    }
    let join = |v: &[i16; 3]| format!("{},{},{}", v[0], v[1], v[2]);
    match &c.kind {
        K::TranslateRotate {
            translation,
            rotation,
            ..
        } => line += &format!(" T{} R{}", join(translation), join(rotation)),
        K::Translate { translation, .. } | K::DisplayListWithOffset { translation, .. } => {
            line += &format!(" T{}", join(translation));
        }
        K::Billboard { translation, .. } if *translation != [0; 3] => {
            line += &format!(" T{}", join(translation));
        }
        K::Rotate { rotation, .. } => line += &format!(" R{}", join(rotation)),
        K::CameraFrustum { function, .. }
        | K::Switch { function, .. }
        | K::AsmCall { function, .. }
        | K::Background { function, .. }
            if *function != 0 =>
        {
            line += &format!(" F{function:08X}");
        }
        K::Scale { scale, .. } => line += &format!(" S{scale}"),
        _ => {}
    }
    line
}

fn w(value: impl Into<u32>) -> u32 {
    value.into()
}

fn behavior_line(opcode: u8, kind: &BehaviorCommandKind) -> String {
    use BehaviorCommandKind as K;
    let args = match *kind {
        K::Begin { obj_type } => vec![w(obj_type)],
        K::Delay { frames } => vec![w(frames)],
        K::Call { target } | K::Goto { target } => vec![target],
        K::BeginRepeat { count } => vec![w(count)],
        K::CallNative { function } => vec![function],
        K::AddFloat { field, value }
        | K::SetFloat { field, value }
        | K::OrInt { field, value }
        | K::BitClear { field, value } => vec![w(field), w(value)],
        K::AddInt { field, value } | K::SetInt { field, value } => {
            vec![w(field), w(value as u16)]
        }
        K::OrLong { field, value }
        | K::SetWord { field, value }
        | K::ParentBitClear { field, value }
        | K::SetIntUnused { field, value } => vec![w(field), value],
        K::SetIntRandRshift { field, min, shift } | K::AddIntRandRshift { field, min, shift } => {
            vec![w(field), w(min), w(shift)]
        }
        K::SetRandomFloat { field, min, range }
        | K::SetRandomInt { field, min, range }
        | K::AddRandomFloat { field, min, range } => vec![w(field), w(min), w(range)],
        K::SetModel { model_id } => vec![w(model_id)],
        K::SpawnChild { model_id, behavior } | K::SpawnObj { model_id, behavior } => {
            vec![model_id, behavior]
        }
        K::SumFloat { dest, a, b } | K::SumInt { dest, a, b } => vec![w(dest), w(a), w(b)],
        K::SetHitbox { radius, height } | K::SetHurtbox { radius, height } => {
            vec![w(radius), w(height)]
        }
        K::CycleCounter { field } => vec![w(field)],
        K::BeginRepeatByte { count } => vec![w(count)],
        K::Animate { index } => vec![w(index)],
        K::SpawnChildWithParam {
            bparam,
            model_id,
            behavior,
        } => vec![w(bparam), model_id, behavior],
        K::LoadCollisionData { address } => vec![address],
        K::SetHitboxWithOffset {
            radius,
            height,
            down_offset,
        } => vec![w(radius), w(height), w(down_offset)],
        K::SetInteractType { value } | K::SetInteractSubtype { value } => vec![value],
        K::SetObjPhysics {
            wall_hitbox_radius,
            gravity,
            bounciness,
            drag_strength,
            friction,
            buoyancy,
        } => [
            wall_hitbox_radius,
            gravity,
            bounciness,
            drag_strength,
            friction,
            buoyancy,
        ]
        .map(w)
        .to_vec(),
        K::ScaleUniform { percent } => vec![w(percent)],
        K::AnimateTexture { field, rate } => vec![w(field), w(rate)],
        K::SpawnWaterDroplet { params } => vec![params],
        _ => Vec::new(),
    };
    args.iter()
        .fold(format!("{opcode:02X}"), |line, a| format!("{line} {a:X}"))
}

fn compare(
    r: &mut Ctx,
    name: &str,
    want: &BTreeMap<String, Vec<String>>,
    got: &BTreeMap<String, Vec<String>>,
) {
    let keys: std::collections::BTreeSet<_> = want.keys().chain(got.keys()).collect();
    let bad: Vec<String> = keys
        .into_iter()
        .filter(|k| want.get(*k).map(|v| &v[1..]) != got.get(*k).map(Vec::as_slice))
        .map(|k| format!("{k}: got {:?}, want {:?}", got.get(k), want.get(k)))
        .collect();
    r.check(
        &format!("{name} ({})", want.len()),
        bad.is_empty() && !want.is_empty(),
        || {
            format!(
                "{} differ: {}",
                bad.len(),
                bad[..bad.len().min(12)].join("\n       ")
            )
        },
    );
}

pub fn run(r: &mut Ctx) {
    r.section("decomp ROM geo layouts and behavior scripts vs HackerSM64 sources");
    let Some(rom) = r.decomp_rom() else { return };
    let Some(golden) = r.golden("decomp") else {
        return;
    };
    let select = |prefix: &str| -> BTreeMap<String, Vec<String>> {
        golden
            .iter()
            .filter(|(k, _)| k.starts_with(prefix))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    };
    let mut session = match RomSession::from_bytes(rom) {
        Ok(s) => s,
        Err(e) => return r.check("open ROM", false, || e.to_string()),
    };
    let mut got = BTreeMap::new();
    let mut errors = Vec::new();
    for id in level_ids(&session) {
        let loaded = match session.load_level(id) {
            Ok(l) => l,
            Err(e) => {
                errors.push(format!("{id:02X}: {e}"));
                continue;
            }
        };
        let models = (0..=0xFF).map(GeoSource::Model);
        let areas = loaded.area_ids().into_iter().map(GeoSource::Area);
        for source in models.chain(areas) {
            let Some(layout) = loaded.model(source).and_then(|m| m.geo_layout.as_ref()) else {
                continue;
            };
            let key = match source {
                GeoSource::Model(m) => format!("geo:{id:02X}:M{m:04X}"),
                GeoSource::Area(a) => format!("geo:{id:02X}:A{a:02X}"),
            };
            let lines: Vec<String> = layout
                .flatten()
                .iter()
                .map(|n| geo_line(&n.command))
                .collect();
            got.insert(key, digest(&lines));
        }
    }
    r.check("every level loads", errors.is_empty(), || errors.join("; "));
    compare(r, "geo layouts", &select("geo:"), &got);

    let want = select("bhv:");
    let starts: Vec<u32> = want
        .keys()
        .filter_map(|k| u32::from_str_radix(&k[4..], 16).ok())
        .collect();
    let Ok(segments) = session.segments() else {
        return;
    };
    let mut got = BTreeMap::new();
    let mut errors = Vec::new();
    for (i, &start) in starts.iter().enumerate() {
        let end = starts.get(i + 1).copied().unwrap_or(u32::MAX);
        match parse_behavior_script(segments, start) {
            Ok(script) => {
                let lines: Vec<String> = script
                    .commands
                    .iter()
                    .filter(|c| (start..end).contains(&c.seg_address))
                    .map(|c| behavior_line(c.opcode(), &c.kind))
                    .collect();
                got.insert(format!("bhv:{start:08X}"), digest(&lines));
            }
            Err(e) => errors.push(format!("{start:08X}: {e}")),
        }
    }
    r.check("every behavior script parses", errors.is_empty(), || {
        errors.join("; ")
    });
    compare(r, "behavior scripts", &want, &got);
}
