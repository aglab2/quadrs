use quad64_sm64::{
    LevelObject, LevelWarp, ObjectKind, ObjectRef, RomPatch, RomSession, RomWrite, WarpKind,
    WarpRef,
};

pub fn parse_level_id(s: &str) -> Result<u16, String> {
    u16::from_str_radix(s.trim_start_matches("0x"), 16)
        .map_err(|e| format!("{s:?} is not a hex level ID: {e}"))
}

pub fn parse_number(s: &str) -> Result<i64, String> {
    let (neg, body) = match s.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, s),
    };
    let value = match body.strip_prefix("0x").or_else(|| body.strip_prefix("0X")) {
        Some(hex) => i64::from_str_radix(hex, 16),
        None => body.parse(),
    }
    .map_err(|e| format!("{s:?} is not a number: {e}"))?;
    Ok(if neg { -value } else { value })
}

pub fn object_tag(kind: ObjectKind) -> char {
    match kind {
        ObjectKind::Regular => 'O',
        ObjectKind::Macro => 'M',
        ObjectKind::Special => 'S',
    }
}

pub fn warp_tag(kind: WarpKind) -> char {
    match kind {
        WarpKind::Normal => 'W',
        WarpKind::Painting => 'P',
        WarpKind::Instant => 'I',
    }
}

pub fn object_key(level: u16, id: &ObjectRef) -> String {
    format!(
        "{level:02X}:{:02X}:{}:{}",
        id.area_id,
        object_tag(id.kind),
        id.index
    )
}

pub fn warp_key(level: u16, id: &WarpRef) -> String {
    format!(
        "{level:02X}:{:02X}:{}{:02}",
        id.area_id,
        warp_tag(id.kind),
        id.index
    )
}

pub fn object_fields(o: &LevelObject) -> Vec<(&'static str, String)> {
    let d = o.data();
    let mut out = Vec::new();
    match o {
        LevelObject::Regular(_) => out.push(("acts", format!("{:02X}", d.act_mask()))),
        LevelObject::Macro(m) => out.push(("preset", format!("{:04X}", m.preset_id))),
        LevelObject::Special(s) => out.push(("preset", format!("{:04X}", s.preset_id))),
    }
    out.push(("model", format!("{:02X}", d.model_id)));
    out.push(("behavior", format!("{:08X}", d.behavior)));
    for (name, b) in ["b1", "b2", "b3", "b4"].into_iter().zip(d.behavior_params) {
        out.push((name, format!("{b:02X}")));
    }
    for (name, v) in ["x", "y", "z"].into_iter().zip(d.position) {
        out.push((name, v.to_string()));
    }
    for (name, v) in ["rx", "ry", "rz"].into_iter().zip(d.rotation) {
        out.push((name, v.to_string()));
    }
    out
}

pub fn warp_fields(w: &LevelWarp) -> Vec<(&'static str, String)> {
    let hex = |name, v: u8| (name, format!("{v:02X}"));
    match w {
        LevelWarp::Normal(w) => vec![
            hex("from", w.from_id),
            hex("level", w.to_level),
            hex("area", w.to_area),
            hex("warp", w.to_warp_id),
        ],
        LevelWarp::Painting(w) => vec![
            hex("from", w.from_id),
            hex("level", w.to_level),
            hex("area", w.to_area),
            hex("warp", w.to_warp_id),
        ],
        LevelWarp::Instant(w) => vec![
            hex("trigger", w.trigger_id),
            hex("area", w.to_area),
            ("x", w.teleport[0].to_string()),
            ("y", w.teleport[1].to_string()),
            ("z", w.teleport[2].to_string()),
        ],
    }
}

fn address(a: Option<u32>) -> String {
    a.map_or_else(|| "read-only".into(), |a| format!("@{a:08X}"))
}

fn join(fields: &[(&str, String)]) -> String {
    fields
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn describe_object(o: &LevelObject) -> String {
    format!("{}  {}", address(o.address()), join(&object_fields(o)))
}

pub fn describe_warp(s: &RomSession, w: &LevelWarp) -> String {
    let name = s.warp_name(w);
    format!(
        "{}  {}  {name}",
        address(w.address()),
        join(&warp_fields(w))
    )
}

pub fn changed_fields(a: &[(&str, String)], b: &[(&str, String)]) -> String {
    a.iter()
        .zip(b)
        .filter(|(x, y)| x.1 != y.1)
        .map(|(x, y)| format!("{}: {} -> {}", x.0, x.1, y.1))
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn object_patch(o: &LevelObject) -> Option<RomPatch> {
    match o {
        LevelObject::Regular(o) => o.patch_verbatim(),
        LevelObject::Macro(o) => o.patch_verbatim(),
        LevelObject::Special(o) => o.patch_verbatim(),
    }
}

pub fn warp_patch(w: &LevelWarp) -> Option<RomPatch> {
    match w {
        LevelWarp::Normal(w) => w.patch_verbatim(),
        LevelWarp::Painting(w) => w.patch_verbatim(),
        LevelWarp::Instant(w) => w.patch_verbatim(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_level_ids_parse() {
        assert_eq!(parse_number("0x1F"), Ok(0x1F));
        assert_eq!(parse_number("-8192"), Ok(-8192));
        assert_eq!(parse_number("-0x10"), Ok(-16));
        assert!(parse_number("zz").is_err());
        assert_eq!(parse_level_id("0x09"), Ok(9));
        assert_eq!(parse_level_id("1A"), Ok(0x1A));
        assert!(parse_level_id("bob").is_err());
    }
}
