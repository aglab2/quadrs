mod diff;
mod fields;
mod patch;

use clap::{Args, Parser, Subcommand, ValueEnum};
use quad64_sm64::{DumpOptions, GeoSource, RomFormat, RomSession, ScriptDump, ServiceError};
use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;

pub use diff::{DiffReport, diff_sessions};
pub use fields::{parse_level_id, parse_number};

#[derive(Debug, thiserror::Error)]
pub enum CliError {
    #[error(transparent)]
    Service(#[from] ServiceError),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Usage(String),
}

pub type CliResult<T> = Result<T, CliError>;

#[derive(Debug, Parser)]
#[command(
    name = "quad64-cli",
    version,
    about = "Headless Super Mario 64 ROM inspection, script dumps, diffs and patches",
    long_about = "Headless Super Mario 64 ROM inspection, script dumps, diffs and patches.\n\n\
                  Level, area, model and address arguments are hexadecimal (an optional 0x prefix is accepted)."
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Print ROM metadata (format, region, header) and the level list
    Inspect {
        rom: PathBuf,
        /// Load every level and list its area IDs
        #[arg(long)]
        areas: bool,
    },
    /// Dump a level script, geo layout, Fast3D display lists or a behavior script
    Dump(DumpArgs),
    /// List the objects and warps of a level
    List {
        rom: PathBuf,
        #[arg(long, value_parser = parse_level_id)]
        level: u16,
        /// Restrict to one area (hex area ID)
        #[arg(long, value_parser = parse_hex_u8)]
        area: Option<u8>,
    },
    /// Report byte differences between two ROMs at the object/warp level
    Diff {
        rom_a: PathBuf,
        rom_b: PathBuf,
        /// Restrict to one level (hex level ID); default compares every level
        #[arg(long, value_parser = parse_level_id)]
        level: Option<u16>,
    },
    /// Edit one object or warp through the service API and save the result
    Patch(patch::PatchArgs),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum DumpKind {
    Levelscript,
    Geo,
    Fast3d,
    Behavior,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum FormatArg {
    Z64,
    V64,
    N64,
}

impl From<FormatArg> for RomFormat {
    fn from(f: FormatArg) -> Self {
        match f {
            FormatArg::Z64 => RomFormat::Z64,
            FormatArg::V64 => RomFormat::V64,
            FormatArg::N64 => RomFormat::N64,
        }
    }
}

#[derive(Debug, Args)]
pub struct DumpArgs {
    pub rom: PathBuf,
    /// Level ID (hex), e.g. 09 for Bob-omb Battlefield
    #[arg(long, value_parser = parse_level_id)]
    pub level: u16,
    #[arg(long, value_enum)]
    pub kind: DumpKind,
    /// Area ID (hex) for geo/fast3d; defaults to the level's start area
    #[arg(long, value_parser = parse_hex_u8, conflicts_with = "model")]
    pub area: Option<u8>,
    /// Model ID (hex) for geo/fast3d
    #[arg(long, value_parser = parse_hex_u16)]
    pub model: Option<u16>,
    /// Fast3D display list index (decimal); default dumps every display list of the source
    #[arg(long)]
    pub dl: Option<usize>,
    /// Segmented behavior address (hex) for --kind behavior, e.g. 13000000
    #[arg(long, value_parser = parse_hex_u32)]
    pub address: Option<u32>,
    /// Also print segmented addresses
    #[arg(long)]
    pub seg: bool,
    #[arg(long)]
    pub no_rom_address: bool,
    #[arg(long)]
    pub no_comments: bool,
    #[arg(long)]
    pub no_indent: bool,
}

fn parse_hex_u8(s: &str) -> Result<u8, String> {
    u8::from_str_radix(s.trim_start_matches("0x"), 16).map_err(|e| format!("{s:?}: {e}"))
}

fn parse_hex_u16(s: &str) -> Result<u16, String> {
    u16::from_str_radix(s.trim_start_matches("0x"), 16).map_err(|e| format!("{s:?}: {e}"))
}

fn parse_hex_u32(s: &str) -> Result<u32, String> {
    u32::from_str_radix(s.trim_start_matches("0x"), 16).map_err(|e| format!("{s:?}: {e}"))
}

pub fn run_from<I, T>(args: I, out: &mut dyn Write) -> CliResult<()>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let cli = Cli::try_parse_from(args).map_err(|e| CliError::Usage(e.to_string()))?;
    run(cli, out)
}

pub fn run(cli: Cli, out: &mut dyn Write) -> CliResult<()> {
    match cli.command {
        Command::Inspect { rom, areas } => inspect(&mut RomSession::open(rom)?, areas, out),
        Command::Dump(args) => {
            let text = dump(&mut RomSession::open(&args.rom)?, &args)?;
            out.write_all(text.as_bytes())?;
            Ok(())
        }
        Command::List { rom, level, area } => list(&mut RomSession::open(rom)?, level, area, out),
        Command::Diff {
            rom_a,
            rom_b,
            level,
        } => {
            let mut a = RomSession::open(rom_a)?;
            let mut b = RomSession::open(rom_b)?;
            let levels = level.map_or_else(
                || a.list_levels().iter().map(|l| l.level_id).collect(),
                |l| vec![l],
            );
            let report = diff_sessions(&mut a, &mut b, &levels);
            out.write_all(report.render().as_bytes())?;
            Ok(())
        }
        Command::Patch(args) => patch::run(&args, out),
    }
}

fn inspect(s: &mut RomSession, areas: bool, out: &mut dyn Write) -> CliResult<()> {
    let m = s.metadata();
    if let Some(p) = &m.path {
        writeln!(out, "path:          {}", p.display())?;
    }
    writeln!(out, "format:        {:?}", m.format)?;
    writeln!(out, "region:        {}", m.region.as_str())?;
    writeln!(out, "kind:          {:?}", m.kind)?;
    writeln!(out, "internal name: {}", m.internal_name.trim_end())?;
    writeln!(out, "game code:     {}", m.game_code)?;
    writeln!(out, "crc1:          {:08X}", m.crc1)?;
    writeln!(out, "crc2:          {:08X}", m.crc2)?;
    writeln!(out, "size:          {} (0x{:X})", m.size, m.size)?;
    if let Some(e) = s.startup_error() {
        writeln!(out, "error:         {e}")?;
    }
    writeln!(out, "levels:")?;
    for info in s.list_levels().to_vec() {
        if !areas {
            writeln!(out, "  {:02X}  {}", info.level_id, info.title())?;
            continue;
        }
        let detail = match s.load_level(info.level_id) {
            Ok(l) => {
                let ids: Vec<String> = l.area_ids().iter().map(|a| format!("{a:02X}")).collect();
                format!("areas {} start {:02X}", ids.join(","), l.current_area_id())
            }
            Err(e) => format!("error: {e}"),
        };
        writeln!(
            out,
            "  {:02X}  {:<32} {detail}",
            info.level_id,
            info.title()
        )?;
    }
    Ok(())
}

pub fn dump(s: &mut RomSession, args: &DumpArgs) -> CliResult<String> {
    let start_area = s.load_level(args.level)?.current_area_id();
    let source = match (args.area, args.model) {
        (_, Some(m)) => GeoSource::Model(m),
        (Some(a), None) => GeoSource::Area(a),
        (None, None) => GeoSource::Area(start_area),
    };
    let options = DumpOptions {
        rom_address: !args.no_rom_address,
        seg_address: args.seg,
        comments: !args.no_comments,
        indent: !args.no_indent,
        format: false,
    };
    let dumps: Vec<ScriptDump> = match args.kind {
        DumpKind::Levelscript => vec![s.dump_levelscript()?],
        DumpKind::Geo => vec![s.dump_geolayout(source)?],
        DumpKind::Fast3d => match args.dl {
            Some(i) => vec![s.dump_fast3d(source, i)?],
            None => {
                let count = s.fast3d_display_list_count(source)?;
                if count == 0 {
                    return Err(ServiceError::ScriptNotFound(format!(
                        "display lists of {source:?}"
                    ))
                    .into());
                }
                (0..count)
                    .map(|i| s.dump_fast3d(source, i))
                    .collect::<Result<_, _>>()?
            }
        },
        DumpKind::Behavior => {
            let address = args.address.ok_or_else(|| {
                CliError::Usage("--kind behavior requires --address <hex>".into())
            })?;
            vec![s.dump_behavior(address)?]
        }
    };
    Ok(dumps.iter().map(|d| d.render(&options)).collect())
}

fn list(s: &mut RomSession, level: u16, area: Option<u8>, out: &mut dyn Write) -> CliResult<()> {
    let ids = match area {
        Some(a) => vec![a],
        None => s.load_level(level)?.area_ids(),
    };
    if area.is_some() {
        s.load_level(level)?;
    }
    for a in ids {
        writeln!(out, "area {a:02X}")?;
        for e in s.list_objects(a)? {
            writeln!(
                out,
                "  {}  {}",
                fields::object_key(level, &e.id),
                fields::describe_object(&e.object)
            )?;
        }
        for e in s.list_warps(a)? {
            writeln!(
                out,
                "  {}  {}",
                fields::warp_key(level, &e.id),
                fields::describe_warp(s, &e.warp)
            )?;
        }
    }
    Ok(())
}
