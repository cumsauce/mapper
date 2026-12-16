//! The 3D scene built from the map: geometry, lights, linked models, gizmos and guides.

use super::*;

#[derive(Default)]
pub(super) struct ViewportGeometry {
    document: Option<(u64, Shading, Option<PathBuf>, u64)>,
    pub(super) inputs: Vec<MapEntity>,
}

/// What a baked mesh's draw was made from: its geometry, material and, for
/// painted terrain, the terrain's layers. A draw with an unchanged key is
/// kept, so an edit re-uploads only the meshes it changed.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct BakedKey(pub(super) u64);

fn baked_key(project: &mapper::Project, mesh: &EvaluatedMesh) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    mesh.entity_id.hash(&mut h);
    mesh.material.hash(&mut h);
    mesh.natural_tile.hash(&mut h);
    for list in [&mesh.positions, &mesh.normals] {
        list.len().hash(&mut h);
        for p in list.iter() {
            p.map(f32::to_bits).hash(&mut h);
        }
    }
    mesh.uvs.len().hash(&mut h);
    for uv in &mesh.uvs {
        uv.map(f32::to_bits).hash(&mut h);
    }
    mesh.indices.hash(&mut h);
    if let Some(EntityKind::Terrain { layers, .. }) =
        project.entities.get(&mesh.entity_id).map(|e| &e.kind)
        && !layers.is_empty()
    {
        serde_json::to_string(layers)
            .unwrap_or_default()
            .hash(&mut h);
    }
    h.finish()
}

/// One material, made once and shared by every draw of it, so the copies of
/// a mesh draw in one batch.
#[derive(Clone)]
enum SharedLook {
    Standard(Handle<StandardMaterial>),
    Terrain(Handle<materials::TerrainMaterial>),
    Layered(Handle<materials::LayeredMaterial>),
}

/// The materials in use, by material name, whether its UVs count meters,
/// and whether it is textured (its meshes then need tangents).
#[derive(Default)]
pub(super) struct SharedLooks(
    std::collections::HashMap<(Option<String>, bool), (SharedLook, bool)>,
);

/// A draw's key: its mesh's, where it stands and when it shows.
fn draw_key(mesh: u64, draw: &mapper::export::Draw) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    mesh.hash(&mut h);
    draw.translation.map(f32::to_bits).hash(&mut h);
    draw.rotation.map(f32::to_bits).hash(&mut h);
    match draw.range {
        mapper::export::Range::Always => 0u32.hash(&mut h),
        mapper::export::Range::Near(m) => (1u32, m.to_bits()).hash(&mut h),
        mapper::export::Range::Far(m) => (2u32, m.to_bits()).hash(&mut h),
    }
    h.finish()
}

fn same_baked_geometry(a: &MapEntity, b: &MapEntity) -> bool {
    a.id == b.id && a.transform == b.transform && a.kind == b.kind
}

fn baked_geometry(project: &mapper::Project) -> impl Iterator<Item = &MapEntity> {
    project.entities.values().filter(|entity| {
        !entity.hidden
            && match &entity.kind {
                EntityKind::Brush { .. }
                | EntityKind::MeshPatch { .. }
                | EntityKind::Terrain { .. }
                | EntityKind::Instance { .. } => true,
                EntityKind::Custom { kind, .. } => mapper::generate::handles(kind),
                _ => false,
            }
    })
}

