use crate::extended_rom::{extended_rom, test_image};
use crate::format::{Failure, Rows, Sections, hex8, lines_sha1, row, sha1_hex};
use crate::levels::RETAIL_LEVELS;
use quad64_sm64::{
    RomSession, ServiceError, ServiceResult, TextureCategory, TextureFormat, TextureInfo,
    decode_texture, encode_texture,
};
use std::collections::HashSet;

const BOB: u16 = 0x09;
const COLOR: [u8; 3] = [3, 17, 30];
const RAW_OFFSETS: [usize; 4] = [0x0, 0x5900, 0x120B8, 0x162B8];
const RAW_FORMATS: [u8; 12] = [
    0x00, 0x10, 0x18, 0x40, 0x48, 0x60, 0x68, 0x70, 0x80, 0x88, 0x90, 0x33,
];
const CROSS_SOURCES: [(usize, u8, usize, usize); 4] = [
    (0x0, 0x10, 16, 16),
    (0x5900, 0x60, 16, 8),
    (0x132B8, 0x68, 64, 64),
    (0x162B8, 0x70, 32, 32),
];
const CROSS_TARGETS: [u8; 8] = [0x00, 0x10, 0x18, 0x60, 0x68, 0x70, 0x80, 0x88];

fn encoded_sha1(format: TextureFormat, rgba: &[u8]) -> Result<Option<String>, Failure> {
    if format.is_ci() {
        return Ok(None);
    }
    Ok(Some(sha1_hex(&encode_texture(format, rgba)?)))
}

pub fn segment_02_textures(session: &RomSession) -> ServiceResult<Vec<(String, TextureInfo)>> {
    let mut seen = HashSet::new();
    Ok(session
        .other_textures()?
        .into_iter()
        .flat_map(|block| block.textures)
        .filter(|t| t.address >> 24 == 0x02)
        .map(|t| {
            let id = format!(
                "texture:{:06X}:{:02X}:{}x{}",
                t.address & 0xFF_FFFF,
                t.format.to_byte(),
                t.width,
                t.height
            );
            let info = TextureInfo {
                address: t.address,
                rom_address: t.rom_address,
                format: t.format,
                width: t.width as u32,
                height: t.height as u32,
            };
            (id, info)
        })
        .filter(|(id, _)| seen.insert(id.clone()))
        .collect())
}

pub fn texture_codecs(rom: &[u8]) -> Sections {
    let mut session = RomSession::from_bytes(rom.to_vec())?;
    session.load_level(BOB)?;
    let bank = session.level()?.banks.data(0x02, None).unwrap();
    let mut rows = Rows::new();
    for (id, t) in segment_02_textures(&session)? {
        let (w, h) = (t.width as usize, t.height as usize);
        let at = (t.address & 0xFF_FFFF) as usize;
        let data = &bank[at..at + t.format.data_size(w, h)];
        let rgba = decode_texture(t.format, data, w, h, &[])?;
        assert_eq!(encode_texture(t.format, &rgba)?, data, "{id}");
        rows.push(row! {
            "id": id,
            "format": t.format.name(),
            "decoded_sha1": sha1_hex(&rgba),
            "encoded_sha1": encoded_sha1(t.format, &rgba)?,
        });
    }
    let palette: Vec<u16> = bank[..512]
        .chunks(2)
        .map(|c| u16::from_be_bytes([c[0], c[1]]))
        .collect();
    for byte in RAW_FORMATS {
        let format = TextureFormat::from_byte(byte);
        let full = format.data_size(32, 32);
        for at in RAW_OFFSETS {
            for len in [full, full - 1] {
                if len != full && at != 0 {
                    continue;
                }
                let rgba = decode_texture(format, &bank[at..at + len], 32, 32, &palette)?;
                rows.push(row! {
                    "id": format!("raw:{at:06X}:{byte:02X}:32x32:{len}"),
                    "format": format.name(),
                    "decoded_sha1": sha1_hex(&rgba),
                    "encoded_sha1": encoded_sha1(format, &rgba)?,
                });
            }
        }
    }
    for (at, byte, w, h) in CROSS_SOURCES {
        let format = TextureFormat::from_byte(byte);
        let rgba = decode_texture(format, &bank[at..at + format.data_size(w, h)], w, h, &[])?;
        for target in CROSS_TARGETS {
            let to = TextureFormat::from_byte(target);
            rows.push(row! {
                "id": format!("convert:{at:06X}:{byte:02X}:{w}x{h}:{target:02X}"),
                "format": format!("{} to {}", format.name(), to.name()),
                "encoded_sha1": encoded_sha1(to, &rgba)?,
            });
        }
    }
    Ok(vec![("texture_codecs", rows)])
}

