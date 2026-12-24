use crate::levelscript::{
    CommandKind, LEVEL_IDS, LevelScript, WIDE_INSTANT_WARP, parse_level_script_with,
};
use crate::rom::RomDescriptor;
use crate::segments::{SegmentBanks, split_segmented};
use quad64_core::{Quad64CoreError, Result};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Warp {
    pub from_id: u8,
    pub to_level: u8,
    pub to_area: u8,
    pub to_warp_id: u8,
    pub rom_address: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaintingWarp {
    pub from_id: u8,
    pub to_level: u8,
    pub to_area: u8,
    pub to_warp_id: u8,
    pub rom_address: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstantWarp {
    pub trigger_id: u8,
    pub to_area: u8,
    pub teleport: [i32; 3],
    pub wide: bool,
    pub rom_address: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AreaWarps {
    pub area_id: u8,
    pub warps: Vec<Warp>,
    pub painting_warps: Vec<PaintingWarp>,
    pub instant_warps: Vec<InstantWarp>,
}

fn command<const N: usize>(cmd: &[u8], opcode: u8) -> Result<[u8; N]> {
    match cmd.get(..N) {
        Some(b) if b[0] == opcode => Ok(b.try_into().unwrap()),
        _ => Err(Quad64CoreError::InvalidData(format!(
            "expected level script command 0x{opcode:02X} of at least {N} bytes"
        ))),
    }
}

fn rom_slice(rom: &mut [u8], address: Option<u32>, len: usize) -> Result<Option<&mut [u8]>> {
    let Some(addr) = address else {
        return Ok(None);
    };
    let start = addr as usize;
    rom.get_mut(start..start + len)
        .map(Some)
        .ok_or(Quad64CoreError::OutOfBounds { offset: start, len })
}

fn level_name(level: u8, area: u8) -> String {
    let name = LEVEL_IDS
        .iter()
        .find(|(_, id)| *id == level as u16)
        .map_or("Unknown", |(n, _)| n);
    format!("{name} ({area})")
}

macro_rules! connect_warp {
    ($ty:ident, $opcode:expr) => {
        impl $ty {
            pub const OPCODE: u8 = $opcode;

            pub fn from_command(cmd: &[u8], rom_address: Option<u32>) -> Result<Self> {
                let b = command::<6>(cmd, Self::OPCODE)?;
                Ok(Self {
                    from_id: b[2],
                    to_level: b[3],
                    to_area: b[4],
                    to_warp_id: b[5],
                    rom_address,
                })
            }

            pub fn encode_into(&self, cmd: &mut [u8]) {
                cmd[2..6].copy_from_slice(&[
                    self.from_id,
                    self.to_level,
                    self.to_area,
                    self.to_warp_id,
                ]);
            }

            pub fn write_to(&self, rom: &mut [u8]) -> Result<()> {
                if let Some(dst) = rom_slice(rom, self.rom_address, 6)? {
                    self.encode_into(dst);
                }
                Ok(())
            }

            pub fn is_read_only(&self) -> bool {
                self.rom_address.is_none()
            }
        }
    };
}

connect_warp!(Warp, 0x26);
connect_warp!(PaintingWarp, 0x27);

impl InstantWarp {
    pub const OPCODE: u8 = 0x28;

    pub fn from_command(cmd: &[u8], rom_address: Option<u32>) -> Result<Self> {
        let b = command::<10>(cmd, Self::OPCODE)?;
        let wide = cmd.len() >= WIDE_INSTANT_WARP;
        let h = |o: usize| i16::from_be_bytes([b[o], b[o + 1]]) as i32;
        let w = |o: usize| i32::from_be_bytes([cmd[o], cmd[o + 1], cmd[o + 2], cmd[o + 3]]);
        Ok(Self {
            trigger_id: b[2],
            to_area: b[3],
            teleport: if wide {
                [w(4), w(8), w(12)]
            } else {
                [h(4), h(6), h(8)]
            },
            wide,
            rom_address,
        })
    }

    pub fn encode_into(&self, cmd: &mut [u8]) {
        cmd[2] = self.trigger_id;
        cmd[3] = self.to_area;
        for (i, v) in self.teleport.iter().enumerate() {
            if self.wide {
                cmd[4 + 4 * i..8 + 4 * i].copy_from_slice(&v.to_be_bytes());
            } else {
                cmd[4 + 2 * i..6 + 2 * i].copy_from_slice(&(*v as i16).to_be_bytes());
            }
        }
    }

    pub fn encoded_len(&self) -> usize {
        if self.wide { WIDE_INSTANT_WARP } else { 10 }
    }

    pub fn fits(&self) -> bool {
        self.wide || self.teleport.iter().all(|v| i16::try_from(*v).is_ok())
    }

    pub fn write_to(&self, rom: &mut [u8]) -> Result<()> {
        if let Some(dst) = rom_slice(rom, self.rom_address, self.encoded_len())? {
            self.encode_into(dst);
        }
        Ok(())
    }

    pub fn is_read_only(&self) -> bool {
        self.rom_address.is_none()
    }

    pub fn collision_trigger(&self) -> u16 {
        self.trigger_id as u16 + 0x1B
    }
}

impl fmt::Display for Warp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = match self.from_id {
            0xF0 => " (Success)",
            0xF1 => " (Failure)",
            0xF2 | 0xF3 => " (Special)",
            _ => "",
        };
        write!(
            f,
            "Warp 0x{:02X}{kind} [to {}]",
            self.from_id,
            level_name(self.to_level, self.to_area)
        )
    }
}

impl fmt::Display for PaintingWarp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Painting 0x{:02X} [to {}]",
            self.from_id,
            level_name(self.to_level, self.to_area)
        )
    }
}

