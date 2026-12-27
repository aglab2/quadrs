use crate::level::ObjectData;
use crate::service::{LoadedLevel, ObjectRef, RomSession, ServiceResult};
use serde::Deserialize;

pub const ACT_COUNT: u8 = 6;

const YELLOW_COIN: u32 = 1;
const BLUE_COIN: u32 = 5;
const BIG_BOOS_HAUNT: u16 = 0x04;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum CoinRule {
    Value(u32),
    Kind(CoinKind),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoinKind {
    Formation,
    ExclamationBox,
    BreakableBox,
    Goomba,
    GoombaGroup,
    Boo,
    FiveBoos,
    MrI,
    Whomp,
    WoodenPost,
    MrBlizzard,
    Bobomb,
    FirePiranhaPlant,
    Koopa,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoinContext {
    pub level_id: u16,
    pub is_decomp: bool,
}

impl CoinRule {
    pub fn value(self, params: [u8; 4], context: CoinContext) -> u32 {
        let kind = match self {
            Self::Value(value) => return value,
            Self::Kind(kind) => kind,
        };
        let [_, kind_param, state, _] = params;
        match kind {
            CoinKind::Formation => formation(kind_param, state),
            CoinKind::ExclamationBox => match kind_param {
                4 => 1,
                5 => 3,
                6 => 10,
                _ => 0,
            },
            CoinKind::BreakableBox => match kind_param {
                1 => 3,
                2 => 5,
                _ => 0,
            },
            CoinKind::Goomba => goomba(kind_param),
            CoinKind::GoombaGroup => goombas_left(kind_param, state) * goomba(kind_param),
            CoinKind::Boo => boo(params[0], context),
            CoinKind::FiveBoos => 5 * boo(0, context),
            CoinKind::MrI if kind_param == 0 => BLUE_COIN,
            // Five for standing on it, then the ground pound resets the count to five more
            CoinKind::Whomp if kind_param == 0 => 10,
            CoinKind::WoodenPost if state == 0 => 5,
            CoinKind::MrBlizzard if kind_param != 1 && state == 0 => 3,
            CoinKind::Bobomb if state & 1 == 0 => 1,
            CoinKind::FirePiranhaPlant if kind_param == 0 => 1,
            CoinKind::FirePiranhaPlant if state == 0 => 2,
            CoinKind::Koopa if matches!(kind_param, 0 | 1 | 4) => BLUE_COIN,
            _ => 0,
        }
    }
}

fn formation(shape: u8, collected: u8) -> u32 {
    let coins = match shape & 7 {
        0 | 1 => 0x1F,
        _ => 0xFF,
    };
    (coins & !collected).count_ones()
}

fn goomba(size: u8) -> u32 {
    match size & 3 {
        1 => BLUE_COIN,
        _ => YELLOW_COIN,
    }
}

pub(crate) fn goombas_left(count: u8, killed: u8) -> u32 {
    let step = 0x1_0000 / (usize::from(count >> 2) + 3);
    (0..0xFFFF)
        .step_by(step)
        .enumerate()
        .filter(|(i, _)| *i >= 8 || killed >> i & 1 == 0)
        .count() as u32
}

fn boo(param: u8, context: CoinContext) -> u32 {
    let blue = if context.is_decomp {
        param != 1
    } else {
        context.level_id == BIG_BOOS_HAUNT
    };
    if blue { BLUE_COIN } else { YELLOW_COIN }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoinSource {
    pub object: ObjectRef,
    pub value: Option<u32>,
    in_acts: u8,
}

impl CoinSource {
    pub fn is_in_act(&self, act: u8) -> bool {
        self.in_acts >> act & 1 != 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CoinTotal {
    pub value: u32,
    pub not_counted: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CoinReport {
    pub areas: Vec<u8>,
    pub sources: Vec<CoinSource>,
}

impl CoinReport {
    pub fn sources(&self, area: Option<u8>, act: u8) -> impl Iterator<Item = &CoinSource> {
        self.sources
            .iter()
            .filter(move |s| area.is_none_or(|a| a == s.object.area_id) && s.is_in_act(act))
    }

    pub fn total(&self, area: Option<u8>, act: u8) -> CoinTotal {
        self.sources(area, act)
            .fold(CoinTotal::default(), |total, s| match s.value {
                Some(value) => CoinTotal {
                    value: total.value + value,
                    ..total
                },
                None => CoinTotal {
                    not_counted: total.not_counted + 1,
                    ..total
                },
            })
    }
}

impl RomSession {
    pub fn coin_value(&self, loaded: &LoadedLevel, data: &ObjectData) -> Option<u32> {
        let context = CoinContext {
            level_id: loaded.level_id(),
            is_decomp: self.is_decomp(),
        };
        let rule = self.known_object(data.behavior)?.coins?;
        Some(rule.value(data.behavior_params, context))
    }

    pub fn coin_report(&self) -> ServiceResult<CoinReport> {
        let loaded = self.level()?;
        let areas = loaded.area_ids();
        let mut sources = Vec::new();
        for &area in &areas {
            sources.extend(loaded.objects(area)?.iter().map(|entry| {
                CoinSource {
                    object: entry.id,
                    value: self.coin_value(loaded, entry.object.data()),
                    in_acts: (0..=ACT_COUNT)
                        .filter(|&act| self.is_in_act(&entry.object, act))
                        .fold(0, |mask, act| mask | 1 << act),
                }
            }));
        }
        Ok(CoinReport { areas, sources })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEVEL: CoinContext = CoinContext {
        level_id: 0x09,
        is_decomp: false,
    };

    fn value(kind: CoinKind, params: [u8; 4]) -> u32 {
        CoinRule::Kind(kind).value(params, LEVEL)
    }

    #[test]
    fn formations_lose_the_collected_coins() {
        let coins = |shape, collected| value(CoinKind::Formation, [0, shape, collected, 0]);
        assert_eq!([0, 1, 2, 3, 4].map(|s| coins(s, 0)), [5, 5, 8, 8, 8]);
        assert_eq!(coins(0x11, 0), 5);
        assert_eq!(coins(0x12, 0b1000_0001), 6);
        assert_eq!(coins(0, 0b1110_0001), 4);
    }

    #[test]
    fn groups_of_goombas_count_the_ones_left() {
        let coins = |count, killed| value(CoinKind::GoombaGroup, [0, count, killed, 0]);
        assert_eq!(coins(0, 0), 3);
        assert_eq!(coins(1, 0), 15);
        assert_eq!(coins(2, 0b11), 1);
        assert_eq!(coins(1 << 2, 0), 4);
        assert_eq!(coins(3 << 2, 0), 7);
        assert_eq!(coins(0xFC, 0), 67);
    }

    #[test]
    fn boos_hold_blue_coins_in_big_boos_haunt() {
        let boo = |level_id, is_decomp, param| {
            CoinRule::Kind(CoinKind::Boo).value(
                [param, 0, 0, 0],
                CoinContext {
                    level_id,
                    is_decomp,
                },
            )
        };
        assert_eq!([boo(4, false, 1), boo(9, false, 0)], [5, 1]);
        assert_eq!([boo(4, true, 1), boo(9, true, 0)], [1, 5]);
    }

    #[test]
    fn parameters_take_coins_away() {
        let coins = |kind, p2, p3| value(kind, [0, p2, p3, 0]);
        assert_eq!(coins(CoinKind::MrBlizzard, 0, 0), 3);
        assert_eq!(coins(CoinKind::MrBlizzard, 1, 0), 0);
        assert_eq!(coins(CoinKind::MrBlizzard, 0, 1), 0);
        assert_eq!(coins(CoinKind::FirePiranhaPlant, 0, 1), 1);
        assert_eq!(coins(CoinKind::FirePiranhaPlant, 1, 0), 2);
        assert_eq!(coins(CoinKind::FirePiranhaPlant, 1, 1), 0);
        assert_eq!(
            [0, 1, 2, 3, 4].map(|p| coins(CoinKind::Koopa, p, 0)),
            [5, 5, 0, 0, 5]
        );
        assert_eq!(
            [4, 5, 6, 7].map(|p| coins(CoinKind::ExclamationBox, p, 0)),
            [1, 3, 10, 0]
        );
    }
}
