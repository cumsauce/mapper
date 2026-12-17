//! The Mapper editor window: a Bevy app over a shared workspace.
// Bevy systems take their resources and queries as arguments.
#![allow(clippy::too_many_arguments, clippy::type_complexity)]
use crate::bridge::{Bridge, BridgeEvent};
use actions::*;
use bevy::{
    a11y::AccessibilityNode,
    asset::{AssetMetaCheck, AssetPlugin, RenderAssetUsages, UnapprovedPathMode},
    camera::Exposure,
    gltf::GltfAssetLabel,
    image::{CompressedImageFormats, ImageLoaderSettings, ImageSampler, ImageType},
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit},
    input_focus::{InputFocus, tab_navigation::TabGroup},
    light::{SunDisk, light_consts::lux},
    mesh::{Indices, PrimitiveTopology},
    picking::hover::Hovered,
    picking::mesh_picking::ray_cast::{MeshRayCast, MeshRayCastSettings, RayCastVisibility},
    prelude::*,
    text::{EditableText, FontSize},
    ui_widgets::Button,
    window::{PrimaryWindow, WindowResizeConstraints},
};
use bevy::{
    curve::{FunctionCurve, Interval},
    light::{
        Atmosphere, AtmosphereEnvironmentMapLight,
        atmosphere::{Falloff, PhaseFunction, ScatteringMedium, ScatteringTerm},
    },
    pbr::{AtmosphereMode, AtmosphereSettings},
    ui_widgets::popover::Popover,
};
use brush::*;
use camera::*;
use chrome::*;
use layout::*;
use mapper::{
    BrushOperation, ColliderShape, Command, Entity as MapEntity, EntityKind, LightType, Planet,
    SkyRendering,
    geometry::EvaluatedMesh,
    workspace::{EditBase, SharedWorkspace},
};
use outline::*;
use scene::*;
use slopkit as ds;
use std::{
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
};
use world::*;

const OUTLINE: f32 = 236.;
const INSPECTOR: f32 = 284.;
const HEADER: f32 = 48.;

#[derive(Resource)]
struct Session(SharedWorkspace);

#[derive(Resource)]
struct Network(mapper_network::Collaboration);

#[derive(Resource)]
struct Theme {
    bg: Color,
    panel: Color,
    accent: Color,
    gap: f32,
}

impl Theme {
    fn shared() -> Self {
        Self {
            bg: ds::BG,
            panel: ds::PANEL,
            accent: ds::ACCENT,
            gap: ds::GAP,
        }
    }
}

mod actions;
mod bridge;
mod brush;
mod camera;
mod chrome;
mod cuts;
mod described;
mod dialogs;
mod editor_ui;
mod footer_ui;
mod header_ui;
mod kind_fields;
mod layout;
mod linked_lod;
mod materials;
mod outline;
mod people_ui;
mod plugin_icon;
mod plugin_script;
mod plugin_ui;
mod plugin_view;
mod plugins;
mod prefs;
mod runs;
mod scene;
mod scene_ui;
mod selection;
mod settings;
mod terrain_draw;
mod tools_ui;
mod ui_events;
mod world;