impl fmt::Display for InstantWarp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Instant Warp 0x{:02X} [to Area {}]",
            self.trigger_id, self.to_area
        )
    }
}

impl AreaWarps {
    pub fn new(area_id: u8) -> Self {
        Self {
            area_id,
            ..Self::default()
        }
    }

    pub fn write_to(&self, rom: &mut [u8]) -> Result<()> {
        self.warps.iter().try_for_each(|w| w.write_to(rom))?;
        self.painting_warps
            .iter()
            .try_for_each(|w| w.write_to(rom))?;
        self.instant_warps.iter().try_for_each(|w| w.write_to(rom))
    }
}

pub fn warps_from_script(script: &LevelScript) -> Result<Vec<AreaWarps>> {
    let mut areas: Vec<AreaWarps> = Vec::new();
    let mut current: u8 = 1;
    for node in script.flatten() {
        let mut raw = node.command.to_bytes();
        raw[0] = node.command.opcode();
        let addr = node.rom_address;
        if let CommandKind::Area { area, .. } = node.command.kind {
            if !areas.iter().any(|a| a.area_id == area) {
                areas.push(AreaWarps::new(area));
            }
            current = area;
            continue;
        }
        if !matches!(raw.first(), Some(0x26..=0x28)) {
            continue;
        }
        let idx = areas.iter().position(|a| a.area_id == current).unwrap_or(0);
        let target = areas.get_mut(idx).ok_or_else(|| {
            Quad64CoreError::InvalidData(format!(
                "warp command at 0x{:08X} appears before any area",
                node.seg_address
            ))
        })?;
        match raw[0] {
            Warp::OPCODE => target.warps.push(Warp::from_command(&raw, addr)?),
            PaintingWarp::OPCODE => target
                .painting_warps
                .push(PaintingWarp::from_command(&raw, addr)?),
            _ => target
                .instant_warps
                .push(InstantWarp::from_command(&raw, addr)?),
        }
    }
    Ok(areas)
}

pub fn parse_level_warps_with(
    rom: &[u8],
    banks: &mut SegmentBanks,
    level_id: u16,
) -> Result<Vec<AreaWarps>> {
    banks.clear_level();
    let (segment, offset) = split_segmented(banks.script_entry());
    let script = parse_level_script_with(rom, banks, level_id, segment, offset)?;
    warps_from_script(&script)
}