pub(super) fn rebuild_scene(
    mut commands: Commands,
    current: Query<Entity, With<MapDraw>>,
    baked_draws: Query<
        (Entity, Option<&BakedKey>),
        (With<MapDraw>, Without<LinkedDraw>, Without<LightDraw>),
    >,
    linked_draws: Query<(Entity, &MapDraw, &LinkedDraw, &Transform, &Visibility)>,
    lights: Query<Entity, (With<MapDraw>, With<LightDraw>)>,
    mut geometry: Local<ViewportGeometry>,
    mut view: ResMut<View>,
    session: Res<Session>,
    mut meshes: ResMut<Assets<Mesh>>,
    assets: Res<AssetServer>,
    linked_materials: Query<
        (Entity, &MeshMaterial3d<StandardMaterial>),
        Without<LinkedPreviewShading>,
    >,
    parents: Query<&ChildOf>,
    mut studio_lights: Query<(&StudioLight, &mut DirectionalLight)>,
    mut ambient: Option<ResMut<GlobalAmbientLight>>,
    (mut materials, mut terrains, mut road_materials): (
        ResMut<Assets<StandardMaterial>>,
        ResMut<Assets<materials::TerrainMaterial>>,
        ResMut<Assets<materials::LayeredMaterial>>,
    ),
    (mut images, mut textures, mut heights, mut looks): (
        ResMut<Assets<Image>>,
        Local<materials::Textures>,
        Local<terrain_draw::HeightsCache>,
        Local<SharedLooks>,
    ),
) {
    let lighting = lighting_profile(view.shading);
    if let Some(ambient) = ambient.as_mut()
        && ambient.brightness != lighting.ambient
    {
        ambient.brightness = lighting.ambient;
    }
    for (studio, mut light) in &mut studio_lights {
        let wanted = if lighting.studio {
            studio.illuminance
        } else {
            0.
        };
        if light.illuminance != wanted {
            light.illuminance = wanted;
        }
    }
    // glTF children arrive asynchronously. Give each linked material a private
    // preview copy so toggling fullbright never changes the imported asset.
    if view.shading == Shading::Fullbright {
        for (entity, handle) in &linked_materials {
            if !is_map_child(entity, &parents, &current) {
                continue;
            }
            if let Some(source) = materials.get(&handle.0) {
                let mut copy = source.clone();
                copy.unlit = true;
                commands
                    .entity(entity)
                    .insert((MeshMaterial3d(materials.add(copy)), LinkedPreviewShading));
            }
        }
    }
    let Ok(workspace) = session.0.lock() else {
        return;
    };
    let project = &workspace.editor.project;
    let key = (
        workspace.document_id,
        project.revision,
        view.shading,
        workspace.path.clone(),
        view.proposal,
    );
    if view.scene_revision.as_ref() == Some(&key) {
        return;
    }
    let mut preview_project = std::borrow::Cow::Borrowed(project);
    if let Some(drag) = &view.drag {
        for entity in selection::dragged(drag) {
            preview_project
                .to_mut()
                .entities
                .insert(entity.id.clone(), entity);
        }
    }
    let project = preview_project.as_ref();
    let root = workspace.root().ok();
    let document = (key.0, key.2, key.3.clone(), view.library);
    let same_context = geometry.document.as_ref() == Some(&document);
    let inputs: Vec<_> = baked_geometry(project).collect();
    let same_inputs = inputs.len() == geometry.inputs.len()
        && inputs
            .iter()
            .zip(&geometry.inputs)
            .all(|(a, b)| same_baked_geometry(a, b));
    let mut reusable: std::collections::HashMap<u64, Vec<Entity>> = Default::default();
    if !same_context {
        looks.0.clear();
    }
    let evaluated = if same_context && same_inputs {
        mapper::export::Draws::default()
    } else {
        match mapper::export::draws(project) {
            Ok(evaluated) => {
                // Draws whose mesh comes out the same are kept below; in a
                // new context (document, shading, library) all are replaced.
                for (draw, key) in &baked_draws {
                    match key {
                        Some(key) if same_context => {
                            reusable.entry(key.0).or_default().push(draw);
                        }
                        _ => commands.entity(draw).despawn(),
                    }
                }
                geometry.inputs = inputs.into_iter().cloned().collect();
                evaluated
            }
            Err(error) => {
                view.status = error.to_string();
                view.scene_revision = Some(key);
                return;
            }
        }
    };
    geometry.document = Some(document);
    view.scene_revision = Some(key);
    let mut retained = std::collections::BTreeSet::new();
    // Models and lights inside blocks and along roads draw as their own.
    let (lowered, _) = mapper::generate::lower(project);
    for (draw, _, linked, current_transform, current_visibility) in &linked_draws {
        let object = lowered.entities.get(&linked.id);
        let retained_object = object.filter(|object| {
            same_context
                && !(object.hidden && view.shading == Shading::Wireframe)
                && matches!(
                    &object.kind,
                    EntityKind::LinkedProp { asset, .. }
                        if *asset == linked.asset && (linked.loaded || asset_path(root, asset).is_none())
                )
        });
        if let Some(object) = retained_object {
            retained.insert(object.id.as_str());
            let transform = to_transform(object);
            let visibility = linked_visibility(object.hidden, view.shading);
            if *current_transform != transform {
                commands.entity(draw).insert(transform);
            }
            if *current_visibility != visibility {
                commands.entity(draw).insert(visibility);
            }
        } else {
            commands.entity(draw).despawn();
        }
    }
    for light in &lights {
        commands.entity(light).despawn();
    }
    textures.start();
    // A mesh several draws share is uploaded once.
    let mut uploaded: std::collections::HashMap<usize, Handle<Mesh>> = Default::default();
    let mut mesh_keys: std::collections::HashMap<usize, u64> = Default::default();
    for (placed, index) in evaluated
        .draws
        .iter()
        .flat_map(|draw| draw.meshes.clone().map(move |index| (draw, index)))
    {
        let source = &evaluated.meshes[index];
        let mesh_key = *mesh_keys.entry(index).or_insert_with(|| {
            if source.entity_id == placed.id {
                baked_key(project, source)
            } else {
                let mut named = source.clone();
                named.entity_id = placed.id.clone();
                baked_key(project, &named)
            }
        });
        let key = draw_key(mesh_key, placed);
        if reusable.get_mut(&key).and_then(Vec::pop).is_some() {
            continue;
        }
        let mut mesh = source.clone();
        mesh.entity_id = placed.id.clone();
        let id = mesh.entity_id.clone();
        let is_terrain = project
            .entities
            .get(&id)
            .is_some_and(|e| matches!(e.kind, EntityKind::Terrain { .. }));
        let frame = Transform {
            translation: Vec3::from_array(placed.translation),
            rotation: Quat::from_array(placed.rotation),
            scale: Vec3::ONE,
        };
        let range = match placed.range {
            mapper::export::Range::Always => None,
            mapper::export::Range::Near(m) => {
                Some(bevy::camera::visibility::VisibilityRange::abrupt(0., m))
            }
            mapper::export::Range::Far(m) => Some(
                bevy::camera::visibility::VisibilityRange::abrupt(m, f32::INFINITY),
            ),
        };
        // The far level's edges would double the near one's.
        let wire = if matches!(placed.range, mapper::export::Range::Far(_)) {
            WireEdges(Vec::new())
        } else {
            wire_edges(&mesh, &frame)
        };
        let unlit = view.shading == Shading::Fullbright;
        let shown = if view.shading == Shading::Wireframe {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        let look_key = (mesh.material.clone(), mesh.natural_tile);
        if !is_terrain && let Some((look, textured)) = looks.0.get(&look_key).cloned() {
            let handle = uploaded
                .entry(index)
                .or_insert_with(|| meshes.add(upload(project, mesh, root, textured)))
                .clone();
            let mut draw = commands.spawn((
                MapDraw(Some(id)),
                BakedKey(key),
                wire,
                shown,
                frame,
                Mesh3d(handle),
            ));
            if let Some(range) = range {
                draw.insert(range);
            }
            match look {
                SharedLook::Standard(h) => draw.insert(MeshMaterial3d(h)),
                SharedLook::Terrain(h) => draw.insert(MeshMaterial3d(h)),
                SharedLook::Layered(h) => draw.insert(MeshMaterial3d(h)),
            };
            continue;
        }
        let texture = mesh
            .material
            .as_deref()
            .filter(|value| !value.starts_with('#') && !value.starts_with("glow:"))
            .and_then(|value| asset_path(root, Path::new(value)))
            .map(|path| {
                assets
                    .load_builder()
                    .with_settings(|settings: &mut ImageLoaderSettings| {
                        settings.sampler = ImageSampler::Descriptor(materials::repeating());
                    })
                    .load(path)
            });
        let glow = mesh
            .material
            .as_deref()
            .and_then(|value| value.strip_prefix("glow:"))
            .and_then(|value| Srgba::hex(value).ok());
        let color = mesh
            .material
            .as_deref()
            .map(|value| value.strip_prefix("glow:").unwrap_or(value))
            .and_then(|value| Srgba::hex(value).ok())
            .map(Color::from)
            .unwrap_or_else(|| Color::srgb(0.59, 0.60, 0.57));
        let look = materials::surface(project, &mesh, root, &mut images, &mut textures);
        let textured = look.is_some();
        let plain = || StandardMaterial {
            base_color: if texture.is_some() {
                Color::WHITE
            } else {
                color
            },
            base_color_texture: texture.clone(),
            perceptual_roughness: 0.85,
            emissive: glow.map_or(LinearRgba::BLACK, LinearRgba::from),
            alpha_mode: if color.alpha() < 1. {
                AlphaMode::Blend
            } else {
                AlphaMode::Opaque
            },
            ..default()
        };
        // Terrains draw with levels of detail, unless in wireframe or with a
        // procedural surface, which only the mesh's own UVs can carry.
        let terrain = project
            .entities
            .get(&id)
            .filter(|_| is_terrain)
            .filter(|_| view.shading != Shading::Wireframe)
            .filter(|_| !matches!(look, Some(materials::Look::Procedural(_))))
            .and_then(|e| Some((e, heights.get(e)?)));
        if let Some((entity, lod)) = terrain {
            let (surface, splat) = match look {
                Some(materials::Look::Terrain(splat)) => (StandardMaterial::default(), Some(splat)),
                Some(materials::Look::Standard(standard)) => (*standard, None),
                _ => (plain(), None),
            };
            let local_uvs = mesh.uvs.clone();
            mesh.uvs = mapper::material::uvs(project, &mesh, root.unwrap_or(Path::new(".")));
            let uv_meters = terrain_draw::uv_meters(&local_uvs, &mesh.uvs);
            terrain_draw::spawn(
                &mut commands,
                &mut meshes,
                entity,
                lod,
                (MapDraw(Some(id)), BakedKey(key), wire),
                to_mesh(mesh),
                StandardMaterial { unlit, ..surface },
                splat,
                uv_meters,
            );
            continue;
        }
        let handle = uploaded
            .entry(index)
            .or_insert_with(|| meshes.add(upload(project, mesh, root, textured)))
            .clone();
        let mut draw = commands.spawn((
            MapDraw(Some(id)),
            BakedKey(key),
            wire,
            shown,
            frame,
            Mesh3d(handle),
        ));
        if let Some(range) = range {
            draw.insert(range);
        }
        let shared = match look {
            Some(materials::Look::Terrain(extension)) => {
                SharedLook::Terrain(terrains.add(materials::TerrainMaterial {
                    base: StandardMaterial { unlit, ..default() },
                    extension,
                }))
            }
            Some(materials::Look::Procedural(extension)) => {
                SharedLook::Layered(road_materials.add(materials::LayeredMaterial {
                    base: StandardMaterial {
                        unlit,
                        alpha_mode: extension.alpha_mode(),
                        ..default()
                    },
                    extension: *extension,
                }))
            }
            look => {
                let standard = match look {
                    Some(materials::Look::Standard(standard)) => *standard,
                    _ => plain(),
                };
                SharedLook::Standard(materials.add(StandardMaterial { unlit, ..standard }))
            }
        };
        match shared.clone() {
            SharedLook::Standard(h) => draw.insert(MeshMaterial3d(h)),
            SharedLook::Terrain(h) => draw.insert(MeshMaterial3d(h)),
            SharedLook::Layered(h) => draw.insert(MeshMaterial3d(h)),
        };
        if !is_terrain {
            looks.0.insert(look_key, (shared, textured));
        }
    }
    for draw in reusable.into_values().flatten() {
        commands.entity(draw).despawn();
    }
    for entity in lowered.entities.values() {
        let transform = to_transform(entity);
        let drawn = if project.entities.contains_key(&entity.id) {
            entity.id.as_str()
        } else {
            mapper::instance::owner(&entity.id)
        }
        .to_owned();
        match &entity.kind {
            EntityKind::LinkedProp { asset, .. }
                if !retained.contains(entity.id.as_str())
                    && !(entity.hidden && view.shading == Shading::Wireframe) =>
            {
                let visibility = linked_visibility(entity.hidden, view.shading);
                if let Some(path) = asset_path(root, asset) {
                    commands.spawn((
                        MapDraw(Some(drawn)),
                        LinkedDraw {
                            id: entity.id.clone(),
                            asset: asset.clone(),
                            loaded: true,
                        },
                        transform,
                        visibility,
                        WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(path))),
                    ));
                } else {
                    if !entity.hidden {
                        view.status = format!("Missing asset {}", asset.display());
                    }
                    commands.spawn((
                        MapDraw(Some(drawn)),
                        LinkedDraw {
                            id: entity.id.clone(),
                            asset: asset.clone(),
                            loaded: false,
                        },
                        transform,
                        visibility,
                        Mesh3d(meshes.add(Cuboid::default())),
                        MeshMaterial3d(materials.add(Color::srgb(0.8, 0.25, 0.6))),
                    ));
                }
            }
            EntityKind::Light {
                light_type,
                color,
                intensity,
                range,
            } if !entity.hidden && lighting.authored => {
                spawn_light(
                    &mut commands,
                    drawn,
                    transform,
                    *light_type,
                    *color,
                    *intensity,
                    *range,
                    project.entities.contains_key(&entity.id),
                    project,
                );
            }
            _ => {}
        }
    }
}

