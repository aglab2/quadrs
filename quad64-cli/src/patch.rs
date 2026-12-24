use crate::fields::{describe_object, describe_warp, parse_number};
use crate::{CliError, CliResult, FormatArg, parse_hex_u8, parse_level_id};
use clap::Args;
use quad64_sm64::{
    LevelObject, LevelWarp, ObjectData, ObjectKind, ObjectRef, RomSession, WarpKind, WarpRef,
};
use std::io::Write;
use std::path::PathBuf;

#[derive(Debug, Args)]
pub struct PatchArgs {
    pub rom: PathBuf,
    /// Level ID (hex)
    #[arg(long, value_parser = parse_level_id)]
    pub level: u16,
    /// Area ID (hex)
    #[arg(long, value_parser = parse_hex_u8)]
    pub area: u8,
    /// Object to edit as KIND:INDEX, KIND one of O (regular), M (macro), S (special)
    #[arg(long, conflicts_with = "warp", required_unless_present = "warp")]
    pub object: Option<String>,
    /// Warp to edit as KIND:INDEX, KIND one of W (normal), P (painting), I (instant)
    #[arg(long)]
    pub warp: Option<String>,
    /// Field assignment FIELD=VALUE (repeatable; VALUE decimal or 0x hex).
    /// Object fields: acts model behavior b1 b2 b3 b4 x y z rx ry rz preset.
    /// Warp fields: from level area warp; instant warp fields: trigger area x y z
    #[arg(long = "set", value_name = "FIELD=VALUE", required = true)]
    pub set: Vec<String>,
    /// Output ROM path
    #[arg(short, long)]
    pub out: PathBuf,
    /// Output byte order; defaults to the input ROM's
    #[arg(long, value_enum)]
    pub format: Option<FormatArg>,
}

fn target(spec: &str, tags: &[(char, usize)]) -> CliResult<(usize, usize)> {
    let bad = || CliError::Usage(format!("{spec:?} is not KIND:INDEX"));
    let (kind, index) = spec.split_once(':').ok_or_else(bad)?;
    let mut chars = kind.chars();
    let tag = chars
        .next()
        .filter(|_| chars.next().is_none())
        .ok_or_else(bad)?;
    let kind = tags
        .iter()
        .find(|(t, _)| t.eq_ignore_ascii_case(&tag))
        .map(|(_, k)| *k)
        .ok_or_else(bad)?;
    let index = index.parse().map_err(|_| bad())?;
    Ok((kind, index))
}

fn assignments(set: &[String]) -> CliResult<Vec<(String, i64)>> {
    set.iter()
        .map(|s| {
            let (k, v) = s
                .split_once('=')
                .ok_or_else(|| CliError::Usage(format!("{s:?} is not FIELD=VALUE")))?;
            let v = parse_number(v).map_err(CliError::Usage)?;
            Ok((k.trim().to_ascii_lowercase(), v))
        })
        .collect()
}

fn fit<T: TryFrom<i64>>(field: &str, v: i64) -> CliResult<T> {
    T::try_from(v).map_err(|_| CliError::Usage(format!("{field}={v} is out of range")))
}

fn fit_i16(field: &str, v: i64) -> CliResult<i16> {
    match v {
        -0x8000..=0x7FFF => Ok(v as i16),
        0x8000..=0xFFFF => Ok(v as u16 as i16),
        _ => Err(CliError::Usage(format!("{field}={v} is out of range"))),
    }
}

fn unknown(field: &str, what: &str) -> CliError {
    CliError::Usage(format!("{what} has no field {field:?}"))
}

fn set_data(d: &mut ObjectData, field: &str, v: i64) -> CliResult<bool> {
    match field {
        "model" => d.model_id = fit(field, v)?,
        "behavior" => d.behavior = fit(field, v)?,
        "b1" | "b2" | "b3" | "b4" => {
            let i = (field.as_bytes()[1] - b'1') as usize;
            d.behavior_params[i] = fit(field, v)?;
        }
        "x" | "y" | "z" => d.position[(field.as_bytes()[0] - b'x') as usize] = fit_i16(field, v)?,
        "rx" | "ry" | "rz" => {
            d.rotation[(field.as_bytes()[1] - b'x') as usize] = fit_i16(field, v)?
        }
        _ => return Ok(false),
    }
    Ok(true)
}