pub fn parse_level_warps(rom: &RomDescriptor, level_id: u16) -> Result<Vec<AreaWarps>> {
    let mut banks = SegmentBanks::for_rom(rom)?;
    parse_level_warps_with(&rom.data, &mut banks, level_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warp_round_trips_and_writes_only_its_fields() {
        let raw = [0x26, 0x08, 0x0A, 0x09, 0x01, 0x0A, 0x80, 0x77];
        let w = Warp::from_command(&raw, Some(2)).unwrap();
        assert_eq!(
            (w.from_id, w.to_level, w.to_area, w.to_warp_id),
            (0x0A, 0x09, 0x01, 0x0A)
        );
        let mut rom = vec![0xEE, 0xEE];
        rom.extend_from_slice(&raw);
        let before = rom.clone();
        w.write_to(&mut rom).unwrap();
        assert_eq!(rom, before);
        let w2 = Warp {
            to_warp_id: 0x33,
            ..w
        };
        w2.write_to(&mut rom).unwrap();
        assert_eq!(rom[7], 0x33);
        assert_eq!(&rom[8..], &[0x80, 0x77]);
        assert_eq!(
            w.to_string(),
            "Warp 0x0A [to [C01] Bob-omb Battlefield (1)]"
        );
    }

    #[test]
    fn painting_and_instant_round_trip() {
        let raw = [0x27, 0x08, 0x00, 0x09, 0x01, 0x0A, 0x00, 0x00];
        let p = PaintingWarp::from_command(&raw, None).unwrap();
        let mut out = raw;
        p.encode_into(&mut out);
        assert_eq!(out, raw);
        assert!(p.is_read_only());
        assert_eq!(
            p.to_string(),
            "Painting 0x00 [to [C01] Bob-omb Battlefield (1)]"
        );

        let raw = [
            0x28, 0x0C, 0x00, 0x01, 0xFC, 0x18, 0x00, 0x64, 0x80, 0x00, 0x00, 0x00,
        ];
        let i = InstantWarp::from_command(&raw, Some(0)).unwrap();
        assert_eq!(i.teleport, [-1000, 100, i16::MIN.into()]);
        assert_eq!(i.collision_trigger(), 0x1B);
        let mut out = raw;
        i.encode_into(&mut out);
        assert_eq!(out, raw);
        assert_eq!(i.to_string(), "Instant Warp 0x00 [to Area 1]");
    }

    #[test]
    fn rejects_wrong_opcode() {
        assert!(Warp::from_command(&[0x27, 0x08, 0, 0, 0, 0, 0, 0], None).is_err());
        assert!(InstantWarp::from_command(&[0x28, 0x08, 0, 0, 0, 0, 0, 0], None).is_err());
    }

    fn rom() -> Option<RomDescriptor> {
        let path = std::env::var_os("QUAD64_ROM")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                concat!(env!("CARGO_MANIFEST_DIR"), "/../ROMs/baserom.us.z64").into()
            });
        let bytes = std::fs::read(path).ok()?;
        RomDescriptor::from_bytes(bytes).ok()
    }

    #[test]
    fn identity_round_trip_on_fixture_rom() {
        let Some(rom) = rom() else {
            eprintln!("skipping: no fixture ROM (set QUAD64_ROM)");
            return;
        };
        let mut banks = SegmentBanks::for_rom(&rom).unwrap();
        let mut out = rom.data.clone();
        let mut counts = [0usize; 3];
        for (_, id) in LEVEL_IDS {
            for area in parse_level_warps_with(&rom.data, &mut banks, id).unwrap() {
                counts[0] += area.warps.len();
                counts[1] += area.painting_warps.len();
                counts[2] += area.instant_warps.len();
                for w in &area.warps {
                    let a = w.rom_address.unwrap() as usize;
                    assert_eq!(
                        Warp::from_command(&rom.data[a..a + 8], w.rom_address).unwrap(),
                        *w
                    );
                }
                for w in &area.painting_warps {
                    let a = w.rom_address.unwrap() as usize;
                    assert_eq!(
                        PaintingWarp::from_command(&rom.data[a..a + 8], w.rom_address).unwrap(),
                        *w
                    );
                }
                for w in &area.instant_warps {
                    let a = w.rom_address.unwrap() as usize;
                    assert_eq!(
                        InstantWarp::from_command(&rom.data[a..a + 10], w.rom_address).unwrap(),
                        *w
                    );
                }
                area.write_to(&mut out).unwrap();
            }
        }
        assert!(counts.iter().all(|&c| c > 0), "{counts:?}");
        assert!(out == rom.data);
    }
}
