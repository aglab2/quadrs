use crate::ctx::{Ctx, be32, sha1_hex};
use quad64_sm64::{RomDescriptor, RomFormat, RomKind, RomRegion};

pub fn run(r: &mut Ctx) {
    r.section("rom identity & header");
    let rom_bytes = &r.rom.clone();
    // Known SHA-1 of the retail Super Mario 64 (U) [!] .z64.
    r.eq(
        "sha1 is retail SM64 (U)",
        sha1_hex(rom_bytes),
        "9bef1128717f958171a4afac3ed78ee2bb4e86ce".to_string(),
    );

    let rom = match RomDescriptor::from_bytes(rom_bytes.to_vec()) {
        Ok(d) => d,
        Err(e) => {
            r.check("RomDescriptor::from_bytes", false, || e.to_string());
            return;
        }
    };
    r.eq("format", rom.format, RomFormat::Z64);
    r.eq("region", rom.region, RomRegion::NorthAmerica);
    r.eq("kind", rom.kind, RomKind::Vanilla);
    r.eq("size", rom.data.len(), 8 * 1024 * 1024);
    r.eq(
        "title",
        String::from_utf8_lossy(&rom.data[0x20..0x34]).to_string(),
        "SUPER MARIO 64      ".to_string(),
    );
    r.eq(
        "game code",
        String::from_utf8_lossy(&rom.data[0x3B..0x3F]).to_string(),
        "NSME".to_string(),
    );
    r.eq("crc1", be32(&rom.data, 0x10), 0x635A_2BFF);
    r.eq("crc2", be32(&rom.data, 0x14), 0x8B02_2326);

    // Byte-swapped containers must normalise to the identical image.
    let mut v64 = rom_bytes.to_vec();
    v64.as_chunks_mut::<2>()
        .0
        .iter_mut()
        .for_each(|c| c.swap(0, 1));
    let mut n64 = rom_bytes.to_vec();
    n64.as_chunks_mut::<4>()
        .0
        .iter_mut()
        .for_each(|c| c.reverse());
    for (name, bytes, fmt) in [("v64", v64, RomFormat::V64), ("n64", n64, RomFormat::N64)] {
        match RomDescriptor::from_bytes(bytes) {
            Ok(d) => {
                r.eq(&format!("{name} detected"), d.format, fmt);
                r.check(
                    &format!("{name} normalises to z64"),
                    d.data == *rom_bytes,
                    || "bytes differ".into(),
                );
            }
            Err(e) => r.check(&format!("{name} parses"), false, || e.to_string()),
        }
    }
}