fn set_object(o: &mut LevelObject, field: &str, v: i64) -> CliResult<()> {
    match (o, field) {
        (LevelObject::Regular(o), "acts") => o.data.set_act_mask(fit(field, v)?),
        (LevelObject::Macro(o), "preset") => o.preset_id = fit(field, v)?,
        (LevelObject::Special(o), "preset") => o.preset_id = fit(field, v)?,
        (o, _) => {
            if !set_data(o.data_mut(), field, v)? {
                return Err(unknown(field, &format!("{:?} object", o.kind())));
            }
        }
    }
    Ok(())
}

fn set_warp(w: &mut LevelWarp, field: &str, v: i64) -> CliResult<()> {
    let kind = w.kind();
    let (from, level, area, warp) = match w {
        LevelWarp::Normal(w) => (
            &mut w.from_id,
            &mut w.to_level,
            &mut w.to_area,
            &mut w.to_warp_id,
        ),
        LevelWarp::Painting(w) => (
            &mut w.from_id,
            &mut w.to_level,
            &mut w.to_area,
            &mut w.to_warp_id,
        ),
        LevelWarp::Instant(w) => {
            match field {
                "trigger" => w.trigger_id = fit(field, v)?,
                "area" => w.to_area = fit(field, v)?,
                "x" | "y" | "z" => {
                    w.teleport[(field.as_bytes()[0] - b'x') as usize] = if w.wide {
                        fit(field, v)?
                    } else {
                        fit_i16(field, v)?.into()
                    }
                }
                _ => return Err(unknown(field, "Instant warp")),
            }
            return Ok(());
        }
    };
    let slot = match field {
        "from" => from,
        "level" => level,
        "area" => area,
        "warp" => warp,
        _ => return Err(unknown(field, &format!("{kind:?} warp"))),
    };
    *slot = fit(field, v)?;
    Ok(())
}

pub fn apply(s: &mut RomSession, args: &PatchArgs) -> CliResult<(String, String)> {
    let sets = assignments(&args.set)?;
    s.load_level(args.level)?;
    if let Some(spec) = &args.object {
        let (kind, index) = target(spec, &[('O', 0), ('M', 1), ('S', 2)])?;
        let kind = [ObjectKind::Regular, ObjectKind::Macro, ObjectKind::Special][kind];
        let id = ObjectRef {
            area_id: args.area,
            kind,
            index,
        };
        let before = s.object(id)?;
        let mut after = before;
        for (k, v) in &sets {
            set_object(&mut after, k, *v)?;
        }
        s.edit_object(id, after)?;
        let after = s.object(id)?;
        return Ok((describe_object(&before), describe_object(&after)));
    }
    let spec = args
        .warp
        .as_deref()
        .ok_or_else(|| CliError::Usage("one of --object or --warp is required".into()))?;
    let (kind, index) = target(spec, &[('W', 0), ('P', 1), ('I', 2)])?;
    let kind = [WarpKind::Normal, WarpKind::Painting, WarpKind::Instant][kind];
    let id = WarpRef {
        area_id: args.area,
        kind,
        index,
    };
    let before = s.warp(id)?;
    let mut after = before;
    for (k, v) in &sets {
        set_warp(&mut after, k, *v)?;
    }
    s.edit_warp(id, after)?;
    let after = s.warp(id)?;
    Ok((describe_warp(s, &before), describe_warp(s, &after)))
}

pub fn run(args: &PatchArgs, out: &mut dyn Write) -> CliResult<()> {
    let mut s = RomSession::open(&args.rom)?;
    let format = args.format.map_or(s.metadata().format, Into::into);
    let (before, after) = apply(&mut s, args)?;
    s.save_as(&args.out, format)?;
    writeln!(out, "before {before}")?;
    writeln!(out, "after  {after}")?;
    writeln!(out, "wrote  {} ({format:?})", args.out.display())?;
    Ok(())
}
