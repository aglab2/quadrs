use crate::combiner::{CombinedMaterial, CombinerInput as I};
use crate::fast3d::{Fast3DModel, Mesh, ModelTexture, TextureWrap};
use crate::render_mode::AlphaMode;

const CUTOUT_ALPHA: f32 = 0.5;
const LEAST_ALPHA: f32 = 0.004;
const SAMPLES_PER_TEXEL: f32 = 2.0;
const MAX_SAMPLES: f32 = 128.0;

pub type Corners = [[f32; 3]; 2];

#[derive(Default)]
struct Extent(Option<Corners>);

impl Extent {
    fn add(&mut self, point: [f32; 3]) {
        let [low, high] = self.0.get_or_insert([point; 2]);
        for axis in 0..3 {
            low[axis] = low[axis].min(point[axis]);
            high[axis] = high[axis].max(point[axis]);
        }
    }

    fn contains(&self, point: [f32; 3]) -> bool {
        self.0.is_some_and(|[low, high]| {
            (0..3).all(|axis| (low[axis]..=high[axis]).contains(&point[axis]))
        })
    }
}

fn mix<const N: usize>(weights: [f32; 3], values: [[f32; N]; 3]) -> [f32; N] {
    std::array::from_fn(|i| (0..3).map(|k| weights[k] * values[k][i]).sum())
}

fn texel_index(at: f32, stored: u32, tile: u32, wrap: TextureWrap, is_mirrored: bool) -> usize {
    let size = i64::from(stored);
    let at = at.floor() as i64;
    let (at, is_mirrored) = match wrap {
        TextureWrap::Repeat => (at, false),
        TextureWrap::MirroredRepeat => (at, true),
        TextureWrap::ClampToEdge => {
            let last = i64::from(stored.max(tile)) - 1;
            (at.clamp(0, last), is_mirrored)
        }
    };
    let inside = at.rem_euclid(size);
    let is_flipped = is_mirrored && at.div_euclid(size) % 2 != 0;
    (if is_flipped {
        size - 1 - inside
    } else {
        inside
    }) as usize
}

fn is_solid(texture: &ModelTexture) -> bool {
    is_empty(texture) || texture.rgba.iter().skip(3).step_by(4).all(|a| *a == 0xFF)
}

fn texture_alpha(texture: &ModelTexture, [s, t]: [f32; 2]) -> f32 {
    if is_empty(texture) {
        return 1.0;
    }
    let [mirrored_s, mirrored_t] = texture.is_mirrored;
    let x = texel_index(
        s,
        texture.width,
        texture.tile[0],
        texture.wrap_s,
        mirrored_s,
    );
    let y = texel_index(
        t,
        texture.height,
        texture.tile[1],
        texture.wrap_t,
        mirrored_t,
    );
    f32::from(texture.rgba[(y * texture.width as usize + x) * 4 + 3]) / 255.0
}

fn is_empty(texture: &ModelTexture) -> bool {
    let size = texture.width as usize * texture.height as usize * 4;
    size == 0 || texture.rgba.len() != size
}

fn combined_alpha(material: &CombinedMaterial, texels: [f32; 2], shade: f32) -> f32 {
    let mut combined = 0.0;
    for cycle in material.combiner.cycles {
        let [a, b, c, d] = cycle.alpha.map(|input| match input {
            I::Combined | I::CombinedAlpha => combined,
            I::Texel0 | I::Texel0Alpha => texels[0],
            I::Texel1 | I::Texel1Alpha => texels[1],
            I::Primitive | I::PrimitiveAlpha => f32::from(material.primitive[3]) / 255.0,
            I::Shade | I::ShadeAlpha => shade,
            I::Environment | I::EnvironmentAlpha => f32::from(material.environment[3]) / 255.0,
            I::One => 1.0,
            I::Zero => 0.0,
            I::PrimitiveLod => f32::from(material.primitive_lod) / 256.0,
            I::Noise => 0.5,
        });
        combined = (a - b) * c + d;
    }
    combined.clamp(0.0, 1.0)
}

impl Mesh {
    fn is_always_visible(&self) -> bool {
        match &self.combined {
            Some(material) => material.alpha == AlphaMode::Opaque,
            None => is_solid(&self.texture) && self.colors.iter().all(|c| c[3] >= CUTOUT_ALPHA),
        }
    }

    fn is_visible_at(&self, texel: [f32; 2], shade: f32) -> bool {
        let first = texture_alpha(&self.texture, texel);
        let Some(material) = &self.combined else {
            return first * shade >= CUTOUT_ALPHA;
        };
        let second = self.second_texture.as_ref().map_or(1.0, |second| {
            let at = [0, 1].map(|i| texel[i] * second.scale[i] + second.offset[i]);
            texture_alpha(&second.texture, at)
        });
        let least = match material.alpha {
            AlphaMode::Cutout => CUTOUT_ALPHA,
            _ => LEAST_ALPHA,
        };
        combined_alpha(material, [first, second], shade) >= least
    }

