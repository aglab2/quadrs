use crate::viewer::scene::{Bounds, SceneObject};
use glam::Vec3;
use quad64_sm64::{ObjectRef, RomSession};
use std::collections::HashMap;

/// Where the coins of each formation of an area are, in the world.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FormationCoins(HashMap<ObjectRef, Vec<Vec3>>);

impl FormationCoins {
    pub fn new(session: &RomSession, area: u8, game_act: u8) -> Self {
        let coins = session.formation_coins(area, Some(game_act));
        let places = coins.unwrap_or_default().into_iter();
        Self(
            places
                .map(|(id, coins)| (id, coins.into_iter().map(Vec3::from).collect()))
                .collect(),
        )
    }

    pub fn of(&self, id: ObjectRef) -> &[Vec3] {
        self.0.get(&id).map_or(&[], Vec::as_slice)
    }

    pub fn bounds(&self, id: ObjectRef, coin: &SceneObject) -> Option<Bounds> {
        let coins = self.of(id);
        let low = coins.iter().copied().reduce(Vec3::min)?;
        let high = coins.iter().copied().reduce(Vec3::max)?;
        let coin = coin.bounds_any_way();
        Some(Bounds {
            lower: low + coin.lower,
            upper: high + coin.upper,
        })
    }
}
