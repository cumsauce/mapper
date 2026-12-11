//! What each core op does.

use super::*;

pub(super) fn run(
    project: &mut Project,
    op: &ShapeOp,
    touched: &mut BTreeSet<String>,
) -> Result<(), String> {
    match op {
        ShapeOp::Drop { .. }
        | ShapeOp::Script { .. }
        | ShapeOp::Plugin { .. }
        | ShapeOp::PluginRemove { .. }
        | ShapeOp::PluginDetach { .. } => {
            unreachable!("handled by apply_in")
        }
        ShapeOp::Custom { op, args } => custom(project, op, args, touched)?,
        ShapeOp::TerrainCreate {
            id,
            center,
            size,
            spacing,
            material,
        } => {
            if project.entities.contains_key(id) {
                return Err(format!("`{id}` already exists"));
            }
            if !(spacing.is_finite() && *spacing > 0.) || size.iter().any(|v| !(*v > 0.)) {
                return Err("size and spacing must be positive".into());
            }
            let [width, depth] = size.map(|v| (v / spacing).round() as u32 + 1);
            if !(2..=MAX_SIDE).contains(&width) || !(2..=MAX_SIDE).contains(&depth) {
                return Err(format!(
                    "terrain needs 2 to {MAX_SIDE} samples a side, not {width} by {depth}"
                ));
            }
            let mut made = Entity::new(
                id.clone(),
                id.clone(),
                EntityKind::Terrain {
                    width,
                    depth,
                    spacing: *spacing,
                    heights: vec![0.; (width * depth) as usize],
                    material: material.clone(),
                    layers: vec![],
                    holes: vec![],
                    tiles: Default::default(),
                },
            );
            made.transform.translation = [
                center[0] - (width - 1) as f32 * spacing / 2.,
                center[1],
                center[2] - (depth - 1) as f32 * spacing / 2.,
            ];
            project.entities.insert(id.clone(), made);
            touched.insert(id.clone());
        }
        ShapeOp::TerrainSculpt {
            id,
            mode,
            at,
            radius,
            amount,
            height,
        } => {
            if !(*radius > 0. && amount.is_finite() && height.is_finite()) {
                return Err("radius must be positive and amounts finite".into());
            }
            let mut ground = ground(project, id)?;
            let t = ground.transform.clone();
            let rise = t.scale[1];
            // The brush's reach in the terrain's own units, and the detail
            // it asks for: an eighth of its radius.
            let local = |x: f32, z: f32| {
                let p = crate::geometry::untransformed([x, t.translation[1], z], &t);
                [p[0], p[2]]
            };
            let corners = [
                local(at[0] - radius, at[1] - radius),
                local(at[0] + radius, at[1] - radius),
                local(at[0] - radius, at[1] + radius),
                local(at[0] + radius, at[1] + radius),
            ];
            let lo = [
                corners.iter().map(|c| c[0]).fold(f32::MAX, f32::min),
                corners.iter().map(|c| c[1]).fold(f32::MAX, f32::min),
            ];
            let hi = [
                corners.iter().map(|c| c[0]).fold(f32::MIN, f32::max),
                corners.iter().map(|c| c[1]).fold(f32::MIN, f32::max),
            ];
            let detail = radius / 8. / t.scale[0].abs().max(1e-6);
            // New samples under the brush curve smoothly through the old
            // ones, fading to the old triangles a base cell past its reach.
            let middle = local(at[0], at[1]);
            let (reach, cell) = (radius / t.scale[0].abs().max(1e-6), ground.field.spacing);
            ground.field.refine_smooth(lo, hi, detail, |p| {
                let d = (p[0] - middle[0]).hypot(p[1] - middle[1]);
                1. - ((d - reach - cell) / cell).clamp(0., 1.)
            });
            let mut reached = 0;
            ground.field.edit(lo, hi, |view, sample| {
                let world = transformed([sample.p[0], sample.h, sample.p[1]], &t);
                let away = (world[0] - at[0]).hypot(world[2] - at[1]) / radius;
                if away >= 1. {
                    return sample.h;
                }
                reached += 1;
                let x = 1. - away;
                let weight = x * x * (3. - 2. * x);
                let h = sample.h;
                match mode {
                    Sculpt::Raise => h + amount * weight / rise,
                    Sculpt::Lower => h - amount * weight / rise,
                    Sculpt::Flatten => {
                        let target = (height - t.translation[1]) / rise;
                        h + (target - h) * amount.clamp(0., 1.) * weight
                    }
                    Sculpt::Smooth => {
                        // The level's own neighbours, from before the stroke.
                        let s = view.spacing_of(sample.level);
                        let around = [(-1, 0), (1, 0), (0, -1), (0, 1)].map(|(di, dj)| {
                            view.sample(sample.level, sample.i + di, sample.j + dj)
                                .or_else(|| {
                                    view.height([
                                        sample.p[0] + di as f32 * s,
                                        sample.p[1] + dj as f32 * s,
                                    ])
                                })
                                .unwrap_or(h)
                        });
                        let mean = around.iter().sum::<f32>() / 4.;
                        h + (mean - h) * amount.clamp(0., 1.) * weight
                    }
                }
            });
            if reached == 0 {
                return Err(format!("no sample of `{id}` is within the radius"));
            }
            touched.insert(id.clone());
        }
        ShapeOp::TerrainSimplify { id, tolerance } => {
            if !(*tolerance >= 0.) {
                return Err("tolerance must be 0 or more".into());
            }
            let mut ground = ground(project, id)?;
            let rise = ground.transform.scale[1].abs().max(1e-6);
            ground.field.simplify(tolerance / rise);
            touched.insert(id.clone());
        }
        ShapeOp::TerrainHeights {
            id,
            origin,
            spacing,
            width,
            depth,
            heights,
        } => {
            let mut ground = ground(project, id)?;
            let t = ground.transform.clone();
            if t.rotation != [0.; 3] || t.scale[0] <= 0. || (t.scale[0] - t.scale[2]).abs() > 1e-6 {
                return Err("terrain_heights needs an unrotated, unmirrored terrain scaled alike in X and Z".into());
            }
            let lo = [
                (origin[0] - t.translation[0]) / t.scale[0],
                (origin[1] - t.translation[2]) / t.scale[2],
            ];
            let spacing = spacing / t.scale[0];
            let (w, d) = (*width as usize, *depth as usize);
            let local: Vec<f32> = heights
                .iter()
                .map(|y| (y - t.translation[1]) / t.scale[1])
                .collect();
            ground.field.write_grid(lo, spacing, w, d, &local)?;
            touched.insert(id.clone());
        }
        ShapeOp::TerrainNoise {
            id,
            amount,
            feature,
            seed,
        } => {
            if !(*feature > 0. && amount.is_finite()) {
                return Err("feature must be positive and amount finite".into());
            }
            let mut ground = ground(project, id)?;
            let e = ground.field.view().extent();
            ground.field.edit([0., 0.], e, |_, sample| {
                sample.h + amount * noise(sample.p[0] / feature, sample.p[1] / feature, *seed)
            });
            touched.insert(id.clone());
        }
        ShapeOp::BrushToMesh { id } => {
            let mut alone = project.clone();
            alone.entities.retain(|other, entity| {
                other == id
                    || matches!(
                        entity.kind,
                        EntityKind::Brush {
                            operation: crate::BrushOperation::Subtract,
                            ..
                        }
                    )
            });
            let target = entity(project, id)?;
            let EntityKind::Brush {
                operation: crate::BrushOperation::Add,
                material,
                mapping,
                ..
            } = &target.kind
            else {
                return Err(format!("`{id}` is not an additive brush"));
            };
            let (material, mapping) = (material.clone(), mapping.clone());
            let natural = mapping.tile.is_none();
            if let Some(own) = alone.entities.get_mut(id) {
                own.hidden = false;
            }
            let mut vertices = Vec::new();
            let mut indices = Vec::new();
            let mut uvs = Vec::new();
            let mut known = BTreeMap::new();
            for mesh in evaluate(&alone).map_err(|e| e.to_string())?.meshes {
                for &i in &mesh.indices {
                    let (p, n) = (mesh.positions[i as usize], mesh.normals[i as usize]);
                    // Every face follows the main mapping, which is all a
                    // patch keeps.
                    let uv = crate::geometry::box_uv(n, p, &mapping);
                    let corner = (key(p), uv.map(f32::to_bits));
                    indices.push(*known.entry(corner).or_insert_with(|| {
                        vertices.push(p);
                        uvs.push(uv);
                        vertices.len() as u32 - 1
                    }));
                }
            }
            if indices.is_empty() {
                return Err(format!("nothing of `{id}` is left after its cuts"));
            }
            target.transform = crate::Transform::default();
            target.kind = EntityKind::MeshPatch {
                vertices,
                indices,
                uvs,
                material,
                uvs_in_meters: natural,
                detail: Default::default(),
            };
            touched.insert(id.clone());
        }
        ShapeOp::MeshMove { id, vertices, by } => {
            let patch = patch(project, id)?;
            check(vertices, patch.vertices.len(), "vertex")?;
            let moved: BTreeSet<_> = vertices
                .iter()
                .map(|&i| key(patch.vertices[i as usize]))
                .collect();
            for p in patch.vertices.iter_mut() {
                if moved.contains(&key(*p)) {
                    *p = std::array::from_fn(|a| p[a] + by[a]);
                }
            }
            touched.insert(id.clone());
        }
        ShapeOp::MeshExtrude {
            id,
            triangles,
            distance,
        } => {
            let patch = patch(project, id)?;
            check(triangles, patch.indices.len() / 3, "triangle")?;
            let chosen: BTreeSet<usize> = triangles.iter().map(|&t| t as usize).collect();
            if chosen.is_empty() || !distance.is_finite() || *distance == 0. {
                return Err("choose triangles and a nonzero distance".into());
            }
            let corners: Vec<[u32; 3]> = chosen
                .iter()
                .map(|&t| std::array::from_fn(|c| patch.indices[t * 3 + c]))
                .collect();
            let mut normal = [0.; 3];
            // An edge used in one direction only is on the region's rim.
            let mut edges = BTreeMap::new();
            for tri in &corners {
                let p = tri.map(|i| patch.vertices[i as usize]);
                let a: [f32; 3] = std::array::from_fn(|i| p[1][i] - p[0][i]);
                let b: [f32; 3] = std::array::from_fn(|i| p[2][i] - p[0][i]);
                normal[0] += a[1] * b[2] - a[2] * b[1];
                normal[1] += a[2] * b[0] - a[0] * b[2];
                normal[2] += a[0] * b[1] - a[1] * b[0];
                for c in 0..3 {
                    let (from, to) = (tri[c], tri[(c + 1) % 3]);
                    let ends = (key(p[c]), key(p[(c + 1) % 3]));
                    if edges.remove(&(ends.1, ends.0)).is_none() {
                        edges.insert(ends, (from, to));
                    }
                }
            }
            let length = normal.iter().map(|v| v * v).sum::<f32>().sqrt();
            if length <= 1e-8 {
                return Err("those triangles face opposite ways; extrude one side".into());
            }
            let by = normal.map(|v| v / length * distance);
            let textured = !patch.uvs.is_empty();
            let mut copies = BTreeMap::new();
            let mut lifted = |i: u32, vertices: &mut Vec<[f32; 3]>, uvs: &mut Vec<[f32; 2]>| {
                *copies.entry(i).or_insert_with(|| {
                    let p = vertices[i as usize];
                    vertices.push(std::array::from_fn(|a| p[a] + by[a]));
                    if textured {
                        uvs.push(uvs[i as usize]);
                    }
                    vertices.len() as u32 - 1
                })
            };
            for &t in &chosen {
                for c in 0..3 {
                    let i = patch.indices[t * 3 + c];
                    patch.indices[t * 3 + c] = lifted(i, patch.vertices, patch.uvs);
                }
            }
            for (from, to) in edges.into_values() {
                let a = lifted(from, patch.vertices, patch.uvs);
                let b = lifted(to, patch.vertices, patch.uvs);
                patch.indices.extend([from, to, b, from, b, a]);
            }
            touched.insert(id.clone());
        }
        ShapeOp::MeshDelete { id, triangles } => {
            let patch = patch(project, id)?;
            check(triangles, patch.indices.len() / 3, "triangle")?;
            let gone: BTreeSet<usize> = triangles.iter().map(|&t| t as usize).collect();
            let (mut vertices, mut uvs, mut indices) = (Vec::new(), Vec::new(), Vec::new());
            let mut kept = BTreeMap::new();
            for (t, tri) in patch.indices.as_chunks::<3>().0.iter().enumerate() {
                if gone.contains(&t) {
                    continue;
                }
                for &i in tri {
                    indices.push(*kept.entry(i).or_insert_with(|| {
                        vertices.push(patch.vertices[i as usize]);
                        if let Some(uv) = patch.uvs.get(i as usize) {
                            uvs.push(*uv);
                        }
                        vertices.len() as u32 - 1
                    }));
                }
            }
            if indices.is_empty() {
                return Err("that would delete every triangle; delete the entity instead".into());
            }
            (*patch.vertices, *patch.uvs, *patch.indices) = (vertices, uvs, indices);
            touched.insert(id.clone());
        }
        ShapeOp::MeshUvProject { id, mapping } => {
            let patch = patch(project, id)?;
            let (mut vertices, mut uvs, mut indices) = (Vec::new(), Vec::new(), Vec::new());
            let mut known = BTreeMap::new();
            for tri in patch.indices.as_chunks::<3>().0 {
                let p = [tri[0], tri[1], tri[2]].map(|i| patch.vertices[i as usize]);
                let a: [f32; 3] = std::array::from_fn(|i| p[1][i] - p[0][i]);
                let b: [f32; 3] = std::array::from_fn(|i| p[2][i] - p[0][i]);
                let n = [
                    a[1] * b[2] - a[2] * b[1],
                    a[2] * b[0] - a[0] * b[2],
                    a[0] * b[1] - a[1] * b[0],
                ];
                for corner in p {
                    let uv = crate::geometry::box_uv(n, corner, mapping);
                    let seen = (key(corner), uv.map(f32::to_bits));
                    indices.push(*known.entry(seen).or_insert_with(|| {
                        vertices.push(corner);
                        uvs.push(uv);
                        vertices.len() as u32 - 1
                    }));
                }
            }
            (*patch.vertices, *patch.uvs, *patch.indices) = (vertices, uvs, indices);
            if let EntityKind::MeshPatch { uvs_in_meters, .. } = &mut entity(project, id)?.kind {
                *uvs_in_meters = mapping.tile.is_none();
            }
            touched.insert(id.clone());
        }
        ShapeOp::MeshUvSet { id, vertices, uvs } => {
            let patch = patch(project, id)?;
            check(vertices, patch.vertices.len(), "vertex")?;
            if vertices.len() != uvs.len() || uvs.iter().flatten().any(|v| !v.is_finite()) {
                return Err("give one finite uv per vertex".into());
            }
            if patch.uvs.is_empty() {
                *patch.uvs = patch.vertices.iter().map(|p| [p[0], p[2]]).collect();
            }
            for (&i, &uv) in vertices.iter().zip(uvs) {
                patch.uvs[i as usize] = uv;
            }
            touched.insert(id.clone());
        }
        ShapeOp::TerrainPaint {
            id,
            material,
            at,
            radius,
            strength,
        } => {
            if !(*radius > 0. && (0. ..=1.).contains(strength)) {
                return Err("radius must be positive and strength 0 to 1".into());
            }
            let target = entity(project, id)?;
            let transform = target.transform.clone();
            let EntityKind::Terrain {
                width,
                depth,
                spacing,
                heights,
                material: own,
                layers,
                ..
            } = &mut target.kind
            else {
                return Err(format!("`{id}` is not a terrain"));
            };
            let samples = (*width as usize) * (*depth as usize);
            let layer = if own.as_deref() == Some(material.as_str()) {
                None
            } else if let Some(at) = layers.iter().position(|l| l.material == *material) {
                Some(at)
            } else if layers.len() < crate::MAX_LAYERS {
                layers.push(crate::TerrainLayer {
                    material: material.clone(),
                    weights: vec![0; samples],
                });
                Some(layers.len() - 1)
            } else {
                return Err("a terrain holds at most 8 painted materials".into());
            };
            let mut reached = 0;
            for i in 0..samples.min(heights.len()) {
                let (x, z) = (i % *width as usize, i / *width as usize);
                let world = transformed(
                    [x as f32 * *spacing, heights[i], z as f32 * *spacing],
                    &transform,
                );
                let away = (world[0] - at[0]).hypot(world[2] - at[1]) / radius;
                if away >= 1. {
                    continue;
                }
                reached += 1;
                let t = 1. - away;
                let amount = strength * t * t * (3. - 2. * t);
                if let Some(layer) = layer {
                    let w = f32::from(layers[layer].weights[i]);
                    layers[layer].weights[i] = (w + (255. - w) * amount).round() as u8;
                }
                for above in layers.iter_mut().skip(layer.map_or(0, |l| l + 1)) {
                    above.weights[i] = (f32::from(above.weights[i]) * (1. - amount)).round() as u8;
                }
            }
            if reached == 0 {
                return Err(format!("no sample of `{id}` is within the radius"));
            }
            layers.retain(|l| l.weights.iter().any(|&w| w > 0));
            touched.insert(id.clone());
        }
        ShapeOp::Array { ids, count, offset } => {
            if *count == 0 || u64::from(*count) * ids.len() as u64 > u64::from(MAX_COPIES) {
                return Err(format!("make 1 to {MAX_COPIES} copies"));
            }
            for step in 1..=*count {
                duplicate(project, ids, touched, |entity| {
                    for a in 0..3 {
                        entity.transform.translation[a] += offset[a] * step as f32;
                    }
                })?;
            }
        }
        ShapeOp::Mirror {
            ids,
            axis,
            at,
            copy,
        } => {
            let axis = *axis as usize;
            let reflect = |entity: &mut Entity| {
                let t = &mut entity.transform;
                t.translation[axis] = 2. * at - t.translation[axis];
                for (other, r) in t.rotation.iter_mut().enumerate() {
                    if other != axis {
                        *r = -*r;
                    }
                }
                t.scale[axis] = -t.scale[axis];
            };
            if *copy {
                duplicate(project, ids, touched, reflect)?;
            } else {
                for id in ids {
                    reflect(entity(project, id)?);
                    touched.insert(id.clone());
                }
            }
        }
        ShapeOp::Scatter {
            id,
            count,
            min,
            max,
            seed,
            on,
            spin,
        } => {
            if !(1..=MAX_COPIES).contains(count) || (0..2).any(|a| !(max[a] >= min[a])) {
                return Err(format!(
                    "make 1 to {MAX_COPIES} copies in a min to max rectangle"
                ));
            }
            let surface = match on {
                Some(on) => {
                    let mut alone = project.clone();
                    alone.entities.retain(|other, _| other == on);
                    let meshes = evaluate(&alone).map_err(|e| e.to_string())?.meshes;
                    if meshes.is_empty() {
                        return Err(format!("nothing visible called `{on}` to stand on"));
                    }
                    Some(meshes)
                }
                None => None,
            };
            let mut state = u64::from(*seed).wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
            let mut random = move || {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                (state >> 40) as f32 / (1u64 << 24) as f32
            };
            for _ in 0..*count {
                let x = min[0] + (max[0] - min[0]) * random();
                let z = min[1] + (max[1] - min[1]) * random();
                let turn = random() * std::f32::consts::TAU;
                let ground = match &surface {
                    Some(meshes) => Some(
                        height_at(
                            meshes.iter().flat_map(|m| {
                                m.indices
                                    .as_chunks::<3>()
                                    .0
                                    .iter()
                                    .map(|t| t.map(|i| m.positions[i as usize]))
                            }),
                            x,
                            z,
                        )
                        .ok_or_else(|| format!("({x:.1}, {z:.1}) is off the terrain"))?,
                    ),
                    None => None,
                };
                duplicate(project, std::slice::from_ref(id), touched, |entity| {
                    let t = &mut entity.transform;
                    t.translation[0] = x;
                    t.translation[2] = z;
                    if let Some(ground) = ground {
                        t.translation[1] += ground;
                    }
                    if *spin {
                        t.rotation[1] += turn;
                    }
                })?;
            }
        }
        ShapeOp::Group { ids, group } => {
            for id in ids {
                entity(project, id)?.group = group.clone();
                touched.insert(id.clone());
            }
        }
        ShapeOp::PrefabPlace {
            id,
            prefab,
            at,
            yaw,
        } => {
            if project.entities.contains_key(id) {
                return Err(format!("`{id}` is already in use"));
            }
            let pivot = crate::instance::pivot(project, prefab)
                .ok_or_else(|| format!("no group `{prefab}`"))?;
            let mut copy = Entity::new(
                id.clone(),
                prefab.clone(),
                EntityKind::Instance {
                    prefab: prefab.clone(),
                    pivot: Some(pivot),
                },
            );
            copy.transform.translation = *at;
            copy.transform.rotation[1] = *yaw;
            project.entities.insert(id.clone(), copy);
            touched.insert(id.clone());
        }
        ShapeOp::Delete { ids, group, kind } => {
            if ids.is_empty() && group.is_none() && kind.is_none() {
                return Err("delete needs ids, group or kind".into());
            }
            if let Some(missing) = ids.iter().find(|id| !project.entities.contains_key(*id)) {
                return Err(format!("no entity `{missing}`"));
            }
            let mut gone: BTreeSet<String> = ids.iter().cloned().collect();
            gone.extend(
                project
                    .entities
                    .values()
                    .filter(|e| {
                        group.as_ref().is_some_and(|g| e.group.as_ref() == Some(g))
                            || kind
                                .as_ref()
                                .is_some_and(|k| crate::generate::tag(&e.kind) == k)
                    })
                    .map(|e| e.id.clone()),
            );
            if gone.is_empty() {
                return Err("nothing matches".into());
            }
            // Cuts that only served what goes.
            let cuts: Vec<String> = project
                .entities
                .values()
                .filter(|e| {
                    matches!(&e.kind, EntityKind::Brush { operation: crate::BrushOperation::Subtract, targets, .. }
                        if !targets.is_empty() && targets.iter().all(|t| gone.contains(t)))
                })
                .map(|e| e.id.clone())
                .collect();
            gone.extend(cuts);
            let mut removed = Vec::new();
            for id in gone {
                removed.extend(project.entities.remove(&id));
                touched.insert(id);
            }
            after_delete(project, &removed, group.as_deref(), touched)?;
        }
        ShapeOp::RenameGroup { from, to } => {
            let mut found = false;
            for entity in project.entities.values_mut() {
                if entity.group.as_deref() == Some(from) {
                    entity.group = Some(to.clone());
                    touched.insert(entity.id.clone());
                    found = true;
                }
            }
            if !found {
                return Err(format!("no group `{from}`"));
            }
        }
    }
    Ok(())
}
