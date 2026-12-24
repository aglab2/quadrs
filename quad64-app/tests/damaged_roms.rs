mod common;

use common::{Harness, fixture};
use quad64_app::script_dumps::DUMP_KINDS;
use quad64_app::{CentralView, ItemRef, MenuAction, TextureTab};
use quad64_sm64::{GeoSource, RomSession};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

#[path = "../../quad64-sm64/tests/support/levels.rs"]
mod levels;

use levels::RETAIL_LEVELS;

struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n
    }
}

fn script_addresses(rom: &[u8], level: u16) -> Vec<usize> {
    let mut session = RomSession::from_bytes(rom.to_vec()).unwrap();
    if session.switch_level(level).is_err() {
        return Vec::new();
    }
    let areas = session.level().unwrap().area_ids();
    let geometry = areas
        .into_iter()
        .filter_map(|a| session.dump_geolayout(GeoSource::Area(a)).ok());
    std::iter::once(session.dump_levelscript().unwrap())
        .chain(geometry)
        .flat_map(|d| d.entries)
        .filter_map(|e| e.rom_address)
        .map(|a| a as usize)
        .collect()
}

fn damage(rom: &[u8], targets: &[usize], random: &mut Random) -> Vec<u8> {
    let mut rom = rom.to_vec();
    for _ in 0..=random.below(5) {
        let at = if targets.is_empty() || random.below(8) == 0 {
            random.below(rom.len())
        } else {
            targets[random.below(targets.len())] + random.below(12)
        };
        let flipped = rom[at] ^ (1 << random.below(8));
        rom[at] = [0, 0xFF, random.below(256) as u8, flipped][random.below(4)];
    }
    if random.below(10) == 0 {
        rom.truncate(random.below(rom.len()));
    }
    rom
}

fn explore(rom: Vec<u8>, level: u16) -> bool {
    let mut h = Harness::new();
    if h.state.service.open_bytes(rom).is_err() {
        return false;
    }
    h.state.apply(MenuAction::LoadLevel(level));
    let mut clean = h.state.error.take().is_none();
    for area in h.state.service.area_ids() {
        h.state.apply(MenuAction::LoadArea(area));
        for view in [
            CentralView::Viewport,
            CentralView::Textures,
            CentralView::ScriptDumps,
        ] {
            h.state.layout.central = view;
            h.frame(Vec::new());
        }
        for tab in TextureTab::ALL {
            h.state.textures.tab = tab;
            h.state.layout.central = CentralView::Textures;
            h.frame(Vec::new());
        }
        for kind in DUMP_KINDS {
            h.state.script_dumps.select_kind(kind);
            h.state.script_dumps.sync(&h.state.service);
        }
        h.state.viewport.scene(&h.state.service);
        let session = h.state.service.session().unwrap();
        let first = session.list_objects(area).unwrap_or_default();
        if let Some(entry) = first.first() {
            h.state.select_item(ItemRef::Object(entry.id), false);
            h.frame(Vec::new());
            let start = vec![(entry.id, *entry.object.data())];
            h.state.move_objects(&start, [40_000.0, -5.0, 0.0]);
            h.state.drop_to_ground();
        }
        clean &= h.state.error.take().is_none();
    }
    clean
}

#[test]
fn damaged_roms_give_errors_instead_of_panics() {
    let Some(rom) = fixture() else { return };
    let rom = std::fs::read(rom).unwrap();
    let seconds = std::env::var("QUAD64_FUZZ_SECONDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(5);
    let limit = Duration::from_secs(seconds);
    let start = Instant::now();
    let (runs, rejected) = (AtomicUsize::new(0), AtomicUsize::new(0));
    std::thread::scope(|scope| {
        for seed in 1..=4u64 {
            let (rom, runs, rejected) = (&rom, &runs, &rejected);
            scope.spawn(move || {
                let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
                while start.elapsed() < limit {
                    let level = RETAIL_LEVELS[random.below(RETAIL_LEVELS.len())];
                    let targets = script_addresses(rom, level);
                    let case = damage(rom, &targets, &mut random);
                    if !explore(case, level) {
                        rejected.fetch_add(1, Ordering::Relaxed);
                    }
                    runs.fetch_add(1, Ordering::Relaxed);
                }
            });
        }
    });
    let (runs, rejected) = (runs.into_inner(), rejected.into_inner());
    eprintln!("{runs} damaged ROMs, {rejected} reported an error");
    assert!(rejected > 0 && rejected < runs);
}
