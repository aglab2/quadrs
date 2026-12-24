use super::probe::Region;
use super::surface::length;
use super::{InvisibleWall, WallKind};
use std::collections::HashMap;

const MAX_OFFSET: f64 = 1.0;
const MAX_GAP: f64 = 3.0;
const SHORT_LINE: f64 = 1e-6;

fn joined_ends(a: &InvisibleWall, b: &InvisibleWall) -> Option<[[f64; 2]; 2]> {
    let apart = (0..2).any(|axis| {
        let range = |w: &InvisibleWall| {
            let [p, q] = w.ends.map(|e| e[axis]);
            [p.min(q), p.max(q)]
        };
        let ([a0, a1], [b0, b1]) = (range(a), range(b));
        b0 > a1 + MAX_GAP + MAX_OFFSET || b1 < a0 - (MAX_GAP + MAX_OFFSET)
    });
    if apart {
        return None;
    }
    let origin = a.ends[0];
    let line = [a, b].into_iter().find_map(|w| {
        let [dx, dz] = [0, 1].map(|i| w.ends[1][i] - w.ends[0][i]);
        let long = length(dx, dz);
        (long >= SHORT_LINE).then_some([dx / long, dz / long])
    });
    let [ux, uz] = match line {
        Some(line) => line,
        None if length(b.ends[0][0] - origin[0], b.ends[0][1] - origin[1]) > MAX_GAP => {
            return None;
        }
        None => [1.0, 0.0],
    };
    let offset = |[x, z]: [f64; 2]| (-uz * (x - origin[0]) + ux * (z - origin[1])).abs();
    if b.ends.into_iter().any(|e| offset(e) > MAX_OFFSET) {
        return None;
    }
    let range = |w: &InvisibleWall| {
        let [p, q] = w
            .ends
            .map(|[x, z]| ux * (x - origin[0]) + uz * (z - origin[1]));
        [p.min(q), p.max(q)]
    };
    let ([a0, a1], [b0, b1]) = (range(a), range(b));
    if b0 > a1 + MAX_GAP || a0 > b1 + MAX_GAP {
        return None;
    }
    Some([a0.min(b0), a1.max(b1)].map(|t| [origin[0] + ux * t, origin[1] + uz * t]))
}

pub(super) fn merge(walls: impl Iterator<Item = InvisibleWall>) -> Vec<InvisibleWall> {
    let mut places: HashMap<(WallKind, Option<u32>), usize> = HashMap::new();
    let mut groups: Vec<Vec<InvisibleWall>> = Vec::new();
    for wall in walls {
        let place = *places
            .entry((wall.kind, wall.blocker))
            .or_insert(groups.len());
        if place == groups.len() {
            groups.push(Vec::new());
        }
        groups[place].push(wall);
    }
    for group in &mut groups {
        let mut changed = true;
        while changed {
            changed = false;
            let mut i = 0;
            while i < group.len() {
                let mut j = i + 1;
                while j < group.len() {
                    if let Some(ends) = joined_ends(&group[i], &group[j]) {
                        let other = group.remove(j);
                        group[i].ends = ends;
                        group[i].columns.extend(other.columns);
                        changed = true;
                        j = i + 1;
                    } else {
                        j += 1;
                    }
                }
                i += 1;
            }
        }
    }
    let mut walls: Vec<_> = groups.into_iter().flatten().collect();
    walls.iter_mut().for_each(InvisibleWall::join_columns);
    walls
}

pub(super) fn splice(
    walls: &[InvisibleWall],
    patches: &[(Region, Vec<InvisibleWall>)],
) -> Vec<InvisibleWall> {
    let replaced = |x, z| patches.iter().any(|(region, _)| region.contains(x, z));
    walls
        .iter()
        .filter_map(|wall| {
            let mut wall = wall.clone();
            wall.columns.retain(|c| !replaced(c.x, c.z));
            (!wall.columns.is_empty()).then_some(wall)
        })
        .chain(patches.iter().flat_map(|(_, walls)| walls.iter().cloned()))
        .collect()
}