fn linked_visibility(hidden: bool, shading: Shading) -> Visibility {
    if hidden || shading == Shading::Wireframe {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    }
}

pub(super) fn asset_path(root: Option<&Path>, path: &Path) -> Option<PathBuf> {
    let root = root?.canonicalize().ok()?;
    let path = root.join(path).canonicalize().ok()?;
    if path.starts_with(root) {
        path.strip_prefix("/").ok().map(Path::to_owned)
    } else {
        None
    }
}

pub(super) fn to_transform(object: &MapEntity) -> Transform {
    let [x, y, z] = object.transform.rotation;
    Transform {
        translation: Vec3::from_array(object.transform.translation),
        rotation: Quat::from_euler(EulerRot::XYZ, x, y, z),
        scale: Vec3::from_array(object.transform.scale),
    }
}

#[derive(Component)]
pub(super) struct LinkedPreviewShading;

fn is_map_child(
    mut entity: Entity,
    parents: &Query<&ChildOf>,
    roots: &Query<Entity, With<MapDraw>>,
) -> bool {
    while let Ok(parent) = parents.get(entity) {
        entity = parent.parent();
        if roots.contains(entity) {
            return true;
        }
    }
    false
}

#[derive(Component)]
pub(super) struct WireEdges(Vec<(Vec3, Vec3)>);

