use crate::animation::AnimationFrame;
use crate::fast3d::{Fast3DModel, Fast3DState, ModelBuilder, ModelSource};
use crate::geolayout::{GeoCommandKind, GeoDisplayList, GeoLayout, GeoLayoutNode, GeoSource};
use crate::looks::Pose;
use crate::segments::Segments;
use crate::service::RomSession;
use crate::transform::Transform;
use crate::visible::Corners;
use quad64_core::Result;

/// A part of a model that always faces the camera. It is not scaled by its geo layout, only by the object.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Billboard {
    pub pivot: [f32; 3],
    pub model: Fast3DModel,
}

/// A model as the game draws it, unlike `LevelModel`, which has all parts as they are stored.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ObjectModel {
    pub body: Fast3DModel,
    pub billboards: Vec<Billboard>,
}

impl ObjectModel {
    /// The corners of the box around the body and all turns of the billboards.
    pub fn visible_bounds(&self) -> Option<Corners> {
        let turned = |b: &Billboard| {
            let [low, high] = b.model.visible_bounds()?;
            let reach = [low[0], low[2], high[0], high[2]]
                .into_iter()
                .fold(0.0, |reach: f32, c| reach.max(c.abs()));
            let [x, y, z] = b.pivot;
            Some([
                [x - reach, y + low[1], z - reach],
                [x + reach, y + high[1], z + reach],
            ])
        };
        self.body
            .visible_bounds()
            .into_iter()
            .chain(self.billboards.iter().filter_map(turned))
            .reduce(|[low, high], [other_low, other_high]| {
                [
                    [0, 1, 2].map(|i| low[i].min(other_low[i])),
                    [0, 1, 2].map(|i| high[i].max(other_high[i])),
                ]
            })
    }
}

#[derive(Clone, Copy, Default)]
struct Node {
    transform: Transform,
    billboard: Option<usize>,
    is_hidden: bool,
    shown_child: Option<usize>,
}

#[derive(Default)]
struct Level {
    parent: Node,
    children: usize,
}

struct Drawn {
    list: GeoDisplayList,
    transform: Transform,
    billboard: Option<usize>,
}

struct Walker<'a> {
    state: u16,
    animation: Option<AnimationFrame<'a>>,
    lists: std::iter::Peekable<std::slice::Iter<'a, GeoDisplayList>>,
    levels: Vec<Level>,
    last: Node,
    pivots: Vec<[f32; 3]>,
    drawn: Vec<Drawn>,
}

fn is_node(kind: &GeoCommandKind) -> bool {
    use GeoCommandKind as K;
    !matches!(
        kind,
        K::BranchAndStore { .. }
            | K::End
            | K::Branch { .. }
            | K::Return
            | K::OpenNode
            | K::CloseNode
            | K::Nop1A
            | K::Nop1E
            | K::Nop1F
    )
}

