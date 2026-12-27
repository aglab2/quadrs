use crate::coins::{CoinKind, CoinRule};
use crate::invisible_walls::Ground;
use crate::level::ObjectData;
use crate::service::{ObjectRef, RomSession, ServiceResult};
use std::collections::HashMap;
use std::f64::consts::TAU;

const SHAPE: u8 = 7;
const FLYING: u8 = 0x10;
const HORIZONTAL_LINE: u8 = 0;
const VERTICAL_LINE: u8 = 1;
const HORIZONTAL_RING: u8 = 2;
const VERTICAL_RING: u8 = 3;
const ARROW: u8 = 4;
const LINE_LENGTH: u8 = 5;
const MAX_COINS: u8 = 8;
const DROP_FROM: f64 = 300.0;
const ARROW_COINS: [[i32; 2]; MAX_COINS as usize] = [
    [0, -150],
    [0, -50],
    [0, 50],
    [0, 150],
    [-50, 100],
    [-100, 50],
    [50, 100],
    [100, 50],
];

fn coin_offset(shape: u8, coin: u8) -> Option<[i32; 3]> {
    let (sin, cos) = (f64::from(coin) / f64::from(MAX_COINS) * TAU).sin_cos();
    let is_in_line = coin < LINE_LENGTH;
    let coin = i32::from(coin);
    match shape & SHAPE {
        HORIZONTAL_LINE => is_in_line.then_some([0, 0, 160 * (coin - 2)]),
        VERTICAL_LINE => is_in_line.then_some([0, coin * 128, 0]),
        HORIZONTAL_RING => Some([(sin * 300.0) as i32, 0, (cos * 300.0) as i32]),
        VERTICAL_RING => Some([(cos * 200.0) as i32, (sin * 200.0 + 200.0) as i32, 0]),
        ARROW => {
            let [x, z] = ARROW_COINS[coin as usize];
            Some([x, 0, z])
        }
        _ => Some([0; 3]),
    }
}

fn drops(shape: u8) -> bool {
    shape & FLYING == 0 && !matches!(shape & SHAPE, VERTICAL_LINE | VERTICAL_RING)
}

/// Turned like the game does it: by Z, then X, then Y.
fn turned([x, y, z]: [f64; 3], rotation: [i16; 3]) -> [f64; 3] {
    let [(sx, cx), (sy, cy), (sz, cz)] = rotation.map(|r| f64::from(r).to_radians().sin_cos());
    let [x, y] = [x * cz - y * sz, x * sz + y * cz];
    let [y, z] = [y * cx - z * sx, y * sx + z * cx];
    [x * cy + z * sy, y, z * cy - x * sy]
}

/// The coins that are left, before they drop to the ground.
fn coins(data: &ObjectData) -> impl Iterator<Item = [f64; 3]> {
    let [_, shape, collected, _] = data.behavior_params;
    let (position, rotation) = (data.position, data.rotation);
    (0..MAX_COINS)
        .filter(move |coin| collected >> coin & 1 == 0)
        .filter_map(move |coin| coin_offset(shape, coin))
        .map(move |offset| {
            let offset = turned(offset.map(f64::from), rotation);
            [0, 1, 2].map(|i| f64::from(position[i]) + offset[i])
        })
}

impl RomSession {
    pub fn is_coin_formation(&self, data: &ObjectData) -> bool {
        let known = self.known_object(data.behavior);
        known.is_some_and(|k| k.coins == Some(CoinRule::Kind(CoinKind::Formation)))
    }

    /// The places of the coins of every formation. Coins without ground do not exist in the game either.
    /// The ground can also be a solid object of the act.
    pub fn formation_coins(
        &self,
        area_id: u8,
        act: Option<u8>,
    ) -> ServiceResult<HashMap<ObjectRef, Vec<[f32; 3]>>> {
        let mut finder = CoinFinder::default();
        drop(finder.find(self, area_id, act)?);
        let found = finder.known.into_iter();
        Ok(found.map(|(id, (_, coins))| (id, coins)).collect())
    }
}

/// Finds only the coins again that could have moved since the last time.
#[derive(Default)]
pub struct CoinFinder {
    place: Option<(u64, u8, Option<u8>)>,
    ground: Option<Ground>,
    known: HashMap<ObjectRef, (ObjectData, Vec<[f32; 3]>)>,
}