/// The mesh as uploaded: its UVs in texture repeats, and tangents when a
/// normal map needs them.
fn upload(
    project: &mapper::Project,
    mut mesh: EvaluatedMesh,
    root: Option<&Path>,
    textured: bool,
) -> Mesh {
    mesh.uvs = mapper::material::uvs(project, &mesh, root.unwrap_or(Path::new(".")));
    let mut mesh = to_mesh(mesh);
    if textured {
        let _ = mesh.generate_tangents();
    }
    mesh
}

/// The mesh's edges in the world, its positions being in `frame`.
fn wire_edges(mesh: &EvaluatedMesh, frame: &Transform) -> WireEdges {
    let mut edges = Vec::with_capacity(mesh.indices.len());
    for triangle in mesh.indices.as_chunks::<3>().0 {
        let p = [triangle[0], triangle[1], triangle[2]]
            .map(|i| frame.transform_point(Vec3::from_array(mesh.positions[i as usize])));
        edges.extend([(p[0], p[1]), (p[1], p[2]), (p[2], p[0])]);
    }
    WireEdges(edges)
}

fn to_mesh(mesh: EvaluatedMesh) -> Mesh {
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, mesh.positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, mesh.normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, mesh.uvs)
    .with_inserted_indices(Indices::U32(mesh.indices))
}