impl Walker<'_> {
    fn node(&mut self, kind: &GeoCommandKind) -> Result<Node> {
        let level = self.levels.last_mut().unwrap();
        let place = level.children;
        level.children += 1;
        let parent = level.parent;
        let is_hidden = parent.is_hidden || parent.shown_child.is_some_and(|shown| shown != place);
        let local = match (kind, &mut self.animation) {
            (GeoCommandKind::DisplayListWithOffset { translation, .. }, Some(animation))
                if !is_hidden =>
            {
                animation.part(*translation)?
            }
            _ => kind.transform(),
        };
        let mut node = Node {
            transform: parent.transform.then_local(&local),
            billboard: parent.billboard,
            is_hidden,
            shown_child: None,
        };
        match kind {
            GeoCommandKind::Switch { param, .. } => {
                let is_known = self.state < *param;
                node.shown_child = Some(if is_known { self.state.into() } else { 0 });
            }
            GeoCommandKind::RenderRange { min, .. } => node.is_hidden |= *min > 0,
            GeoCommandKind::Billboard { .. } if node.billboard.is_none() && !node.is_hidden => {
                node.billboard = Some(self.pivots.len());
                self.pivots.push(node.transform.translation);
                node.transform = Transform::default();
            }
            _ => {}
        }
        Ok(node)
    }

    fn walk(&mut self, nodes: &[GeoLayoutNode]) -> Result<()> {
        for n in nodes {
            match &n.command.kind {
                GeoCommandKind::OpenNode => self.levels.push(Level {
                    parent: self.last,
                    children: 0,
                }),
                GeoCommandKind::CloseNode => {
                    if self.levels.len() > 1 {
                        self.last = self.levels.pop().unwrap().parent;
                    }
                }
                kind if is_node(kind) => self.last = self.node(kind)?,
                _ => {}
            }
            let most = if n.command.attached_batches.is_some() {
                usize::MAX
            } else {
                1
            };
            for _ in 0..most {
                let list = self
                    .lists
                    .next_if(|list| list.command_address == n.seg_address);
                let Some(list) = list else { break };
                if !self.last.is_hidden && list.address != 0 {
                    self.drawn.push(Drawn {
                        list: *list,
                        transform: self.last.transform,
                        billboard: self.last.billboard,
                    });
                }
            }
            self.walk(&n.children)?;
        }
        Ok(())
    }
}

fn walked<'a>(
    layout: &'a GeoLayout,
    state: u16,
    animation: Option<AnimationFrame<'a>>,
) -> Result<Walker<'a>> {
    let mut walker = Walker {
        state,
        animation,
        lists: layout.display_lists.iter().peekable(),
        levels: vec![Level::default()],
        last: Node::default(),
        pivots: Vec::new(),
        drawn: Vec::new(),
    };
    walker.walk(&layout.nodes)?;
    Ok(walker)
}

fn posed_model(banks: Segments, layout: &GeoLayout, pose: Pose) -> ObjectModel {
    let animated = pose.animation.and_then(|address| {
        let frame = AnimationFrame::new(banks, address, layout.area).ok()?;
        walked(layout, pose.state, Some(frame)).ok()
    });
    let Some(walker) = animated.or_else(|| walked(layout, pose.state, None).ok()) else {
        return ObjectModel::default();
    };
    let mut drawn = walker.drawn;
    drawn.sort_by_key(|d| d.list.layer);
    let mut state = Fast3DState::for_model(banks);
    let mut body = ModelBuilder::new();
    let mut turned = vec![ModelBuilder::new(); walker.pivots.len()];
    for d in drawn {
        let builder = d.billboard.map_or(&mut body, |i| &mut turned[i]);
        builder.transform = Some(d.transform);
        builder.expect_other_material();
        let (_, result) = builder.add_geo_display_list(banks, &mut state, &d.list, layout.area);
        if result.is_err() {
            break;
        }
    }
    ObjectModel {
        body: body.build(),
        billboards: std::iter::zip(walker.pivots, turned)
            .filter(|(_, builder)| builder.triangle_count() > 0)
            .map(|(pivot, builder)| Billboard {
                pivot,
                model: builder.build(),
            })
            .collect(),
    }
}

