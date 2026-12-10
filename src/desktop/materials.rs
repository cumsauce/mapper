//! The inspector's Material section and how materials are drawn.
use super::*;
use mapper::{Face, FaceStyle, Mapping, material};
use mapper_terrain::{Kind, Layer, SplatMaps, texture};
pub(super) use mapper_terrain::{
    LayeredMaterial, LayeredSurface, TerrainMaterial, TerrainSplat, repeating,
};
use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
};

const FACES: [(&str, Option<Face>); 7] = [
    ("All faces", None),
    ("Top", Some(Face::Top)),
    ("Bottom", Some(Face::Bottom)),
    ("Front", Some(Face::Front)),
    ("Back", Some(Face::Back)),
    ("Left", Some(Face::Left)),
    ("Right", Some(Face::Right)),
];

/// What the chosen face (or every face) of a brush shows.
fn shown(kind: &EntityKind, face: Option<Face>) -> Option<FaceStyle> {
    let EntityKind::Brush {
        material,
        mapping,
        faces,
        ..
    } = kind
    else {
        return None;
    };
    Some(
        face.and_then(|face| faces.get(&face).cloned())
            .unwrap_or_else(|| FaceStyle {
                material: material.clone(),
                mapping: mapping.clone(),
            }),
    )
}

/// Changes the chosen face, or the brush itself for every face.
fn restyle(kind: &mut EntityKind, face: Option<Face>, change: impl Fn(&mut FaceStyle)) {
    let Some(mut style) = shown(kind, face) else {
        return;
    };
    change(&mut style);
    if let EntityKind::Brush {
        material,
        mapping,
        faces,
        ..
    } = kind
    {
        match face {
            Some(face) => {
                faces.insert(face, style);
            }
            None => {
                *material = style.material;
                *mapping = style.mapping;
            }
        }
    }
}

/// Applies a change to every selected brush as one edit.
fn edit_brushes(
    view: &View,
    workspace: &mut mapper::workspace::Workspace,
    description: &str,
    change: impl Fn(&mut EntityKind),
) -> Result<(), String> {
    let commands: Vec<_> = selection::chosen(view)
        .into_iter()
        .filter_map(|id| workspace.editor.project.entities.get(&id))
        .filter_map(|entity| {
            let mut next = entity.clone();
            change(&mut next.kind);
            (next != *entity).then_some(Command::Put { entity: next })
        })
        .collect();
    if !commands.is_empty() {
        workspace.edit("You".into(), description.into(), commands)?;
    }
    Ok(())
}

pub(super) fn set_material(
    view: &View,
    workspace: &mut mapper::workspace::Workspace,
    value: &Option<String>,
) -> Result<(), String> {
    let face = view.face;
    edit_brushes(view, workspace, "Changed material", |kind| {
        restyle(kind, face, |style| style.material = value.clone());
    })
}

pub(super) fn reset_face(
    view: &View,
    workspace: &mut mapper::workspace::Workspace,
) -> Result<(), String> {
    let Some(face) = view.face else {
        return Ok(());
    };
    edit_brushes(view, workspace, "Reset face material", |kind| {
        if let EntityKind::Brush { faces, .. } = kind {
            faces.remove(&face);
        }
    })
}

fn label(material: &Option<String>) -> String {
    match material.as_deref() {
        None => "None".into(),
        Some(value) => value.strip_prefix(material::PREFIX).unwrap_or(value).into(),
    }
}

/// The Material group for a brush: the face shown (`face`, `faces`), its
/// material (`value`, with `options` and `labels`), whether the face has its
/// own (`overridden`), and its mapping. Null for anything else.
pub(super) fn model(view: &View, entity: &MapEntity, root: Option<&Path>) -> serde_json::Value {
    let Some(style) = shown(&entity.kind, view.face) else {
        return serde_json::Value::Null;
    };
    let root = root.unwrap_or(Path::new("."));
    let face = FACES
        .iter()
        .find(|(_, face)| *face == view.face)
        .map_or("All faces", |(name, _)| name);
    let overridden = matches!(
        (&entity.kind, view.face),
        (EntityKind::Brush { faces, .. }, Some(face)) if faces.contains_key(&face)
    );
    let options: Vec<Option<String>> = std::iter::once(None)
        .chain(
            material::library(root)
                .into_iter()
                .map(|entry| Some(format!("{}{}", material::PREFIX, entry.name))),
        )
        .collect();
    // Without its own tile size a face uses the material's.
    let natural = style
        .material
        .as_deref()
        .and_then(|value| value.strip_prefix(material::PREFIX))
        .and_then(|name| material::load(root, name).ok())
        .map_or(1., |baked| baked.tile);
    let Mapping {
        tile,
        offset,
        rotation,
    } = style.mapping;
    let id = |value: &Option<String>| value.clone().unwrap_or_else(|| "none".into());
    serde_json::json!({
        "face": face,
        "faces": FACES.map(|(name, _)| name),
        "overridden": overridden,
        "value": id(&style.material),
        "options": options.iter().map(id).collect::<Vec<_>>(),
        "labels": options.iter().map(label).collect::<Vec<_>>(),
        "tile": tile.unwrap_or(natural),
        "offset": offset,
        "rotation": rotation,
    })
}