#[derive(Clone, Copy)]
pub(super) struct GizmoLine {
    pub(super) mode: usize,
    pub(super) axis: usize,
    pub(super) start: Vec3,
    pub(super) end: Vec3,
}

/// Move, rotate and scale handles are always shown together.
pub(super) const TRANSFORM_MODES: [bool; 3] = [true; 3];

pub(super) fn gizmo_geometry(origin: Vec3, scale: f32, modes: [bool; 3]) -> Vec<GizmoLine> {
    let axes = [Vec3::X, Vec3::Y, Vec3::Z];
    let combined = modes.into_iter().filter(|on| *on).count() > 1;
    let mut lines = Vec::new();
    for (axis, direction) in axes.into_iter().enumerate() {
        if modes[0] {
            lines.push(GizmoLine {
                mode: 0,
                axis,
                start: origin + direction * scale * if combined { 1.35 } else { 0.15 },
                end: origin + direction * scale * 1.75,
            });
        }
        if modes[2] {
            lines.push(GizmoLine {
                mode: 2,
                axis,
                start: origin + direction * scale * 0.15,
                end: origin + direction * scale * if combined { 0.55 } else { 1.25 },
            });
        }
        if modes[1] {
            let u = axes[(axis + 1) % 3];
            let v = axes[(axis + 2) % 3];
            for i in 0..48 {
                let a = i as f32 * std::f32::consts::TAU / 48.;
                let b = (i + 1) as f32 * std::f32::consts::TAU / 48.;
                lines.push(GizmoLine {
                    mode: 1,
                    axis,
                    start: origin + (u * a.cos() + v * a.sin()) * scale,
                    end: origin + (u * b.cos() + v * b.sin()) * scale,
                });
            }
        }
    }
    lines
}

