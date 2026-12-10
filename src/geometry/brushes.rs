//! Brush solids: each additive brush less its cuts, all joined, so hidden
//! faces between touching brushes disappear.
use super::{
    BrushShape, EvaluatedMesh, EvaluatedScene, GeometryError, Skin, cuts, face_uv, part,
    transformed,
};
use crate::{BrushOperation, Entity, Face};
use manifold_csg::Manifold;
use std::collections::{BTreeMap, HashMap};

pub(super) struct Brush<'a> {
    pub entity: &'a Entity,
    pub operation: BrushOperation,
    pub size: [f32; 3],
    pub shape: BrushShape,
    pub skin: Skin<'a>,
}

/// Faces meant to be flush can differ by f32 rounding; corners snap to this.
const SNAP_M: f64 = 1e-5;

/// The convex pieces of a shape, as corners in a cube from -1/2 to 1/2.
fn pieces(shape: BrushShape) -> Vec<Vec<[f32; 3]>> {
    use std::f32::consts::{PI, TAU};
    let block = |low: [f32; 3], high: [f32; 3]| {
        (0..8)
            .map(|i| std::array::from_fn(|a| if i >> a & 1 == 0 { low[a] } else { high[a] }))
            .collect::<Vec<[f32; 3]>>()
    };
    // A ring touches all four sides of the cube at the usual side counts.
    let ring = |sides: u32, y: f32, radius: f32| {
        (0..sides).map(move |i| {
            let angle = TAU * i as f32 / sides as f32 + if sides == 4 { PI / 4. } else { 0. };
            let radius = if sides == 4 {
                radius * 2f32.sqrt()
            } else {
                radius
            };
            [radius * angle.cos(), y, radius * angle.sin()]
        })
    };
    match shape {
        BrushShape::Box => vec![block([-0.5; 3], [0.5; 3])],
        BrushShape::Wedge => vec![vec![
            [-0.5, -0.5, -0.5],
            [0.5, -0.5, -0.5],
            [-0.5, -0.5, 0.5],
            [0.5, -0.5, 0.5],
            [-0.5, 0.5, -0.5],
            [0.5, 0.5, -0.5],
        ]],
        BrushShape::Cylinder { sides } => {
            vec![
                ring(sides, -0.5, 0.5)
                    .chain(ring(sides, 0.5, 0.5))
                    .collect(),
            ]
        }
        BrushShape::Cone { sides } => vec![
            ring(sides, -0.5, 0.5)
                .chain(std::iter::once([0., 0.5, 0.]))
                .collect(),
        ],
        BrushShape::Sphere { segments } => {
            let stacks = (segments / 2).max(2);
            let mut points = vec![[0., -0.5, 0.], [0., 0.5, 0.]];
            for i in 1..stacks {
                let latitude = PI * i as f32 / stacks as f32;
                points.extend(ring(segments, -0.5 * latitude.cos(), 0.5 * latitude.sin()));
            }
            vec![points]
        }
        BrushShape::Arch {
            segments,
            thickness,
        } => {
            let inner = 1. - thickness as f32 / 100.;
            (0..segments)
                .map(|i| {
                    let mut corners = Vec::new();
                    for end in [i, i + 1] {
                        let (sin, cos) = (PI * end as f32 / segments as f32).sin_cos();
                        for radius in [1., inner] {
                            for z in [-0.5, 0.5] {
                                corners.push([0.5 * radius * cos, -0.5 + radius * sin, z]);
                            }
                        }
                    }
                    corners
                })
                .collect()
        }
        BrushShape::Stairs { steps } => (0..steps)
            .map(|i| {
                let depth = 1. / steps as f32;
                let back = 0.5 - (i + 1) as f32 * depth;
                block(
                    [-0.5, -0.5, back],
                    [0.5, -0.5 + (i + 1) as f32 * depth, back + depth],
                )
            })
            .collect(),
    }
}

fn solid(brush: &Brush<'_>) -> Result<Manifold, GeometryError> {
    let hulls: Vec<Manifold> = pieces(brush.shape)
        .into_iter()
        .map(|corners| {
            let points: Vec<[f64; 3]> = corners
                .into_iter()
                .map(|p| {
                    let local = std::array::from_fn(|i| p[i] * brush.size[i]);
                    transformed(local, &brush.entity.transform)
                        .map(|v| (f64::from(v) / SNAP_M).round() * SNAP_M)
                })
                .collect();
            Manifold::hull_pts(&points)
        })
        .collect();
    let joined = Manifold::batch_union(&hulls);
    if joined.volume() <= 0. {
        return Err(GeometryError(format!(
            "brush {} is too thin to make a solid",
            brush.entity.id
        )));
    }
    Ok(joined)
}

