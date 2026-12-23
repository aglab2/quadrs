//! Texture editor data and imports vs the ORIGINAL texture editor form driven headless
//! (golden/textures.tsv, from tools/oracle/textures; row kinds and the `ext` ROM variant are described there).

use crate::ctx::{Ctx, sha1_hex};
use quad64_sm64::{
    LEVEL_IDS, RomSession, ServiceError, ServiceResult, TextureCategory, TextureInfo,
};
use std::collections::{BTreeMap, HashSet};

#[path = "../../../../tests/support/extended_rom.rs"]
mod extended_rom;

use extended_rom::{extended_rom, test_image};

type Rows = BTreeMap<String, Vec<String>>;

const GROUPS: [(&str, &str); 11] = [
    ("rom", "derived ROM variants are identical to the oracle's"),
    (
        "list",
        "texture list of every level and category matches original",
    ),
    ("tex", "Bob-omb Battlefield texture rows match original"),
    (
        "other",
        "other textures (blocks, addresses, pixels) match original",
    ),
    (
        "sky",
        "background info and skybox image of every area match original",
    ),
    (
        "import",
        "ROM after a level texture import matches original",
    ),
    (
        "otherimport",
        "ROM after an other-texture import matches original",
    ),
    ("skyimport", "ROM after a skybox import matches original"),
    (
        "skycolor",
        "ROM after a background (and fog) color change matches original",
    ),
    (
        "skytexture",
        "ROM after switching back to the skybox matches original",
    ),
    ("fog", "fog colors in compressed data are never written"),
];
const COLOR: [u8; 3] = [3, 17, 30];

fn category_key(category: TextureCategory) -> &'static str {
    match category {
        TextureCategory::All => "all",
        TextureCategory::Level => "level",
        TextureCategory::Models => "models",
        TextureCategory::Objects => "objects",
    }
}

fn rom_address(address: Option<u32>) -> String {
    address.map_or_else(|| "N/A".into(), |a| format!("{a:X}"))
}

fn outcome(session: &RomSession, result: ServiceResult<()>) -> String {
    match result {
        Ok(()) => sha1_hex(session.data()),
        Err(ServiceError::CompressedTexture(_)) if !session.is_dirty() => "refused".into(),
        Err(e) => format!("error: {e}"),
    }
}

struct Runner {
    variant: &'static str,
    rom: Vec<u8>,
    rows: Rows,
}

impl Runner {
    fn add(&mut self, kind: &str, key: String, cols: Vec<String>) {
        self.rows
            .insert(format!("{kind}:{}:{key}", self.variant), cols);
    }

    fn session(&self, level: u16, area: u8) -> ServiceResult<RomSession> {
        let mut s = RomSession::from_bytes(self.rom.clone())?;
        s.switch_level(level)?;
        s.load_area(area)?;
        Ok(s)
    }

    fn level_tab(&mut self, s: &RomSession, level: u16) -> ServiceResult<()> {
        let mut picks: Vec<TextureInfo> = Vec::new();
        for category in TextureCategory::ALL {
            let textures = s.textures(category)?;
            let mut lines = String::new();
            for (i, t) in textures.iter().enumerate() {
                let row = vec![
                    format!("{:08X}", t.address),
                    rom_address(t.rom_address),
                    t.format.name().into(),
                    format!("{}x{}", t.width, t.height),
                    sha1_hex(&s.texture_pixels(t)?),
                ];
                lines += &row.join("\t");
                lines.push('\n');
                if level == 0x09 {
                    let key = format!("{level:02X}:{}:{i:03}", category_key(category));
                    self.add("tex", key, row);
                }
                let known = |p: &TextureInfo| {
                    (p.format, p.rom_address.is_some()) == (t.format, t.rom_address.is_some())
                };
                if category == TextureCategory::All && !picks.iter().any(known) {
                    picks.push(*t);
                }
            }
            self.add(
                "list",
                format!("{level:02X}:{}", category_key(category)),
                vec![textures.len().to_string(), sha1_hex(lines.as_bytes())],
            );
        }
        for t in picks {
            let mut s = self.session(level, s.current_area_id()?)?;
            let (w, h) = (t.width as usize, t.height as usize);
            let result = s.texture_encode(t.address, t.format, w, h, &test_image(w, h));
            let row = vec![outcome(&s, result)];
            self.add("import", format!("{level:02X}:{:08X}", t.address), row);
        }
        Ok(())
    }

    fn other_tab(&mut self, s: &RomSession, level: u16, import: bool) -> ServiceResult<()> {
        for (g, block) in s.other_textures()?.iter().enumerate() {
            let mut seen = HashSet::new();
            for (i, t) in block.textures.iter().enumerate() {
                let key = format!("{level:02X}:{g}:{i:03}");
                let row = vec![
                    block.name.clone(),
                    t.name.clone(),
                    format!("{:08X}", t.address),
                    rom_address(t.rom_address),
                    t.format.name().into(),
                    format!("{}x{}", t.width, t.height),
                    sha1_hex(&t.decode(t.format, &[])?),
                ];
                self.add("other", key.clone(), row);
                if import && seen.insert((t.address >> 24, t.format)) {
                    let mut s = self.session(level, s.current_area_id()?)?;
                    let result =
                        s.import_other_texture(t, t.format, &test_image(t.width, t.height));
                    let row = vec![outcome(&s, result)];
                    self.add("otherimport", key, row);
                }
            }
        }
        Ok(())
    }