pub(super) fn point_segment_distance(point: Vec2, a: Vec2, b: Vec2) -> f32 {
    let delta = b - a;
    let length = delta.length_squared();
    let t = if length > 1e-6 {
        ((point - a).dot(delta) / length).clamp(0., 1.)
    } else {
        0.
    };
    point.distance(a + delta * t)
}

pub(super) fn gizmo_scale(camera: &Camera, transform: &GlobalTransform, origin: Vec3) -> f32 {
    let unit = origin + *transform.right();
    match (
        camera.world_to_viewport(transform, origin),
        camera.world_to_viewport(transform, unit),
    ) {
        (Ok(a), Ok(b)) => 38. / a.distance(b).max(1.),
        _ => 1.,
    }
}

pub(super) fn draw_guides(
    mut gizmos: Gizmos,
    mut transform_gizmos: Gizmos<TransformGizmos>,
    session: Res<Session>,
    view: Res<View>,
    theme: Res<Theme>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    wire_meshes: Query<&WireEdges>,
    linked_meshes: Query<(Entity, &Mesh3d, &GlobalTransform)>,
    mesh_assets: Res<Assets<Mesh>>,
    parents: Query<&ChildOf>,
    roots: Query<Entity, With<MapDraw>>,
) {
    if view.shading == Shading::Wireframe {
        for mesh in &wire_meshes {
            for &(a, b) in &mesh.0 {
                gizmos.line(a, b, Color::srgb(0.65, 0.73, 0.76));
            }
        }
        for (entity, handle, transform) in &linked_meshes {
            if !is_map_child(entity, &parents, &roots) {
                continue;
            }
            let Some(mesh) = mesh_assets.get(&handle.0) else {
                continue;
            };
            let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                continue;
            };
            let indices: Vec<usize> = match mesh.indices() {
                Some(Indices::U16(values)) => values.iter().map(|i| *i as usize).collect(),
                Some(Indices::U32(values)) => values.iter().map(|i| *i as usize).collect(),
                None => (0..positions.len()).collect(),
            };
            for tri in indices.as_chunks::<3>().0 {
                let Some(p) = tri
                    .iter()
                    .map(|i| {
                        positions
                            .get(*i)
                            .map(|p| transform.transform_point(Vec3::from_array(*p)))
                    })
                    .collect::<Option<Vec<_>>>()
                else {
                    continue;
                };
                for (a, b) in [(0, 1), (1, 2), (2, 0)] {
                    gizmos.line(p[a], p[b], Color::srgb(0.65, 0.73, 0.76));
                }
            }
        }
    }
    let grid = Color::srgba(0.38, 0.42, 0.37, 0.26);
    if view.show_grid {
        for i in -18..=18 {
            let coordinate = i as f32;
            gizmos.line(
                Vec3::new(-18., 0.055, coordinate),
                Vec3::new(18., 0.055, coordinate),
                grid,
            );
            gizmos.line(
                Vec3::new(coordinate, 0.055, -18.),
                Vec3::new(coordinate, 0.055, 18.),
                grid,
            );
        }
    }
    let Ok(workspace) = session.0.lock() else {
        return;
    };
    let project = &workspace.editor.project;
    let accent = theme.accent;
    if view.tool == ObjectTool::Transform
        && let Some(object) = view
            .selected
            .as_ref()
            .and_then(|id| project.entities.get(id))
            .filter(|object| !object.hidden)
    {
        let position = match &view.drag {
            Some(drag) => {
                drag.pivot
                    .unwrap_or(Vec3::from_array(drag.entity.transform.translation))
                    + drag.offset
            }
            None => selection::center(&view, project)
                .unwrap_or(Vec3::from_array(object.transform.translation)),
        };
        let scale = cameras.single().map_or(1., |(camera, transform)| {
            gizmo_scale(camera, transform, position)
        });
        let colors = [
            Color::srgb(1., 0.36, 0.36),
            Color::srgb(0.39, 0.82, 0.47),
            Color::srgb(0.4, 0.58, 1.),
        ];
        for line in gizmo_geometry(position, scale, TRANSFORM_MODES) {
            let color = colors[line.axis];
            if line.mode == 0 {
                transform_gizmos.arrow(line.start, line.end, color);
            } else {
                transform_gizmos.line(line.start, line.end, color);
            }
            if line.mode == 2 {
                transform_gizmos.cube(
                    Transform::from_translation(line.end).with_scale(Vec3::splat(scale * 0.12)),
                    color,
                );
            }
        }
    }
    if let Some(activity) = &workspace.latest_activity
        && view.show_presence
        && activity.author != "You"
    {
        for id in &activity.selection {
            if let Some(object) = project.entities.get(id) {
                gizmos.cube(
                    Transform::from_translation(Vec3::from_array(object.transform.translation)),
                    accent,
                );
            }
        }
    }
    if view.show_presence {
        for participant in &view.participants {
            for id in &participant.presence.selected {
                if let Some(entity) = project.entities.get(id) {
                    gizmos.cube(to_transform(entity), Color::srgb(0.75, 0.58, 1.));
                }
            }
            if let Some(entity) = &participant.presence.preview {
                gizmos.cube(to_transform(entity), Color::srgba(0.75, 0.58, 1., 0.5));
            }
        }
    }
    for object in project.entities.values().filter(|object| !object.hidden) {
        let transform = to_transform(object);
        match &object.kind {
            EntityKind::Marker { .. } => {
                gizmos.cube(transform.with_scale(Vec3::splat(0.3)), accent)
            }
            EntityKind::Light { .. } => gizmos.cube(
                transform.with_scale(Vec3::splat(0.24)),
                Color::srgb(1., 0.75, 0.42),
            ),
            EntityKind::Collider {
                shape: ColliderShape::Box { size },
            } => gizmos.cube(
                transform.with_scale(Vec3::from_array(*size)),
                Color::srgb(0.43, 0.89, 0.64),
            ),
            _ => {}
        }
    }
    if let Some(draft) = &view.brush {
        // The footprint is flat until its height is being set.
        let mut shown = draft.clone();
        if shown.extrusion_anchor.is_none() {
            shown.height = 0.;
        }
        let (center, rotation, size) = shown.solid();
        let color = if draft.cuts() {
            Color::srgb(0.83, 0.4, 0.42)
        } else {
            accent
        };
        gizmos.cube(
            Transform::from_translation(center)
                .with_rotation(rotation)
                .with_scale(size),
            color,
        );
    }
    if let Some(id) = view.proposal
        && let Some(proposal) = workspace
            .proposals()
            .into_iter()
            .find(|proposal| proposal.id == id)
    {
        for command in proposal.commands {
            match command {
                Command::Put { entity } => gizmos.cube(to_transform(&entity), accent),
                Command::Delete { id } => {
                    if let Some(entity) = project.entities.get(&id) {
                        gizmos.cube(to_transform(entity), Color::srgb(0.92, 0.39, 0.42));
                    }
                }
            }
        }
    }
}