#[derive(Default, Resource)]
struct View {
    /// File dialogs actions asked for, opened next frame (`dialogs::ask`).
    asking: Vec<dialogs::Ask>,
    /// Outline lines folded away: "g:" a group, "e:" a brush with cuts.
    collapsed: std::collections::BTreeSet<String>,
    /// Flags described UI keeps, by owner (`editor` or a plugin) and name:
    /// a group that is open. `toggle:<name>` flips one.
    ui_flags: std::collections::BTreeSet<(String, String)>,
    /// The world while a slider or colour is dragged, shown but not kept.
    world_preview: Option<mapper::World>,
    /// Described UI should be described again in place, keeping its entities.
    redescribe: bool,
    selected: Option<String>,
    /// The rest of a multi-selection, and the primary it belongs to.
    also: (Option<String>, std::collections::BTreeSet<String>),
    hovered: Option<String>,
    clipboard: Vec<MapEntity>,
    additive: bool,
    single: bool,
    ui_generation: Option<u64>,
    /// The material library as last seen; a change redraws the map.
    library: u64,
    scene_revision: Option<(u64, u64, Shading, Option<PathBuf>, Option<u64>)>,
    status: String,
    snap: bool,
    shading: Shading,
    tab: SidebarTab,
    /// The plugin whose tab is open, while `tab` is [`SidebarTab::Plugin`].
    plugin_tab: Option<String>,
    proposal: Option<u64>,
    drag: Option<Drag>,
    bridge: Option<(PathBuf, Mutex<Bridge>)>,
    tool: ObjectTool,
    entity_choice: EntityChoice,
    light_type: LightType,
    brush: Option<BrushDraft>,
    pending_entity: Option<MapEntity>,
    participants: Vec<mapper_network::Participant>,
    follow: Option<String>,
    /// The brush face the Material section edits; `None` is all of them.
    face: Option<mapper::Face>,
    show_grid: bool,
    show_presence: bool,
    show_all_participants: bool,
    reset_camera: bool,
    camera_mode: CameraMode,
    asset_search: String,
    /// The Settings dialog, while it is open.
    settings: Option<settings::State>,
    /// Tools of the plugins this project uses, refreshed on each rebuild.
    plugin_tools: Vec<plugins::Entry>,
    /// The plugin toolbar button whose subtools are showing.
    plugin_flyout: Option<(String, String)>,
    /// The editor's own tool whose flyout is open (`snap`, `shading`,
    /// `shape`, `light`, `type`); any other action closes it.
    flyout: Option<String>,
    /// The plugin tool picked as the active tool (plugin, tool), while
    /// `tool` is [`ObjectTool::Plugin`].
    plugin_active: Option<(String, String)>,
    /// Where a press with a picked plugin tool began.
    plugin_press: Option<Vec3>,
    /// Settings people changed in plugin sections, by (plugin, tool).
    plugin_args:
        std::collections::BTreeMap<(String, String), serde_json::Map<String, serde_json::Value>>,
    /// Settings being edited in the Inspector's Run section.
    runs: runs::State,
}