impl CoinFinder {
    pub fn find(
        &mut self,
        session: &RomSession,
        area_id: u8,
        act: Option<u8>,
    ) -> ServiceResult<impl Iterator<Item = (ObjectRef, &[[f32; 3]])>> {
        let level = session.level()?;
        let formations: Vec<_> = level
            .objects(area_id)?
            .into_iter()
            .map(|entry| (entry.id, *entry.object.data()))
            .filter(|(_, data)| session.is_coin_formation(data))
            .collect();
        let place = Some((level.revision, area_id, act));
        let five_acts_are_all = level.banks.dialect().five_acts_are_all();
        let is_current = |ground: &Ground| {
            level
                .area(area_id)
                .is_some_and(|area| ground.has_solids_of(area, act, five_acts_are_all))
        };
        if self.place != place || !self.ground.as_ref().is_none_or(is_current) {
            *self = Self {
                place,
                ..Self::default()
            };
        }
        let mut before = std::mem::take(&mut self.known);
        let mut dropping = Vec::new();
        for (id, data) in formations {
            let same = before.remove(&id).filter(|(known, _)| *known == data);
            let found = same.unwrap_or_else(|| {
                if drops(data.behavior_params[1]) {
                    dropping.extend(coins(&data).map(|coin| (id, coin)));
                    return (data, Vec::new());
                }
                (data, coins(&data).map(|c| c.map(|v| v as f32)).collect())
            });
            self.known.insert(id, found);
        }
        if !dropping.is_empty() {
            self.drop_coins(session, area_id, act, dropping)?;
        }
        Ok(self.known.iter().map(|(id, (_, coins))| (*id, &coins[..])))
    }

    fn drop_coins(
        &mut self,
        session: &RomSession,
        area_id: u8,
        act: Option<u8>,
        dropping: Vec<(ObjectRef, [f64; 3])>,
    ) -> ServiceResult<()> {
        let ground = match self.ground.take() {
            Some(ground) => ground,
            None => Ground::new(session.wall_scene(area_id, act)?),
        };
        let from = |[x, y, z]: [f64; 3]| [x, y + DROP_FROM, z];
        let points: Vec<_> = dropping.iter().map(|(_, coin)| from(*coin)).collect();
        let heights = self.ground.insert(ground).below(&points);
        for ((id, [x, _, z]), height) in dropping.into_iter().zip(heights) {
            if let (Some((_, coins)), Some(height)) = (self.known.get_mut(&id), height) {
                coins.push([x, height, z].map(|v| v as f32));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn formation(shape: u8, collected: u8, rotation: [i16; 3]) -> Vec<[i32; 3]> {
        let data = ObjectData {
            position: [1000, 200, -500],
            rotation,
            behavior_params: [0, shape, collected, 0],
            ..ObjectData::default()
        };
        coins(&data).map(|c| c.map(|v| v.round() as i32)).collect()
    }

    #[test]
    fn shapes_have_the_coins_of_the_game() {
        let line = formation(0, 0, [0; 3]);
        assert_eq!(line[0], [1000, 200, -820]);
        assert_eq!(line[4], [1000, 200, -180]);
        assert_eq!(formation(1, 0, [0; 3])[4], [1000, 712, -500]);
        let ring = formation(2, 0, [0; 3]);
        assert_eq!(ring[..2], [[1000, 200, -200], [1212, 200, -288]]);
        let ring = formation(3, 0, [0; 3]);
        assert_eq!(
            ring[..3],
            [[1200, 400, -500], [1141, 541, -500], [1000, 600, -500]]
        );
        assert_eq!(formation(4, 0, [0; 3])[7], [1100, 200, -450]);
        let counts = [0, 1, 2, 3, 4, 0x12].map(|s| formation(s, 0, [0; 3]).len());
        assert_eq!(counts, [5, 5, 8, 8, 8, 8]);
    }

    #[test]
    fn formations_turn_and_lose_collected_coins() {
        assert_eq!(formation(0, 0, [0, 90, 0])[4], [1320, 200, -500]);
        assert_eq!(formation(1, 0, [90, 0, 0])[1], [1000, 200, -372]);
        assert_eq!(formation(0, 0b1_0111, [0; 3]), [[1000, 200, -340]]);
    }

    #[test]
    fn standing_and_flying_shapes_do_not_drop() {
        let shapes = [0, 1, 2, 3, 4, 0x10, 0x12, 0x14];
        let expected = [true, false, true, false, true, false, false, false];
        assert_eq!(shapes.map(drops), expected);
    }
}