/// An authored light: point, spot, sun (with its disk) or rect.
#[allow(clippy::too_many_arguments)]
fn spawn_light(
    commands: &mut Commands,
    drawn: String,
    transform: Transform,
    light_type: LightType,
    color: [f32; 3],
    intensity: f32,
    range: f32,
    shadows: bool,
    project: &mapper::Project,
) {
    let color = Color::srgb(color[0], color[1], color[2]);
    // Lights a generator places (a street's lamps, a tunnel's) are many,
    // and a shadow-casting point light redraws the scene six times: a city
    // of them overran the GPU's time and lost the device. Only lights a
    // person places cast shadows (`shadows`).
    let mut light = commands.spawn((MapDraw(Some(drawn)), LightDraw, transform));
    match light_type {
        LightType::Point => light.insert(PointLight {
            color,
            intensity,
            range,
            shadow_maps_enabled: shadows,
            ..default()
        }),
        LightType::Spot => light.insert(SpotLight {
            color,
            intensity,
            range,
            shadow_maps_enabled: shadows,
            ..default()
        }),
        LightType::Directional => light.insert((
            DirectionalLight {
                color,
                illuminance: intensity,
                shadow_maps_enabled: true,
                ..default()
            },
            match project
                .world
                .atmosphere
                .as_ref()
                .and_then(|a| a.sun.as_ref())
            {
                Some(path) => SunDisk {
                    angular_size: path.size_deg.to_radians(),
                    ..SunDisk::EARTH
                },
                None => match project.world.atmosphere.as_ref().map(|air| air.planet) {
                    Some(Planet::Mars) => SunDisk::MARS,
                    Some(Planet::Venus) => SunDisk {
                        angular_size: 0.0129,
                        ..SunDisk::EARTH
                    },
                    Some(Planet::Titan) => SunDisk {
                        angular_size: 0.00098,
                        ..SunDisk::EARTH
                    },
                    _ => SunDisk::EARTH,
                },
            },
        )),
        LightType::Rect => light.insert(RectLight {
            color,
            intensity,
            range,
            ..default()
        }),
    };
}