    fn add_visible(&self, extent: &mut Extent) {
        let size = [self.texture.width, self.texture.height].map(|s| s as f32);
        for triangle in self.indices.as_chunks::<3>().0 {
            let corners = triangle.map(|i| self.positions[i as usize]);
            if corners.iter().all(|c| extent.contains(*c)) {
                continue;
            }
            let texels = triangle.map(|i| {
                let uv = self.tex_coords[i as usize];
                [uv[0] * size[0], uv[1] * size[1]]
            });
            let shades = triangle.map(|i| [self.colors[i as usize][3]]);
            let edge = |a: usize, b: usize| {
                (0..2)
                    .map(|i| (texels[a][i] - texels[b][i]).abs())
                    .fold(0.0, f32::max)
            };
            let longest = edge(0, 1).max(edge(1, 2)).max(edge(2, 0));
            let steps = (longest * SAMPLES_PER_TEXEL).ceil().clamp(2.0, MAX_SAMPLES) as u16;
            for i in 0..=steps {
                for j in 0..=steps - i {
                    let weights = [i, j, steps - i - j].map(|w| f32::from(w) / f32::from(steps));
                    let point = mix(weights, corners);
                    if !extent.contains(point)
                        && self.is_visible_at(mix(weights, texels), mix(weights, shades)[0])
                    {
                        extent.add(point);
                    }
                }
            }
        }
    }
}

impl Fast3DModel {
    /// The corners of the box around what can be seen of the model, `None` if it has no triangles.
    pub fn visible_bounds(&self) -> Option<Corners> {
        let mut extent = Extent::default();
        let points = |mesh: &Mesh| {
            mesh.indices
                .iter()
                .map(|i| mesh.positions[*i as usize])
                .collect::<Vec<_>>()
        };
        let (solid, partly): (Vec<_>, Vec<_>) =
            self.meshes.iter().partition(|m| m.is_always_visible());
        for mesh in solid {
            points(mesh).into_iter().for_each(|p| extent.add(p));
        }
        for mesh in partly {
            mesh.add_visible(&mut extent);
        }
        if extent.0.is_none() {
            self.meshes
                .iter()
                .flat_map(points)
                .for_each(|p| extent.add(p));
        }
        extent.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fast3d::TextureFilter;

    fn quad(wrap: TextureWrap, repeats: f32, combined: Option<CombinedMaterial>) -> Fast3DModel {
        let alphas = [0, 0, 0xFF, 0];
        Fast3DModel {
            meshes: vec![Mesh {
                texture: ModelTexture {
                    address: 0,
                    format: None,
                    width: 4,
                    height: 1,
                    stored: [4, 1],
                    tile: [4, 1],
                    is_partial: false,
                    is_mirrored: [false; 2],
                    rgba: alphas.into_iter().flat_map(|a| [9, 9, 9, a]).collect(),
                    wrap_s: wrap,
                    wrap_t: TextureWrap::Repeat,
                    filter: TextureFilter::Point,
                },
                second_texture: None,
                combined,
                positions: vec![
                    [0.0; 3],
                    [80.0, 0.0, 0.0],
                    [80.0, 10.0, 0.0],
                    [0.0, 10.0, 0.0],
                ],
                tex_coords: vec![[0.0, 0.0], [repeats, 0.0], [repeats, 1.0], [0.0, 1.0]],
                colors: vec![[1.0; 4]; 4],
                normals: Vec::new(),
                lights: None,
                indices: vec![0, 1, 2, 0, 2, 3],
                triangle_layers: vec![4, 4],
            }],
            ..Fast3DModel::default()
        }
    }

    fn columns(model: &Fast3DModel) -> [f32; 2] {
        model.visible_bounds().unwrap().map(|corner| corner[0])
    }

    #[test]
    fn transparent_texels_do_not_count() {
        let near = |got: [f32; 2], want: [f32; 2]| {
            assert!(
                (0..2).all(|i| (got[i] - want[i]).abs() <= 10.0),
                "{got:?} {want:?}"
            );
        };
        near(columns(&quad(TextureWrap::Repeat, 1.0, None)), [40.0, 60.0]);
        near(columns(&quad(TextureWrap::Repeat, 2.0, None)), [20.0, 70.0]);
        near(
            columns(&quad(TextureWrap::MirroredRepeat, 2.0, None)),
            [20.0, 60.0],
        );
        let opaque = CombinedMaterial {
            combiner: crate::combiner::Combiner::one_cycle(0),
            environment: [0; 4],
            primitive: [0; 4],
            primitive_lod: 0,
            alpha: AlphaMode::Opaque,
            translucency: None,
        };
        assert_eq!(
            columns(&quad(TextureWrap::Repeat, 1.0, Some(opaque))),
            [0.0, 80.0]
        );
    }

    #[test]
    fn invisible_models_keep_their_size_and_empty_ones_have_none() {
        let mut model = quad(TextureWrap::Repeat, 1.0, None);
        model.meshes[0].texture.rgba = vec![0; model.meshes[0].texture.rgba.len()].into();
        assert_eq!(columns(&model), [0.0, 80.0]);
        assert_eq!(Fast3DModel::default().visible_bounds(), None);
    }
}