/// What the entity tool places.
#[derive(Clone, Default, PartialEq)]
enum EntityChoice {
    #[default]
    Entity,
    Light,
    Template(String),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Shading {
    #[default]
    Shaded,
    Lit,
    Fullbright,
    Wireframe,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum CameraMode {
    #[default]
    Perspective,
    Orthographic,
}

impl CameraMode {
    fn projection(self) -> Projection {
        match self {
            Self::Perspective => Projection::Perspective(PerspectiveProjection::default()),
            Self::Orthographic => Projection::Orthographic(courtyard_orthographic_projection()),
        }
    }

    fn matches(self, projection: &Projection) -> bool {
        matches!(
            (self, projection),
            (Self::Perspective, Projection::Perspective(_))
                | (Self::Orthographic, Projection::Orthographic(_))
        )
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
enum ObjectTool {
    #[default]
    Transform,
    Brush,
    Entity,
    /// A plugin's mode is chosen: none of the core tools is.
    Plugin,
}
#[derive(Clone)]
struct BrushDraft {
    start: Vec3,
    normal: Vec3,
    u: Vec3,
    v: Vec3,
    end: Vec3,
    height: f32,
    extrusion_anchor: Option<Vec2>,
    numeric: String,
    /// The footprint was drawn on the face of an additive brush.
    on_solid: bool,
    flip: bool,
}

struct Drag {
    base: EditBase,
    entity: MapEntity,
    others: Vec<MapEntity>,
    /// The center of a selection of several objects.
    pivot: Option<Vec3>,
    start: Vec3,
    offset: Vec3,
    mode: usize,
    axis: usize,
    cursor: Vec2,
    value: f32,
}

#[derive(Component)]
struct EditorUi;
#[derive(Component)]
struct TitlebarDragRegion;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum SidebarTab {
    #[default]
    Scene,
    Assets,
    World,
    /// A plugin's own tab: its world sections (`View::plugin_tab`).
    Plugin,
}

#[derive(Component)]
struct SharedText;
#[derive(Component)]
struct PendingIcon(ds::Icon);

/// A [`PendingIcon`] set within a line of text, in the text's color.
#[derive(Component)]
struct InlineIcon(Color);
#[derive(Component)]
struct AccessibleLabel(String);

#[derive(Component)]
struct MapDraw(Option<String>);

#[derive(Component)]
struct LinkedDraw {
    /// The entity drawn; for a copy inside a block, its own lowered ID.
    id: String,
    asset: PathBuf,
    loaded: bool,
}

#[derive(Default, Reflect, GizmoConfigGroup)]
struct TransformGizmos;

#[derive(Component, Clone)]
enum Action {
    /// Run a plugin tool with its default settings: plugin, tool.
    Plugin(String, String),
    /// Open or close the subtools under a plugin's toolbar button.
    PluginFlyout(String, String),
    /// Set a value of an entity's kind from a plugin section: entity, path, value.
    PluginBind(String, String, serde_json::Value),
    /// Pick a plugin's tool as the active tool, used in the viewport.
    PluginPick(String, String),
    /// A button of the Inspector's Run section.
    Run(runs::Op),
    Settings(settings::Do),
    New,
    Open,
    Save,
    Export,
    Snap,
    EnableGridSnap,
    SetShading(Shading),
    Tab(SidebarTab),
    /// Open a plugin's own sidebar tab.
    PluginTab(String),
    AddAtmosphere(Planet),
    RemoveAtmosphere,
    AddSun,
    /// Flip a flag of described UI: its owner and name.
    UiFlag(String, String),
    ToggleOutline(String),
    SelectGroup(String),
    Add,
    Select(String),
    Review(u64, bool),
    Preview(u64),
    EditInModeler,
    LinkSource,
    ObjectTool(ObjectTool),
    SetEntityChoice(EntityChoice),
    SetLightType(LightType),
    AssignModel,
    Follow(String),
    Suggest(String, bool),
    Revoke(String),
    Invite(bool),
    LoadDefinitions,
    /// Opens one of the editor's tool flyouts, or closes it when open.
    Flyout(String),
    ResetFace,
    Grid,
    ResetCamera,
    CameraMode(CameraMode),
    Presence,
    MoreParticipants,
    ToggleObject(String),
    PlaceAsset(PathBuf),
}

#[derive(Clone, Copy)]
enum AddKind {
    Brush,
    Light(LightType),
    Entity,
}

pub fn run(workspace: SharedWorkspace, network: Option<mapper_network::Collaboration>) {
    let theme = Theme::shared();
    let background = theme.bg;
    let mut app = App::new();
    if let Some(network) = network {
        app.insert_resource(Network(network));
    }
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Mapper".into(),
                    fullsize_content_view: cfg!(target_os = "macos"),
                    titlebar_transparent: cfg!(target_os = "macos"),
                    titlebar_show_title: !cfg!(target_os = "macos"),
                    resolution: (1352, 860).into(),
                    resize_constraints: WindowResizeConstraints {
                        min_width: 960.,
                        min_height: 560.,
                        ..default()
                    },
                    ..default()
                }),
                ..default()
            })
            .set(AssetPlugin {
                file_path: "/".into(),
                meta_check: AssetMetaCheck::Never,
                unapproved_path_mode: UnapprovedPathMode::Forbid,
                ..default()
            }),
    )
    .add_plugins(ds::SlopkitPlugin)
    .add_plugins(mapper_terrain::MapperTerrainPlugin)
    .insert_gizmo_config(
        TransformGizmos,
        bevy::gizmos::config::GizmoConfig {
            depth_bias: -1.,
            ..default()
        },
    )
    .insert_resource(ClearColor(background))
    .insert_resource(theme)
    .insert_resource(Session(workspace))
    .init_resource::<dialogs::Asking>()
    .init_resource::<prefs::Prefs>()
    .insert_resource(View {
        snap: true,
        show_grid: true,
        show_presence: true,
        ..default()
    })
    .add_systems(Startup, setup)
    .add_systems(Update, (materials::watch, plugins_changed, prefs::watch))
    .add_systems(Update, (selection::modifiers, selection::outlines))
    .add_systems(
        Update,
        (
            settings::escape,
            ui_events::events,
            dialogs::ask.after(ui_events::events),
            // Places are filled the frame the window is built.
            described::redescribe
                .after(ui_events::events)
                .after(rebuild_ui),
            plugin_view::tips,
            plugin_view::icons,
            linked_lod::range_linked_meshes,
        ),
    )
    .add_systems(
        Update,
        (
            sync_world,
            preview_sun,
            tooltips,
            history_shortcuts,
            drag_titlebar,
            watch_modeler,
            reload_shared_assets,
            camera,
            sync_presence,
            place_drag,
            rebuild_scene,
            draw_guides,
            rebuild_ui,
            attach_shared_assets,
            update_brush_dimensions,
        )
            .chain(),
    )
    .run();
}

