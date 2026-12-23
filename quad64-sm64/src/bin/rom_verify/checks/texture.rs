//! Texture codecs vs the ORIGINAL C# TextureFormats.cs (golden/texture.tsv, from tools/oracle/texture).
//! Inputs are taken from segment 0x02 (MIO0 at 0x108A40); row keys are described in the oracle.

use crate::ctx::{Ctx, sha1_hex};
use quad64_sm64::{TextureFormat, decode_mio0, decode_texture, encode_texture};

const SEG02_ROM: usize = 0x108A40;

fn hex(s: &str) -> usize {
    usize::from_str_radix(s, 16).unwrap()
}

fn dims(s: &str) -> (usize, usize) {
    let (w, h) = s.split_once('x').unwrap();
    (w.parse().unwrap(), h.parse().unwrap())
}

fn palette(seg: &[u8], off: usize) -> Vec<u16> {
    (0..256)
        .map(|i| u16::from_be_bytes([seg[off + i * 2], seg[off + i * 2 + 1]]))
        .collect()
}

fn encoded_hash(f: TextureFormat, rgba: &[u8]) -> String {
    if f.is_ci() {
        return "-".into();
    }
    encode_texture(f, rgba)
        .map(|e| sha1_hex(&e))
        .unwrap_or_else(|e| format!("ERR {e}"))
}

pub fn run(r: &mut Ctx) {
    r.section("Texture decode/encode vs original Quad64 TextureFormats");
    let rom = r.rom.clone();
    let Some(want) = r.golden("texture") else {
        return;
    };
    let seg = match decode_mio0(&rom[SEG02_ROM..]) {
        Ok(s) => s,
        Err(e) => {
            r.check("segment 0x02 decodes", false, || e.to_string());
            return;
        }
    };

    let kinds = |k: &str| want.keys().filter(|key| key.starts_with(k)).count();
    r.check(
        "golden has tex/raw/cross rows",
        kinds("tex:") > 0 && kinds("raw:") > 0 && kinds("cross:") > 0,
        || {
            format!(
                "tex {} raw {} cross {}",
                kinds("tex:"),
                kinds("raw:"),
                kinds("cross:")
            )
        },
    );

    let (mut bad_dec, mut bad_enc, mut bad_rt) = (Vec::new(), Vec::new(), Vec::new());
    for (key, cols) in &want {
        let p: Vec<&str> = key.split(':').collect();
        let off = hex(p[1]);
        let f = TextureFormat::from_byte(hex(p[2]) as u8);
        let (w, h) = dims(p[3]);
        match p[0] {
            "tex" | "raw" => {
                let len: usize = p[4].parse().unwrap();
                let data = &seg[off..off + len];
                let pal = if p[0] == "raw" {
                    palette(&seg, hex(p[5]))
                } else {
                    Vec::new()
                };
                let rgba = match decode_texture(f, data, w, h, &pal) {
                    Ok(px) => px,
                    Err(e) => {
                        bad_dec.push(format!("{key}: {e}"));
                        continue;
                    }
                };
                if sha1_hex(&rgba) != cols[0] {
                    bad_dec.push(key.clone());
                }
                if encoded_hash(f, &rgba) != cols[1] {
                    bad_enc.push(key.clone());
                }
                if p[0] == "tex" && encode_texture(f, &rgba).ok().as_deref() != Some(data) {
                    bad_rt.push(key.clone());
                }
            }
            "cross" => {
                let rgba =
                    decode_texture(f, &seg[off..off + f.data_size(w, h)], w, h, &[]).unwrap();
                let dst = TextureFormat::from_byte(hex(p[4]) as u8);
                if encoded_hash(dst, &rgba) != cols[0] {
                    bad_enc.push(key.clone());
                }
            }
            _ => bad_dec.push(format!("{key}: unknown row kind")),
        }
    }
    r.check(
        "decoded RGBA matches original for every row (sha1)",
        bad_dec.is_empty(),
        || bad_dec.join(", "),
    );
    r.check(
        "encoded bytes match original for every row (sha1)",
        bad_enc.is_empty(),
        || bad_enc.join(", "),
    );
    r.check(
        "every real texture round-trips byte-identically",
        bad_rt.is_empty(),
        || bad_rt.join(", "),
    );
}