    fn sky_tab(&mut self, level: u16, area: u8) -> ServiceResult<()> {
        let key = format!("{level:02X}:{area:02X}");
        let mut s = self.session(level, area)?;
        let sky = s.sky_background()?;
        let texture = sky
            .texture
            .filter(|t| sky.uses_texture() && t.rom_address.is_some());
        let mut row = vec![
            format!("{:08X}", sky.function),
            format!("{:04X}", sky.id_or_color),
            (sky.is_end_cake as u8).to_string(),
            format!("{:08X}", sky.rom_address.unwrap_or(0)),
            (!sky.fog_locations.is_empty() as u8).to_string(),
            sky.fog_locations
                .iter()
                .map(|l| format!("{l:08X}"))
                .collect::<Vec<_>>()
                .join(","),
        ];
        match &texture {
            Some(t) => row.extend([
                format!("{}x{}", t.width, t.height),
                rom_address(t.rom_address),
                sha1_hex(&s.sky_pixels()?),
            ]),
            None => row.extend(["-".into(), "-".into(), "-".into()]),
        }
        self.add("sky", key.clone(), row);
        if !sky.is_editable() {
            let refused = s.set_sky_color(COLOR, false).is_err() && !s.is_dirty();
            assert!(refused, "background of {key} must be read-only");
            return Ok(());
        }
        if let Some(t) = &texture {
            let result = s.import_sky(&test_image(t.width, t.height));
            let row = vec![outcome(&s, result)];
            self.add("skyimport", key.clone(), row);
        }
        let mut s = self.session(level, area)?;
        let result = s.set_sky_color(COLOR, false);
        let color = outcome(&s, result);
        if texture.is_some() {
            let result = s.use_sky_texture();
            let row = vec![outcome(&s, result)];
            self.add("skytexture", key.clone(), row);
        }
        let mut s = self.session(level, area)?;
        let with_fog = if sky.fog_editable {
            let result = s.set_sky_color(COLOR, true);
            outcome(&s, result)
        } else {
            if !sky.fog_locations.is_empty() {
                let refused = s.set_sky_color(COLOR, true).is_err() && !s.is_dirty();
                self.add("fog", key.clone(), vec![refused.to_string()]);
            }
            color.clone()
        };
        self.add("skycolor", key, vec![color, with_fog]);
        Ok(())
    }

    fn run(&mut self) -> ServiceResult<()> {
        let key = format!("rom:{}", self.variant);
        self.rows.insert(key, vec![sha1_hex(&self.rom)]);
        let mut s = RomSession::from_bytes(self.rom.clone())?;
        for &(_, level) in LEVEL_IDS.iter() {
            let areas = s.switch_level(level)?.area_ids();
            self.level_tab(&s, level)?;
            for area in areas {
                self.sky_tab(level, area)?;
            }
            if matches!(level, 0x09 | 0x10) {
                self.other_tab(&s, level, level == 0x09)?;
            }
        }
        Ok(())
    }
}

fn expected(mut want: Rows, got: &Rows) -> Rows {
    for (key, cols) in &mut want {
        if cols.first().is_some_and(|c| c == "refused") {
            cols.truncate(1);
        }
        if let Some(rest) = key.strip_prefix("skycolor:")
            && got.contains_key(&format!("fog:{rest}"))
        {
            cols[1] = cols[0].clone();
        }
    }
    for key in got.keys().filter(|k| k.starts_with("fog:")) {
        want.insert(key.clone(), vec!["true".into()]);
    }
    want
}

pub fn run(r: &mut Ctx) {
    r.section("texture editor lists, previews and imports vs original Quad64 TextureEditor");
    let Some(want) = r.golden("textures") else {
        return;
    };
    let mut got = Rows::new();
    for (variant, rom) in [("us", r.rom.clone()), ("ext", extended_rom(&r.rom))] {
        let mut runner = Runner {
            variant,
            rom,
            rows: Rows::new(),
        };
        if let Err(e) = runner.run() {
            r.check(&format!("{variant} ROM is readable"), false, || {
                e.to_string()
            });
        }
        got.append(&mut runner.rows);
    }
    let want = expected(want, &got);
    for (group, name) in GROUPS {
        let prefix = format!("{group}:");
        let keys: HashSet<&String> = want
            .keys()
            .chain(got.keys())
            .filter(|k| k.starts_with(&prefix))
            .collect();
        let mut bad: Vec<String> = keys
            .iter()
            .filter(|k| want.get(**k) != got.get(**k))
            .map(|k| format!("{k}: got {:?}, want {:?}", got.get(*k), want.get(*k)))
            .collect();
        bad.sort();
        r.check(name, !keys.is_empty() && bad.is_empty(), || {
            format!(
                "{} rows differ: {}",
                bad.len(),
                bad[..bad.len().min(5)].join("; ")
            )
        });
    }
}