fn category_key(category: TextureCategory) -> &'static str {
    match category {
        TextureCategory::All => "all",
        TextureCategory::Level => "level",
        TextureCategory::Models => "models",
        TextureCategory::Objects => "objects",
    }
}

fn outcome(session: &RomSession, result: ServiceResult<()>) -> Result<String, Failure> {
    match result {
        Ok(()) => Ok(sha1_hex(session.data())),
        Err(ServiceError::CompressedTexture(_)) if !session.is_dirty() => Ok("refused".into()),
        Err(e) => Err(e.into()),
    }
}

#[derive(Default)]
struct Editor {
    variant: &'static str,
    rom: Vec<u8>,
    lists: Rows,
    textures: Rows,
    other: Rows,
    skies: Rows,
    edits: Rows,
}

impl Editor {
    fn session(&self, level: u16, area: u8) -> ServiceResult<RomSession> {
        let mut s = RomSession::from_bytes(self.rom.clone())?;
        s.switch_level(level)?;
        s.load_area(area)?;
        Ok(s)
    }

    fn edit(&mut self, id: String, rom: String) {
        self.edits.push(row! { "id": id, "rom_sha1": rom });
    }

    fn level_tab(&mut self, s: &RomSession, level: u16) -> Result<(), Failure> {
        let variant = self.variant;
        let mut picks: Vec<TextureInfo> = Vec::new();
        for category in TextureCategory::ALL {
            let key = format!("{variant}:{level:02X}:{}", category_key(category));
            let textures = s.textures(category)?;
            let mut lines = Vec::new();
            for (i, t) in textures.iter().enumerate() {
                let rom = t.rom_address.map(|a| format!("{a:X}"));
                let size = format!("{}x{}", t.width, t.height);
                let sha1 = sha1_hex(&s.texture_pixels(t)?);
                lines.push(format!(
                    "{:08X}\t{}\t{}\t{size}\t{sha1}",
                    t.address,
                    rom.as_deref().unwrap_or("N/A"),
                    t.format.name(),
                ));
                if level == BOB {
                    self.textures.push(row! {
                        "id": format!("{key}:{i:03}"),
                        "address": hex8(t.address),
                        "rom": t.rom_address.map(hex8),
                        "format": t.format.name(),
                        "size": size,
                        "sha1": sha1,
                    });
                }
                let known = |p: &TextureInfo| {
                    (p.format, p.rom_address.is_some()) == (t.format, t.rom_address.is_some())
                };
                if category == TextureCategory::All && !picks.iter().any(known) {
                    picks.push(*t);
                }
            }
            self.lists.push(row! {
                "id": key,
                "textures": textures.len(),
                "sha1": lines_sha1(&lines),
            });
        }
        for t in picks {
            let mut s = self.session(level, s.current_area_id()?)?;
            let (w, h) = (t.width as usize, t.height as usize);
            let result = s.texture_encode(t.address, t.format, w, h, &test_image(w, h));
            let id = format!("{variant}:{level:02X}:import:{:08X}", t.address);
            self.edit(id, outcome(&s, result)?);
        }
        Ok(())
    }