/// The extended macOS title bar is draggable outside interactive header controls.
fn drag_titlebar(
    mouse: Res<ButtonInput<MouseButton>>,
    regions: Query<&Hovered, With<TitlebarDragRegion>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    if !cfg!(target_os = "macos")
        || !mouse.just_pressed(MouseButton::Left)
        || !regions.iter().any(|item| item.0)
    {
        return;
    }
    let Ok(mut window) = windows.single_mut() else {
        return;
    };
    let Some(cursor) = window.cursor_position() else {
        return;
    };
    if cursor.y < HEADER && cursor.x >= 82. {
        window.start_drag_move();
    }
}

fn courtyard_camera() -> Transform {
    Transform::from_xyz(-14., 11., 15.).looking_at(Vec3::new(-1., 0.8, -1.), Vec3::Y)
}

fn courtyard_orthographic_projection() -> OrthographicProjection {
    OrthographicProjection {
        // Orthographic editor navigation can move the camera through the map.
        // Include both sides of its origin instead of cutting away the scene
        // at Bevy's default 3D near plane (zero).
        near: -1000.,
        scaling_mode: bevy::camera::ScalingMode::FixedVertical {
            viewport_height: 18.,
        },
        ..OrthographicProjection::default_3d()
    }
}

/// Lights belonging to the editor's stable studio rig, never the map.
#[derive(Component)]
struct LightDraw;

#[derive(Component)]
struct StudioLight {
    illuminance: f32,
}

#[derive(Debug, Clone, Copy)]
struct LightingProfile {
    studio: bool,
    authored: bool,
    ambient: f32,
}
fn lighting_profile(shading: Shading) -> LightingProfile {
    match shading {
        Shading::Shaded => LightingProfile {
            studio: true,
            authored: false,
            ambient: 150.,
        },
        Shading::Lit => LightingProfile {
            studio: false,
            authored: true,
            ambient: 3.,
        },
        Shading::Fullbright | Shading::Wireframe => LightingProfile {
            studio: false,
            authored: false,
            ambient: 0.,
        },
    }
}

#[derive(Resource)]
struct MapperIcon(Handle<Image>);

