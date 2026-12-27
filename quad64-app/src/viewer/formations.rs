use crate::viewer::scene::{Bounds, SceneObject};
use glam::Vec3;
use quad64_sm64::ObjectRef;
use std::collections::HashMap;

/// Where the coins of each formation of an area are, in the world.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FormationCoins(HashMap<ObjectRef, Vec<Vec3>>);

impl FormationCoins {
    pub fn new<'a>(places: impl Iterator<Item = (ObjectRef, &'a [[f32; 3]])>) -> Self {
        Self(
            places
                .map(|(id, coins)| (id, coins.iter().copied().map(Vec3::from).collect()))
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
