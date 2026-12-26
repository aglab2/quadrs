mod common;

use common::{Harness, fixture};
use quad64_app::coin_counter::act_columns;
use quad64_app::{ItemRef, MenuAction};
use quad64_sm64::{CoinTotal, LevelObject};

const BOB: u16 = 0x09;
const THI: u16 = 0x0D;
const KOOPA: u32 = 0x1300_4580;
const UNKNOWN_BEHAVIOR: u32 = 0x1F00_0000;

fn opened(level: u16) -> Option<Harness> {
    let mut h = Harness::new();
    h.state.apply(MenuAction::ShowCoins);
    assert!(!h.state.coins.open);
    assert!(h.state.open_rom(fixture()?));
    h.state.apply(MenuAction::LoadLevel(level));
    h.click("File");
    h.click("Coin Counter");
    assert!(h.state.coins.open);
    Some(h)
}

fn is_koopa(object: &LevelObject) -> bool {
    matches!(object, LevelObject::Regular(_))
        && object.data().behavior == KOOPA
        && object.data().act_mask() != 0x1F
}

fn columns(h: &Harness) -> Vec<u8> {
    let report = h.state.service.session().unwrap().coin_report().unwrap();
    act_columns(&h.state.service, &report)
}

fn total(h: &Harness, act: u8) -> CoinTotal {
    let session = h.state.service.session().unwrap();
    session.coin_report().unwrap().total(None, act)
}

fn edit(h: &mut Harness, wanted: impl Fn(&LevelObject) -> bool, change: impl Fn(&mut LevelObject)) {
    let session = h.state.service.session_mut().unwrap();
    let area = session.current_area_id().unwrap();
    let mut entry = session
        .list_objects(area)
        .unwrap()
        .into_iter()
        .find(|e| wanted(&e.object))
        .unwrap();
    change(&mut entry.object);
    session.edit_object(entry.id, entry.object).unwrap();
}

#[test]
fn the_window_shows_areas_acts_and_objects() {
    let Some(mut h) = opened(THI) else { return };
    assert_eq!(columns(&h), [1]);
    assert!(!h.shows("Act 1"));
    for text in ["Area 1", "Area 3", "Total", "Coins", "193", "123"] {
        assert!(h.shows(text), "{text}");
    }
    assert!(!h.shows("Not counted"));

    let third = h.right_of("Area 3");
    h.click_at(third);
    assert_eq!((h.state.coins.area, h.state.coins.act), (Some(3), Some(1)));
    let red = h.visible().into_iter().find(|(t, _)| t.starts_with("16  "));
    let (title, _) = red.expect("eight red coins are worth 16");
    assert!(title.ends_with("(8)"), "{title}");
    h.click(&title);
    h.click("Area 3 macro object #0");
    let Some(ItemRef::Object(id)) = h.state.selection.primary() else {
        panic!("nothing selected")
    };
    assert_eq!((id.area_id, id.index), (3, 0));
    assert_eq!(h.state.service.current_area_id(), Some(3));

    h.state.apply(MenuAction::LoadLevel(BOB));
    let shown = h.visible();
    let count = |text: &str| shown.iter().filter(|(t, _)| t == text).count();
    assert_eq!([count("141"), count("146")], [1, 4]);
    assert_eq!(columns(&h), [1, 3, 4, 5, 6]);
    assert!(h.shows("Act 1") && !h.shows("Act 2") && h.shows("Act 3"));
    h.state.apply(MenuAction::CloseRom);
    assert!(!h.state.coins.open);
}

#[test]
fn levels_without_acts_have_one_column() {
    let Some(mut h) = opened(0x10) else { return };
    assert_eq!(columns(&h), [0]);
    assert!(h.shows("Coins"));
    assert!(!h.shows("Act 1"));
    h.state.apply(MenuAction::LoadLevel(0x1E));
    assert_eq!(columns(&h), [1]);
    assert!(h.shows("No coins"));
}

#[test]
fn totals_follow_edits() {
    let Some(mut h) = opened(BOB) else { return };
    let before = total(&h, 3);
    assert_eq!((before.value, before.not_counted), (146, 0));
    edit(&mut h, is_koopa, |o| o.data_mut().set_act_mask(0x20));
    assert_eq!(total(&h, 3).value, 141);
    assert_eq!(total(&h, 6), before);
    edit(&mut h, is_koopa, |o| {
        o.data_mut().behavior = UNKNOWN_BEHAVIOR
    });
    let after = total(&h, 6);
    assert_eq!((after.value, after.not_counted), (141, 1));
    assert!(h.shows("141 + 1?"));
    let last = h.position("141 + 1?");
    h.click_at(last);
    assert!(h.shows("Not counted"));
}