    fn other_tab(&mut self, s: &RomSession, level: u16, import: bool) -> Result<(), Failure> {
        let variant = self.variant;
        for (g, block) in s.other_textures()?.iter().enumerate() {
            let mut seen = HashSet::new();
            for (i, t) in block.textures.iter().enumerate() {
                self.other.push(row! {
                    "id": format!("{variant}:{level:02X}:{g}:{i:03}"),
                    "block": block.name,
                    "address": hex8(t.address),
                    "rom": t.rom_address.map(hex8),
                    "format": t.format.name(),
                    "size": format!("{}x{}", t.width, t.height),
                    "sha1": sha1_hex(&t.decode(t.format, &[])?),
                    "name": t.name,
                });
                if import && seen.insert((t.address >> 24, t.format)) {
                    let mut s = self.session(level, s.current_area_id()?)?;
                    let image = test_image(t.width, t.height);
                    let result = s.import_other_texture(t, t.format, &image);
                    let id = format!("{variant}:{level:02X}:import_other:{g}:{i:03}");
                    self.edit(id, outcome(&s, result)?);
                }
            }
        }
        Ok(())
    }

    fn sky_tab(&mut self, level: u16, area: u8) -> Result<(), Failure> {
        let key = format!("{}:{level:02X}:{area:02X}", self.variant);
        let mut s = self.session(level, area)?;
        let sky = s.sky_background()?;
        let texture = sky
            .texture
            .filter(|t| sky.uses_texture() && t.rom_address.is_some());
        let pixels = texture.map(|_| s.sky_pixels()).transpose()?;
        self.skies.push(row! {
            "id": key,
            "function": hex8(sky.function),
            "id_or_color": format!("{:04X}", sky.id_or_color),
            "end_cake": sky.is_end_cake,
            "rom": sky.rom_address.map(hex8),
            "fog_rom": sky.fog_locations.iter().map(|l| hex8(*l)).collect::<Vec<_>>(),
            "texture_size": texture.map(|t| format!("{}x{}", t.width, t.height)),
            "texture_rom": texture.and_then(|t| t.rom_address).map(hex8),
            "texture_sha1": pixels.map(|p| sha1_hex(&p)),
        });
        if !sky.is_editable() {
            assert!(s.set_sky_color(COLOR, false).is_err() && !s.is_dirty());
            return Ok(());
        }
        if let Some(t) = &texture {
            let result = s.import_sky(&test_image(t.width, t.height));
            self.edit(format!("{key}:import_sky"), outcome(&s, result)?);
        }
        let mut s = self.session(level, area)?;
        let result = s.set_sky_color(COLOR, false);
        self.edit(format!("{key}:sky_color"), outcome(&s, result)?);
        if texture.is_some() {
            let result = s.use_sky_texture();
            self.edit(format!("{key}:sky_color_undone"), outcome(&s, result)?);
        }
        if sky.fog_locations.is_empty() {
            return Ok(());
        }
        let mut s = self.session(level, area)?;
        let result = s.set_sky_color(COLOR, true);
        if sky.fog_editable {
            self.edit(format!("{key}:sky_and_fog_color"), outcome(&s, result)?);
        } else {
            assert!(result.is_err() && !s.is_dirty(), "{key} fog is compressed");
        }
        Ok(())
    }

    fn run(&mut self) -> Result<(), Failure> {
        self.edit(format!("{}:unedited", self.variant), sha1_hex(&self.rom));
        let mut s = RomSession::from_bytes(self.rom.clone())?;
        for level in RETAIL_LEVELS {
            let areas = s.switch_level(level)?.area_ids();
            self.level_tab(&s, level)?;
            for area in areas {
                self.sky_tab(level, area)?;
            }
            if matches!(level, 0x09 | 0x10) {
                self.other_tab(&s, level, level == BOB)?;
            }
        }
        Ok(())
    }
}

pub fn texture_editor(rom: &[u8]) -> Sections {
    let variants = [("us", rom.to_vec()), ("ext", extended_rom(rom))];
    let [us, ext] = std::thread::scope(|scope| {
        variants
            .map(|(variant, rom)| {
                scope.spawn(move || {
                    let mut editor = Editor {
                        variant,
                        rom,
                        ..Editor::default()
                    };
                    editor.run().unwrap();
                    editor
                })
            })
            .map(|running| running.join().unwrap())
    });
    Ok(vec![
        ("texture_lists", [us.lists, ext.lists].concat()),
        ("textures", [us.textures, ext.textures].concat()),
        ("other_textures", [us.other, ext.other].concat()),
        ("skies", [us.skies, ext.skies].concat()),
        ("texture_edits", [us.edits, ext.edits].concat()),
    ])
}
