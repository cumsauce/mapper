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

#[derive(Component, Clone, Copy)]
pub(super) enum SkinNumber {
    Tile,
    OffsetU,
    OffsetV,
    Rotation,
}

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

/// A list that opens in place, so the scrolling inspector never clips it.
fn list(parent: &mut ChildSpawnerCommands, theme: &Theme, choices: Vec<MenuEntry>) {
    parent.spawn(column()).with_children(|holder| {
        let popup = menu_popup(holder, theme, choices, px(0), px(0), 156.);
        holder
            .commands()
            .entity(popup)
            .entry::<Node>()
            .and_modify(|mut node| node.position_type = PositionType::Relative);
    });
}

pub(super) fn section(
    parent: &mut ChildSpawnerCommands,
    theme: &Theme,
    view: &View,
    entity: &MapEntity,
    root: Option<&Path>,
) {
    let Some(style) = shown(&entity.kind, view.face) else {
        return;
    };
    let root = root.unwrap_or(Path::new("."));
    text(parent, "MATERIAL", 11., ds::DIM);
    let face_name = FACES
        .iter()
        .find(|(_, face)| *face == view.face)
        .map_or("All faces", |(name, _)| name);
    button(
        parent,
        theme,
        face_name,
        Action::Menu(DesktopMenu::Face),
        view.menu == Some(DesktopMenu::Face),
    );
    if view.menu == Some(DesktopMenu::Face) {
        let choices = FACES.map(|(name, face)| MenuEntry {
            selected: face == view.face,
            ..MenuEntry::new(name, Action::SetFace(face))
        });
        list(parent, theme, choices.into());
    }
    let overridden = matches!(
        (&entity.kind, view.face),
        (EntityKind::Brush { faces, .. }, Some(face)) if faces.contains_key(&face)
    );
    if overridden {
        button(
            parent,
            theme,
            "Use the brush material",
            Action::ResetFace,
            false,
        );
    }
    button(
        parent,
        theme,
        label(&style.material),
        Action::Menu(DesktopMenu::Material),
        view.menu == Some(DesktopMenu::Material),
    );
    if view.menu == Some(DesktopMenu::Material) {
        let names = material::library(root)
            .into_iter()
            .map(|entry| Some(format!("{}{}", material::PREFIX, entry.name)));
        let choices = std::iter::once(None)
            .chain(names)
            .map(|value| MenuEntry {
                selected: value == style.material,
                ..MenuEntry::new(&label(&value), Action::SetMaterial(value.clone()))
            })
            .collect();
        list(parent, theme, choices);
    }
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
    for (name, fields) in [
        (
            "Tile size (m)",
            vec![("", SkinNumber::Tile, tile.unwrap_or(natural))],
        ),
        (
            "Offset (m)",
            vec![
                ("U", SkinNumber::OffsetU, offset[0]),
                ("V", SkinNumber::OffsetV, offset[1]),
            ],
        ),
        ("Rotation (°)", vec![("", SkinNumber::Rotation, rotation)]),
    ] {
        text(parent, name, 12., theme.dim);
        parent
            .spawn(Node {
                width: percent(100),
                column_gap: px(5),
                flex_shrink: 0.,
                ..default()
            })
            .with_children(|row| {
                for (axis, which, value) in fields {
                    number(row, theme, axis, which, value);
                }
            });
    }
}

fn number(
    row: &mut ChildSpawnerCommands,
    theme: &Theme,
    axis: &str,
    which: SkinNumber,
    value: f32,
) {
    row.spawn((
        Node {
            flex_grow: 1.,
            flex_basis: px(0),
            min_width: px(0),
            height: px(27),
            align_items: AlignItems::Center,
            padding: UiRect::horizontal(px(6)),
            border: UiRect::all(px(1)),
            border_radius: BorderRadius::all(px(ds::RADIUS)),
            ..default()
        },
        BackgroundColor(ds::FIELD),
        BorderColor::all(ds::LINE),
        FeathersTextInputContainer,
        FocusWithinIndicator,
    ))
    .with_children(|field| {
        if !axis.is_empty() {
            text(field, axis, 11., theme.dim);
        }
        field.spawn((
            which,
            text_editor(),
            EditableText::new(format!("{value:.2}")),
            SharedText,
            TextLayout::no_wrap().with_justify(bevy::text::Justify::Right),
            TextFont {
                font_size: FontSize::Px(11.),
                ..default()
            },
            TextColor(theme.fg),
            Node {
                flex_grow: 1.,
                flex_basis: px(0),
                min_width: px(0),
                padding: UiRect::left(px(3)),
                ..default()
            },
        ));
    });
}

pub(super) fn commit(
    keys: Res<ButtonInput<KeyCode>>,
    mut focus: ResMut<InputFocus>,
    inputs: Query<(&SkinNumber, &EditableText)>,
    session: Res<Session>,
    mut view: ResMut<View>,
) {
    let Some((&which, input)) = focus.get().and_then(|id| inputs.get(id).ok()) else {
        return;
    };
    if !keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter]) {
        return;
    }
    let Ok(value) = input.value().to_string().trim().parse::<f32>() else {
        view.status = "Enter a number".into();
        return;
    };
    let Ok(mut workspace) = session.0.lock() else {
        return;
    };
    let face = view.face;
    let result = edit_brushes(&view, &mut workspace, "Changed texture mapping", |kind| {
        restyle(kind, face, |style| match which {
            SkinNumber::Tile => style.mapping.tile = Some(value),
            SkinNumber::OffsetU => style.mapping.offset[0] = value,
            SkinNumber::OffsetV => style.mapping.offset[1] = value,
            SkinNumber::Rotation => style.mapping.rotation = value,
        });
    });
    if let Err(error) = result {
        view.status = error;
    }
    view.ui_generation = None;
    focus.clear();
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
            let surface =
                LayeredSurface::new(&layered.recipe, layered.size, &slots, |size, pixels, kind| {
                    textures.get(images, size, pixels, kind)
                });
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