impl RomSession {
    pub fn object_model(&self, model_id: u16, pose: Pose) -> Option<ObjectModel> {
        if model_id == 0 {
            return None;
        }
        let model = self.level().ok()?.model(GeoSource::Model(model_id))?;
        Some(match (&model.source, &model.geo_layout) {
            (ModelSource::GeoModel(_), Some(layout)) => {
                posed_model(self.segments().ok()?, layout, pose)
            }
            _ => ObjectModel {
                body: (*model.model).clone(),
                billboards: Vec::new(),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geolayout::parse_geo_layout;
    use crate::segments::{SegmentBank, SegmentBanks, SegmentData};
    use std::sync::Arc;

    const VERTICES: usize = 0x200;
    const DISPLAY_LIST: usize = 0x300;

    fn bytes(hex: &str) -> Vec<u8> {
        let hex: String = hex.split_whitespace().collect();
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect()
    }

    fn model(geo: &str, pose: Pose) -> ObjectModel {
        let mut data = bytes(geo);
        data.resize(VERTICES, 0);
        for [x, y] in [[0u8, 0], [8, 0], [0, 8]] {
            data.extend([0, x, 0, y, 0, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF]);
        }
        data.resize(DISPLAY_LIST, 0);
        data.extend(bytes(
            "04200030 0E000200 BF000000 00000A14 B8000000 00000000",
        ));
        let mut banks = SegmentBanks::new();
        banks.insert(
            0x0E,
            SegmentBank {
                rom_start: 0,
                is_compressed: false,
                data: SegmentData::Unpacked(Arc::new(data)),
            },
            None,
        );
        let layout = parse_geo_layout(banks.with_rom(&[]), 0x0E00_0000, None).unwrap();
        posed_model(banks.with_rom(&[]), &layout, pose)
    }

    fn of_state(state: u16) -> Pose {
        Pose {
            state,
            ..Pose::default()
        }
    }

    fn starts(model: &Fast3DModel) -> Vec<[f32; 3]> {
        model
            .meshes
            .iter()
            .flat_map(|m| {
                let first = m.indices.iter().step_by(3);
                first.map(|i| m.positions[*i as usize])
            })
            .collect()
    }

    #[test]
    fn a_switch_shows_one_child() {
        let geo = "0E000002 80000000
             04000000
             13010001 00000000 0E000300
             04000000
             13010002 00000000 0E000300
             05000000
             13010014 00000000 0E000300
             05000000
             13010032 00000000 0E000300
             01000000";
        let shown = |state| starts(&model(geo, of_state(state)).body);
        assert_eq!(
            shown(0),
            [[1.0, 0.0, 0.0], [3.0, 0.0, 0.0], [50.0, 0.0, 0.0]]
        );
        assert_eq!(shown(1), [[20.0, 0.0, 0.0], [50.0, 0.0, 0.0]]);
        assert_eq!(shown(2), shown(0));
    }

    #[test]
    fn nodes_change_only_their_children() {
        let geo = "1D000000 00008000
             04000000
             1100000A 00000000
             04000000
             15010000 0E000300
             05000000
             05000000
             0D000000 03E87FFF
             04000000
             15010000 0E000300
             05000000
             15010000 0E000300
             01000000";
        assert_eq!(
            starts(&model(geo, Pose::default()).body),
            [[5.0, 0.0, 0.0], [0.0; 3]]
        );
    }

    #[test]
    fn billboards_are_unscaled_parts_around_their_place() {
        let geo = "1D000000 00008000
             04000000
             1400000A 00000000
             04000000
             13010004 00000000 0E000300
             05000000
             15010000 0E000300
             05000000
             01000000";
        let model = model(geo, Pose::default());
        assert_eq!(starts(&model.body), [[0.0; 3]]);
        assert_eq!(model.billboards.len(), 1);
        assert_eq!(model.billboards[0].pivot, [5.0, 0.0, 0.0]);
        assert_eq!(starts(&model.billboards[0].model), [[4.0, 0.0, 0.0]]);
        assert_eq!(
            model.visible_bounds(),
            Some([[-7.0, 0.0, -12.0], [17.0, 8.0, 12.0]])
        );
    }

    #[test]
    fn broken_animations_leave_the_model_as_it_is() {
        let geo = "13010005 00000000 0E000300 01000000";
        let posed = |animation| {
            let pose = Pose {
                state: 0,
                animation,
            };
            model(geo, pose)
        };
        let unposed = posed(None);
        assert_eq!(starts(&unposed.body), [[5.0, 0.0, 0.0]]);
        for address in [0, 0x0E00_0000, 0x0E00_FFFF, 0x0600_0000] {
            assert_eq!(posed(Some(address)), unposed);
        }
    }
}
