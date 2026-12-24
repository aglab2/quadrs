//! Editor service on the HackerSM64 decomp ROM: backgrounds vs the retail ROM, the skybox function vs the
//! linker symbol (golden/decomp.tsv), and an edit -> encode -> reopen round trip.

use crate::ctx::{Ctx, sha1_hex};
use quad64_sm64::{LevelObject, RomFormat, RomKind, RomSession, ServiceResult};

const CASTLE_GROUNDS: u16 = 0x10;
const BOB_OMB_BATTLEFIELD: u16 = 0x09;

pub fn level_ids(session: &RomSession) -> Vec<u16> {
    session.list_levels().iter().map(|l| l.level_id).collect()
}

fn backgrounds(session: &mut RomSession) -> ServiceResult<Vec<String>> {
    let mut out = Vec::new();
    for id in level_ids(session) {
        let areas = session.load_level(id)?.area_ids();
        for area in areas {
            session.load_area(area)?;
            let sky = session.sky_background()?;
            let pixels = if sky.uses_texture() {
                sha1_hex(&session.sky_pixels()?)
            } else {
                String::new()
            };
            out.push(format!(
                "{id:02X}:{area:02X} {:?} {} {} {pixels}",
                sky.color(),
                sky.uses_texture(),
                sky.is_end_cake
            ));
        }
    }
    Ok(out)
}

fn edited_object(session: &mut RomSession) -> ServiceResult<(LevelObject, LevelObject)> {
    session.load_level(BOB_OMB_BATTLEFIELD)?;
    let entry = session.list_objects(1)?.remove(0);
    let mut object = entry.object;
    object.data_mut().position = [123, -456, 789];
    session.edit_object(entry.id, object)?;
    let mut reopened = RomSession::from_bytes(session.encoded(RomFormat::V64))?;
    reopened.load_level(BOB_OMB_BATTLEFIELD)?;
    Ok((object, reopened.object(entry.id)?))
}

fn sky_function(session: &mut RomSession) -> ServiceResult<(u32, u32)> {
    session.load_level(CASTLE_GROUNDS)?;
    session.load_area(1)?;
    session.set_sky_color([1, 2, 3], false)?;
    let cleared = session.sky_background()?.function;
    session.use_sky_texture()?;
    Ok((cleared, session.sky_background()?.function))
}

pub fn run(r: &mut Ctx) {
    r.section("editor service on the decomp ROM");
    let Some(rom) = r.decomp_rom() else { return };
    let Some(want) = r.golden("decomp") else {
        return;
    };
    let sessions = RomSession::from_bytes(rom)
        .and_then(|decomp| Ok((decomp, RomSession::from_bytes(r.rom.clone())?)));
    let (mut decomp, mut retail) = match sessions {
        Ok(s) => s,
        Err(e) => return r.check("open ROMs", false, || e.to_string()),
    };
    r.eq("metadata kind", decomp.metadata().kind, RomKind::Decomp);
    r.eq(
        "levels, courses and names",
        decomp.list_levels(),
        retail.list_levels(),
    );
    match (backgrounds(&mut decomp), backgrounds(&mut retail)) {
        (Ok(got), Ok(want)) => {
            let bad: Vec<String> = got
                .iter()
                .zip(&want)
                .filter(|(g, w)| g != w)
                .map(|(g, w)| format!("{g} vs {w}"))
                .collect();
            r.check(
                &format!("{} area backgrounds match the retail ROM", got.len()),
                bad.is_empty() && got.len() == want.len(),
                || bad.join("; "),
            );
        }
        (a, b) => r.check("area backgrounds", false, || {
            format!("{:?} {:?}", a.err(), b.err())
        }),
    }
    r.check(
        "retail texture and name lists are not used",
        decomp.other_textures().is_ok_and(|t| t.is_empty())
            && decomp.object_combos().entries().is_empty(),
        String::new,
    );
    let names = decomp.behavior_names();
    let linked = want.iter().filter_map(|(id, row)| {
        let address = u32::from_str_radix(id.strip_prefix("bhv:")?, 16).ok()?;
        Some((address, row[0].as_str()))
    });
    let mut count = 0;
    let bad: Vec<String> = linked
        .inspect(|_| count += 1)
        .filter(|(address, name)| names.name(*address) != Some(name))
        .map(|(address, name)| format!("{address:08X} {name}: {:?}", names.name(address)))
        .collect();
    r.check(
        &format!("{count} behaviors are named as in the linker symbols"),
        count > 0 && bad.is_empty(),
        || bad.join("; "),
    );
    match edited_object(&mut decomp) {
        Ok((want, got)) => r.eq("edited object survives save and reopen", got, want),
        Err(e) => r.check("edit an object", false, || e.to_string()),
    }
    match sky_function(&mut decomp) {
        Ok((cleared, set)) => r.eq(
            "background color, then image: draw function",
            [format!("{cleared:08X}"), format!("{set:08X}")],
            ["00000000".to_string(), want["skybox"][0].clone()],
        ),
        Err(e) => r.check("switch the background", false, || e.to_string()),
    }
}