fn setup(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let icon = Image::from_buffer(
        include_bytes!("../../../assets/mapper-map.png"),
        ImageType::Extension("png"),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::linear(),
        RenderAssetUsages::default(),
    );
    if let Ok(icon) = icon {
        commands.insert_resource(MapperIcon(images.add(icon)));
    }

    commands.spawn((
        Camera3d::default(),
        bevy::camera::Hdr,
        bevy::render::view::Tonemapping::SomewhatBoringDisplayTransform,
        bevy::render::view::ColorGrading {
            global: bevy::render::view::ColorGradingGlobal {
                post_saturation: 1.12,
                ..default()
            },
            midtones: bevy::render::view::ColorGradingSection {
                contrast: 1.10,
                ..default()
            },
            ..default()
        },
        CameraMode::default().projection(),
        courtyard_camera(),
    ));
    commands.spawn((
        StudioLight {
            illuminance: 8_500.,
        },
        DirectionalLight {
            illuminance: 8_500.,
            ..default()
        },
        Transform::from_xyz(-4., 10., 6.).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    commands.spawn((
        StudioLight {
            illuminance: 1_500.,
        },
        DirectionalLight {
            illuminance: 1_500.,
            ..default()
        },
        Transform::from_xyz(6., 4., -5.).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    // Match the muted, open-air viewport rather than the dark UI surface.
    commands.insert_resource(GlobalAmbientLight {
        color: Color::WHITE,
        brightness: 150.,
        ..default()
    });
}

fn column() -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        ..default()
    }
}

fn attach_shared_assets(
    mut commands: Commands,
    mut icons: ResMut<ds::Icons>,
    mut images: ResMut<Assets<Image>>,
    pending: Query<(Entity, &PendingIcon, Option<&InlineIcon>)>,
    mut fonts: Query<&mut TextFont, Added<SharedText>>,
    mut labels: Query<(&AccessibleLabel, &mut AccessibilityNode), Changed<AccessibleLabel>>,
) {
    for (entity, icon, inline) in &pending {
        let (size, tint) = inline.map_or((16., ds::DIM), |inline| (11., inline.0));
        commands
            .entity(entity)
            .insert(ds::icon(&mut icons, &mut images, icon.0, size, tint))
            .remove::<PendingIcon>();
    }
    for (label, mut node) in &mut labels {
        node.set_label(label.0.clone());
    }
    let font = ds::face(ds::Face::Regular);
    for mut text in &mut fonts {
        text.font = font.clone().into();
    }
}

/// When the project's plugins change (opened elsewhere, turned on or off),
/// the map and the tools are drawn again with the new ones.
fn plugins_changed(mut view: ResMut<View>, mut seen: Local<u64>) {
    let current = mapper::plugin::registry::changes();
    if current == *seen {
        return;
    }
    *seen = current;
    view.scene_revision = None;
    view.ui_generation = None;
}

fn reload_shared_assets(
    network: Option<Res<Network>>,
    session: Res<Session>,
    assets: Res<AssetServer>,
    mut view: ResMut<View>,
    mut generation: Local<u64>,
) {
    let Some(network) = network else { return };
    let current = network.0.asset_generation();
    if current == *generation {
        return;
    }
    *generation = current;
    view.scene_revision = None;
    let Ok(workspace) = session.0.lock() else {
        return;
    };
    let Ok(root) = workspace.root() else { return };
    for path in network.0.changed_assets() {
        if let Some(asset) = asset_path(Some(root), &path) {
            assets.reload(asset);
        }
    }
}

fn watch_modeler(mut view: ResMut<View>, assets: Res<AssetServer>) {
    let Some((root, bridge)) = &view.bridge else {
        return;
    };
    let Ok(bridge) = bridge.lock() else { return };
    let events = bridge.poll();
    let root = root.clone();
    drop(bridge);
    for event in events {
        match event {
            BridgeEvent::Opened => view.status = "Editing linked source in Modeler".into(),
            BridgeEvent::Exporting => view.status = "Updating linked asset…".into(),
            BridgeEvent::Reload(path) => {
                if let Some(asset) = asset_path(Some(&root), &path) {
                    assets.reload(asset);
                    view.status = "All linked instances refreshed".into();
                }
            }
            BridgeEvent::Error(error) => view.status = error,
            BridgeEvent::Closed => {
                view.bridge = None;
            }
        }
        view.ui_generation = None;
    }
}

#[cfg(test)]
mod tests;