/// A `skin.<what>` bind: the face shown, its material, or its mapping.
pub(super) fn set(
    view: &mut View,
    workspace: &mut mapper::workspace::Workspace,
    what: &str,
    value: &serde_json::Value,
) -> Result<(), String> {
    match what {
        "face" => {
            let name = value.as_str().unwrap_or_default();
            view.face = FACES
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, face)| *face)
                .ok_or_else(|| format!("`{name}` is not a face"))?;
            return Ok(());
        }
        "material" => {
            let chosen = match value.as_str() {
                None | Some("none") => None,
                Some(value) => Some(value.to_owned()),
            };
            return set_material(view, workspace, &chosen);
        }
        _ => {}
    }
    let number = value.as_f64().ok_or("Enter a number")? as f32;
    let face = view.face;
    edit_brushes(view, workspace, "Changed texture mapping", |kind| {
        restyle(kind, face, |style| match what {
            "tile" => style.mapping.tile = Some(number),
            "offset.0" => style.mapping.offset[0] = number,
            "offset.1" => style.mapping.offset[1] = number,
            "rotation" => style.mapping.rotation = number,
            _ => {}
        });
    })
}

/// Redraws the map when a material is saved in Modeler's library.
pub(super) fn watch(
    time: Res<Time<Real>>,
    mut wait: Local<f32>,
    session: Res<Session>,
    mut view: ResMut<View>,
) {
    *wait -= time.delta_secs();
    if *wait > 0. {
        return;
    }
    *wait = 1.;
    let Ok(workspace) = session.0.lock() else {
        return;
    };
    let seen = material::stamp(workspace.root().ok().unwrap_or(Path::new(".")));
    if view.library != seen {
        view.library = seen;
        view.scene_revision = None;
        view.ui_generation = None;
    }
}

/// Textures of the last rebuild by content, so an edit does not filter and
/// upload unchanged ones again.
#[derive(Default)]
pub(super) struct Textures {
    used: HashMap<u64, Handle<Image>>,
    previous: HashMap<u64, Handle<Image>>,
}

impl Textures {
    pub(super) fn start(&mut self) {
        self.previous = std::mem::take(&mut self.used);
    }

    /// A square or weight-map texture array; `layers` of one size, packed.
    fn get(
        &mut self,
        images: &mut Assets<Image>,
        [width, height, layers]: [u32; 3],
        pixels: &[u8],
        kind: Kind,
    ) -> Handle<Image> {
        let mut hasher = DefaultHasher::new();
        (width, height, layers, kind as u8, pixels).hash(&mut hasher);
        let key = hasher.finish();
        if let Some(handle) = self.used.get(&key) {
            return handle.clone();
        }
        let handle = self
            .previous
            .remove(&key)
            .unwrap_or_else(|| images.add(texture([width, height, layers], pixels, kind)));
        self.used.insert(key, handle.clone());
        handle
    }
}

pub(super) enum Look {
    Standard(Box<StandardMaterial>),
    Terrain(TerrainSplat),
    /// A procedural (`surface:`) surface, drawn by the layered-surface shader.
    Procedural(Box<LayeredSurface>),
}

/// The textured look of a mesh, or `None` for plain colors and images or
/// when a material cannot be read.
pub(super) fn surface(
    project: &mapper::Project,
    mesh: &EvaluatedMesh,
    root: Option<&Path>,
    images: &mut Assets<Image>,
    textures: &mut Textures,
) -> Option<Look> {
    match material::surface(project, mesh, root.unwrap_or(Path::new("."))).ok()?? {
        material::Surface::One(baked) => {
            let square = [baked.size, baked.size, 1];
            let metal_rough = textures.get(images, square, &baked.metal_rough, Kind::Data);
            Some(Look::Standard(Box::new(StandardMaterial {
                base_color_texture: Some(textures.get(images, square, &baked.base, Kind::Color)),
                metallic: 1.,
                perceptual_roughness: 1.,
                metallic_roughness_texture: Some(metal_rough),
                normal_map_texture: Some(textures.get(images, square, &baked.normal, Kind::Data)),
                emissive: if baked.emissive.is_some() {
                    LinearRgba::WHITE
                } else {
                    LinearRgba::BLACK
                },
                emissive_texture: baked
                    .emissive
                    .as_ref()
                    .map(|pixels| textures.get(images, square, pixels, Kind::Color)),
                alpha_mode: if baked.translucent {
                    AlphaMode::Blend
                } else {
                    AlphaMode::Opaque
                },
                ..default()
            })))
        }
        material::Surface::Procedural(layered) => {
            let slots: Vec<Layer> = layered
                .slots
                .iter()
                .map(|l| Layer {
                    tile_m: l.tile,
                    base: &l.base,
                    normal: &l.normal,
                    metal_rough: &l.metal_rough,
                })
                .collect();
            let surface = LayeredSurface::new(
                &layered.recipe,
                layered.size,
                &slots,
                |size, pixels, kind| textures.get(images, size, pixels, kind),
            );
            Some(Look::Procedural(Box::new(surface)))
        }
        material::Surface::Blend(splat) => {
            let maps = SplatMaps {
                size: splat.size,
                layers: splat
                    .layers
                    .iter()
                    .map(|l| Layer {
                        tile_m: l.tile,
                        base: &l.base,
                        normal: &l.normal,
                        metal_rough: &l.metal_rough,
                    })
                    .collect(),
                grid: splat.grid,
                spacing_m: splat.spacing,
                weights: &splat.weights,
            };
            // The editor's terrain UVs already count meters.
            Some(Look::Terrain(
                maps.extension(Vec2::ONE, |size, pixels, kind| {
                    textures.get(images, size, pixels, kind)
                }),
            ))
        }
    }
}