/// The face a surface belongs to, by the way it points in the brush's axes.
fn facing(entity: &Entity, normal: [f32; 3]) -> Face {
    let mut turned = entity.transform.clone();
    turned.translation = [0.; 3];
    turned.scale = [1.; 3];
    let mut local = [0.; 3];
    for axis in 0..3 {
        let mut unit = [0.; 3];
        unit[axis] = 1.;
        let world = transformed(unit, &turned);
        local[axis] = (0..3).map(|i| world[i] * normal[i]).sum::<f32>()
            * entity.transform.scale[axis].signum();
    }
    let [x, y, z]: [f32; 3] = local;
    // Slopes at 45 degrees count as floors and ceilings.
    if y.abs() + 1e-4 >= x.abs().max(z.abs()) {
        if y > 0. { Face::Top } else { Face::Bottom }
    } else if x.abs() > z.abs() {
        if x > 0. { Face::Right } else { Face::Left }
    } else if z > 0. {
        Face::Front
    } else {
        Face::Back
    }
}

pub(super) fn evaluate(
    brushes: &[Brush<'_>],
    scene: &mut EvaluatedScene,
) -> Result<(), GeometryError> {
    let mut cutters = Vec::new();
    for brush in brushes {
        if brush.operation == BrushOperation::Subtract {
            cutters.push((brush, solid(brush)?));
        }
    }
    // Every surface in the result remembers which additive brush owns it,
    // including the surfaces a cut leaves behind.
    let mut owners = HashMap::new();
    let mut parts = Vec::new();
    for (index, brush) in brushes.iter().enumerate() {
        if brush.operation != BrushOperation::Add {
            continue;
        }
        let mut body = solid(brush)?.as_original();
        owners.insert(body.original_id() as u32, index);
        for (cutter, shape) in &cutters {
            if cuts(cutter.entity, brush.entity) {
                let shape = shape.as_original();
                owners.insert(shape.original_id() as u32, index);
                body = body.difference(&shape);
            }
        }
        parts.push(body);
    }
    if parts.is_empty() {
        return Ok(());
    }
    let world = Manifold::batch_union(&parts);
    world
        .status()
        .map_err(|e| GeometryError(format!("brush solids: {e}")))?;
    let mesh = world.to_meshgl64();
    let (properties, stride) = (mesh.vert_properties(), mesh.num_prop());
    let (indices, runs, ids) = (mesh.tri_verts(), mesh.run_index(), mesh.run_original_id());
    let point = |i: u64| -> [f32; 3] {
        std::array::from_fn(|a| properties[i as usize * stride + a] as f32)
    };
    let mut meshes: BTreeMap<usize, Vec<EvaluatedMesh>> = BTreeMap::new();
    for (run, id) in ids.iter().enumerate() {
        let Some(&owner) = owners.get(id) else {
            return Err(GeometryError("a surface lost its brush".into()));
        };
        let brush = &brushes[owner];
        let transform = &brush.entity.transform;
        let turned = transform.rotation.iter().any(|v| *v != 0.);
        for triangle in indices[runs[run] as usize..runs[run + 1] as usize]
            .as_chunks::<3>()
            .0
        {
            let p = [point(triangle[0]), point(triangle[1]), point(triangle[2])];
            let [a, b] = [super::sub(p[1], p[0]), super::sub(p[2], p[0])];
            let normal = [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ];
            let length = normal.iter().map(|v| v * v).sum::<f32>().sqrt();
            if length <= 1e-8 {
                continue; // A sliver with no visible area.
            }
            let face = facing(brush.entity, normal.map(|v| v / length));
            let (material, mapping) = brush.skin.face(face);
            // World-aligned, so neighbouring brushes line up. A turned brush
            // carries its texture with it.
            let uv = p.map(|p| {
                let at = if turned {
                    let d = super::sub(p, transform.translation);
                    std::array::from_fn(|axis| {
                        let mut unit = [0.; 3];
                        unit[axis] = 1.;
                        let mut spin = transform.clone();
                        spin.translation = [0.; 3];
                        spin.scale = [1.; 3];
                        let world = transformed(unit, &spin);
                        (0..3).map(|i| world[i] * d[i]).sum()
                    })
                } else {
                    p
                };
                face_uv(face, at, mapping)
            });
            part(
                meshes.entry(owner).or_default(),
                brush.entity,
                material,
                mapping,
            )
            .triangle(p, uv)?;
        }
    }
    scene.meshes.extend(meshes.into_values().flatten());
    Ok(())
}
