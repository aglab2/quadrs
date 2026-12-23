//! MIO0: Rust decoder vs the ORIGINAL C# decoder (golden/mio0.tsv, from tools/oracle/mio0).

use crate::ctx::{Ctx, be32, sha1_hex};
use quad64_sm64::{decode_header, decode_mio0, encode_mio0};

/// Same plausibility filter as tools/oracle/mio0/Oracle.cs.
fn scan(rom: &[u8]) -> Vec<usize> {
    let mut found = Vec::new();
    let mut off = 0;
    while off + 16 <= rom.len() {
        if &rom[off..off + 4] == b"MIO0" {
            let dest = be32(rom, off + 4) as usize;
            let comp = be32(rom, off + 8) as usize;
            let uncomp = be32(rom, off + 12) as usize;
            if dest != 0
                && dest <= 0x40_0000
                && off + comp < rom.len()
                && off + uncomp < rom.len()
                && decode_mio0(&rom[off..]).is_ok()
            {
                found.push(off);
            }
        }
        off += 4;
    }
    found
}

pub fn run(r: &mut Ctx) {
    r.section("MIO0 blocks vs original Quad64 decoder");
    let rom = r.rom.clone();
    let Some(want) = r.golden("mio0") else { return };

    let got: Vec<String> = scan(&rom).iter().map(|o| format!("{o:X}")).collect();
    let want_offsets: Vec<String> = want.keys().cloned().collect();
    r.eq("MIO0 block count", got.len(), want_offsets.len());
    r.eq("MIO0 block offsets", got, want_offsets);

    let (mut bad_dec, mut bad_rt) = (Vec::new(), Vec::new());
    for (off_hex, f) in &want {
        // columns: dest_size, comp_offset, uncomp_offset, decoded_len, sha1
        let off = usize::from_str_radix(off_hex, 16).unwrap();
        let num = |i: usize| f[i].parse::<usize>().unwrap();
        let blk = &rom[off..];
        match decode_header(blk) {
            Ok(h) if (h.dest_size, h.comp_offset, h.uncomp_offset) == (num(0), num(1), num(2)) => {}
            other => bad_dec.push(format!("{off_hex}: header {other:?}")),
        }
        match decode_mio0(blk) {
            Ok(d) if d.len() == num(3) && sha1_hex(&d) == f[4] => {
                // Our encoder is not byte-compatible with Nintendo's: check semantic round trip.
                match encode_mio0(&d).and_then(|e| decode_mio0(&e)) {
                    Ok(back) if back == d => {}
                    _ => bad_rt.push(off_hex.clone()),
                }
            }
            Ok(d) => bad_dec.push(format!("{off_hex}: len {} sha1 {}", d.len(), sha1_hex(&d))),
            Err(e) => bad_dec.push(format!("{off_hex}: {e}")),
        }
    }
    r.check(
        "every block decodes identically to original (len + sha1)",
        bad_dec.is_empty(),
        || bad_dec.join("; "),
    );
    r.check(
        "every block survives encode->decode round trip",
        bad_rt.is_empty(),
        || bad_rt.join(", "),
    );
}
