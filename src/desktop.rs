use crate::bridge::{Bridge, BridgeEvent};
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
    picking::events::{PointerDragDrop, PointerDragEnter, PointerDragLeave},
    picking::hover::Hovered,
    picking::mesh_picking::ray_cast::{MeshRayCast, MeshRayCastSettings, RayCastVisibility},
    prelude::*,
    text::{EditableText, FontSize},
    ui_widgets::{Activate, Button},
    window::{PrimaryWindow, WindowResizeConstraints},
};
use bevy::{
    curve::{FunctionCurve, Interval},
    light::{
        Atmosphere, AtmosphereEnvironmentMapLight,
        atmosphere::{Falloff, PhaseFunction, ScatteringMedium, ScatteringTerm},
    },
    pbr::{AtmosphereMode, AtmosphereSettings},
    ui_widgets::{SliderValue, ValueChange, popover::Popover},
};
use mapper::{
    BrushOperation, ColliderShape, Command, Entity as MapEntity, EntityKind, LightType, Planet,
    SkyRendering,
    geometry::{EvaluatedMesh, evaluate},
    workspace::{EditBase, SharedWorkspace},
};
use slopkit as ds;
use std::{
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

const OUTLINE: f32 = 236.;
const INSPECTOR: f32 = 284.;
const HEADER: f32 = 48.;

#[derive(Resource)]
struct Session(SharedWorkspace);

#[derive(Resource)]
struct Network(crate::network::Collaboration);

#[derive(Resource)]
struct Theme {
    bg: Color,
    field: Color,
    panel: Color,
    fg: Color,
    dim: Color,
    accent: Color,
    gap: f32,
    row: f32,
}

impl Theme {
    fn shared() -> Self {
        Self {
            bg: ds::BG,
            field: ds::FIELD,
            panel: ds::PANEL,
            fg: ds::FG,
            dim: ds::DIM,
            accent: ds::ACCENT,
            gap: ds::GAP,
            row: ds::ROW_H,
        }
    }
}

mod cuts;
mod dialog;
mod materials;
mod plugin_icon;
mod plugin_ui;
mod plugins;
mod runs;
mod selection;
mod settings;

#[derive(Default, Resource)]
struct View {
    /// Outline lines folded away: "g:" a group, "e:" a brush with cuts.
    collapsed: std::collections::BTreeSet<String>,
    /// How far the sidebar is scrolled, kept across panel rebuilds.
    sidebar_scroll: f32,
    /// How far the Inspector is scrolled, kept across panel rebuilds.
    inspector_scroll: f32,
    /// The World tab's Location group is open.
    locating: bool,
    selected: Option<String>,
    /// The rest of a multi-selection, and the primary it belongs to.
    also: (Option<String>, std::collections::BTreeSet<String>),
    hovered: Option<String>,
    clipboard: Vec<MapEntity>,
    additive: bool,
    single: bool,
    ui_generation: Option<u64>,
    visibility_updates: Vec<String>,
    /// The material library as last seen; a change redraws the map.
    library: u64,
    scene_revision: Option<(u64, u64, Shading, Option<PathBuf>, Option<u64>)>,
    status: String,
    snap: bool,
    shading: Shading,
    tab: SidebarTab,
    proposal: Option<u64>,
    drag: Option<Drag>,
    bridge: Option<(PathBuf, Mutex<Bridge>)>,
    tool: ObjectTool,
    entity_choice: EntityChoice,
    light_type: LightType,
    brush: Option<BrushDraft>,
    pending_entity: Option<MapEntity>,
    participants: Vec<crate::network::Participant>,
    follow: Option<String>,
    menu: Option<DesktopMenu>,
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
    /// The plugin mode chosen, if any.
    plugin_mode: Option<(String, String)>,
    /// The tool of the plugin mode used in the viewport.
    plugin_active: Option<(String, String)>,
    /// Where a press in a plugin mode began.
    plugin_press: Option<Vec3>,
    /// Settings people changed in plugin sections, by (plugin, tool).
    plugin_args:
        std::collections::BTreeMap<(String, String), serde_json::Map<String, serde_json::Value>>,
    /// Settings being edited in the Inspector's Run section.
    runs: runs::State,
}

#[derive(Clone, Copy, PartialEq)]
enum DesktopMenu {
    Face,
    Material,
    File,
    View,
    Settings,
    Mode,
    Snap,
    Shading,
    BrushShape,
    EntityType,
    LightType,
    Atmosphere,
    SkyRendering,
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

#[derive(Component)]
struct BrushDimensionsLabel;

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
struct EntityField {
    component: String,
    field: String,
    ty: String,
    draft: bool,
}

#[derive(Component)]
struct EditorUi;
#[derive(Component)]
struct SceneRow(String);

#[derive(Component)]
struct SceneRowName(String);

#[derive(Component)]
struct SceneVisibilityIcon(String);

#[derive(Component)]
struct ProjectTitle;
#[derive(Component)]
struct TitlebarDragRegion;

/// The scrolling Inspector panel.
#[derive(Component)]
struct InspectorPanel;

#[derive(Component, Default)]
struct SelectionInspector {
    rendered: Option<Option<String>>,
}

#[derive(Component)]
struct AssetSearch;

#[derive(Clone, Copy, Default, PartialEq)]
enum SidebarTab {
    #[default]
    Scene,
    Assets,
    World,
}

#[derive(Component)]
struct NumericField {
    property: AxisProperty,
    axis: usize,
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

#[derive(Default)]
struct ViewportGeometry {
    document: Option<(u64, Shading, Option<PathBuf>, u64)>,
    inputs: Vec<MapEntity>,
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

#[derive(Default, Reflect, GizmoConfigGroup)]
struct TransformGizmos;

#[derive(Component, Clone)]
enum Action {
    /// Add or drop a solid from the selected cut's targets.
    CutTarget(String),
    /// Run a plugin tool with its default settings: plugin, tool.
    Plugin(String, String),
    /// Open or close the subtools under a plugin's toolbar button.
    PluginFlyout(String, String),
    /// Set a value of an entity's kind from a plugin section: entity, path, value.
    PluginBind(String, String, serde_json::Value),
    /// Choose a plugin's edit mode (plugin, mode), or the core tools.
    PluginMode(Option<(String, String)>),
    /// Pick a tool of the plugin mode to use in the viewport.
    PluginPick(String, String),
    /// A button of the Inspector's Run section.
    Run(runs::Op),
    /// Set a plugin tool's setting: plugin, tool, setting, value.
    PluginSet(String, String, String, serde_json::Value),
    Settings(settings::Do),
    New,
    Open,
    Save,
    Export,
    Snap,
    EnableGridSnap,
    SetShading(Shading),
    Tab(SidebarTab),
    AddAtmosphere(Planet),
    RemoveAtmosphere,
    AddSun,
    ToggleLocation,
    ToggleOutline(String),
    SelectGroup(String),
    SetSkyRendering(SkyRendering),
    Add,
    Select(String),
    Review(u64, bool),
    Preview(u64),
    Adjust(AxisProperty, usize, f32),
    EditInModeler,
    LinkSource,
    ObjectTool(ObjectTool),
    SetEntityChoice(EntityChoice),
    SetLightType(LightType),
    AssignModel,
    SetBrushOperation(BrushOperation),
    Follow(String),
    Suggest(String, bool),
    Revoke(String),
    Invite(bool),
    LoadDefinitions,
    Menu(DesktopMenu),
    SetFace(Option<mapper::Face>),
    SetMaterial(Option<String>),
    ResetFace,
    Grid,
    ResetCamera,
    CameraMode(CameraMode),
    Presence,
    MoreParticipants,
    ToggleObject(String),
    PlaceAsset(PathBuf),
    ToggleField {
        component: String,
        field: String,
        draft: bool,
        value: bool,
    },
}

#[derive(Clone, Copy)]
enum AxisProperty {
    Position,
    Rotation,
    Scale,
    Size,
    Light,
}

#[derive(Clone, Copy)]
enum AddKind {
    Brush,
    Light(LightType),
    Entity,
}

pub fn run(workspace: SharedWorkspace, network: Option<crate::network::Collaboration>) {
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
    .insert_resource(View {
        snap: true,
        show_grid: true,
        show_presence: true,
        ..default()
    })
    .add_systems(Startup, setup)
    .add_systems(Update, (materials::commit, materials::watch))
    .add_systems(Update, (selection::modifiers, selection::outlines))
    .add_systems(Update, (scroll_sidebar, scroll_inspector))
    .add_systems(
        Update,
        (
            settings::name_input,
            settings::escape,
            plugin_icon::load,
            plugins::commit_field,
            runs::commit_field,
            plugins::commit_bound,
        ),
    )
    .add_systems(
        Update,
        (
            commit_entity_field,
            commit_numeric_field,
            asset_search_input,
            commit_world_field,
            sync_world,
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
            refresh_selection,
            refresh_visibility,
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
        include_bytes!("../assets/mapper-map.png"),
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

/// [`text`] with the Mac key symbols the fonts lack drawn as icons.
fn shortcut_text(parent: &mut ChildSpawnerCommands, content: &str, size: f32, color: Color) {
    let key = |c: char| match c {
        '⌘' => Some(ds::Icon::Command),
        '⇧' => Some(ds::Icon::Shift),
        _ => None,
    };
    parent
        .spawn(Node {
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|line| {
            let mut run = String::new();
            for c in content.chars() {
                let Some(icon) = key(c) else {
                    // Spaces beside an icon would otherwise be trimmed away.
                    run.push(if c == ' ' { '\u{a0}' } else { c });
                    continue;
                };
                if !run.is_empty() {
                    text(line, std::mem::take(&mut run), size, color);
                }
                line.spawn((PendingIcon(icon), InlineIcon(color)));
            }
            if !run.is_empty() {
                text(line, run, size, color);
            }
        });
}

fn text(parent: &mut ChildSpawnerCommands, content: impl Into<String>, size: f32, color: Color) {
    parent.spawn((
        Text::new(content),
        SharedText,
        ds::Ink::Main,
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
    ));
}

/// A floating vertical menu in the viewport's tool column.
fn tool_menu() -> impl Bundle {
    (
        Node {
            min_width: px(40),
            row_gap: px(2),
            padding: UiRect::all(px(4)),
            border_radius: BorderRadius::all(px(ds::OVERLAY_RADIUS)),
            ..column()
        },
        BackgroundColor(ds::OVERLAY),
        ds::overlay_shadow(),
    )
}

/// The options strip under the tools: one icon per setting, each opening a
/// menu to its right. Transform has no settings, so it has no strip.
fn tool_options(
    column: &mut ChildSpawnerCommands,
    theme: &Theme,
    view: &View,
    definitions: Option<&mapper::definitions::Definitions>,
) {
    let entry = |label: &str, icon, action, selected| MenuEntry {
        selected,
        icon: Some(icon),
        ..MenuEntry::new(label, action)
    };
    match view.tool {
        ObjectTool::Transform | ObjectTool::Plugin => {}
        ObjectTool::Brush => {
            column.spawn(tool_menu()).with_children(|strip| {
                let boxes = Action::ObjectTool(ObjectTool::Brush);
                let mut shapes = vec![entry("Box", ds::Icon::Cube, boxes.clone(), true)];
                // Only box brushes exist so far.
                shapes.extend(
                    [
                        ("Cylinder", ds::Icon::Cylinder),
                        ("Wedge", ds::Icon::Wedge),
                        ("Sphere", ds::Icon::Sphere),
                    ]
                    .map(|(label, icon)| MenuEntry {
                        disabled: true,
                        ..entry(label, icon, boxes.clone(), false)
                    }),
                );
                dropdown(
                    strip,
                    theme,
                    view,
                    DesktopMenu::BrushShape,
                    "Shape",
                    false,
                    shapes,
                );
            });
        }
        ObjectTool::Entity => {
            column.spawn(tool_menu()).with_children(|strip| {
                let entity = view.entity_choice == EntityChoice::Entity;
                let action = Action::SetEntityChoice(EntityChoice::Entity);
                strip_button(strip, "Entity", ds::Icon::Diamond, action, entity);

                let types = [
                    ("Point", ds::Icon::Light, LightType::Point),
                    ("Spot", ds::Icon::Cone, LightType::Spot),
                    ("Directional", ds::Icon::Sun, LightType::Directional),
                    ("Rect", ds::Icon::Square, LightType::Rect),
                ]
                .map(|(label, icon, value)| {
                    let selected = view.light_type == value;
                    entry(label, icon, Action::SetLightType(value), selected)
                });
                let light = view.entity_choice == EntityChoice::Light;
                let menu = DesktopMenu::LightType;
                dropdown(strip, theme, view, menu, "Light", light, types.into());

                // Types from loaded project definitions get their own menu.
                let templates: Vec<_> = definitions
                    .iter()
                    .flat_map(|d| &d.templates)
                    .map(|t| {
                        let value = EntityChoice::Template(t.id.clone());
                        let selected = view.entity_choice == value;
                        let action = Action::SetEntityChoice(value);
                        entry(&t.label, ds::Icon::Part, action, selected)
                    })
                    .collect();
                if !templates.is_empty() {
                    let chosen = templates.iter().any(|t| t.selected);
                    let menu = DesktopMenu::EntityType;
                    dropdown(strip, theme, view, menu, "Type", chosen, templates);
                }
            });
        }
    }
}

/// The name shown beside a tool button after a short hover.
#[derive(Component)]
struct Tooltip {
    label: String,
    hovered_for: f32,
    popup: Option<Entity>,
}

impl Tooltip {
    fn new(label: String) -> Self {
        Self {
            label,
            hovered_for: 0.,
            popup: None,
        }
    }
}

fn tooltips(
    mut commands: Commands,
    time: Res<Time>,
    view: Res<View>,
    mut buttons: Query<(Entity, &Hovered, &mut Tooltip)>,
) {
    for (button, hovered, mut tooltip) in &mut buttons {
        if !hovered.0 || view.menu.is_some() {
            tooltip.hovered_for = 0.;
            if let Some(popup) = tooltip.popup.take() {
                commands.entity(popup).despawn();
            }
            continue;
        }
        tooltip.hovered_for += time.delta_secs();
        if tooltip.popup.is_some() || tooltip.hovered_for < 0.4 {
            continue;
        }
        let popup = commands
            .spawn((
                ChildOf(button),
                Node {
                    position_type: PositionType::Absolute,
                    left: px(42),
                    top: px(4),
                    padding: UiRect::axes(px(8), px(4)),
                    border: UiRect::all(px(1)),
                    border_radius: BorderRadius::all(px(6)),
                    ..default()
                },
                BackgroundColor(ds::RAISE),
                BorderColor::all(ds::FIELD),
                GlobalZIndex(11),
                Pickable::IGNORE,
            ))
            .with_children(|popup| {
                text(popup, tooltip.label.clone(), 12., ds::FG);
            })
            .id();
        tooltip.popup = Some(popup);
    }
}

fn strip_button(
    parent: &mut ChildSpawnerCommands,
    label: impl Into<String>,
    icon: ds::Icon,
    action: Action,
    on: bool,
) {
    let kind = ds::Kind::IconButton;
    let label = label.into();
    parent
        .spawn((
            Button,
            action,
            ds::piece(kind),
            Tooltip::new(label.clone()),
            AccessibleLabel(label),
        ))
        .insert((
            ds::Ui::new(kind).on(on),
            Node {
                width: px(32),
                height: px(32),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border_radius: BorderRadius::all(px(ds::RADIUS)),
                ..default()
            },
        ))
        .observe(activate)
        .with_children(|row| {
            row.spawn((PendingIcon(icon), ds::Ink::Icon));
        });
}

fn dropdown(
    strip: &mut ChildSpawnerCommands,
    theme: &Theme,
    view: &View,
    menu: DesktopMenu,
    name: &str,
    on: bool,
    choices: Vec<MenuEntry>,
) {
    let open = view.menu == Some(menu);
    let Some(current) = choices.iter().find(|c| c.selected).or(choices.first()) else {
        return;
    };
    let icon = current.icon.unwrap_or(ds::Icon::Part);
    let label = format!("{name}: {}", current.label);
    strip.spawn(Node::default()).with_children(|anchor| {
        strip_button(anchor, label, icon, Action::Menu(menu), on || open);
        // A corner caret marks the menu without taking any space.
        anchor
            .spawn((
                Node {
                    position_type: PositionType::Absolute,
                    right: px(0),
                    bottom: px(0),
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|corner| {
                corner.spawn((PendingIcon(ds::Icon::Corner), Pickable::IGNORE));
            });
        if open {
            menu_popup(anchor, theme, choices, px(0), px(32. + 10.), 156.);
        }
    });
}

fn button(
    parent: &mut ChildSpawnerCommands,
    _theme: &Theme,
    label: impl Into<String>,
    action: Action,
    active: bool,
) {
    let (kind, icon) = match &action {
        Action::Select(_) => (ds::Kind::Row, Some(ds::Icon::Part)),
        Action::Tab(_) => (ds::Kind::Tab, None),
        Action::RemoveAtmosphere => (ds::Kind::IconButton, Some(ds::Icon::X)),
        Action::AddSun => (ds::Kind::Button, Some(ds::Icon::Sun)),
        Action::ToggleLocation => (
            ds::Kind::Button,
            Some(if active {
                ds::Icon::Chevron
            } else {
                ds::Icon::ChevronRight
            }),
        ),
        Action::Menu(DesktopMenu::Atmosphere) => (ds::Kind::Button, Some(ds::Icon::Plus)),
        Action::Menu(DesktopMenu::Face | DesktopMenu::Material) | Action::ResetFace => {
            (ds::Kind::Button, None)
        }
        Action::Menu(_) => (ds::Kind::ViewportChip, None),
        Action::ObjectTool(ObjectTool::Transform) => (ds::Kind::IconButton, Some(ds::Icon::Move)),
        Action::ObjectTool(ObjectTool::Brush) => (ds::Kind::IconButton, Some(ds::Icon::Cube)),
        Action::ObjectTool(ObjectTool::Entity) => {
            (ds::Kind::IconButton, Some(ds::Icon::CirclePlus))
        }
        Action::Snap => (ds::Kind::IconButton, Some(ds::Icon::Magnet)),
        // A choice: the current one is filled.
        Action::SetBrushOperation(_) => (ds::Kind::IconButton, None),
        Action::Grid => (ds::Kind::ViewportChip, Some(ds::Icon::Grid)),
        Action::Open => (ds::Kind::Button, Some(ds::Icon::FolderOpen)),
        Action::EditInModeler | Action::LinkSource => {
            (ds::Kind::IconButton, Some(ds::Icon::Pencil))
        }
        Action::ToggleObject(_) => (
            ds::Kind::IconButton,
            Some(if active {
                ds::Icon::Eye
            } else {
                ds::Icon::Hide
            }),
        ),
        _ => (ds::Kind::Button, None),
    };
    let label = label.into();
    let tool = matches!(&action, Action::ObjectTool(_));
    let choice = matches!(
        &action,
        Action::SetBrushOperation(_) | Action::SetSkyRendering(_)
    );
    let icon_only = matches!(
        &action,
        Action::ObjectTool(_)
            | Action::ToggleObject(_)
            | Action::RemoveAtmosphere
            | Action::Snap
            | Action::EditInModeler
            | Action::LinkSource
    );
    let chevron = match &action {
        Action::Menu(_) => Some(ds::Icon::Chevron),
        _ => None,
    };
    let mut piece = parent.spawn((
        Button,
        action,
        ds::piece(kind),
        AccessibleLabel(label.clone()),
    ));
    piece.insert(ds::Ui::new(kind).on(active));
    if tool {
        piece.insert(Tooltip::new(label.clone()));
    }
    if icon_only {
        piece.insert(Node {
            width: px(32),
            height: px(32),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border_radius: BorderRadius::all(px(ds::RADIUS)),
            ..default()
        });
    }
    if choice {
        piece.insert(Node {
            height: px(ds::ROW_H),
            padding: UiRect::horizontal(px(10)),
            align_items: AlignItems::Center,
            border_radius: BorderRadius::all(px(ds::RADIUS)),
            ..default()
        });
    }
    piece.observe(activate).with_children(|row| {
        if let Some(icon) = icon {
            row.spawn((PendingIcon(icon), ds::Ink::Icon));
        }
        if !icon_only {
            text(row, label, 13., ds::FG);
        }
        if let Some(chevron) = chevron {
            row.spawn((PendingIcon(chevron), ds::Ink::Icon));
        }
    });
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

fn rebuild_ui(
    mut commands: Commands,
    existing: Query<Entity, With<EditorUi>>,
    sidebars: Query<Entity, With<Sidebar>>,
    mut sidebar_key: Local<Option<SidebarKey>>,
    session: Res<Session>,
    theme: Res<Theme>,
    icon: Option<Res<MapperIcon>>,
    network: Option<Res<Network>>,
    mut view: ResMut<View>,
) {
    let Ok(workspace) = session.0.lock() else {
        return;
    };
    if view.ui_generation == Some(workspace.generation) {
        return;
    }
    view.ui_generation = Some(workspace.generation);
    view.plugin_tools = plugins::enabled(&workspace);
    // A mode whose plugin is gone (disabled, or another project) ends.
    if view.plugin_mode.is_some() && plugins::mode_name(&view).is_none() {
        view.plugin_mode = None;
        view.plugin_active = None;
        view.tool = ObjectTool::Transform;
    }
    // Keep the sidebar when nothing it shows changed; it is the costly part.
    let key = SidebarKey::of(&view, workspace.generation);
    let kept_sidebar = sidebars
        .single()
        .ok()
        // The Assets tab lists files on disk, which change behind our back.
        .filter(|_| key.tab != SidebarTab::Assets && sidebar_key.as_ref() == Some(&key));
    *sidebar_key = Some(key);
    if let Some(sidebar) = kept_sidebar {
        commands.entity(sidebar).remove::<ChildOf>();
    }
    for entity in &existing {
        commands.entity(entity).despawn();
    }
    let project = &workspace.editor.project;
    let proposals = workspace.proposals();
    commands
        .spawn((
            EditorUi,
            TabGroup::new(0),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                ..column()
            },
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    min_height: px(HEADER),
                    padding: UiRect {
                        left: px(if cfg!(target_os = "macos") { 82. } else { 14. }),
                        right: px(14),
                        top: px(8),
                        bottom: px(8),
                    },
                    align_items: AlignItems::Center,
                    column_gap: px(theme.gap),
                    ..default()
                },
                BackgroundColor(ds::BG),
            ))
            .with_children(|top| {
                if let Some(icon) = &icon {
                    top.spawn((
                        Node {
                            width: px(32.),
                            height: px(32.),
                            flex_shrink: 0.,
                            ..default()
                        },
                        ImageNode::new(icon.0.clone()),
                        Pickable::IGNORE,
                    ));
                }
                text(top, "Mapper", 16., theme.fg);
                for (label, menu) in [
                    ("File", DesktopMenu::File),
                    ("View", DesktopMenu::View),
                    ("Settings", DesktopMenu::Settings),
                ] {
                    title_menu(top, &theme, &view, label, menu);
                }
                top.spawn(ds::divider(true));
                // The project this map belongs to, when it has a name.
                if let Some(name) = workspace
                    .root()
                    .ok()
                    .and_then(|folder| mapper::plugin::project(folder).ok())
                    .map(|(_, settings)| settings.name)
                    .filter(|name| !name.is_empty())
                {
                    text(top, format!("{name} ›"), 13., theme.dim);
                }
                top.spawn((
                    ProjectTitle,
                    SharedText,
                    Text::new(project_title(&workspace)),
                    TextFont {
                        font_size: FontSize::Px(14.),
                        ..default()
                    },
                    TextColor(theme.fg),
                ));
                if let Some(filename) = workspace.path.as_deref().and_then(Path::file_name) {
                    text(
                        top,
                        format!("/ {}", filename.to_string_lossy()),
                        13.,
                        theme.dim,
                    );
                }
                top.spawn((
                    Node {
                        flex_grow: 1.,
                        align_self: AlignSelf::Stretch,
                        ..default()
                    },
                    BackgroundColor(Color::NONE),
                    Pickable::default(),
                    Hovered::default(),
                    TitlebarDragRegion,
                ));
                if view.show_presence {
                    for participant in
                        view.participants
                            .iter()
                            .take(if view.show_all_participants {
                                usize::MAX
                            } else {
                                3
                            })
                    {
                        let initials: String = participant
                            .name
                            .split_whitespace()
                            .take(2)
                            .filter_map(|word| word.chars().next())
                            .collect();
                        let palette = [
                            Color::srgb(0.36, 0.43, 0.67),
                            Color::srgb(0.48, 0.37, 0.56),
                            Color::srgb(0.30, 0.52, 0.46),
                            Color::srgb(0.62, 0.43, 0.33),
                            Color::srgb(0.43, 0.45, 0.32),
                        ];
                        let seed = participant
                            .id
                            .bytes()
                            .fold(0_u32, |n, b| n.wrapping_mul(31).wrapping_add(u32::from(b)));
                        top.spawn((
                            Button,
                            Hovered::default(),
                            Action::Follow(participant.id.clone()),
                            Node {
                                min_width: px(30),
                                min_height: px(30),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                border_radius: BorderRadius::all(px(6)),
                                ..default()
                            },
                            BackgroundColor(palette[seed as usize % palette.len()]),
                        ))
                        .observe(activate)
                        .with_children(|avatar| {
                            text(avatar, initials.to_uppercase(), 12., theme.fg)
                        });
                    }
                    if view.participants.len() > 3 {
                        button(
                            top,
                            &theme,
                            &format!("+{}", view.participants.len() - 3),
                            Action::MoreParticipants,
                            view.show_all_participants,
                        );
                    }
                }
            });
            root.spawn(Node {
                flex_grow: 1.,
                min_height: px(0),
                ..default()
            })
            .with_children(|workbench| {
                match kept_sidebar {
                    Some(sidebar) => {
                        let at = workbench.target_entity();
                        workbench.commands().entity(sidebar).insert(ChildOf(at));
                    }
                    None => spawn_sidebar(workbench, &theme, &view, project, workspace.root().ok()),
                }
                workbench
                    .spawn((
                        Node {
                            flex_grow: 1.,
                            padding: UiRect {
                                left: px(OUTLINE + 24.),
                                right: px(INSPECTOR + 24.),
                                top: px(12),
                                ..default()
                            },
                            row_gap: px(theme.gap),
                            flex_direction: FlexDirection::Column,
                            align_items: AlignItems::Start,
                            ..default()
                        },
                        Pickable::IGNORE,
                    ))
                    .with_children(|viewport| {
                        viewport
                            .spawn(ds::viewport_group(Node {
                                align_self: AlignSelf::Center,
                                padding: UiRect::all(px(3)),
                                ..default()
                            }))
                            .with_children(|toolbar| {
                                title_menu(
                                    toolbar,
                                    &theme,
                                    &view,
                                    &plugins::mode_name(&view).unwrap_or_else(|| "Object".into()),
                                    DesktopMenu::Mode,
                                );
                                toolbar.spawn(ds::divider(true));
                                toolbar
                                    .spawn((
                                        Node {
                                            align_items: AlignItems::Center,
                                            border_radius: BorderRadius::all(px(ds::RADIUS)),
                                            ..default()
                                        },
                                        BackgroundColor(
                                            if view.snap || view.menu == Some(DesktopMenu::Snap) {
                                                ds::toggle_fill(false)
                                            } else {
                                                Color::NONE
                                            },
                                        ),
                                    ))
                                    .with_children(|snap| {
                                        button(
                                            snap,
                                            &theme,
                                            "Snap to grid",
                                            Action::Snap,
                                            view.snap,
                                        );
                                        title_menu(
                                            snap,
                                            &theme,
                                            &view,
                                            "Snap settings",
                                            DesktopMenu::Snap,
                                        );
                                    });
                                toolbar.spawn(ds::divider(true));
                                title_menu(toolbar, &theme, &view, "Shading", DesktopMenu::Shading);
                            });
                        viewport
                            .spawn((
                                Node {
                                    position_type: PositionType::Absolute,
                                    left: px(OUTLINE + 24.),
                                    top: px(12),
                                    row_gap: px(ds::GAP),
                                    align_items: AlignItems::Start,
                                    ..column()
                                },
                                Pickable::IGNORE,
                            ))
                            .with_children(|stack| {
                                if view.plugin_mode.is_none() {
                                    stack.spawn(tool_menu()).with_children(|tools| {
                                        for (label, tool) in [
                                            ("Transform", ObjectTool::Transform),
                                            ("Draw brush", ObjectTool::Brush),
                                            ("Add entity", ObjectTool::Entity),
                                        ] {
                                            button(
                                                tools,
                                                &theme,
                                                label,
                                                Action::ObjectTool(tool),
                                                view.tool == tool,
                                            );
                                        }
                                    });
                                }
                                tool_options(stack, &theme, &view, project.definitions.as_ref());
                                plugins::toolbar(stack, &theme, &view);
                            });
                    });
                workbench
                    .spawn((Node {
                        position_type: PositionType::Absolute,
                        right: px(12),
                        top: px(12),
                        bottom: px(12),
                        width: px(INSPECTOR),
                        flex_shrink: 0.,
                        row_gap: px(12),
                        ..column()
                    },))
                    .with_children(|panels| {
                        panels
                            .spawn((
                                Node {
                                    flex_shrink: 1.,
                                    min_height: px(0),
                                    max_height: percent(100),
                                    padding: UiRect::all(px(12)),
                                    row_gap: px(theme.gap),
                                    overflow: Overflow::scroll_y(),
                                    border_radius: BorderRadius::all(px(ds::OVERLAY_RADIUS)),
                                    ..column()
                                },
                                BackgroundColor(ds::OVERLAY),
                                ds::overlay_shadow(),
                                InspectorPanel,
                                ScrollPosition(Vec2::new(0., view.inspector_scroll)),
                            ))
                            .with_children(|inspector| {
                                text(inspector, "INSPECTOR", 11., ds::DIM);
                                inspector.spawn((
                                    SelectionInspector::default(),
                                    Node {
                                        row_gap: px(ds::GAP),
                                        ..column()
                                    },
                                ));
                                if view.show_presence && !view.participants.is_empty() {
                                    text(inspector, "Collaborators", 16., theme.fg);
                                    for participant in &view.participants {
                                        text(
                                            inspector,
                                            format!(
                                                "{}{}",
                                                participant.name,
                                                if participant.agent { " · agent" } else { "" }
                                            ),
                                            13.,
                                            theme.fg,
                                        );
                                        button(
                                            inspector,
                                            &theme,
                                            "Follow",
                                            Action::Follow(participant.id.clone()),
                                            view.follow.as_deref() == Some(&participant.id),
                                        );
                                        if network.as_ref().is_some_and(|n| n.0.is_host()) {
                                            button(
                                                inspector,
                                                &theme,
                                                if participant.suggest {
                                                    "Revoke suggest"
                                                } else {
                                                    "Allow suggest"
                                                },
                                                Action::Suggest(
                                                    participant.id.clone(),
                                                    !participant.suggest,
                                                ),
                                                participant.suggest,
                                            );
                                            button(
                                                inspector,
                                                &theme,
                                                "Disconnect",
                                                Action::Revoke(participant.id.clone()),
                                                false,
                                            );
                                        }
                                    }
                                }
                                if !proposals.is_empty() {
                                    text(inspector, "Suggestions", 16., theme.fg);
                                }
                                for proposal in proposals {
                                    text(
                                        inspector,
                                        format!("{} · {}", proposal.author, proposal.description),
                                        13.,
                                        theme.fg,
                                    );
                                    inspector
                                        .spawn(Node {
                                            column_gap: px(theme.gap),
                                            ..default()
                                        })
                                        .with_children(|row| {
                                            button(
                                                row,
                                                &theme,
                                                "Preview",
                                                Action::Preview(proposal.id),
                                                view.proposal == Some(proposal.id),
                                            );
                                            button(
                                                row,
                                                &theme,
                                                "Accept",
                                                Action::Review(proposal.id, true),
                                                false,
                                            );
                                            button(
                                                row,
                                                &theme,
                                                "Reject",
                                                Action::Review(proposal.id, false),
                                                false,
                                            );
                                        });
                                }
                            });
                    });
            });
            root.spawn((
                Node {
                    height: px(28),
                    padding: UiRect::horizontal(px(12)),
                    align_items: AlignItems::Center,
                    column_gap: px(16),
                    ..default()
                },
                BackgroundColor(theme.panel),
            ))
            .with_children(|foot| {
                text(
                    foot,
                    match view.camera_mode {
                        CameraMode::Perspective => {
                            "Right-drag to look · A/D and Q/E to pan · W/S or scroll to fly"
                        }
                        CameraMode::Orthographic => {
                            "Right-drag to look · A/D and Q/E to pan · W/S or scroll to zoom"
                        }
                    },
                    12.,
                    theme.dim,
                );
                foot.spawn(Node {
                    flex_grow: 1.,
                    ..default()
                });
                foot.spawn((
                    BrushDimensionsLabel,
                    Text::default(),
                    TextFont {
                        font_size: FontSize::Px(12.),
                        ..default()
                    },
                    TextColor(theme.accent),
                ));
                let status = if view.status.is_empty() {
                    workspace
                        .latest_activity
                        .as_ref()
                        .filter(|item| view.show_presence && item.author != "You")
                        .map(|item| format!("{} · {}", item.author, item.description))
                        .unwrap_or_else(|| format!("{} objects", project.entities.len()))
                } else {
                    view.status.clone()
                };
                shortcut_text(foot, &status, 12., theme.fg);
            });
            if let Some(state) = &view.settings {
                settings::spawn(root, state);
            }
        });
}

fn refresh_selection(
    mut commands: Commands,
    mut rows: Query<(&SceneRow, &mut ds::Ui)>,
    mut inspectors: Query<(Entity, &mut SelectionInspector)>,
    view: Res<View>,
    theme: Res<Theme>,
    session: Res<Session>,
    network: Option<Res<Network>>,
) {
    let Ok((container, mut inspector)) = inspectors.single_mut() else {
        return;
    };
    if inspector.rendered.as_ref() == Some(&view.selected) {
        return;
    }
    let Ok(workspace) = session.0.lock() else {
        return;
    };
    inspector.rendered = Some(view.selected.clone());
    for (row, mut ui) in &mut rows {
        let on = selection::chosen(&view).contains(&row.0);
        if ui.on != on {
            ui.on = on;
        }
    }
    let project = &workspace.editor.project;
    commands
        .entity(container)
        .despawn_children()
        .with_children(|content| {
            // A draft takes the inspector only while it has fields to set.
            if let Some(entity) = view
                .pending_entity
                .as_ref()
                .filter(|entity| !entity.components.is_empty())
            {
                text(content, format!("Place {}", entity.name), 14., theme.fg);
                model_row(content, &theme, entity);
                entity_fields(content, &theme, entity, project.definitions.as_ref(), true);
            } else if selection::chosen(&view).len() > 1 {
                let count = selection::chosen(&view).len();
                text(content, format!("{count} objects selected"), 14., theme.fg);
            } else if let Some(entity) = view
                .selected
                .as_ref()
                .and_then(|id| project.entities.get(id))
            {
                inspector_identity(
                    content,
                    &theme,
                    entity,
                    network.as_ref().is_none_or(|network| network.0.is_host()),
                );
                content.spawn(ds::divider(false));
                text(content, "PROPERTIES", 11., ds::DIM);
                controls(content, &theme, entity);
                cuts::section(content, project, entity);
                materials::section(content, &theme, &view, entity, workspace.root().ok());
                entity_fields(content, &theme, entity, project.definitions.as_ref(), false);
                if let Some(run) = runs::owner(project, &entity.id) {
                    runs::section(content, &theme, &view, workspace.root().ok(), run);
                }
                plugins::buttons(
                    content,
                    &theme,
                    &view,
                    mapper::plugin::Place::Inspector,
                    Some(entity),
                );
            } else {
                text(content, "Select an object", 13., theme.dim);
            }
        });
}

fn project_title(workspace: &mapper::workspace::Workspace) -> String {
    format!(
        "{}{}",
        workspace.editor.project.name,
        if workspace.dirty() { "  •" } else { "" }
    )
}

fn refresh_visibility(
    mut commands: Commands,
    mut view: ResMut<View>,
    session: Res<Session>,
    mut names: Query<(&SceneRowName, &mut TextColor)>,
    eyes: Query<(Entity, &SceneVisibilityIcon, &ChildOf)>,
    mut title: Query<&mut Text, With<ProjectTitle>>,
) {
    if view.visibility_updates.is_empty() {
        return;
    }
    let Ok(workspace) = session.0.lock() else {
        return;
    };
    let entities = &workspace.editor.project.entities;
    for (name, mut color) in &mut names {
        if view.visibility_updates.contains(&name.0)
            && let Some(object) = entities.get(&name.0)
        {
            color.0 = if object.hidden { ds::FAINT } else { ds::FG };
        }
    }
    for (icon, eye, parent) in &eyes {
        if view.visibility_updates.contains(&eye.0)
            && let Some(object) = entities.get(&eye.0)
        {
            let (glyph, action) = if object.hidden {
                (ds::Icon::Hide, "Show")
            } else {
                (ds::Icon::Eye, "Hide")
            };
            commands.entity(icon).insert(PendingIcon(glyph));
            commands
                .entity(parent.parent())
                .insert(AccessibleLabel(format!("{action} {}", object.name)));
        }
    }
    if let Ok(mut title) = title.single_mut() {
        title.0 = project_title(&workspace);
    }
    view.visibility_updates.clear();
}

fn title_menu(
    parent: &mut ChildSpawnerCommands,
    theme: &Theme,
    view: &View,
    label: &str,
    menu: DesktopMenu,
) {
    let open = view.menu == Some(menu);
    parent.spawn(column()).with_children(|anchor| {
        let kind = if menu == DesktopMenu::Mode {
            ds::Kind::Button
        } else if menu == DesktopMenu::Snap {
            ds::Kind::IconButton
        } else {
            ds::Kind::ViewportChip
        };
        let mut trigger = anchor.spawn((
            Button,
            ds::piece(kind),
            AccessibleLabel(label.to_owned()),
            Action::Menu(menu),
        ));
        trigger.insert(ds::Ui::new(kind).on(open));
        if menu == DesktopMenu::Snap {
            trigger.insert(Node {
                width: px(24),
                height: px(32),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border_radius: BorderRadius::all(px(ds::RADIUS)),
                ..default()
            });
        }
        trigger.observe(activate).with_children(|row| {
            match menu {
                DesktopMenu::Snap => {}
                DesktopMenu::Shading => {
                    row.spawn((PendingIcon(shading_icon(view.shading)), ds::Ink::Icon));
                }
                _ => text(row, label, 13., theme.fg),
            }
            row.spawn((PendingIcon(ds::Icon::Chevron), ds::Ink::Icon));
        });
        if !open {
            return;
        }
        let shortcut = |mac, other| {
            if cfg!(target_os = "macos") {
                mac
            } else {
                other
            }
        };
        let item = |label: &str, action| MenuEntry::new(label, action);
        let choices = match menu {
            DesktopMenu::File => [
                MenuEntry {
                    shortcut: shortcut("⌘O", "Ctrl+O"),
                    ..item("Open…", Action::Open)
                },
                MenuEntry {
                    shortcut: shortcut("⌘S", "Ctrl+S"),
                    ..item("Save", Action::Save)
                },
                MenuEntry {
                    shortcut: shortcut("⇧⌘E", "Ctrl+Shift+E"),
                    ..item("Export BSN…", Action::Export)
                },
                item("Load entity definitions…", Action::LoadDefinitions),
                item("New map…", Action::New),
            ]
            .into_iter()
            .chain(
                plugins::menu(view, "file")
                    .into_iter()
                    .map(|(label, action)| item(&label, action)),
            )
            .collect(),
            DesktopMenu::View => vec![
                MenuEntry {
                    selected: view.show_grid,
                    ..item("Show grid", Action::Grid)
                },
                MenuEntry {
                    selected: view.camera_mode == CameraMode::Perspective,
                    ..item("Perspective", Action::CameraMode(CameraMode::Perspective))
                },
                MenuEntry {
                    selected: view.camera_mode == CameraMode::Orthographic,
                    ..item("Orthographic", Action::CameraMode(CameraMode::Orthographic))
                },
                item("Reset camera", Action::ResetCamera),
            ]
            .into_iter()
            .chain(
                plugins::menu(view, "view")
                    .into_iter()
                    .map(|(label, action)| item(&label, action)),
            )
            .collect(),
            DesktopMenu::Settings => vec![
                MenuEntry {
                    selected: view.show_presence,
                    ..item("Show agent presence", Action::Presence)
                },
                item(
                    "Project settings…",
                    Action::Settings(settings::Do::Open(settings::Page::Project)),
                ),
                item(
                    "Plugins…",
                    Action::Settings(settings::Do::Open(settings::Page::Plugins)),
                ),
                item("Invite…", Action::Invite(false)),
                item("Invite agent…", Action::Invite(true)),
            ],
            DesktopMenu::Mode => std::iter::once(MenuEntry {
                selected: view.plugin_mode.is_none(),
                ..item("Object", Action::PluginMode(None))
            })
            .chain(
                plugins::modes(view)
                    .into_iter()
                    .map(|(name, plugin, mode)| {
                        let chosen =
                            view.plugin_mode.as_ref() == Some(&(plugin.clone(), mode.clone()));
                        MenuEntry {
                            selected: chosen,
                            ..item(&name, Action::PluginMode(Some((plugin, mode))))
                        }
                    }),
            )
            .collect(),
            DesktopMenu::Snap => vec![MenuEntry {
                selected: view.snap,
                icon: Some(ds::Icon::Grid),
                ..item("Grid · 0.5 m", Action::EnableGridSnap)
            }],
            DesktopMenu::Shading => [
                ("Shaded", Shading::Shaded),
                ("Lit", Shading::Lit),
                ("Fullbright", Shading::Fullbright),
                ("Wireframe", Shading::Wireframe),
            ]
            .into_iter()
            .map(|(label, shading)| MenuEntry {
                selected: view.shading == shading,
                icon: Some(shading_icon(shading)),
                ..item(label, Action::SetShading(shading))
            })
            .collect(),
            // Built by `dropdown` in the tool strip.
            DesktopMenu::BrushShape
            | DesktopMenu::EntityType
            | DesktopMenu::LightType
            | DesktopMenu::Atmosphere
            | DesktopMenu::SkyRendering
            | DesktopMenu::Face
            | DesktopMenu::Material => return,
        };
        let width = if menu == DesktopMenu::File {
            214.
        } else {
            156.
        };
        menu_popup(anchor, theme, choices, px(ds::ROW_H + 5.), px(0), width);
    });
}

fn menu_popup(
    anchor: &mut ChildSpawnerCommands,
    theme: &Theme,
    choices: Vec<MenuEntry>,
    top: Val,
    left: Val,
    min_width: f32,
) -> Entity {
    anchor
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top,
                left,
                min_width: px(min_width),
                padding: UiRect::all(px(4)),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(6)),
                ..column()
            },
            BackgroundColor(ds::RAISE),
            BorderColor::all(ds::FIELD),
            ds::overlay_shadow(),
            GlobalZIndex(10),
        ))
        .with_children(|popup| {
            for entry in choices {
                let mut piece = popup.spawn((
                    Button,
                    ds::piece(ds::Kind::Row),
                    entry.action,
                    AccessibleLabel(entry.label.clone()),
                ));
                if entry.disabled {
                    let mut ui = ds::Ui::new(ds::Kind::Row);
                    ui.disabled = true;
                    piece.insert(ui);
                } else {
                    piece.observe(activate);
                }
                piece.with_children(|row| {
                    if let Some(icon) = entry.icon {
                        row.spawn((PendingIcon(icon), ds::Ink::Icon));
                    }
                    let ink = if entry.disabled { theme.dim } else { theme.fg };
                    text(row, entry.label, 12., ink);
                    row.spawn(Node {
                        flex_grow: 1.,
                        ..default()
                    });
                    if entry.selected {
                        row.spawn((PendingIcon(ds::Icon::Check), ds::Ink::Icon));
                    }
                    if !entry.shortcut.is_empty() {
                        shortcut_text(row, entry.shortcut, 11., theme.dim);
                    }
                });
            }
        })
        .id()
}

struct MenuEntry {
    label: String,
    action: Action,
    shortcut: &'static str,
    icon: Option<ds::Icon>,
    selected: bool,
    disabled: bool,
}

impl MenuEntry {
    fn new(label: &str, action: Action) -> Self {
        Self {
            label: label.into(),
            action,
            shortcut: "",
            icon: None,
            selected: false,
            disabled: false,
        }
    }
}

fn shading_icon(shading: Shading) -> ds::Icon {
    match shading {
        Shading::Shaded => ds::Icon::Cube,
        Shading::Lit => ds::Icon::Light,
        Shading::Fullbright => ds::Icon::Contrast,
        Shading::Wireframe => ds::Icon::Edge,
    }
}

/// What the sidebar shows: it is rebuilt only when this changes, so menus,
/// tools and selection leave its rows (one per object) alone.
#[derive(Clone, PartialEq)]
struct SidebarKey {
    generation: u64,
    tab: SidebarTab,
    collapsed: std::collections::BTreeSet<String>,
    asset_search: String,
    locating: bool,
    menu: Option<DesktopMenu>,
    plugins: Vec<(String, usize)>,
    plugin_args:
        std::collections::BTreeMap<(String, String), serde_json::Map<String, serde_json::Value>>,
}

impl SidebarKey {
    fn of(view: &View, generation: u64) -> Self {
        let world = view.tab == SidebarTab::World;
        Self {
            generation,
            tab: view.tab,
            collapsed: view.collapsed.clone(),
            asset_search: view.asset_search.clone(),
            locating: world && view.locating,
            menu: view.menu.filter(|_| world),
            plugins: view
                .plugin_tools
                .iter()
                .map(|e| (e.plugin.clone(), e.tools.len()))
                .collect(),
            plugin_args: if world {
                view.plugin_args.clone()
            } else {
                Default::default()
            },
        }
    }
}

/// The sidebar: the Scene, Assets and World tabs.
fn spawn_sidebar(
    parent: &mut ChildSpawnerCommands,
    theme: &Theme,
    view: &View,
    project: &mapper::Project,
    root: Option<&Path>,
) {
    parent
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(12),
                top: px(12),
                bottom: px(12),
                width: px(OUTLINE),
                border_radius: BorderRadius::all(px(ds::OVERLAY_RADIUS)),
                flex_shrink: 0.,
                padding: UiRect::all(px(10)),
                row_gap: px(theme.gap),
                overflow: Overflow::scroll_y(),
                ..column()
            },
            BackgroundColor(ds::OVERLAY),
            ds::overlay_shadow(),
            Sidebar,
            // Rows take their own drops; this one is the space
            // around them, which ungroups.
            OutlineDrop(None),
            ScrollPosition(Vec2::new(0., view.sidebar_scroll)),
        ))
        .observe(drop_on_outline)
        .with_children(|outline| {
            outline
                .spawn(Node {
                    column_gap: px(theme.gap),
                    ..default()
                })
                .with_children(|row| {
                    for (label, tab) in [
                        ("Scene", SidebarTab::Scene),
                        ("Assets", SidebarTab::Assets),
                        ("World", SidebarTab::World),
                    ] {
                        let action = Action::Tab(tab);
                        button(row, &theme, label, action, view.tab == tab);
                    }
                });
            if view.tab == SidebarTab::World {
                let sunlit = has_sun(project);
                world_panel(outline, &theme, &view, &project.world, sunlit);
                plugins::buttons(outline, &theme, &view, mapper::plugin::Place::World, None);
            }
            if view.tab == SidebarTab::Assets {
                text(outline, "Search project assets · Enter", 12., theme.dim);
                outline.spawn((
                    AssetSearch,
                    ds::text_field(),
                    EditableText::new(&view.asset_search),
                    TextFont {
                        font_size: FontSize::Px(13.),
                        ..default()
                    },
                    TextColor(theme.fg),
                    Node {
                        min_height: px(theme.row),
                        width: percent(100),
                        padding: UiRect::all(px(5)),
                        ..default()
                    },
                    BackgroundColor(theme.field),
                ));
                if let Some(root) = root {
                    for asset in project_assets(root, &view.asset_search) {
                        button(
                            outline,
                            &theme,
                            asset.to_string_lossy(),
                            Action::PlaceAsset(asset.clone()),
                            false,
                        );
                    }
                }
                button(outline, &theme, "Import linked asset…", Action::Add, false);
            }
            if view.tab == SidebarTab::Scene {
                let mut groups: Vec<&str> = project
                    .entities
                    .values()
                    .filter_map(|entity| entity.group.as_deref())
                    .collect();
                groups.sort_unstable();
                groups.dedup();
                let chosen = selection::chosen(&view);
                for group in groups {
                    let all = selection::members(project, group)
                        .iter()
                        .all(|id| chosen.contains(id));
                    if !outline_heading(outline, &view, group, all) {
                        continue;
                    }
                    for object in project
                        .entities
                        .values()
                        .filter(|entity| entity.group.as_deref() == Some(group))
                        .filter(|entity| !nested(project, entity))
                    {
                        outline_branch(outline, project, object, &view, 1);
                    }
                }
                for object in project
                    .entities
                    .values()
                    .filter(|entity| entity.group.is_none())
                    .filter(|entity| !nested(project, entity))
                    // Plugin runs are records, not objects.
                    .filter(|e| !matches!(e.kind, EntityKind::PluginRun { .. }))
                {
                    outline_branch(outline, project, object, &view, 0);
                }
            }
        });
}

/// The sidebar panel, which scrolls under the mouse wheel.
#[derive(Component)]
struct Sidebar;

/// Where an outline line puts what is dropped on it; `None` is ungrouped.
#[derive(Component, Clone)]
struct OutlineDrop(Option<String>);

/// A group's line. Clicking it selects the group, and its arrow folds it.
/// Returns whether it is unfolded.
fn outline_heading(
    parent: &mut ChildSpawnerCommands,
    view: &View,
    group: &str,
    active: bool,
) -> bool {
    let key = format!("g:{group}");
    let open = !view.collapsed.contains(&key);
    let (fold, verb) = if open {
        (ds::Icon::Chevron, "Collapse")
    } else {
        (ds::Icon::ChevronRight, "Expand")
    };
    parent
        .spawn((
            Button,
            Action::SelectGroup(group.to_owned()),
            AccessibleLabel(format!("Select group {group}")),
            ds::piece(ds::Kind::Row),
        ))
        .insert((
            ds::Ui::new(ds::Kind::Row).on(active),
            OutlineDrop(Some(group.to_owned())),
            Hovered::default(),
            Node {
                height: px(28),
                flex_shrink: 0.,
                width: percent(100),
                align_items: AlignItems::Center,
                column_gap: px(6),
                overflow: Overflow::clip_x(),
                border_radius: BorderRadius::all(px(ds::RADIUS)),
                ..default()
            },
        ))
        .observe(activate)
        .observe(drag_over_outline)
        .observe(drag_off_outline)
        .observe(drop_on_outline)
        .with_children(|row| {
            row.spawn((
                Button,
                Action::ToggleOutline(key),
                AccessibleLabel(format!("{verb} {group}")),
                Node {
                    width: px(14),
                    flex_shrink: 0.,
                    ..default()
                },
            ))
            .observe(activate)
            .with_children(|button| {
                button.spawn((PendingIcon(fold), Pickable::IGNORE));
            });
            row.spawn((PendingIcon(ds::Icon::FolderOpen), Pickable::IGNORE));
            row.spawn((
                Text::new(group.to_owned()),
                SharedText,
                TextFont {
                    font_size: FontSize::Px(13.),
                    ..default()
                },
                TextColor(ds::DIM),
                TextLayout::no_wrap(),
                Pickable::IGNORE,
                Node {
                    min_width: px(0),
                    overflow: Overflow::clip_x(),
                    ..default()
                },
            ));
        });
    open
}

fn drag_over_outline(
    mut over: On<PointerDragEnter>,
    rows: Query<(), With<SceneRow>>,
    mut commands: Commands,
) {
    if rows.contains(over.dragged) {
        commands
            .entity(over.entity)
            .insert(Outline::new(px(1), px(-1), ds::ACCENT));
    }
    over.propagate(false);
}

fn drag_off_outline(mut off: On<PointerDragLeave>, mut commands: Commands) {
    commands.entity(off.entity).remove::<Outline>();
    off.propagate(false);
}

fn drop_on_outline(
    mut drop: On<PointerDragDrop>,
    rows: Query<&SceneRow>,
    targets: Query<&OutlineDrop>,
    session: Res<Session>,
    mut view: ResMut<View>,
    mut commands: Commands,
) {
    drop.propagate(false);
    commands.entity(drop.entity).remove::<Outline>();
    let (Ok(row), Ok(target)) = (rows.get(drop.dropped), targets.get(drop.entity)) else {
        return;
    };
    let Ok(mut workspace) = session.0.lock() else {
        return;
    };
    let commands = regroup(
        &view,
        &workspace.editor.project,
        &row.0,
        target.0.as_deref(),
    );
    if commands.is_empty() {
        return;
    }
    let description = match &target.0 {
        Some(group) => format!("Moved to {group}"),
        None => "Removed from group".into(),
    };
    view.status = match workspace.edit("You".into(), description.clone(), commands) {
        Ok(()) => description,
        Err(error) => error,
    };
    view.ui_generation = None;
}

/// Edits that move a dragged row to `group`. Dragging a selected row takes the
/// whole selection, and cuts go with their brush.
fn regroup(
    view: &View,
    project: &mapper::Project,
    dragged: &str,
    group: Option<&str>,
) -> Vec<Command> {
    let mut ids = selection::chosen(view);
    if !ids.iter().any(|id| id == dragged) {
        ids = vec![dragged.into()];
    }
    let cuts = selection::children(project, &ids);
    ids.iter()
        .filter_map(|id| project.entities.get(id).cloned())
        .chain(cuts)
        .filter(|entity| entity.group.as_deref() != group)
        .map(|mut entity| {
            entity.group = group.map(str::to_owned);
            Command::Put { entity }
        })
        .collect()
}

fn scroll_sidebar(
    scroll: Res<AccumulatedMouseScroll>,
    window: Query<&Window, With<PrimaryWindow>>,
    mut panels: Query<(&mut ScrollPosition, &ComputedNode), With<Sidebar>>,
    mut view: ResMut<View>,
) {
    let (Ok(window), Ok((mut position, node))) = (window.single(), panels.single_mut()) else {
        return;
    };
    if scroll.delta.y == 0. || !over_sidebar(window) {
        return;
    }
    let step = match scroll.unit {
        MouseScrollUnit::Line => 30.,
        MouseScrollUnit::Pixel => 1.,
    };
    let end = (node.content_size.y - node.size.y).max(0.) * node.inverse_scale_factor;
    view.sidebar_scroll = (position.y - scroll.delta.y * step).clamp(0., end);
    position.y = view.sidebar_scroll;
}

/// The mouse wheel over the Inspector scrolls it, as `scroll_sidebar` does
/// the outline.
fn scroll_inspector(
    scroll: Res<AccumulatedMouseScroll>,
    window: Query<&Window, With<PrimaryWindow>>,
    mut panels: Query<(&mut ScrollPosition, &ComputedNode), With<InspectorPanel>>,
    mut view: ResMut<View>,
) {
    let (Ok(window), Ok((mut position, node))) = (window.single(), panels.single_mut()) else {
        return;
    };
    let over = window
        .cursor_position()
        .is_some_and(|cursor| cursor.x > window.width() - INSPECTOR - 12. && cursor.y > HEADER);
    if scroll.delta.y == 0. || !over {
        return;
    }
    let step = match scroll.unit {
        MouseScrollUnit::Line => 30.,
        MouseScrollUnit::Pixel => 1.,
    };
    let end = (node.content_size.y - node.size.y).max(0.) * node.inverse_scale_factor;
    view.inspector_scroll = (position.y - scroll.delta.y * step).clamp(0., end);
    position.y = view.inspector_scroll;
}

fn over_sidebar(window: &Window) -> bool {
    window
        .cursor_position()
        .is_some_and(|cursor| cursor.x < OUTLINE + 12. && cursor.y > HEADER)
}

/// Whether the outline lists `entity` under the brush it cuts.
fn nested(project: &mapper::Project, entity: &MapEntity) -> bool {
    selection::parent_of(entity)
        .and_then(|id| project.entities.get(id))
        .is_some_and(|parent| parent.group == entity.group)
}

/// A row and, indented under it, its child cuts.
fn outline_branch(
    outline: &mut ChildSpawnerCommands,
    project: &mapper::Project,
    object: &MapEntity,
    view: &View,
    depth: usize,
) {
    let selected = selection::chosen(view);
    let cuts: Vec<_> = selection::children(project, std::slice::from_ref(&object.id))
        .into_iter()
        .filter(|child| nested(project, child))
        .collect();
    let open = !view.collapsed.contains(&format!("e:{}", object.id));
    let fold = (!cuts.is_empty()).then_some(open);
    outline_row(outline, object, &selected, depth, fold);
    for child in cuts.iter().filter(|_| open) {
        outline_row(outline, child, &selected, depth + 1, None);
    }
}

fn outline_row(
    parent: &mut ChildSpawnerCommands,
    object: &MapEntity,
    selected: &[String],
    depth: usize,
    fold: Option<bool>,
) {
    let active = selected.contains(&object.id);
    parent
        .spawn((
            Button,
            Action::Select(object.id.clone()),
            AccessibleLabel(format!("Select {}", object.name)),
            ds::piece(ds::Kind::Row),
        ))
        .insert((
            ds::Ui::new(ds::Kind::Row).on(active),
            SceneRow(object.id.clone()),
            OutlineDrop(object.group.clone()),
            Node {
                height: px(30),
                flex_shrink: 0.,
                width: percent(100),
                align_items: AlignItems::Center,
                // Fold arrows hang in the margin, so icons at one level line
                // up with or without one.
                padding: UiRect::left(
                    px((depth * 12 + if fold.is_some() { 0 } else { 20 }) as f32),
                ),
                column_gap: px(6),
                border_radius: BorderRadius::all(px(ds::RADIUS)),
                ..default()
            },
        ))
        .observe(activate)
        .observe(drag_over_outline)
        .observe(drag_off_outline)
        .observe(drop_on_outline)
        .with_children(|row| {
            if object.group.is_some() {
                // The guide that ties a member to its folder.
                row.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(7),
                        top: px(-8),
                        bottom: px(0),
                        width: px(1),
                        ..default()
                    },
                    BackgroundColor(ds::FAINT.with_alpha(0.5)),
                    Pickable::IGNORE,
                ));
            }
            if let Some(open) = fold {
                let (icon, verb) = if open {
                    (ds::Icon::Chevron, "Collapse")
                } else {
                    (ds::Icon::ChevronRight, "Expand")
                };
                row.spawn((
                    Button,
                    Action::ToggleOutline(format!("e:{}", object.id)),
                    AccessibleLabel(format!("{verb} {}", object.name)),
                    Node {
                        width: px(14),
                        flex_shrink: 0.,
                        ..default()
                    },
                ))
                .observe(activate)
                .with_children(|button| {
                    button.spawn((PendingIcon(icon), ds::Ink::Icon, Pickable::IGNORE));
                });
            }
            row.spawn((PendingIcon(ds::Icon::Part), ds::Ink::Icon, Pickable::IGNORE));
            row.spawn((
                Text::new(object.name.clone()),
                SceneRowName(object.id.clone()),
                SharedText,
                TextFont {
                    font_size: FontSize::Px(13.),
                    ..default()
                },
                TextColor(if object.hidden { ds::FAINT } else { ds::FG }),
                TextLayout::no_wrap(),
                Pickable::IGNORE,
                Node {
                    flex_grow: 1.,
                    flex_basis: px(0),
                    min_width: px(0),
                    overflow: Overflow::clip_x(),
                    ..default()
                },
            ));
            let label = format!(
                "{} {}",
                if object.hidden { "Show" } else { "Hide" },
                object.name
            );
            row.spawn((
                Button,
                Action::ToggleObject(object.id.clone()),
                ds::piece(ds::Kind::IconButton),
                AccessibleLabel(label),
            ))
            .insert(Node {
                width: px(28),
                height: px(28),
                flex_shrink: 0.,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            })
            .observe(activate)
            .with_children(|eye| {
                eye.spawn((
                    SceneVisibilityIcon(object.id.clone()),
                    PendingIcon(if object.hidden {
                        ds::Icon::Hide
                    } else {
                        ds::Icon::Eye
                    }),
                    ds::Ink::Icon,
                    Pickable::IGNORE,
                ));
            });
        });
}

fn project_assets(root: &Path, search: &str) -> Vec<PathBuf> {
    fn visit(root: &Path, dir: &Path, search: &str, out: &mut Vec<PathBuf>) {
        if out.len() >= 250 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() {
                visit(root, &path, search, out);
            } else if kind.is_file()
                && path.extension().and_then(|s| s.to_str()).is_some_and(|s| {
                    s.eq_ignore_ascii_case("glb") || s.eq_ignore_ascii_case("gltf")
                })
            {
                if let Ok(relative) = path.strip_prefix(root) {
                    if relative.to_string_lossy().to_lowercase().contains(search) {
                        out.push(relative.to_owned());
                    }
                }
            }
        }
    }
    let mut out = Vec::new();
    visit(root, root, &search.to_lowercase(), &mut out);
    out.sort();
    out
}

fn asset_search_input(
    keys: Res<ButtonInput<KeyCode>>,
    mut focus: ResMut<InputFocus>,
    inputs: Query<&EditableText, With<AssetSearch>>,
    mut view: ResMut<View>,
) {
    if !keys.just_pressed(KeyCode::Enter) {
        return;
    }
    if let Some(input) = focus.get().and_then(|id| inputs.get(id).ok()) {
        view.asset_search = input.value().to_string();
        focus.clear();
        view.ui_generation = None;
    }
}

fn history_shortcuts(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    focus: Res<InputFocus>,
    editors: Query<(), With<EditableText>>,
    session: Res<Session>,
    network: Option<Res<Network>>,
    mut view: ResMut<View>,
) {
    if focus.get().is_some_and(|entity| editors.contains(entity)) {
        return;
    }
    if view.menu.is_some() && keys.just_pressed(KeyCode::Escape) {
        view.menu = None;
        view.ui_generation = None;
        return;
    }
    let shortcut_modifier = keys.pressed(KeyCode::SuperLeft)
        || keys.pressed(KeyCode::SuperRight)
        || keys.pressed(KeyCode::ControlLeft)
        || keys.pressed(KeyCode::ControlRight);
    if selection::shortcut(&keys, shortcut_modifier, &mut view, &session) {
        return;
    }
    if !shortcut_modifier {
        return;
    }
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    let file_action = if keys.just_pressed(KeyCode::KeyO) {
        Some(Action::Open)
    } else if keys.just_pressed(KeyCode::KeyS) {
        Some(Action::Save)
    } else if shift && keys.just_pressed(KeyCode::KeyE) {
        Some(Action::Export)
    } else {
        None
    };
    if let Some(action) = file_action {
        if let Err(error) = run_action(&action, &session, network.as_deref(), &mut view) {
            view.status = error;
        }
        view.ui_generation = None;
        return;
    }
    let redo = keys.just_pressed(KeyCode::KeyY) || shift && keys.just_pressed(KeyCode::KeyZ);
    // Undoing in the middle of a drag would pull the map out from under it.
    if !(redo || keys.just_pressed(KeyCode::KeyZ)) || mouse.pressed(MouseButton::Left) {
        return;
    }
    if let Ok(mut workspace) = session.0.lock() {
        let (done, none) = if redo {
            ("Redo", "Nothing to redo")
        } else {
            ("Undo", "Nothing to undo")
        };
        view.status = match workspace.history("You".into(), redo) {
            Ok(true) => done.into(),
            Ok(false) => none.into(),
            Err(error) => error,
        };
        view.ui_generation = None;
    }
}

fn entity_fields(
    parent: &mut ChildSpawnerCommands,
    theme: &Theme,
    entity: &MapEntity,
    definitions: Option<&mapper::definitions::Definitions>,
    draft: bool,
) {
    let Some(definitions) = definitions else {
        return;
    };
    for (component, value) in &entity.components {
        let Some(definition) = definitions.components.get(component) else {
            continue;
        };
        text(parent, component, 14., theme.fg);
        for (field, info) in &definition.fields {
            text(
                parent,
                format!("{} · {}", info.label, info.field_type),
                12.,
                theme.dim,
            );
            let value = value
                .get(field)
                .or(info.default.as_ref())
                .cloned()
                .unwrap_or(serde_json::Value::Null);
            if info.field_type == "bool" {
                let current = value.as_bool().unwrap_or(false);
                button(
                    parent,
                    theme,
                    if current { "On" } else { "Off" },
                    Action::ToggleField {
                        component: component.clone(),
                        field: field.clone(),
                        draft,
                        value: !current,
                    },
                    current,
                );
                continue;
            }
            let initial = match value {
                serde_json::Value::String(v) => v,
                value => value.to_string(),
            };
            parent.spawn((
                EntityField {
                    component: component.clone(),
                    field: field.clone(),
                    ty: info.field_type.clone(),
                    draft,
                },
                ds::text_field(),
                EditableText::new(initial),
                TextFont {
                    font_size: FontSize::Px(13.),
                    ..default()
                },
                TextColor(theme.fg),
                Node {
                    min_height: px(theme.row),
                    width: percent(100),
                    padding: UiRect::all(px(5)),
                    ..default()
                },
                BackgroundColor(theme.field),
            ));
        }
    }
}

fn commit_entity_field(
    keys: Res<ButtonInput<KeyCode>>,
    mut focus: ResMut<InputFocus>,
    inputs: Query<(&EntityField, &EditableText)>,
    session: Res<Session>,
    mut view: ResMut<View>,
) {
    let Some(focused) = focus.get() else { return };
    let Ok((field, input)) = inputs.get(focused) else {
        return;
    };
    if !keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter]) {
        return;
    }
    let value = if matches!(field.ty.as_str(), "string" | "ref") {
        serde_json::Value::String(input.value().to_string())
    } else {
        match serde_json::from_str(&input.value().to_string()) {
            Ok(value) => value,
            Err(error) => {
                view.status = format!("Invalid value: {error}");
                view.ui_generation = None;
                return;
            }
        }
    };
    if matches!(field.ty.as_str(), "f32" | "i32" | "u32") && !value.is_number() {
        view.status = "Enter a numeric value".into();
        view.ui_generation = None;
        return;
    }
    let Ok(mut workspace) = session.0.lock() else {
        return;
    };
    let mut entity = if field.draft {
        view.pending_entity.clone()
    } else {
        view.selected
            .as_ref()
            .and_then(|id| workspace.editor.project.entities.get(id))
            .cloned()
    };
    let Some(mut entity) = entity.take() else {
        return;
    };
    let Some(fields) = entity
        .components
        .get_mut(&field.component)
        .and_then(serde_json::Value::as_object_mut)
    else {
        return;
    };
    fields.insert(field.field.clone(), value);
    if let Some(definitions) = &workspace.editor.project.definitions {
        if let Err(error) = definitions.validate_components(&entity.components) {
            view.status = error;
            view.ui_generation = None;
            return;
        }
    }
    if field.draft {
        view.pending_entity = Some(entity);
    } else if let Err(error) = workspace.edit(
        "You".into(),
        format!("Edited {}", entity.name),
        vec![Command::Put { entity }],
    ) {
        view.status = error;
    }
    focus.clear();
    view.ui_generation = None;
}

fn inspector_identity(
    parent: &mut ChildSpawnerCommands,
    theme: &Theme,
    entity: &MapEntity,
    can_edit_modeler: bool,
) {
    parent
        .spawn(Node {
            align_items: AlignItems::Center,
            column_gap: px(ds::GAP),
            ..default()
        })
        .with_children(|row| {
            row.spawn((
                Node {
                    width: px(34),
                    height: px(34),
                    flex_shrink: 0.,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    border_radius: BorderRadius::all(px(ds::RADIUS)),
                    ..default()
                },
                BackgroundColor(ds::ACCENT_SOFT),
            ))
            .with_children(|badge| {
                badge.spawn(PendingIcon(ds::Icon::Diamond));
            });
            row.spawn(Node {
                flex_grow: 1.,
                min_width: px(0),
                ..column()
            })
            .with_children(|label| {
                text(label, &entity.name, 14., theme.fg);
                if let EntityKind::LinkedProp { asset, .. } = &entity.kind {
                    if let Some(stem) = asset.file_stem() {
                        text(
                            label,
                            stem.to_string_lossy().replace(['-', '_'], " "),
                            11.,
                            theme.dim,
                        );
                    }
                }
            });
            if let EntityKind::LinkedProp { source, .. } = &entity.kind {
                if can_edit_modeler {
                    if source.is_some() {
                        button(row, theme, "Edit in Modeler", Action::EditInModeler, false);
                    } else {
                        button(row, theme, "Link Modeler source", Action::LinkSource, false);
                    }
                }
            }
        });
}

fn controls(inspector: &mut ChildSpawnerCommands, theme: &Theme, entity: &MapEntity) {
    for (label, property, values, step) in [
        (
            "Position",
            AxisProperty::Position,
            entity.transform.translation,
            0.5,
        ),
        (
            "Rotation (°)",
            AxisProperty::Rotation,
            entity.transform.rotation.map(f32::to_degrees),
            15.,
        ),
        ("Scale", AxisProperty::Scale, entity.transform.scale, 0.1),
    ] {
        control_row(inspector, theme, label, property, values, step);
    }
    match &entity.kind {
        EntityKind::Brush {
            size, operation, ..
        } => {
            control_row(
                inspector,
                theme,
                "Dimensions",
                AxisProperty::Size,
                *size,
                0.5,
            );
            text(inspector, "Operation", 13., theme.dim);
            for (label, value) in [
                ("Add", BrushOperation::Add),
                ("Cut", BrushOperation::Subtract),
            ] {
                let action = Action::SetBrushOperation(value);
                button(inspector, theme, label, action, *operation == value);
            }
        }
        EntityKind::Marker { .. } | EntityKind::LinkedProp { .. } => {
            model_row(inspector, theme, entity)
        }
        EntityKind::Light {
            light_type,
            intensity,
            ..
        } => {
            let unit = if *light_type == LightType::Directional {
                "lx"
            } else {
                "lm"
            };
            text(
                inspector,
                format!("Intensity {intensity:.0} {unit}"),
                13.,
                theme.dim,
            );
            button(
                inspector,
                theme,
                "Brighter",
                Action::Adjust(AxisProperty::Light, 0, 150.),
                false,
            );
            button(
                inspector,
                theme,
                "Dimmer",
                Action::Adjust(AxisProperty::Light, 0, -150.),
                false,
            );
        }
        _ => {}
    }
}

fn model_row(inspector: &mut ChildSpawnerCommands, theme: &Theme, entity: &MapEntity) {
    let name = match &entity.kind {
        EntityKind::LinkedProp { asset, .. } => asset.file_stem().map(|s| s.to_string_lossy()),
        EntityKind::Marker { .. } => None,
        _ => return,
    };
    text(inspector, "Model", 13., theme.dim);
    button(
        inspector,
        theme,
        name.unwrap_or("Choose…".into()),
        Action::AssignModel,
        false,
    );
}

#[derive(Component, Clone, Copy)]
enum WorldNumber {
    Radius,
    Height,
    SkyLight,
    Haze,
    Samples,
    GasThickness,
    GasHeight,
    DustThickness,
    DustHeight,
    Forward,
    AbsorberThickness,
    Latitude,
    Tilt,
    North,
    SunSize,
    Sunlight,
}

#[derive(Component, Clone, Copy)]
enum WorldColor {
    Clear,
    Albedo,
    Gas,
    Dust,
    Absorber,
}

/// A sun slider, with the readout that follows it.
#[derive(Component, Clone, Copy)]
struct SunSlider {
    orbit: bool,
    readout: Entity,
    elevation: Entity,
}

fn world_row(parent: &mut ChildSpawnerCommands, theme: &Theme, label: &str) -> Entity {
    let mut field = Entity::PLACEHOLDER;
    parent
        .spawn(Node {
            min_height: px(30),
            flex_shrink: 0.,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            ..default()
        })
        .with_children(|row| {
            text(row, label, 12., theme.fg);
            field = row
                .spawn(Node {
                    width: percent(46),
                    height: px(26),
                    ..default()
                })
                .id();
        });
    field
}

/// A colour field: the swatch fills the field and opens its sliders.
fn color_field(
    parent: &mut ChildSpawnerCommands,
    theme: &Theme,
    label: &str,
    which: WorldColor,
    value: [f32; 3],
) {
    let field = world_row(parent, theme, label);
    let color = Color::srgb(value[0], value[1], value[2]);
    parent
        .commands()
        .spawn((
            ds::color_input(color),
            which,
            AccessibleLabel(label.into()),
            ChildOf(field),
        ))
        .observe(world_color_changed);
}

fn world_color_changed(
    change: On<ValueChange<Color>>,
    fields: Query<&WorldColor>,
    session: Res<Session>,
    mut view: ResMut<View>,
    mut clear: ResMut<ClearColor>,
    mut commands: Commands,
) {
    let Ok(which) = fields.get(change.source) else {
        return;
    };
    // World colors are opaque; the picker's alpha slider has no meaning here.
    let value = change.value.with_alpha(1.);
    commands.entity(change.source).insert(ds::ColorInput(value));
    if matches!(which, WorldColor::Clear) {
        clear.0 = value;
    }
    if !change.is_final {
        return;
    }
    let Ok(mut workspace) = session.0.lock() else {
        return;
    };
    let color = value.to_srgba();
    let color = [color.red, color.green, color.blue].map(|v| v.clamp(0., 1.));
    let mut world = workspace.editor.project.world.clone();
    match which {
        WorldColor::Clear => world.clear_color = color,
        WorldColor::Albedo => {
            if let Some(air) = &mut world.atmosphere {
                air.ground_albedo = color;
            }
        }
        WorldColor::Gas | WorldColor::Dust | WorldColor::Absorber => {
            if let Some(atmosphere) = &mut world.atmosphere {
                let air = own_air(atmosphere);
                *match which {
                    WorldColor::Gas => &mut air.gas_color,
                    WorldColor::Dust => &mut air.dust_color,
                    _ => &mut air.absorber_color,
                } = color;
            }
        }
    }
    // Rebuilding the panel would close the open picker.
    let current = view.ui_generation == Some(workspace.generation);
    if let Err(error) = workspace.set_world("You".into(), world) {
        view.status = error;
        view.scene_revision = None;
    } else if current {
        view.ui_generation = Some(workspace.generation);
    }
}

/// The map's own air, copied from its preset the first time it is edited.
fn own_air(atmosphere: &mut mapper::Atmosphere) -> &mut mapper::Air {
    let planet = atmosphere.planet;
    atmosphere
        .air
        .get_or_insert_with(|| mapper::Air::preset(planet))
}

fn sun_path(atmosphere: &mapper::Atmosphere) -> mapper::SunPath {
    atmosphere
        .sun
        .clone()
        .unwrap_or_else(|| mapper::SunPath::preset(atmosphere.planet))
}

fn rotation_readout(degrees: f32) -> String {
    if degrees == 0. {
        "Noon".into()
    } else {
        format!("{degrees:+.0}° from noon")
    }
}

fn elevation_readout(path: &mapper::SunPath) -> String {
    let angle = path.elevation_deg().round();
    let side = if angle > 0. { "above" } else { "below" };
    format!("Sun {:.0}° {side} the horizon", angle.abs())
}

fn slider_text(content: impl Into<String>, color: Color) -> impl Bundle {
    (
        Text::new(content),
        SharedText,
        TextFont {
            font_size: FontSize::Px(12.),
            ..default()
        },
        TextColor(color),
    )
}

fn sun_slider_changed(
    change: On<ValueChange<f32>>,
    sliders: Query<&SunSlider>,
    session: Res<Session>,
    mut view: ResMut<View>,
    mut texts: Query<&mut Text>,
    mut commands: Commands,
    mut lights: Query<(&MapDraw, &mut Transform, &mut DirectionalLight), With<LightDraw>>,
) {
    let Ok(slider) = sliders.get(change.source) else {
        return;
    };
    let value = change.value.round();
    commands.entity(change.source).insert(SliderValue(value));
    let Ok(mut workspace) = session.0.lock() else {
        return;
    };
    let mut world = workspace.editor.project.world.clone();
    let Some(atmosphere) = &mut world.atmosphere else {
        return;
    };
    let mut path = sun_path(atmosphere);
    if slider.orbit {
        path.orbit_deg = value;
    } else {
        path.rotation_deg = value;
    }
    if let Ok(mut text) = texts.get_mut(slider.readout) {
        text.0 = if slider.orbit {
            format!("{value:.0}°")
        } else {
            rotation_readout(value)
        };
    }
    if let Ok(mut text) = texts.get_mut(slider.elevation) {
        text.0 = elevation_readout(&path);
    }
    // Move the drawn sun as the handle moves; the sky follows it. The map
    // itself changes on release, so a whole drag is one undo step.
    if let Some(id) = mapper::SunPath::target(&workspace.editor.project.entities) {
        let [x, y, z] = path.light_rotation();
        for (draw, mut transform, mut light) in &mut lights {
            if draw.0.as_ref() == Some(&id) {
                transform.rotation = Quat::from_euler(EulerRot::XYZ, x, y, z);
                light.illuminance = path.illuminance_lx;
            }
        }
    }
    if !change.is_final {
        return;
    }
    atmosphere.sun = Some(path);
    // Rebuilding the panel would drop the slider's keyboard focus.
    let current = view.ui_generation == Some(workspace.generation);
    if let Err(error) = workspace.set_world("You".into(), world) {
        view.status = error;
    } else if current {
        view.ui_generation = Some(workspace.generation);
    }
}

fn world_panel(
    parent: &mut ChildSpawnerCommands,
    theme: &Theme,
    view: &View,
    world: &mapper::World,
    sunlit: bool,
) {
    text(parent, "BACKGROUND", 11., ds::DIM);
    color_field(
        parent,
        theme,
        "Clear color",
        WorldColor::Clear,
        world.clear_color,
    );
    let Some(air) = &world.atmosphere else {
        text(parent, "ATMOSPHERE", 11., ds::DIM);
        parent.spawn(column()).with_children(|anchor| {
            let menu = DesktopMenu::Atmosphere;
            button(
                anchor,
                theme,
                "Add atmosphere",
                Action::Menu(menu),
                view.menu == Some(menu),
            );
            if view.menu == Some(menu) {
                let choices = [
                    ("Earth", ds::Icon::Sphere, Planet::Earth),
                    ("Hazy Earth", ds::Icon::Sphere, Planet::HazyEarth),
                    ("Mars", ds::Icon::CircleDot, Planet::Mars),
                    ("Venus", ds::Icon::CircleDot, Planet::Venus),
                    ("Titan", ds::Icon::CircleDot, Planet::Titan),
                    ("Custom", ds::Icon::Plus, Planet::Custom),
                ]
                .map(|(label, icon, planet)| MenuEntry {
                    icon: Some(icon),
                    ..MenuEntry::new(label, Action::AddAtmosphere(planet))
                });
                menu_popup(
                    anchor,
                    theme,
                    choices.into(),
                    px(ds::ROW_H + 5.),
                    px(0),
                    156.,
                );
            }
        });
        return;
    };
    parent
        .spawn(Node {
            flex_shrink: 0.,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            ..default()
        })
        .with_children(|row| {
            text(row, "ATMOSPHERE", 11., ds::DIM);
            button(
                row,
                theme,
                "Remove atmosphere",
                Action::RemoveAtmosphere,
                false,
            );
        });
    let number = |parent: &mut ChildSpawnerCommands, label: &str, which, value: String| {
        let field = world_row(parent, theme, label);
        parent.commands().spawn((
            ChildOf(field),
            which,
            ds::text_field(),
            EditableText::new(&value),
            TextFont {
                font_size: FontSize::Px(12.),
                ..default()
            },
            TextColor(theme.fg),
            AccessibleLabel(label.into()),
            Node {
                width: percent(100),
                height: percent(100),
                padding: UiRect::all(px(5)),
                border_radius: BorderRadius::all(px(ds::RADIUS)),
                ..default()
            },
            BackgroundColor(theme.field),
        ));
    };
    if sunlit {
        let path = sun_path(air);
        text(parent, "SUN", 11., ds::DIM);
        // Spawned now so the sliders can update it; placed below them.
        let elevation = parent.commands().spawn_empty().id();
        for (label, orbit, value, start, end) in [
            ("Rotation", false, path.rotation_deg, -180., 180.),
            ("Orbit", true, path.orbit_deg, 0., 360.),
        ] {
            let shown = if orbit {
                format!("{value:.0}°")
            } else {
                rotation_readout(value)
            };
            let (slider, readout) = ds::slider(
                parent,
                slider_text(label, theme.fg),
                slider_text(shown, ds::DIM),
                value,
                start,
                end,
            );
            parent
                .commands()
                .entity(slider)
                .insert((
                    SunSlider {
                        orbit,
                        readout,
                        elevation,
                    },
                    AccessibleLabel(label.into()),
                ))
                .observe(sun_slider_changed);
        }
        let panel = parent.target_entity();
        parent.commands().entity(elevation).insert((
            slider_text(elevation_readout(&path), ds::DIM),
            ChildOf(panel),
        ));
        button(
            parent,
            theme,
            "Location",
            Action::ToggleLocation,
            view.locating,
        );
        if view.locating {
            for (label, which, value) in [
                ("Latitude (°)", WorldNumber::Latitude, path.latitude_deg),
                ("Axial tilt (°)", WorldNumber::Tilt, path.axial_tilt_deg),
                ("North (°)", WorldNumber::North, path.north_deg),
                ("Sun size (°)", WorldNumber::SunSize, path.size_deg),
                ("Sunlight (lx)", WorldNumber::Sunlight, path.illuminance_lx),
            ] {
                number(parent, label, which, value.to_string());
            }
        }
    } else {
        button(parent, theme, "Add sun", Action::AddSun, false);
    }
    text(parent, "BODY", 11., ds::DIM);
    number(
        parent,
        "Radius (km)",
        WorldNumber::Radius,
        air.radius_km.to_string(),
    );
    number(
        parent,
        "Height (km)",
        WorldNumber::Height,
        air.height_km.to_string(),
    );
    color_field(
        parent,
        theme,
        "Ground albedo",
        WorldColor::Albedo,
        air.ground_albedo,
    );
    number(
        parent,
        "Sky light",
        WorldNumber::SkyLight,
        air.sky_light.to_string(),
    );
    let values = air
        .air
        .clone()
        .unwrap_or_else(|| mapper::Air::preset(air.planet));
    text(parent, "GAS", 11., ds::DIM);
    color_field(parent, theme, "Color", WorldColor::Gas, values.gas_color);
    for (label, which, value) in [
        ("Thickness", WorldNumber::GasThickness, values.gas_thickness),
        (
            "Scale height (km)",
            WorldNumber::GasHeight,
            values.gas_scale_height_km,
        ),
    ] {
        number(parent, label, which, value.to_string());
    }
    text(parent, "DUST AND HAZE", 11., ds::DIM);
    color_field(parent, theme, "Color", WorldColor::Dust, values.dust_color);
    for (label, which, value) in [
        (
            "Thickness",
            WorldNumber::DustThickness,
            values.dust_thickness,
        ),
        (
            "Scale height (km)",
            WorldNumber::DustHeight,
            values.dust_scale_height_km,
        ),
        ("Forward scatter", WorldNumber::Forward, values.dust_forward),
    ] {
        number(parent, label, which, value.to_string());
    }
    text(parent, "ABSORPTION", 11., ds::DIM);
    color_field(
        parent,
        theme,
        "Color",
        WorldColor::Absorber,
        values.absorber_color,
    );
    number(
        parent,
        "Thickness",
        WorldNumber::AbsorberThickness,
        values.absorber_thickness.to_string(),
    );
    text(parent, "RENDERING", 11., ds::DIM);
    let field = world_row(parent, theme, "Rendering");
    parent.commands().entity(field).with_children(|anchor| {
        let menu = DesktopMenu::SkyRendering;
        let choices = [
            ("Lookup", SkyRendering::Lookup),
            ("Ray marched", SkyRendering::Raymarched),
        ];
        let current = choices
            .iter()
            .find(|(_, value)| *value == air.rendering)
            .map_or("Lookup", |(label, _)| label);
        button(
            anchor,
            theme,
            current,
            Action::Menu(menu),
            view.menu == Some(menu),
        );
        if view.menu == Some(menu) {
            let entries = choices.map(|(label, value)| MenuEntry {
                selected: value == air.rendering,
                ..MenuEntry::new(label, Action::SetSkyRendering(value))
            });
            menu_popup(anchor, theme, entries.into(), px(30), px(0), 120.);
        }
    });
    number(
        parent,
        "Haze (km)",
        WorldNumber::Haze,
        air.haze_km.to_string(),
    );
    number(
        parent,
        "Sky samples",
        WorldNumber::Samples,
        air.sky_samples.to_string(),
    );
    text(parent, "Shown in Lit shading.", 11., ds::DIM);
}

fn commit_world_field(
    keys: Res<ButtonInput<KeyCode>>,
    mut focus: ResMut<InputFocus>,
    inputs: Query<(&WorldNumber, &EditableText)>,
    session: Res<Session>,
    mut view: ResMut<View>,
) {
    let Some((field, input)) = focus.get().and_then(|id| inputs.get(id).ok()) else {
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
    let mut world = workspace.editor.project.world.clone();
    let Some(air) = &mut world.atmosphere else {
        return;
    };
    match field {
        WorldNumber::Radius => air.radius_km = value,
        WorldNumber::Height => air.height_km = value,
        WorldNumber::SkyLight => air.sky_light = value,
        WorldNumber::Haze => air.haze_km = value,
        WorldNumber::Samples => air.sky_samples = value.round().max(0.) as u32,
        WorldNumber::GasThickness => own_air(air).gas_thickness = value,
        WorldNumber::GasHeight => own_air(air).gas_scale_height_km = value,
        WorldNumber::DustThickness => own_air(air).dust_thickness = value,
        WorldNumber::DustHeight => own_air(air).dust_scale_height_km = value,
        WorldNumber::Forward => own_air(air).dust_forward = value,
        WorldNumber::AbsorberThickness => own_air(air).absorber_thickness = value,
        WorldNumber::Latitude
        | WorldNumber::Tilt
        | WorldNumber::North
        | WorldNumber::SunSize
        | WorldNumber::Sunlight => {
            let mut path = sun_path(air);
            match field {
                WorldNumber::Latitude => path.latitude_deg = value,
                WorldNumber::Tilt => path.axial_tilt_deg = value,
                WorldNumber::North => path.north_deg = value,
                WorldNumber::SunSize => path.size_deg = value,
                _ => path.illuminance_lx = value,
            }
            air.sun = Some(path);
        }
    }
    if let Err(error) = workspace.set_world("You".into(), world) {
        view.status = error;
    }
    focus.clear();
    view.ui_generation = None;
}

/// Bevy's Mars medium takes its dust phase from a texture Bevy does not ship.
/// This stands in for it: Henyey-Greenstein lobes that peak more sharply in
/// blue, which gives Mars its blue sunsets.
fn mars_medium() -> ScatteringMedium {
    let phase = FunctionCurve::new(Interval::new(-1., 1.).unwrap_or(Interval::UNIT), |cos| {
        let lobe = |g: f32| {
            let base = 1. + g * g - 2. * g * cos;
            (1. - g * g) / (4. * std::f32::consts::PI * base * base.sqrt())
        };
        LinearRgba::rgb(lobe(0.65), lobe(0.70), lobe(0.76))
    });
    // The image handle is replaced by the curve before it is ever loaded.
    let mut medium = ScatteringMedium::mars(256, 256, Handle::default());
    for term in &mut medium.terms {
        if matches!(term.phase, PhaseFunction::ChromaticTexture(_)) {
            term.phase = PhaseFunction::from_chromatic_curve(phase.clone());
        }
    }
    medium
}

/// How a planet's air scatters light. Hazy Earth, Venus and Titan are not
/// Bevy presets; their coefficients are chosen for the look, not measured.
fn medium(planet: Planet) -> ScatteringMedium {
    match planet {
        Planet::Earth | Planet::Custom => ScatteringMedium::default(),
        Planet::HazyEarth => {
            let mut medium = ScatteringMedium::default();
            // Thicken the aerosol term.
            if let Some(haze) = medium.terms.get_mut(1) {
                haze.scattering *= 8.;
                haze.absorption *= 8.;
            }
            medium
        }
        Planet::Mars => mars_medium(),
        Planet::Venus => thick_medium(
            15.9 / 100.,
            Vec3::new(3.0e-5, 2.6e-5, 1.8e-5),
            Vec3::new(1.0e-6, 6.0e-6, 2.4e-5),
        ),
        Planet::Titan => thick_medium(
            50. / 300.,
            Vec3::new(7.0e-6, 5.0e-6, 3.0e-6),
            Vec3::new(5.0e-7, 2.5e-6, 7.0e-6),
        ),
    }
}

/// A gas layer under a forward-scattering haze that swallows blue.
fn thick_medium(scale: f32, scattering: Vec3, absorption: Vec3) -> ScatteringMedium {
    let term = |absorption, scattering, phase| ScatteringTerm {
        absorption,
        scattering,
        falloff: Falloff::Exponential { scale },
        phase,
    };
    ScatteringMedium::new(
        256,
        256,
        [
            term(
                Vec3::ZERO,
                Vec3::new(5.8e-6, 1.35e-5, 3.31e-5),
                PhaseFunction::Rayleigh,
            ),
            term(
                absorption,
                scattering,
                PhaseFunction::Mie { asymmetry: 0.7 },
            ),
        ],
    )
}

/// The medium for air of the map's own, in a body `height_km` tall.
fn own_medium(air: &mapper::Air, height_km: f32) -> ScatteringMedium {
    let linear = |[r, g, b]: [f32; 3]| {
        let color = Color::srgb(r, g, b).to_linear();
        Vec3::new(color.red, color.green, color.blue)
    };
    // Optical depth straight up becomes a ground coefficient per meter.
    let ground = |thickness: f32, depth_km: f32| thickness / (depth_km * 1000.);
    let exponential = |scale_km: f32| Falloff::Exponential {
        scale: scale_km / height_km,
    };
    let gas = ground(air.gas_thickness, air.gas_scale_height_km);
    let dust = ground(air.dust_thickness, air.dust_scale_height_km);
    ScatteringMedium::new(
        256,
        256,
        [
            ScatteringTerm {
                absorption: Vec3::ZERO,
                scattering: linear(air.gas_color) * gas,
                falloff: exponential(air.gas_scale_height_km),
                phase: PhaseFunction::Rayleigh,
            },
            ScatteringTerm {
                absorption: (Vec3::ONE - linear(air.dust_color)) * dust,
                scattering: linear(air.dust_color) * dust,
                falloff: exponential(air.dust_scale_height_km),
                phase: PhaseFunction::Mie {
                    asymmetry: air.dust_forward,
                },
            },
            // An upper layer like Earth's ozone; its tent covers 0.15 of the height.
            ScatteringTerm {
                absorption: linear(air.absorber_color)
                    * ground(air.absorber_thickness, 0.15 * height_km),
                scattering: Vec3::ZERO,
                falloff: Falloff::Tent {
                    center: 0.75,
                    width: 0.3,
                },
                phase: PhaseFunction::Isotropic,
            },
        ],
    )
}

#[derive(Component)]
struct WorldAtmosphere;

/// Apply the map's clear color, and its atmosphere while Lit shading shows
/// the map's own lights.
fn sync_world(
    mut commands: Commands,
    session: Res<Session>,
    view: Res<View>,
    mut clear: ResMut<ClearColor>,
    mut media: ResMut<Assets<ScatteringMedium>>,
    cameras: Query<Entity, With<Camera3d>>,
    skies: Query<Entity, With<WorldAtmosphere>>,
    mut applied: Local<Option<(mapper::World, bool)>>,
) {
    let Ok(workspace) = session.0.lock() else {
        return;
    };
    let world = &workspace.editor.project.world;
    let lit = view.shading == Shading::Lit;
    if applied
        .as_ref()
        .is_some_and(|(w, l)| w == world && *l == lit)
    {
        return;
    }
    let Ok(camera) = cameras.single() else {
        return;
    };
    *applied = Some((world.clone(), lit));
    let [r, g, b] = world.clear_color;
    clear.0 = Color::srgb(r, g, b);
    for sky in &skies {
        commands.entity(sky).despawn();
    }
    let Some(air) = world.atmosphere.as_ref().filter(|_| lit) else {
        commands
            .entity(camera)
            .remove::<(AtmosphereSettings, AtmosphereEnvironmentMapLight)>()
            .insert(Exposure::default());
        return;
    };
    let radius = air.radius_km * 1000.;
    let [r, g, b] = air.ground_albedo;
    commands.spawn((
        WorldAtmosphere,
        Atmosphere {
            inner_radius: radius,
            outer_radius: radius + air.height_km * 1000.,
            ground_albedo: Vec3::new(r, g, b),
            medium: media.add(match &air.air {
                Some(own) => own_medium(own, air.height_km),
                None => medium(air.planet),
            }),
        },
        Transform::from_translation(Vec3::NEG_Y * radius),
    ));
    commands.entity(camera).insert((
        // The exposure of Bevy's atmosphere example.
        Exposure { ev100: 13. },
        AtmosphereSettings {
            aerial_view_lut_max_distance: air.haze_km * 1000.,
            sky_max_samples: air.sky_samples,
            sky_view_lut_samples: air.sky_samples,
            rendering_method: match air.rendering {
                SkyRendering::Lookup => AtmosphereMode::LookupTexture,
                SkyRendering::Raymarched => AtmosphereMode::Raymarched,
            },
            ..default()
        },
        AtmosphereEnvironmentMapLight {
            intensity: air.sky_light,
            ..default()
        },
    ));
}

fn control_row(
    parent: &mut ChildSpawnerCommands,
    theme: &Theme,
    name: &str,
    property: AxisProperty,
    values: [f32; 3],
    _step: f32,
) {
    text(parent, name, 12., theme.dim);
    parent
        .spawn(Node {
            width: percent(100),
            column_gap: px(5),
            ..default()
        })
        .with_children(|row| {
            let colors = [
                Color::srgb(0.9, 0.55, 0.54),
                Color::srgb(0.55, 0.8, 0.61),
                Color::srgb(0.55, 0.71, 0.94),
            ];
            for (axis, value) in values.into_iter().enumerate() {
                number_field(
                    row,
                    theme,
                    (["X", "Y", "Z"][axis], colors[axis]),
                    value,
                    NumericField { property, axis },
                );
            }
        });
}

/// A numeric field: a framed, right-aligned editor after a short label
/// (empty for none). `marker` goes on the editor.
fn number_field(
    parent: &mut ChildSpawnerCommands,
    theme: &Theme,
    (label, label_color): (&str, Color),
    value: f32,
    marker: impl Bundle,
) {
    parent
        .spawn((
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
            ds::text_frame(),
            BorderColor::all(ds::LINE),
        ))
        .with_children(|field| {
            if !label.is_empty() {
                field.spawn((
                    Text::new(label),
                    SharedText,
                    TextFont {
                        font_size: FontSize::Px(11.),
                        ..default()
                    },
                    TextColor(label_color),
                    Pickable::IGNORE,
                ));
            }
            field.spawn((
                marker,
                ds::text_field(),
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

fn commit_numeric_field(
    keys: Res<ButtonInput<KeyCode>>,
    mut focus: ResMut<InputFocus>,
    inputs: Query<(&NumericField, &EditableText)>,
    session: Res<Session>,
    mut view: ResMut<View>,
) {
    let Some((field, input)) = focus.get().and_then(|id| inputs.get(id).ok()) else {
        return;
    };
    if !keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter]) {
        return;
    }
    let Ok(value) = input.value().to_string().trim().parse::<f32>() else {
        view.status = "Enter a number".into();
        return;
    };
    if !value.is_finite()
        || (matches!(field.property, AxisProperty::Scale | AxisProperty::Size) && value <= 0.)
    {
        view.status = "Enter a finite positive value".into();
        return;
    }
    let Ok(mut workspace) = session.0.lock() else {
        return;
    };
    if let Some(mut entity) = view
        .selected
        .as_ref()
        .and_then(|id| workspace.editor.project.entities.get(id))
        .cloned()
    {
        match field.property {
            AxisProperty::Position => entity.transform.translation[field.axis] = value,
            AxisProperty::Rotation => entity.transform.rotation[field.axis] = value.to_radians(),
            AxisProperty::Scale => entity.transform.scale[field.axis] = value,
            AxisProperty::Size => {
                if let EntityKind::Brush { size, .. } = &mut entity.kind {
                    size[field.axis] = value;
                }
            }
            _ => {}
        }
        let description = format!("Edited {}", entity.name);
        let project = &workspace.editor.project;
        let commands = match project.entities.get(&entity.id) {
            Some(before) => selection::carried(project, before, entity),
            None => vec![entity],
        }
        .into_iter()
        .map(|entity| Command::Put { entity })
        .collect();
        if let Err(error) = workspace.edit("You".into(), description, commands) {
            view.status = error;
        }
    }
    focus.clear();
    view.ui_generation = None;
}

fn activate(
    event: On<Activate>,
    actions: Query<&Action>,
    session: Res<Session>,
    network: Option<Res<Network>>,
    mut view: ResMut<View>,
    mut commands: Commands,
) {
    let Ok(action) = actions.get(event.entity) else {
        return;
    };
    if let Action::Settings(step) = action {
        view.menu = None;
        settings::run(step, &session, &mut view);
        view.ui_generation = None;
        return;
    }
    if let Action::Select(id) = action {
        selection::pick(&mut view, vec![id.clone()]);
        if view.menu.take().is_some() {
            view.ui_generation = None;
        }
        return;
    }
    if matches!(action, Action::ToggleObject(_)) && view.menu.is_none() {
        if let Err(error) = run_action(action, &session, network.as_deref(), &mut view) {
            view.status = error;
            view.ui_generation = None;
        }
        return;
    }
    view.status.clear();
    // Inviting is what starts sharing; a map is private until then.
    let started = if network.is_none() && matches!(action, Action::Invite(_)) {
        match crate::network::Collaboration::host(session.0.clone()) {
            Ok(host) => Some(Network(host)),
            Err(error) => {
                view.status = error;
                view.menu = None;
                view.ui_generation = None;
                return;
            }
        }
    } else {
        None
    };
    let result = run_action(
        action,
        &session,
        network.as_deref().or(started.as_ref()),
        &mut view,
    );
    if let Some(started) = started {
        commands.insert_resource(started);
    }
    if let Err(error) = result {
        view.status = error;
    }
    view.ui_generation = None;
}

fn run_action(
    action: &Action,
    session: &Session,
    network: Option<&Network>,
    view: &mut View,
) -> Result<(), String> {
    let mut workspace = session.0.lock().map_err(|e| e.to_string())?;
    if !matches!(action, Action::Menu(_)) {
        view.menu = None;
    }
    if !matches!(action, Action::PluginFlyout(..) | Action::PluginSet(..)) {
        view.plugin_flyout = None;
    }
    match action {
        Action::Settings(_) => {}
        Action::CutTarget(solid) => {
            let cut = view
                .selected
                .as_ref()
                .and_then(|id| workspace.editor.project.entities.get(id))
                .cloned();
            if let Some(cut) = cut {
                cuts::toggle(&mut workspace, &cut, solid)?;
            }
        }
        Action::Plugin(plugin, tool) => {
            let set = view.plugin_args.get(&(plugin.clone(), tool.clone()));
            view.status = plugins::run(&mut workspace, plugin, tool, set)?;
        }
        Action::PluginBind(id, path, value) => {
            view.status = match plugins::bind(&mut workspace, id, path, value.clone()) {
                Ok(()) => String::new(),
                Err(error) => error,
            };
            view.ui_generation = None;
        }
        Action::PluginPick(plugin, tool) => {
            view.plugin_active = Some((plugin.clone(), tool.clone()));
        }
        Action::PluginMode(mode) => {
            view.plugin_mode = mode.clone();
            view.plugin_active = None;
            view.plugin_press = None;
            view.tool = if mode.is_some() {
                ObjectTool::Plugin
            } else {
                ObjectTool::Transform
            };
            view.brush = None;
            view.pending_entity = None;
            view.drag = None;
        }
        Action::PluginSet(plugin, tool, param, value) => {
            plugins::set(view, plugin, tool, param, value.clone());
        }
        Action::Run(op) => {
            let selected = view.selected.clone();
            let said = runs::act(&mut workspace, &mut view.runs, selected.as_deref(), op)?;
            if !said.is_empty() {
                view.status = said;
                if !matches!(op, runs::Op::Update(_)) {
                    view.selected = None;
                }
            }
        }
        Action::PluginFlyout(plugin, tool) => {
            let key = (plugin.clone(), tool.clone());
            view.plugin_flyout = (view.plugin_flyout.as_ref() != Some(&key)).then_some(key);
        }
        Action::New => {
            workspace.create("Untitled".into())?;
            view.selected = None;
        }
        Action::Open => {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("Mapper map", &["map"])
                .pick_file()
            {
                workspace.open(path)?;
                view.selected = None;
            }
        }
        Action::Save => {
            let path = if workspace.path.is_some() {
                None
            } else {
                let Some(path) = rfd::FileDialog::new()
                    .set_file_name("level.map")
                    .add_filter("Mapper map", &["map"])
                    .save_file()
                else {
                    return Ok(());
                };
                Some(path)
            };
            workspace.save(path)?;
            view.status = "Map saved".into();
        }
        Action::Export => {
            let root = workspace.root()?.to_owned();
            let project = workspace.editor.project.clone();
            drop(workspace);
            if let Some(path) = rfd::FileDialog::new()
                .set_file_name("level.bsn")
                .add_filter("Bevy scene", &["bsn"])
                .save_file()
            {
                mapper::export::export_project(&project, &root, &path)
                    .map_err(|e| e.to_string())?;
                view.status = format!("Exported {}", path.display());
            }
        }
        Action::ToggleField {
            component,
            field,
            draft,
            value,
        } => {
            let entity = if *draft {
                view.pending_entity.clone()
            } else {
                view.selected
                    .as_ref()
                    .and_then(|id| workspace.editor.project.entities.get(id))
                    .cloned()
            };
            if let Some(mut entity) = entity {
                if let Some(fields) = entity
                    .components
                    .get_mut(component)
                    .and_then(serde_json::Value::as_object_mut)
                {
                    fields.insert(field.clone(), serde_json::Value::Bool(*value));
                }
                if let Some(definitions) = &workspace.editor.project.definitions {
                    definitions.validate_components(&entity.components)?;
                }
                if *draft {
                    view.pending_entity = Some(entity);
                } else {
                    workspace.edit(
                        "You".into(),
                        format!("Edited {}", entity.name),
                        vec![Command::Put { entity }],
                    )?;
                }
            }
        }
        Action::Menu(menu) => {
            view.menu = (view.menu != Some(*menu)).then_some(*menu);
            // The light button also picks lights, with the type it shows.
            if *menu == DesktopMenu::LightType {
                view.entity_choice = EntityChoice::Light;
                arm_entity(view, &workspace)?;
            }
        }
        Action::Grid => view.show_grid = !view.show_grid,
        Action::ResetCamera => view.reset_camera = true,
        Action::CameraMode(mode) => view.camera_mode = *mode,
        Action::Presence => view.show_presence = !view.show_presence,
        Action::MoreParticipants => view.show_all_participants = !view.show_all_participants,
        Action::ToggleObject(id) => {
            if let Some(mut entity) = workspace.editor.project.entities.get(id).cloned() {
                entity.hidden = !entity.hidden;
                let previous_generation = workspace.generation;
                workspace.edit(
                    "You".into(),
                    format!("Changed {} visibility", entity.name),
                    vec![Command::Put { entity }],
                )?;
                if view.ui_generation == Some(previous_generation)
                    && workspace.generation == previous_generation + 1
                {
                    view.ui_generation = Some(workspace.generation);
                    view.visibility_updates.push(id.clone());
                }
            }
        }
        Action::PlaceAsset(path) => {
            let id = format!(
                "asset-{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_err(|e| e.to_string())?
                    .as_nanos()
            );
            let name = path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            view.pending_entity = Some(MapEntity::new(
                id,
                name,
                EntityKind::LinkedProp {
                    asset: path.clone(),
                    source: None,
                },
            ));
            view.tool = ObjectTool::Entity;
        }
        Action::LoadDefinitions => {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("Entity definitions", &["json"])
                .pick_file()
            {
                let definitions = mapper::definitions::Definitions::load(&path)?;
                workspace.set_definitions("You".into(), Some(definitions))?;
            }
        }
        Action::SetEntityChoice(choice) => {
            view.entity_choice = choice.clone();
            arm_entity(view, &workspace)?;
        }
        Action::SetLightType(light_type) => {
            view.light_type = *light_type;
            arm_entity(view, &workspace)?;
        }
        Action::AssignModel => {
            let draft = view
                .pending_entity
                .clone()
                .filter(|entity| !entity.components.is_empty());
            let is_draft = draft.is_some();
            let Some(mut entity) = draft.or_else(|| {
                view.selected
                    .as_ref()
                    .and_then(|id| workspace.editor.project.entities.get(id))
                    .cloned()
            }) else {
                return Ok(());
            };
            let Some(kind) = pick_model(&workspace, network)? else {
                return Ok(());
            };
            entity.kind = kind;
            if is_draft {
                view.pending_entity = Some(entity);
            } else {
                workspace.edit(
                    "You".into(),
                    format!("Assigned a model to {}", entity.name),
                    vec![Command::Put { entity }],
                )?;
            }
        }
        Action::Follow(id) => {
            view.follow = if view.follow.as_ref() == Some(id) {
                None
            } else {
                Some(id.clone())
            }
        }
        Action::Suggest(id, value) => network.ok_or("Not connected")?.0.set_suggest(id, *value)?,
        Action::Revoke(id) => network.ok_or("Not connected")?.0.revoke(id)?,
        Action::Invite(agent) => {
            if let Some(path) = rfd::FileDialog::new()
                .set_file_name("mapper-invite.json")
                .save_file()
            {
                // The save dialog has already confirmed replacing a file.
                if path.exists() {
                    std::fs::remove_file(&path).map_err(|e| e.to_string())?;
                }
                network
                    .ok_or("Sharing is not running")?
                    .0
                    .new_invite(*agent, &path)?;
                view.status = format!("Invite saved to {}", path.display());
            }
        }
        Action::ObjectTool(tool) => {
            view.tool = *tool;
            view.brush = None;
            view.pending_entity = None;
            view.drag = None;
            if *tool == ObjectTool::Entity {
                arm_entity(view, &workspace)?;
            }
        }
        Action::SetBrushOperation(next) => {
            if let Some(mut entity) = view
                .selected
                .as_ref()
                .and_then(|id| workspace.editor.project.entities.get(id))
                .cloned()
            {
                if let EntityKind::Brush {
                    operation, targets, ..
                } = &mut entity.kind
                {
                    if operation == next {
                        return Ok(());
                    }
                    *operation = *next;
                    targets.clear();
                    // Follow the operation with the name, unless it was renamed.
                    if entity.name == "Brush" || entity.name == "Cut" {
                        entity.name = match next {
                            BrushOperation::Add => "Brush",
                            BrushOperation::Subtract => "Cut",
                        }
                        .into();
                    }
                    if *next == BrushOperation::Subtract {
                        // Becoming a cut makes it a child of the brush around it.
                        let center = Vec3::from_array(entity.transform.translation);
                        let mut others = workspace.editor.project.clone();
                        others.entities.remove(&entity.id);
                        adopt(&mut entity, &others, center);
                    }
                    workspace.edit(
                        "You".into(),
                        format!("Changed {} operation", entity.name),
                        vec![Command::Put { entity }],
                    )?;
                }
            }
        }
        Action::SetFace(face) => {
            view.face = *face;
            view.menu = None;
            view.ui_generation = None;
        }
        Action::SetMaterial(value) => {
            materials::set_material(view, &mut workspace, value)?;
            view.menu = None;
            view.ui_generation = None;
        }
        Action::ResetFace => materials::reset_face(view, &mut workspace)?,
        Action::Snap => view.snap = !view.snap,
        Action::EnableGridSnap => view.snap = true,
        Action::SetShading(shading) => view.shading = *shading,
        Action::AddSun => {
            let sun = new_sun(&workspace.editor.project.world)?;
            view.selected = Some(sun.id.clone());
            // The sky only shows in Lit shading.
            view.shading = Shading::Lit;
            workspace.edit(
                "You".into(),
                "Added sun".into(),
                vec![Command::Put { entity: sun }],
            )?;
        }
        Action::Tab(tab) => {
            view.tab = *tab;
            view.sidebar_scroll = 0.;
        }
        Action::ToggleLocation => view.locating = !view.locating,
        Action::ToggleOutline(key) => {
            if !view.collapsed.remove(key) {
                view.collapsed.insert(key.clone());
            }
        }
        Action::AddAtmosphere(planet) => {
            let mut world = workspace.editor.project.world.clone();
            let mut atmosphere = mapper::Atmosphere::preset(*planet);
            // The sky needs a sun, and only shows in Lit shading. A sun the
            // map already has stays where it was put.
            let lit = has_sun(&workspace.editor.project);
            if !lit {
                atmosphere.sun = Some(mapper::SunPath::preset(*planet));
            }
            world.atmosphere = Some(atmosphere);
            let sun = if lit { None } else { Some(new_sun(&world)?) };
            let commands = sun.map(|entity| Command::Put { entity });
            workspace.change_world("You".into(), world, commands.into_iter().collect())?;
            view.shading = Shading::Lit;
        }
        Action::RemoveAtmosphere => {
            let mut world = workspace.editor.project.world.clone();
            let strength = world
                .atmosphere
                .take()
                .and_then(|a| a.sun)
                .map_or(lux::RAW_SUNLIGHT, |sun| sun.illuminance_lx);
            // Sunlight at daylight strength washes out a map with no sky.
            let suns: Vec<_> = workspace
                .editor
                .project
                .entities
                .values()
                .filter(|entity| is_daylight_sun(entity, strength))
                .map(|entity| Command::Delete {
                    id: entity.id.clone(),
                })
                .collect();
            workspace.change_world("You".into(), world, suns)?;
        }
        Action::SetSkyRendering(rendering) => {
            let mut world = workspace.editor.project.world.clone();
            if let Some(air) = &mut world.atmosphere {
                air.rendering = *rendering;
            }
            workspace.set_world("You".into(), world)?;
        }
        Action::Select(id) => selection::pick(view, vec![id.clone()]),
        Action::SelectGroup(group) => {
            selection::pick(view, selection::members(&workspace.editor.project, group))
        }
        Action::Preview(id) => view.proposal = (view.proposal != Some(*id)).then_some(*id),
        Action::Review(id, accepted) => {
            workspace.review(*id, *accepted)?;
            view.proposal = None;
        }
        // "Import linked asset…" places a new prop from a model file.
        Action::Add => {
            if let Some(kind) = pick_model(&workspace, network)? {
                let name = match &kind {
                    EntityKind::LinkedProp { asset, .. } => {
                        asset.file_stem().map(|s| s.to_string_lossy().into_owned())
                    }
                    _ => None,
                };
                let mut entity = new_object(AddKind::Entity)?;
                entity.name = name.unwrap_or_else(|| "Linked prop".into());
                entity.kind = kind;
                view.pending_entity = Some(entity);
                view.tool = ObjectTool::Entity;
                view.status = "Click a surface to place entity · Esc cancels".into();
            }
        }
        Action::Adjust(property, axis, delta) => {
            if let Some(mut entity) = view
                .selected
                .as_ref()
                .and_then(|id| workspace.editor.project.entities.get(id))
                .cloned()
            {
                let before = entity.clone();
                adjust(&mut entity, *property, *axis, *delta);
                let description = format!("Edited {}", entity.name);
                let commands = selection::carried(&workspace.editor.project, &before, entity)
                    .into_iter()
                    .map(|entity| Command::Put { entity })
                    .collect();
                workspace.edit("You".into(), description, commands)?;
            }
        }
        Action::EditInModeler | Action::LinkSource => {
            let Some(mut entity) = view
                .selected
                .as_ref()
                .and_then(|id| workspace.editor.project.entities.get(id))
                .cloned()
            else {
                return Ok(());
            };
            let EntityKind::LinkedProp { asset, source } = &mut entity.kind else {
                return Ok(());
            };
            let root = workspace
                .root()?
                .canonicalize()
                .map_err(|e| e.to_string())?;
            if matches!(action, Action::LinkSource) {
                let Some(path) = rfd::FileDialog::new()
                    .set_directory(&root)
                    .add_filter("Modeler source", &["json"])
                    .pick_file()
                else {
                    return Ok(());
                };
                let path = path.canonicalize().map_err(|e| e.to_string())?;
                *source = Some(
                    path.strip_prefix(&root)
                        .map_err(|_| "Choose a Modeler source inside the project folder.")?
                        .to_owned(),
                );
                workspace.edit(
                    "You".into(),
                    "Linked Modeler source".into(),
                    vec![Command::Put { entity }],
                )?;
            } else if let Some(source) = source {
                if view.bridge.is_some() {
                    return Err("A linked Modeler edit is already open.".into());
                }
                let bridge = Bridge::open(&root, source, asset)?;
                view.bridge = Some((root, Mutex::new(bridge)));
                view.status = "Opened linked source in Modeler".into();
            }
        }
    }
    Ok(())
}

fn adjust(entity: &mut MapEntity, property: AxisProperty, axis: usize, delta: f32) {
    match property {
        AxisProperty::Position => entity.transform.translation[axis] += delta,
        AxisProperty::Rotation => entity.transform.rotation[axis] += delta.to_radians(),
        AxisProperty::Scale => {
            entity.transform.scale[axis] = (entity.transform.scale[axis] + delta).max(0.1)
        }
        AxisProperty::Size => {
            if let EntityKind::Brush { size, .. } = &mut entity.kind {
                size[axis] = (size[axis] + delta).max(0.5);
            }
        }
        AxisProperty::Light => {
            if let EntityKind::Light { intensity, .. } = &mut entity.kind {
                // Steps grow with the light, so sunlight is adjustable too.
                *intensity = (*intensity + delta * (*intensity / 750.).max(1.)).max(0.);
            }
        }
    }
}

/// Pick a model file for the open map. Guests upload a GLB to the host.
fn pick_model(
    workspace: &mapper::workspace::Workspace,
    network: Option<&Network>,
) -> Result<Option<EntityKind>, String> {
    if let Some(network) = network.filter(|network| !network.0.is_host()) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("GLB model", &["glb"])
            .pick_file()
        else {
            return Ok(None);
        };
        let asset = network.0.import_glb(&path)?;
        return Ok(Some(EntityKind::LinkedProp {
            asset,
            source: None,
        }));
    }
    let root = workspace
        .root()
        .map_err(|_| "Save the map before importing linked assets.")?;
    let Some(path) = rfd::FileDialog::new()
        .set_directory(root)
        .add_filter("glTF", &["gltf", "glb"])
        .pick_file()
    else {
        return Ok(None);
    };
    let path = path.canonicalize().map_err(|e| e.to_string())?;
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let asset = path
        .strip_prefix(&root)
        .map_err(|_| "Choose an asset inside this map’s project folder.")?
        .to_owned();
    let source = asset.with_extension("model.json");
    let source = root.join(&source).is_file().then_some(source);
    Ok(Some(EntityKind::LinkedProp { asset, source }))
}

/// Build the entity the next viewport click places.
fn arm_entity(view: &mut View, workspace: &mapper::workspace::Workspace) -> Result<(), String> {
    let entity = match &view.entity_choice {
        EntityChoice::Entity => new_object(AddKind::Entity)?,
        EntityChoice::Light => new_object(AddKind::Light(view.light_type))?,
        EntityChoice::Template(id) => {
            let definitions = workspace.editor.project.definitions.as_ref();
            let found = definitions.and_then(|definitions| {
                let template = definitions.templates.iter().find(|t| &t.id == id)?;
                Some((definitions, template))
            });
            // The chosen type can disappear when another map is opened.
            let Some((definitions, template)) = found else {
                view.entity_choice = EntityChoice::Entity;
                return arm_entity(view, workspace);
            };
            let kind = if template.preview == "light" {
                AddKind::Light(LightType::Point)
            } else {
                AddKind::Entity
            };
            let mut entity = new_object(kind)?;
            entity.name = template.label.clone();
            entity.components = definitions.template_components(id)?;
            entity
        }
    };
    view.pending_entity = Some(entity);
    view.status = "Click a surface to place · Esc cancels".into();
    Ok(())
}

/// Bevy's atmosphere is lit by raw sunlight, paired with a daylight camera
/// exposure, so a directional light placed under one starts that bright.
fn daylight_sun(entity: &mut MapEntity, world: &mapper::World) {
    if world.atmosphere.is_some()
        && let EntityKind::Light {
            light_type: LightType::Directional,
            intensity,
            ..
        } = &mut entity.kind
    {
        *intensity = lux::RAW_SUNLIGHT;
    }
}

fn has_sun(project: &mapper::Project) -> bool {
    project.entities.values().any(|entity| {
        matches!(
            entity.kind,
            EntityKind::Light {
                light_type: LightType::Directional,
                ..
            }
        )
    })
}

/// The sun added with an atmosphere, while it keeps its name and strength.
fn is_daylight_sun(entity: &MapEntity, strength: f32) -> bool {
    entity.name == "Sun"
        && matches!(
            entity.kind,
            EntityKind::Light {
                light_type: LightType::Directional,
                intensity,
                ..
            } if intensity == lux::RAW_SUNLIGHT || intensity == strength
        )
}

/// An afternoon sun for the World panel, so its shadows show shape.
fn new_sun(world: &mapper::World) -> Result<MapEntity, String> {
    let mut sun = new_object(AddKind::Light(LightType::Directional))?;
    sun.name = "Sun".into();
    sun.transform.translation = [0., 5., 0.];
    sun.transform.rotation = [
        -std::f32::consts::FRAC_PI_4,
        std::f32::consts::FRAC_PI_6,
        0.,
    ];
    daylight_sun(&mut sun, world);
    if let Some(path) = world.atmosphere.as_ref().and_then(|a| a.sun.as_ref()) {
        sun.transform.rotation = path.light_rotation();
        if let EntityKind::Light { intensity, .. } = &mut sun.kind {
            *intensity = path.illuminance_lx;
        }
    }
    Ok(sun)
}

fn new_object(kind: AddKind) -> Result<MapEntity, String> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let id = format!(
        "{:x}-{:x}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    );
    let mut rotation = [0.; 3];
    let (name, kind) = match kind {
        AddKind::Brush => (
            "Brush",
            EntityKind::Brush {
                operation: BrushOperation::Add,
                size: [4., 2., 2.],
                material: None,
                targets: vec![],
                mapping: Default::default(),
                faces: Default::default(),
                shape: Default::default(),
            },
        ),
        AddKind::Light(light_type) => {
            let (name, intensity) = match light_type {
                LightType::Point => ("Point light", 1800.),
                LightType::Spot => ("Spot light", 4000.),
                LightType::Directional => ("Directional light", 5000.),
                LightType::Rect => ("Rect light", 4000.),
            };
            // Aimed lights start pointing at the floor.
            if !light_type.is_point() {
                rotation[0] = -std::f32::consts::FRAC_PI_2;
            }
            (
                name,
                EntityKind::Light {
                    light_type,
                    color: [1., 0.88, 0.66],
                    intensity,
                    range: 12.,
                },
            )
        }
        AddKind::Entity => (
            "Entity",
            EntityKind::Marker {
                category: "entity".into(),
            },
        ),
    };
    let mut entity = MapEntity::new(id, name, kind);
    entity.transform.rotation = rotation;
    Ok(entity)
}

fn camera(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    window: Query<&Window, With<PrimaryWindow>>,
    focus: Res<InputFocus>,
    editors: Query<(), With<EditableText>>,
    mut view: ResMut<View>,
    mut cameras: Query<(&mut Transform, &mut Projection), With<Camera3d>>,
) {
    if focus.get().is_some_and(|entity| editors.contains(entity)) {
        return;
    }
    let Ok((mut camera, mut projection)) = cameras.single_mut() else {
        return;
    };
    if view.reset_camera {
        *camera = courtyard_camera();
        *projection = view.camera_mode.projection();
        view.reset_camera = false;
    } else if !view.camera_mode.matches(&projection) {
        *projection = view.camera_mode.projection();
    }
    if view.menu.is_some() {
        return;
    }
    if scroll.delta.y != 0.
        && window.single().is_ok_and(|window| {
            window.cursor_position().is_some_and(|cursor| {
                cursor.x > OUTLINE + 12.
                    && cursor.x < window.width() - INSPECTOR - 12.
                    && cursor.y > HEADER + 50.
            })
        })
    {
        let rate = match scroll.unit {
            MouseScrollUnit::Line => 0.09,
            MouseScrollUnit::Pixel => 0.002,
        };
        navigate_camera(&mut camera, &mut projection, Vec3::Z, scroll.delta.y * rate);
    }
    if mouse.pressed(MouseButton::Right) && view.brush.is_none() {
        let (yaw, pitch, _) = camera.rotation.to_euler(EulerRot::YXZ);
        camera.rotation = Quat::from_euler(
            EulerRot::YXZ,
            yaw - motion.delta.x * 0.003,
            (pitch - motion.delta.y * 0.003).clamp(-1.55, 1.55),
            0.,
        );
    }
    let amount = |positive, negative| {
        f32::from(u8::from(keys.pressed(positive))) - f32::from(u8::from(keys.pressed(negative)))
    };
    let input = Vec3::new(
        amount(KeyCode::KeyD, KeyCode::KeyA),
        amount(KeyCode::KeyE, KeyCode::KeyQ),
        amount(KeyCode::KeyW, KeyCode::KeyS),
    );
    let speed_multiplier = if keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight)
    {
        3.
    } else {
        1.
    };
    navigate_camera(
        &mut camera,
        &mut projection,
        input,
        time.delta_secs() * speed_multiplier,
    );
}

fn zoom_orthographic(projection: &mut OrthographicProjection, amount: f32) {
    if amount != 0. {
        projection.scale = (projection.scale * (-amount).exp()).clamp(0.18, 5.);
    }
}

fn navigate_camera(camera: &mut Transform, projection: &mut Projection, input: Vec3, seconds: f32) {
    let horizontal = *camera.right() * input.x;
    let displacement = match projection {
        Projection::Orthographic(ortho) => {
            zoom_orthographic(ortho, input.z * seconds);
            (horizontal + *camera.up() * input.y).normalize_or_zero() * ortho.scale
        }
        _ => (horizontal + Vec3::Y * input.y + *camera.forward() * input.z).normalize_or_zero(),
    };
    camera.translation += displacement * 6. * seconds;
}

fn sync_presence(
    network: Option<Res<Network>>,
    session: Res<Session>,
    time: Res<Time>,
    mut elapsed: Local<f32>,
    mut previous: Local<Option<crate::network::Presence>>,
    mut view: ResMut<View>,
    mut cameras: Query<&mut Transform, With<Camera3d>>,
) {
    let Some(network) = network else { return };
    *elapsed += time.delta_secs();
    if *elapsed < 0.2 {
        return;
    }
    *elapsed = 0.;
    let participants = network.0.participants();
    let roster_changed = participants.len() != view.participants.len()
        || participants.iter().zip(&view.participants).any(|(a, b)| {
            a.id != b.id || a.name != b.name || a.agent != b.agent || a.suggest != b.suggest
        });
    if roster_changed {
        view.ui_generation = None;
    }
    view.participants = participants;
    if let Ok(mut camera) = cameras.single_mut() {
        if let Some(participant) = view
            .follow
            .as_ref()
            .and_then(|id| view.participants.iter().find(|p| &p.id == id))
            .filter(|_| view.drag.is_none() && view.brush.is_none())
        {
            if let Some(other) = &participant.presence.camera {
                camera.translation = Vec3::from_array(other.position);
                camera.rotation = Quat::from_euler(EulerRot::YXZ, other.yaw, other.pitch, 0.);
            } else {
                let location = participant
                    .presence
                    .preview
                    .as_ref()
                    .map(|preview| preview.transform.translation)
                    .or_else(|| {
                        let workspace = session.0.lock().ok()?;
                        participant.presence.selected.iter().find_map(|id| {
                            workspace
                                .editor
                                .project
                                .entities
                                .get(id)
                                .filter(|entity| !entity.hidden)
                                .map(|entity| entity.transform.translation)
                        })
                    });
                if let Some(location) = location {
                    focus_agent_selection(&mut camera, Vec3::from_array(location));
                }
            }
        }
        let (yaw, pitch, _) = camera.rotation.to_euler(EulerRot::YXZ);
        let presence = crate::network::Presence {
            selected: view.selected.iter().cloned().collect(),
            camera: Some(crate::network::CameraPresence {
                position: camera.translation.to_array(),
                yaw,
                pitch,
            }),
            preview: view.drag.as_ref().map(|drag| {
                let mut entity = drag.entity.clone();
                if drag.mode == 0 {
                    entity.transform.translation =
                        (Vec3::from_array(entity.transform.translation) + drag.offset).to_array();
                } else if drag.mode == 1 {
                    entity.transform.rotation[drag.axis] += drag.value;
                } else {
                    entity.transform.scale[drag.axis] =
                        (entity.transform.scale[drag.axis] + drag.value).max(0.1);
                }
                entity
            }),
            action: None,
        };
        if previous.as_ref() != Some(&presence) {
            network.0.publish(presence.clone());
            *previous = Some(presence);
        }
    }
}

fn focus_agent_selection(camera: &mut Transform, target: Vec3) {
    // Keep the local viewing angle so stepping through an agent's selections
    // does not spin the user's view around the scene.
    let distance = (camera.translation - target).length().clamp(3., 12.);
    camera.translation = target - *camera.forward() * distance;
}

fn rebuild_scene(
    mut commands: Commands,
    current: Query<Entity, With<MapDraw>>,
    baked_draws: Query<Entity, (With<MapDraw>, Without<LinkedDraw>, Without<LightDraw>)>,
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
    (mut images, mut textures): (ResMut<Assets<Image>>, Local<materials::Textures>),
) {
    let lighting = lighting_profile(view.shading);
    if let Some(ambient) = ambient.as_mut() {
        if ambient.brightness != lighting.ambient {
            ambient.brightness = lighting.ambient;
        }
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
    let evaluated = if same_context && same_inputs {
        Default::default()
    } else {
        match evaluate(project) {
            Ok(evaluated) => {
                for draw in &baked_draws {
                    commands.entity(draw).despawn();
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
    for mesh in evaluated.meshes {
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
        let mut mesh = mesh;
        mesh.uvs = mapper::material::uvs(project, &mesh, root.unwrap_or(Path::new(".")));
        let id = mesh.entity_id.clone();
        let wire = wire_edges(&mesh);
        let unlit = view.shading == Shading::Fullbright;
        let textured = look.is_some();
        let mut draw = commands.spawn((
            MapDraw(Some(id)),
            wire,
            if view.shading == Shading::Wireframe {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            },
            Mesh3d(meshes.add({
                let mut mesh = to_mesh(mesh);
                if textured {
                    // Normal maps need tangents.
                    let _ = mesh.generate_tangents();
                }
                mesh
            })),
        ));
        match look {
            Some(materials::Look::Terrain(extension)) => {
                draw.insert(MeshMaterial3d(terrains.add(materials::TerrainMaterial {
                    base: StandardMaterial { unlit, ..default() },
                    extension,
                })));
            }
            Some(materials::Look::Procedural(extension)) => {
                draw.insert(MeshMaterial3d(road_materials.add(
                    materials::LayeredMaterial {
                        base: StandardMaterial {
                            unlit,
                            alpha_mode: extension.alpha_mode(),
                            ..default()
                        },
                        extension: *extension,
                    },
                )));
            }
            look => {
                let standard = match look {
                    Some(materials::Look::Standard(standard)) => *standard,
                    _ => StandardMaterial {
                        base_color: if texture.is_some() {
                            Color::WHITE
                        } else {
                            color
                        },
                        base_color_texture: texture,
                        perceptual_roughness: 0.85,
                        emissive: glow.map_or(LinearRgba::BLACK, LinearRgba::from),
                        alpha_mode: if color.alpha() < 1. {
                            AlphaMode::Blend
                        } else {
                            AlphaMode::Opaque
                        },
                        ..default()
                    },
                };
                draw.insert(MeshMaterial3d(
                    materials.add(StandardMaterial { unlit, ..standard }),
                ));
            }
        }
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
                let color = Color::srgb(color[0], color[1], color[2]);
                let (intensity, range) = (*intensity, *range);
                let mut light = commands.spawn((MapDraw(Some(drawn)), LightDraw, transform));
                match light_type {
                    LightType::Point => light.insert(PointLight {
                        color,
                        intensity,
                        range,
                        shadow_maps_enabled: true,
                        ..default()
                    }),
                    LightType::Spot => light.insert(SpotLight {
                        color,
                        intensity,
                        range,
                        shadow_maps_enabled: true,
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

fn asset_path(root: Option<&Path>, path: &Path) -> Option<PathBuf> {
    let root = root?.canonicalize().ok()?;
    let path = root.join(path).canonicalize().ok()?;
    if path.starts_with(root) {
        path.strip_prefix("/").ok().map(Path::to_owned)
    } else {
        None
    }
}

fn to_transform(object: &MapEntity) -> Transform {
    let [x, y, z] = object.transform.rotation;
    Transform {
        translation: Vec3::from_array(object.transform.translation),
        rotation: Quat::from_euler(EulerRot::XYZ, x, y, z),
        scale: Vec3::from_array(object.transform.scale),
    }
}

#[derive(Component)]
struct LinkedPreviewShading;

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
struct WireEdges(Vec<(Vec3, Vec3)>);

fn wire_edges(mesh: &EvaluatedMesh) -> WireEdges {
    let mut edges = Vec::with_capacity(mesh.indices.len());
    for triangle in mesh.indices.chunks_exact(3) {
        let p = [triangle[0], triangle[1], triangle[2]]
            .map(|i| Vec3::from_array(mesh.positions[i as usize]));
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
struct GizmoLine {
    mode: usize,
    axis: usize,
    start: Vec3,
    end: Vec3,
}

/// Move, rotate and scale handles are always shown together.
const TRANSFORM_MODES: [bool; 3] = [true; 3];

fn gizmo_geometry(origin: Vec3, scale: f32, modes: [bool; 3]) -> Vec<GizmoLine> {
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

fn point_segment_distance(point: Vec2, a: Vec2, b: Vec2) -> f32 {
    let delta = b - a;
    let length = delta.length_squared();
    let t = if length > 1e-6 {
        ((point - a).dot(delta) / length).clamp(0., 1.)
    } else {
        0.
    };
    point.distance(a + delta * t)
}

fn gizmo_scale(camera: &Camera, transform: &GlobalTransform, origin: Vec3) -> f32 {
    let unit = origin + *transform.right();
    match (
        camera.world_to_viewport(transform, origin),
        camera.world_to_viewport(transform, unit),
    ) {
        (Ok(a), Ok(b)) => 38. / a.distance(b).max(1.),
        _ => 1.,
    }
}

fn draw_guides(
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
            for tri in indices.chunks_exact(3) {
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
    if view.tool == ObjectTool::Transform {
        if let Some(object) = view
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
    }
    if let Some(activity) = &workspace.latest_activity {
        if view.show_presence && activity.author != "You" {
            for id in &activity.selection {
                if let Some(object) = project.entities.get(id) {
                    gizmos.cube(
                        Transform::from_translation(Vec3::from_array(object.transform.translation)),
                        accent,
                    );
                }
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
    if let Some(id) = view.proposal {
        if let Some(proposal) = workspace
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
}

fn brush_basis(normal: Vec3) -> Option<(Vec3, Vec3, Vec3)> {
    let normal = normal.normalize_or_zero();
    if normal.length_squared() < 0.5 {
        return None;
    }
    let reference = if normal.dot(Vec3::X).abs() < 0.9 {
        Vec3::X
    } else {
        Vec3::Z
    };
    let u = (reference - normal * reference.dot(normal)).normalize();
    Some((normal, u, u.cross(normal).normalize()))
}

impl BrushDraft {
    fn dimensions(&self) -> Vec3 {
        let delta = self.end - self.start;
        Vec3::new(
            delta.dot(self.u).abs(),
            self.height.abs(),
            delta.dot(self.v).abs(),
        )
    }

    /// Pushing into a brush cuts it, anything else adds. `flip` reverses that.
    fn cuts(&self) -> bool {
        let into = self.on_solid && self.extrusion_anchor.is_some() && self.height < 0.;
        into != self.flip
    }

    /// Center, rotation and size of the box. A negative height goes into the
    /// drawing surface. On axis-aligned faces the box stays unrotated, which
    /// cuts require.
    fn solid(&self) -> (Vec3, Quat, Vec3) {
        let rise = self.normal * self.height;
        if self.normal.abs().max_element() > 0.999 {
            let low = self.start.min(self.end);
            let high = self.start.max(self.end);
            let (low, high) = (low.min(low + rise), high.max(high + rise));
            ((low + high) * 0.5, Quat::IDENTITY, high - low)
        } else {
            let rotation = Quat::from_mat3(&Mat3::from_cols(self.u, self.normal, self.v));
            let center = (self.start + self.end + rise) * 0.5;
            (center, rotation, self.dimensions())
        }
    }

    fn lock_footprint(&mut self, cursor: Vec2) -> Result<(), &'static str> {
        if !self.numeric.is_empty() {
            let (width, depth) = self
                .numeric
                .split_once(',')
                .and_then(|(width, depth)| Some((brush_dimension(width)?, brush_dimension(depth)?)))
                .ok_or("Enter positive width and depth separated by a comma")?;
            let delta = self.end - self.start;
            self.end = self.start
                + self.u * width * delta.dot(self.u).signum()
                + self.v * depth * delta.dot(self.v).signum();
        }
        let dimensions = self.dimensions();
        if dimensions.x <= f32::EPSILON || dimensions.z <= f32::EPSILON {
            return Err("Choose a footprint with width and depth");
        }
        self.extrusion_anchor = Some(cursor);
        self.numeric.clear();
        Ok(())
    }
}

/// Whether `point` lies in an unrotated additive brush, the kind cuts apply to.
/// Make `cut` a child of the solid brush at `point`, in that brush's group.
fn adopt(cut: &mut MapEntity, project: &mapper::Project, point: Vec3) {
    let Some(solid) = solid_at(project, point) else {
        return;
    };
    cut.group.clone_from(&solid.group);
    if let EntityKind::Brush { targets, .. } = &mut cut.kind {
        *targets = vec![solid.id.clone()];
    }
}

fn inside_solid(project: &mapper::Project, point: Vec3) -> bool {
    solid_at(project, point).is_some()
}

fn solid_at(project: &mapper::Project, point: Vec3) -> Option<&MapEntity> {
    project.entities.values().find(|entity| {
        let EntityKind::Brush {
            operation: BrushOperation::Add,
            size,
            ..
        } = &entity.kind
        else {
            return false;
        };
        let transform = &entity.transform;
        let half = Vec3::from_array(*size) * Vec3::from_array(transform.scale) * 0.5;
        let offset = point - Vec3::from_array(transform.translation);
        !entity.hidden && transform.rotation == [0.; 3] && offset.abs().cmple(half.abs()).all()
    })
}

fn brush_dimension(input: &str) -> Option<f32> {
    let value = input.trim().parse::<f32>().ok()?;
    (value.is_finite() && value > 0.).then_some(value)
}

/// Signed extrusion along the face normal; negative goes into the surface.
fn extrusion_height(pointer_delta: Vec2, projected_normal: Vec2, snap: bool) -> f32 {
    let screen_length_squared = projected_normal.length_squared();
    let mut height = if screen_length_squared >= 16. {
        pointer_delta.dot(projected_normal) / screen_length_squared
    } else {
        -pointer_delta.y * 0.02
    };
    let smallest = if snap {
        height = (height * 2.).round() * 0.5;
        0.5
    } else {
        0.1
    };
    if height.abs() >= smallest {
        height
    } else if height < 0. {
        -smallest
    } else {
        smallest
    }
}

fn update_brush_dimensions(
    view: Res<View>,
    mut labels: Query<&mut Text, With<BrushDimensionsLabel>>,
) {
    let Ok(mut label) = labels.single_mut() else {
        return;
    };
    let next = view.brush.as_ref().map_or_else(String::new, |draft| {
        let dimensions = draft.dimensions();
        let operation = if draft.cuts() { "Cut" } else { "Add" };
        let measurement = if draft.extrusion_anchor.is_some() {
            format!(
                "{:.2} × {:.2} m · Extrusion {:.2} m",
                dimensions.x, dimensions.z, draft.height
            )
        } else {
            format!("Footprint {:.2} × {:.2} m", dimensions.x, dimensions.z)
        };
        let measurement = format!("{operation} · C to switch · {measurement}");
        if draft.numeric.is_empty() {
            measurement
        } else {
            format!("{measurement} · {} ↵", draft.numeric)
        }
    });
    if label.0 != next {
        label.0 = next;
    }
}

fn place_drag(
    window: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    focus: Res<InputFocus>,
    editors: Query<(), With<EditableText>>,
    mut cast: MeshRayCast,
    parents: Query<&ChildOf>,
    drawings: Query<&MapDraw>,
    ui_hover: Query<&Hovered, With<Button>>,
    popovers: Query<(), With<Popover>>,
    session: Res<Session>,
    mut view: ResMut<View>,
) {
    if view.hovered.is_some() {
        view.hovered = None;
    }
    if focus.get().is_some_and(|entity| editors.contains(entity)) {
        return;
    }
    let (Ok(window), Ok((camera, transform))) = (window.single(), cameras.single()) else {
        return;
    };
    if (keys.just_pressed(KeyCode::Escape)
        || (mouse.just_pressed(MouseButton::Right) && view.brush.is_some()))
        && (view.brush.is_some() || view.drag.is_some() || view.pending_entity.is_some())
    {
        view.brush = None;
        view.pending_entity = None;
        view.drag = None;
        view.status = "Edit canceled".into();
        view.ui_generation = None;
        view.scene_revision = None;
        return;
    }
    if mouse.just_released(MouseButton::Left) {
        if let Some(drag) = view.drag.take() {
            if drag.offset != Vec3::ZERO || drag.value != 0. {
                view.scene_revision = None;
            }
            let still = drag.offset.length_squared() <= 0.00001 && drag.value.abs() <= 0.00001;
            // A click on a member of the selection, not a drag, picks it alone.
            if still && drag.mode == 0 && drag.axis == 3 && !drag.others.is_empty() {
                selection::set(&mut view, vec![drag.entity.id.clone()]);
            }
            if !still {
                let Ok(mut workspace) = session.0.lock() else {
                    return;
                };
                let changed = selection::dragged(&drag);
                let description = format!("Transformed {}", drag.entity.name);
                view.status.clear();
                if let Err(error) = workspace.edit_at(
                    drag.base,
                    "You".into(),
                    description,
                    changed
                        .into_iter()
                        .map(|entity| Command::Put { entity })
                        .collect(),
                ) {
                    view.status = error;
                }
                view.ui_generation = None;
            }
        }
    }
    let Some(cursor) = window.cursor_position() else {
        return;
    };
    if ui_hover.iter().any(|hovered| hovered.0) || !popovers.is_empty() {
        return;
    }
    if cursor.x < OUTLINE
        || cursor.x > window.width() - INSPECTOR
        || cursor.y < HEADER + 54.
        || cursor.y > window.height() - 28.
    {
        return;
    }
    let Ok(ray) = camera.viewport_to_world(transform, cursor) else {
        return;
    };
    let ray_settings = if view.shading == Shading::Wireframe {
        MeshRayCastSettings::default().with_visibility(RayCastVisibility::Any)
    } else {
        MeshRayCastSettings::default()
    };
    if view.tool == ObjectTool::Plugin {
        let hits = cast.cast_ray(ray, &ray_settings);
        let point = hits
            .first()
            .map(|(_, hit)| hit.point)
            .or_else(|| {
                ray.intersect_plane(Vec3::ZERO, InfinitePlane3d::new(Vec3::Y))
                    .map(|d| ray.get_point(d))
            })
            .map(|p| if view.snap { (p * 2.).round() * 0.5 } else { p });
        if mouse.just_pressed(MouseButton::Left) && view.plugin_active.is_some() {
            view.plugin_press = point;
        }
        if mouse.just_released(MouseButton::Left)
            && let Some(start) = view.plugin_press.take()
            && let Ok(mut workspace) = session.0.lock()
        {
            let end = point.unwrap_or(start);
            view.status = plugins::run_at(&mut workspace, &view, start, end).unwrap_or_else(|e| e);
            view.ui_generation = None;
        }
        return;
    }
    if view.tool == ObjectTool::Entity && view.pending_entity.is_some() {
        if mouse.just_pressed(MouseButton::Left) {
            let hits = cast.cast_ray(ray, &ray_settings);
            let point = hits.first().map(|(_, hit)| hit.point).or_else(|| {
                ray.intersect_plane(Vec3::ZERO, InfinitePlane3d::new(Vec3::Y))
                    .map(|d| ray.get_point(d))
            });
            if let (Some(point), Some(mut entity)) = (point, view.pending_entity.take()) {
                let point = if view.snap {
                    (point * 2.).round() * 0.5
                } else {
                    point
                };
                // Lights go above the clicked surface so they can light it.
                let lift = if matches!(entity.kind, EntityKind::Light { .. }) {
                    2.5
                } else {
                    0.
                };
                entity.transform.translation = (point + Vec3::Y * lift).to_array();
                let placed = entity.kind.clone();
                if let Ok(mut workspace) = session.0.lock() {
                    view.selected = Some(entity.id.clone());
                    daylight_sun(&mut entity, &workspace.editor.project.world);
                    if let Err(error) = workspace.edit(
                        "You".into(),
                        format!("Added {}", entity.name),
                        vec![Command::Put { entity }],
                    ) {
                        view.status = error;
                    } else if !matches!(placed, EntityKind::LinkedProp { .. }) {
                        if let Err(error) = arm_entity(&mut view, &workspace) {
                            view.status = error;
                        }
                    }
                    view.ui_generation = None;
                }
            }
        }
        return;
    }
    if view.tool == ObjectTool::Brush {
        let snapping = view.snap;
        let existing = view.brush.clone();
        if let Some(mut draft) = existing {
            for (key, ch) in [
                (KeyCode::Digit0, '0'),
                (KeyCode::Digit1, '1'),
                (KeyCode::Digit2, '2'),
                (KeyCode::Digit3, '3'),
                (KeyCode::Digit4, '4'),
                (KeyCode::Digit5, '5'),
                (KeyCode::Digit6, '6'),
                (KeyCode::Digit7, '7'),
                (KeyCode::Digit8, '8'),
                (KeyCode::Digit9, '9'),
                (KeyCode::Period, '.'),
                (KeyCode::Minus, '-'),
                (KeyCode::NumpadSubtract, '-'),
                (KeyCode::Comma, ','),
                (KeyCode::Numpad0, '0'),
                (KeyCode::Numpad1, '1'),
                (KeyCode::Numpad2, '2'),
                (KeyCode::Numpad3, '3'),
                (KeyCode::Numpad4, '4'),
                (KeyCode::Numpad5, '5'),
                (KeyCode::Numpad6, '6'),
                (KeyCode::Numpad7, '7'),
                (KeyCode::Numpad8, '8'),
                (KeyCode::Numpad9, '9'),
                (KeyCode::NumpadDecimal, '.'),
            ] {
                if keys.just_pressed(key) {
                    draft.numeric.push(ch);
                    view.ui_generation = None;
                }
            }
            if keys.just_pressed(KeyCode::KeyC) {
                draft.flip = !draft.flip;
            }
            if keys.just_pressed(KeyCode::Backspace) {
                draft.numeric.pop();
                view.ui_generation = None;
            }
            if let Some(anchor) = draft.extrusion_anchor {
                let center = (draft.start + draft.end) * 0.5;
                let projected_normal = camera
                    .world_to_viewport(transform, center)
                    .and_then(|start| {
                        camera
                            .world_to_viewport(transform, center + draft.normal)
                            .map(|end| end - start)
                    })
                    .unwrap_or_default();
                draft.height = extrusion_height(cursor - anchor, projected_normal, snapping);
            } else {
                if let Some(distance) =
                    ray.intersect_plane(draft.start, InfinitePlane3d::new(draft.normal))
                {
                    let delta = ray.get_point(distance) - draft.start;
                    let mut u = delta.dot(draft.u);
                    let mut v = delta.dot(draft.v);
                    if snapping {
                        u = (u * 2.).round() * 0.5;
                        v = (v * 2.).round() * 0.5;
                    }
                    draft.end = draft.start + draft.u * u + draft.v * v;
                }
            }
            if mouse.just_pressed(MouseButton::Left)
                || keys.just_pressed(KeyCode::Enter)
                || keys.just_pressed(KeyCode::NumpadEnter)
            {
                if draft.extrusion_anchor.is_none() {
                    match draft.lock_footprint(cursor) {
                        Ok(()) => {
                            draft.height = 1.;
                            view.status.clear();
                        }
                        Err(error) => view.status = error.into(),
                    }
                    view.ui_generation = None;
                } else {
                    if !draft.numeric.is_empty() {
                        let height = draft.numeric.trim().parse::<f32>().ok();
                        let Some(height) = height.filter(|h| h.is_finite() && *h != 0.) else {
                            view.status = "Enter a height; negative goes into the surface".into();
                            view.brush = Some(draft);
                            view.ui_generation = None;
                            return;
                        };
                        draft.height = height;
                    }
                    let (center, rotation, size) = draft.solid();
                    let cut = draft.cuts();
                    view.status.clear();
                    let (rx, ry, rz) = rotation.to_euler(EulerRot::XYZ);
                    if let Ok(mut workspace) = session.0.lock() {
                        let kind = AddKind::Brush;
                        if let Ok(mut entity) = new_object(kind) {
                            entity.transform.translation = center.to_array();
                            entity.transform.rotation = [rx, ry, rz];
                            if let EntityKind::Brush {
                                size: dimensions,
                                operation,
                                ..
                            } = &mut entity.kind
                            {
                                *dimensions = size.to_array();
                                if cut {
                                    *operation = BrushOperation::Subtract;
                                    entity.name = "Cut".into();
                                }
                            }
                            if cut {
                                adopt(&mut entity, &workspace.editor.project, center);
                            }
                            view.selected = Some(entity.id.clone());
                            if let Err(error) = workspace.edit(
                                "You".into(),
                                "Drew brush".into(),
                                vec![Command::Put { entity }],
                            ) {
                                view.status = error;
                            }
                        }
                    }
                    view.brush = None;
                    view.ui_generation = None;
                    return;
                }
            }
            view.brush = Some(draft);
        } else if mouse.just_pressed(MouseButton::Left) {
            let hits = cast.cast_ray(ray, &ray_settings);
            let surface = hits
                .first()
                .map(|(_, hit)| (hit.point, hit.normal))
                .or_else(|| {
                    ray.intersect_plane(Vec3::ZERO, InfinitePlane3d::new(Vec3::Y))
                        .map(|d| (ray.get_point(d), Vec3::Y))
                });
            if let Some((point, normal)) = surface {
                let Some((normal, u, v)) = brush_basis(normal) else {
                    return;
                };
                // Snap within the picked plane without moving the face anchor off it.
                let point = if snapping {
                    let pu = point.dot(u);
                    let pv = point.dot(v);
                    point + u * ((pu * 2.).round() * 0.5 - pu) + v * ((pv * 2.).round() * 0.5 - pv)
                } else {
                    point
                };
                let on_solid = session.0.lock().is_ok_and(|workspace| {
                    inside_solid(&workspace.editor.project, point - normal * 0.01)
                });
                view.brush = Some(BrushDraft {
                    on_solid,
                    flip: false,
                    start: point,
                    end: point,
                    normal,
                    u,
                    v,
                    height: 0.,
                    extrusion_anchor: None,
                    numeric: String::new(),
                });
            }
        }
        return;
    }
    if view.tool != ObjectTool::Transform {
        return;
    }
    let snap = view.snap;
    if let Some(drag) = &mut view.drag {
        if drag.mode == 0 && drag.axis < 3 {
            let original = Vec3::from_array(drag.entity.transform.translation);
            let direction = [Vec3::X, Vec3::Y, Vec3::Z][drag.axis];
            if let (Ok(a), Ok(b)) = (
                camera.world_to_viewport(transform, original),
                camera.world_to_viewport(transform, original + direction),
            ) {
                let vector = b - a;
                let amount = (cursor - drag.cursor).dot(vector) / vector.length_squared().max(16.);
                let amount = if snap {
                    (amount * 2.).round() * 0.5
                } else {
                    amount
                };
                let offset = direction * amount;
                if offset != drag.offset {
                    drag.offset = offset;
                    view.scene_revision = None;
                }
            }
            return;
        }
        if drag.mode != 0 {
            let amount = (cursor.x - drag.cursor.x - cursor.y + drag.cursor.y) * 0.01;
            let value = if drag.mode == 1 { amount } else { amount * 0.5 };
            if value != drag.value {
                drag.value = value;
                view.scene_revision = None;
            }
            return;
        }
        if let Some(distance) = ray.intersect_plane(drag.start, InfinitePlane3d::new(Vec3::Y)) {
            let hit = ray.get_point(distance);
            let original = Vec3::from_array(drag.entity.transform.translation);
            let movement = hit - drag.start;
            if movement.length_squared() < 0.0025 && drag.offset.length_squared() < 0.00001 {
                return;
            }
            let proposed = original + movement;
            let proposed = if snap {
                (proposed * 2.).round() * 0.5
            } else {
                proposed
            };
            let offset = (proposed - original).with_y(0.);
            if offset != drag.offset {
                drag.offset = offset;
                view.scene_revision = None;
            }
        }
        return;
    }
    // What a click here would select: the surface under the pointer, or a
    // light, which has no mesh of its own.
    let hit = cast
        .cast_ray(ray, &ray_settings)
        .iter()
        .find_map(|(hit, _)| {
            let mut current = *hit;
            loop {
                if let Ok(draw) = drawings.get(current) {
                    return draw.0.clone();
                }
                current = parents.get(current).ok()?.parent();
            }
        });
    let hit = session.0.lock().ok().and_then(|workspace| {
        let light = workspace.editor.project.entities.values().find(|entity| {
            matches!(entity.kind, EntityKind::Light { .. })
                && !entity.hidden
                && camera
                    .world_to_viewport(transform, Vec3::from_array(entity.transform.translation))
                    .is_ok_and(|point| point.distance(cursor) < 14.)
        });
        light.map(|entity| entity.id.clone()).or(hit)
    });
    view.hovered.clone_from(&hit);
    if !mouse.just_pressed(MouseButton::Left) {
        return;
    }
    if let Some(id) = view.selected.clone() {
        if let Ok(mut workspace) = session.0.lock() {
            if let Some(entity) = workspace
                .editor
                .project
                .entities
                .get(&id)
                .filter(|entity| !entity.hidden)
                .cloned()
            {
                let pivot = selection::center(&view, &workspace.editor.project);
                let origin = pivot.unwrap_or(Vec3::from_array(entity.transform.translation));
                let scale = gizmo_scale(camera, transform, origin);
                let lines = gizmo_geometry(origin, scale, TRANSFORM_MODES);
                let mut best = None;
                let mut nearest = 10.;
                // Arrow and scale heads win at intersections with rotation rings.
                for line in lines.iter().filter(|line| line.mode != 1) {
                    if let Ok(point) = camera.world_to_viewport(transform, line.end) {
                        let distance = point.distance(cursor);
                        if distance < nearest {
                            nearest = distance;
                            best = Some((line.mode, line.axis));
                        }
                    }
                }
                if best.is_none() {
                    for line in &lines {
                        if let (Ok(a), Ok(b)) = (
                            camera.world_to_viewport(transform, line.start),
                            camera.world_to_viewport(transform, line.end),
                        ) {
                            let distance = point_segment_distance(cursor, a, b);
                            if distance < nearest {
                                nearest = distance;
                                best = Some((line.mode, line.axis));
                            }
                        }
                    }
                }
                if let Some((mode, axis)) = best {
                    let others =
                        selection::companions(&view, &workspace.editor.project, &entity.id);
                    view.drag = Some(Drag {
                        others,
                        pivot,
                        base: workspace.edit_base(),
                        entity,
                        start: origin,
                        offset: Vec3::ZERO,
                        mode,
                        axis,
                        cursor,
                        value: 0.,
                    });
                    return;
                }
            }
        }
    }
    let selected = selection::chosen(&view);
    let held = hit.as_ref().filter(|id| selected.contains(id));
    if let Some(id) = held.filter(|_| !view.additive && !view.single) {
        let Ok(mut workspace) = session.0.lock() else {
            return;
        };
        let others = selection::companions(&view, &workspace.editor.project, id);
        let pivot = selection::center(&view, &workspace.editor.project);
        let entities = &workspace.editor.project.entities;
        if let Some(entity) = entities.get(id).cloned() {
            let original = Vec3::from_array(entity.transform.translation);
            if let Some(distance) = ray.intersect_plane(original, InfinitePlane3d::new(Vec3::Y)) {
                view.drag = Some(Drag {
                    base: workspace.edit_base(),
                    entity,
                    others,
                    pivot,
                    start: ray.get_point(distance),
                    offset: Vec3::ZERO,
                    mode: 0,
                    axis: 3,
                    cursor,
                    value: 0.,
                });
            }
        }
        // Dragging keeps the whole selection, with the held object primary.
        let mut ids: Vec<_> = selected.iter().filter(|o| *o != id).cloned().collect();
        ids.push(id.clone());
        selection::set(&mut view, ids);
    } else if let Ok(workspace) = session.0.lock() {
        selection::click(&mut view, &workspace.editor.project, hit);
    }
    if view.menu.take().is_some() {
        view.ui_generation = None;
    }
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
mod tests {
    #[test]
    fn dropping_a_row_moves_the_selection_or_just_that_row() {
        let mut project = mapper::Project::new("t");
        for (id, group) in [("a", None), ("b", None), ("c", Some("Props"))] {
            let kind = mapper::EntityKind::Marker {
                category: "spawn".into(),
            };
            let mut entity = mapper::Entity::new(id, id, kind);
            entity.group = group.map(str::to_owned);
            project.entities.insert(id.into(), entity);
        }
        let view = super::View {
            selected: Some("a".into()),
            ..Default::default()
        };
        assert_eq!(super::regroup(&view, &project, "a", Some("Props")).len(), 1);
        assert_eq!(super::regroup(&view, &project, "c", None).len(), 1);
        assert!(super::regroup(&view, &project, "c", Some("Props")).is_empty());
    }

    #[test]
    fn added_sun_is_daylight_under_an_atmosphere() {
        let world = mapper::World {
            atmosphere: Some(Default::default()),
            ..Default::default()
        };
        let sun = super::new_sun(&world).unwrap();
        assert!(super::is_daylight_sun(&sun, lux::RAW_SUNLIGHT));
        for planet in [
            mapper::Planet::Earth,
            mapper::Planet::HazyEarth,
            mapper::Planet::Mars,
            mapper::Planet::Venus,
            mapper::Planet::Titan,
        ] {
            assert!(!super::medium(planet).terms.is_empty());
        }
        assert!(matches!(
            sun.kind,
            mapper::EntityKind::Light {
                light_type: mapper::LightType::Directional,
                intensity: 130_000.,
                ..
            }
        ));
    }
    #[test]
    fn mars_needs_no_texture() {
        use bevy::light::atmosphere::PhaseFunction;
        assert!(
            super::mars_medium()
                .terms
                .iter()
                .all(|term| !matches!(term.phase, PhaseFunction::ChromaticTexture(_)))
        );
    }
    use super::*;
    #[test]
    fn selecting_an_object_keeps_the_workbench_and_outline_entities() {
        let mut app = App::new();
        let Ok(workspace) = mapper::workspace::Workspace::new(None) else {
            panic!("failed to create test workspace");
        };
        let mut workspace = workspace;
        let object = MapEntity::new(
            "marker",
            "Spawn",
            EntityKind::Marker {
                category: "spawn".into(),
            },
        );
        assert!(
            workspace
                .edit(
                    "test".into(),
                    "add".into(),
                    vec![Command::Put { entity: object }]
                )
                .is_ok()
        );
        app.insert_resource(Session(std::sync::Arc::new(Mutex::new(workspace))))
            .insert_resource(View::default())
            .insert_resource(Theme::shared())
            .add_systems(Update, (rebuild_ui, refresh_selection).chain());
        app.update();

        let world = app.world_mut();
        let mut roots = world.query_filtered::<Entity, With<EditorUi>>();
        let mut rows = world.query_filtered::<Entity, With<SceneRow>>();
        let mut inspectors = world.query_filtered::<Entity, With<SelectionInspector>>();
        let (Ok(root), Ok(row), Ok(inspector)) = (
            roots.single(world),
            rows.single(world),
            inspectors.single(world),
        ) else {
            panic!("workbench entities are missing");
        };
        world.resource_mut::<View>().selected = Some("marker".into());
        app.update();
        let world = app.world();
        assert_eq!(roots.single(world).ok(), Some(root));
        assert_eq!(rows.single(world).ok(), Some(row));
        assert_eq!(inspectors.single(world).ok(), Some(inspector));
        assert!(world.get::<ds::Ui>(row).is_some_and(|ui| ui.on));

        // Opening a menu rebuilds the chrome but keeps the outline's rows.
        let mut view = app.world_mut().resource_mut::<View>();
        view.menu = Some(DesktopMenu::File);
        view.ui_generation = None;
        app.update();
        let world = app.world_mut();
        assert_ne!(roots.single(world).ok(), Some(root));
        assert_eq!(rows.single(world).ok(), Some(row));
        let mut sidebars = world.query_filtered::<&ChildOf, With<Sidebar>>();
        assert!(
            sidebars.single(world).is_ok(),
            "the kept sidebar is placed again"
        );

        // An edit changes what the outline shows, so its rows are new.
        if let Ok(mut workspace) = app.world().resource::<Session>().0.lock() {
            let mut renamed = workspace.editor.project.entities["marker"].clone();
            renamed.name = "Renamed".into();
            assert!(
                workspace
                    .edit(
                        "test".into(),
                        "rename".into(),
                        vec![Command::Put { entity: renamed }]
                    )
                    .is_ok()
            );
        }
        app.update();
        let world = app.world_mut();
        assert!(rows.single(world).is_ok_and(|now| now != row));
    }

    #[test]
    #[ignore = "timing probe"]
    fn time_rebuilds_on_hilly_city() {
        let mut workspace = mapper::workspace::Workspace::new(None).expect("workspace");
        workspace
            .open(
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("examples/hilly-city/hilly-city.map"),
            )
            .expect("open");
        let objects = workspace.editor.project.entities.len();
        let mut app = App::new();
        app.insert_resource(Session(std::sync::Arc::new(Mutex::new(workspace))))
            .insert_resource(View::default())
            .insert_resource(Theme::shared())
            .add_systems(Update, (rebuild_ui, refresh_selection).chain());
        let t = std::time::Instant::now();
        app.update();
        let first = t.elapsed();
        let mut times = vec![];
        for menu in [DesktopMenu::File, DesktopMenu::View, DesktopMenu::File] {
            let mut view = app.world_mut().resource_mut::<View>();
            view.menu = Some(menu);
            view.ui_generation = None;
            let t = std::time::Instant::now();
            app.update();
            times.push(t.elapsed());
        }
        eprintln!("PROBE {objects} objects: first {first:?}, menu rebuilds {times:?}");
    }

    #[test]
    fn toggling_linked_visibility_preserves_outline_and_render_entities() {
        let mut app = App::new();
        let Ok(mut workspace) = mapper::workspace::Workspace::new(None) else {
            panic!("failed to create test workspace");
        };
        let object = MapEntity::new(
            "model",
            "Model",
            EntityKind::LinkedProp {
                asset: PathBuf::from("missing-model.glb"),
                source: None,
            },
        );
        assert!(
            workspace
                .edit(
                    "test".into(),
                    "add".into(),
                    vec![Command::Put { entity: object }]
                )
                .is_ok()
        );
        let session = Session(std::sync::Arc::new(Mutex::new(workspace)));
        app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()))
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .init_resource::<Assets<materials::TerrainMaterial>>()
            .init_resource::<Assets<materials::LayeredMaterial>>()
            .init_resource::<Assets<Image>>()
            .insert_resource(Session(session.0.clone()))
            .insert_resource(View::default())
            .insert_resource(Theme::shared())
            .add_systems(
                Update,
                (rebuild_scene, rebuild_ui, refresh_visibility).chain(),
            );
        app.update();
        let world = app.world_mut();
        let mut rows = world.query_filtered::<Entity, With<SceneRow>>();
        let mut models = world.query_filtered::<Entity, With<LinkedDraw>>();
        let (Ok(row), Ok(model)) = (rows.single(world), models.single(world)) else {
            panic!("missing scene row or linked model placeholder");
        };
        for visibility in [Visibility::Hidden, Visibility::Inherited] {
            let mut view = app.world_mut().resource_mut::<View>();
            assert!(
                run_action(
                    &Action::ToggleObject("model".into()),
                    &session,
                    None,
                    &mut view
                )
                .is_ok()
            );
            app.update();
            let world = app.world();
            assert_eq!(rows.single(world).ok(), Some(row));
            assert_eq!(models.single(world).ok(), Some(model));
            assert_eq!(world.get::<Visibility>(model), Some(&visibility));
        }
    }

    #[test]
    fn inspector_number_click_focuses_the_editor_and_enter_commits() {
        use bevy::input_focus::{AcquireFocus, tab_navigation::acquire_focus_tab_index};

        let Ok(mut workspace) = mapper::workspace::Workspace::new(None) else {
            panic!("failed to create test workspace");
        };
        let entity = MapEntity::new(
            "marker",
            "Marker",
            EntityKind::Marker {
                category: "spawn".into(),
            },
        );
        assert!(
            workspace
                .edit("test".into(), "place".into(), vec![Command::Put { entity }])
                .is_ok()
        );
        let session = std::sync::Arc::new(Mutex::new(workspace));
        let mut app = App::new();
        app.init_resource::<InputFocus>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_observer(acquire_focus_tab_index)
            .insert_resource(Session(session.clone()))
            .insert_resource(View {
                selected: Some("marker".into()),
                ..default()
            })
            .add_systems(Startup, |mut commands: Commands| {
                commands.spawn(Node::default()).with_children(|parent| {
                    control_row(
                        parent,
                        &Theme::shared(),
                        "Position",
                        AxisProperty::Position,
                        [0.; 3],
                        0.5,
                    );
                });
            })
            .add_systems(Update, commit_numeric_field);
        let window = app.world_mut().spawn(Window::default()).id();
        app.update();
        let world = app.world_mut();
        let editor = world
            .query::<(Entity, &NumericField)>()
            .iter(world)
            .find(|(_, field)| field.axis == 0)
            .map(|(entity, _)| entity);
        let Some(editor) = editor else {
            panic!("missing Position X field")
        };
        world.trigger(AcquireFocus {
            focused_entity: editor,
            window,
        });
        assert_eq!(world.resource::<InputFocus>().get(), Some(editor));
        world.entity_mut(editor).insert(EditableText::new("-2.75"));
        world
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::NumpadEnter);
        app.update();
        let Ok(workspace) = session.lock() else {
            panic!("workspace lock")
        };
        assert!(
            (workspace.editor.project.entities["marker"]
                .transform
                .translation[0]
                + 2.75)
                .abs()
                < 1e-5
        );
        assert!(app.world().resource::<InputFocus>().get().is_none());
    }

    #[test]
    fn perspective_is_default_and_forward_moves_the_camera() {
        let mut camera = courtyard_camera();
        let start = camera.translation;
        let forward = *camera.forward();
        let mut projection = View::default().camera_mode.projection();
        assert!(matches!(&projection, Projection::Perspective(_)));
        navigate_camera(&mut camera, &mut projection, Vec3::Z, 0.25);
        assert!((camera.translation - start - forward * 1.5).length() < 1e-5);
        navigate_camera(&mut camera, &mut projection, Vec3::Z, -0.25);
        assert!((camera.translation - start).length() < 1e-5);
    }

    #[test]
    fn orthographic_fly_forward_zooms_and_pan_stays_in_the_view_plane() {
        let mut camera = courtyard_camera();
        let start = camera.translation;
        let mut projection = Projection::Orthographic(courtyard_orthographic_projection());
        navigate_camera(&mut camera, &mut projection, Vec3::Z, 0.25);
        assert!((camera.translation - start).length() < 1e-5);
        assert!(matches!(&projection, Projection::Orthographic(ortho) if ortho.scale < 1.));
        navigate_camera(&mut camera, &mut projection, -Vec3::Z, 0.25);
        assert!((camera.translation - start).length() < 1e-5);
        assert!(
            matches!(&projection, Projection::Orthographic(ortho) if (ortho.scale - 1.).abs() < 1e-5)
        );
        navigate_camera(&mut camera, &mut projection, Vec3::new(1., 1., 0.), 0.25);
        let movement = camera.translation - start;
        assert!(movement.length() > 1.);
        assert!(movement.dot(*camera.forward()).abs() < 1e-5);
    }

    #[test]
    fn renderer_switches_between_studio_and_authored_lights() {
        let mut app = App::new();
        let Ok(mut workspace) = mapper::workspace::Workspace::new(None) else {
            panic!("failed to create test workspace");
        };
        let object = MapEntity::new(
            "lamp",
            "Lamp",
            EntityKind::Light {
                light_type: LightType::Point,
                color: [1., 0.8, 0.6],
                intensity: 400.,
                range: 9.,
            },
        );
        assert!(
            workspace
                .edit(
                    "test".into(),
                    "add".into(),
                    vec![Command::Put { entity: object }],
                )
                .is_ok()
        );
        app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()))
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .init_resource::<Assets<materials::TerrainMaterial>>()
            .init_resource::<Assets<materials::LayeredMaterial>>()
            .init_resource::<Assets<Image>>()
            .insert_resource(Session(std::sync::Arc::new(Mutex::new(workspace))))
            .insert_resource(View::default())
            .init_resource::<Assets<Image>>()
            .add_systems(Startup, setup)
            .add_systems(Update, rebuild_scene);
        app.update();
        let world = app.world_mut();
        let mut studio = world.query_filtered::<&DirectionalLight, With<StudioLight>>();
        let mut authored = world.query_filtered::<&PointLight, With<MapDraw>>();
        assert_eq!(
            studio
                .iter(world)
                .filter(|light| light.illuminance > 0.)
                .count(),
            2
        );
        assert_eq!(authored.iter(world).count(), 0);
        app.world_mut().resource_mut::<View>().shading = Shading::Lit;
        app.update();
        let world = app.world_mut();
        assert!(studio.iter(world).all(|light| light.illuminance == 0.));
        let Ok(light) = authored.single(world) else {
            panic!("missing authored point light");
        };
        assert!((light.intensity - 400.).abs() < 1e-5 && light.shadow_maps_enabled);
        assert!((world.resource::<GlobalAmbientLight>().brightness - 3.).abs() < 1e-5);
        app.world_mut().resource_mut::<View>().shading = Shading::Fullbright;
        app.update();
        let world = app.world_mut();
        assert_eq!(authored.iter(world).count(), 0);
        assert!(studio.iter(world).all(|light| light.illuminance == 0.));
    }

    #[test]
    fn orthographic_depth_includes_geometry_on_both_sides_of_camera() {
        use bevy::camera::CameraProjection;
        let projection = courtyard_orthographic_projection();
        let clip = projection.get_clip_from_view();
        for z in [-500., -1., 0., 1., 500.] {
            let p = clip * Vec4::new(0., 0., z, 1.);
            let depth = p.z / p.w;
            assert!((0.0..=1.0).contains(&depth), "z={z}, depth={depth}");
        }
    }

    #[test]
    fn agent_follow_frames_a_target_without_changing_camera_orientation() {
        let mut camera = Transform::from_xyz(0., 0., 20.);
        let target = Vec3::new(4., 2., -3.);
        focus_agent_selection(&mut camera, target);
        assert_eq!(camera.rotation, Quat::IDENTITY);
        assert_eq!(camera.translation, target + 12. * Vec3::Z);
    }

    #[test]
    fn brush_basis_follows_sloped_surface() {
        let normal = Vec3::new(0.3, 0.8, -0.5).normalize();
        let Some((n, u, v)) = brush_basis(normal) else {
            panic!("valid normal");
        };
        assert!(n.dot(u).abs() < 1e-5 && n.dot(v).abs() < 1e-5 && u.dot(v).abs() < 1e-5);
        assert!((u.cross(n) - v).length() < 1e-5);
        assert!(brush_basis(Vec3::ZERO).is_none());
    }
    #[test]
    fn numeric_brush_dimensions_keep_footprint_direction_and_require_positive_values() {
        let mut draft = BrushDraft {
            start: Vec3::ONE,
            normal: Vec3::Y,
            u: Vec3::X,
            v: Vec3::Z,
            end: Vec3::new(-1., 1., 2.),
            height: 0.,
            extrusion_anchor: None,
            numeric: "2,3".into(),
            on_solid: false,
            flip: false,
        };
        assert!(draft.lock_footprint(Vec2::ONE).is_ok());
        assert_eq!(draft.end, Vec3::new(-1., 1., 4.));
        assert_eq!(draft.extrusion_anchor, Some(Vec2::ONE));
        assert!(draft.numeric.is_empty());
        assert_eq!(brush_dimension("0.25"), Some(0.25));
        for invalid in ["1,2", "0", "NaN", "inf", "-1", ""] {
            assert!(brush_dimension(invalid).is_none());
        }
    }

    #[test]
    fn extrusion_uses_pointer_movement_along_projected_face_normal() {
        let normal = Vec2::new(40., 30.);
        assert_eq!(extrusion_height(Vec2::ZERO, normal, true), 0.5);
        assert_eq!(extrusion_height(normal * 2., normal, false), 2.);
        assert_eq!(extrusion_height(normal * -2., normal, false), -2.);
        assert_eq!(extrusion_height(Vec2::new(0., 50.), Vec2::ZERO, true), -1.);
    }

    #[test]
    fn brushes_extrude_both_ways_and_stay_unrotated_on_walls() {
        let draft = |height| BrushDraft {
            start: Vec3::new(2., 0., 0.),
            end: Vec3::new(2., 1., 3.),
            normal: Vec3::X,
            u: Vec3::Z,
            v: Vec3::Y,
            height,
            extrusion_anchor: None,
            numeric: String::new(),
            on_solid: false,
            flip: false,
        };
        let mut pushed = draft(-1.);
        pushed.extrusion_anchor = Some(Vec2::ZERO);
        assert!(!pushed.cuts(), "empty ground only adds");
        pushed.on_solid = true;
        assert!(pushed.cuts());
        pushed.flip = true;
        assert!(!pushed.cuts());
        for (height, x) in [(1., 2.5), (-1., 1.5)] {
            let (center, rotation, size) = draft(height).solid();
            assert_eq!(center, Vec3::new(x, 0.5, 1.5));
            assert_eq!(rotation, Quat::IDENTITY);
            assert_eq!(size, Vec3::new(1., 1., 3.));
        }
    }
    #[cfg(target_os = "macos")]
    #[test]
    fn titlebar_drag_only_starts_on_blank_header() {
        let mut app = App::new();
        app.init_resource::<ButtonInput<MouseButton>>()
            .add_systems(Update, drag_titlebar);
        let mut window = Window::default();
        window.set_cursor_position(Some(Vec2::new(300., 20.)));
        let window_id = app.world_mut().spawn((window, PrimaryWindow)).id();
        let region = app
            .world_mut()
            .spawn((TitlebarDragRegion, Hovered(true)))
            .id();
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
        assert!(
            app.world_mut()
                .get_mut::<Window>(window_id)
                .is_some_and(|mut w| w.internal.take_move_request())
        );
        app.world_mut().entity_mut(region).insert(Hovered(false));
        app.world_mut().spawn((Button, Hovered(true)));
        app.update();
        assert!(
            app.world_mut()
                .get_mut::<Window>(window_id)
                .is_some_and(|mut w| !w.internal.take_move_request())
        );
        app.world_mut().entity_mut(region).insert(Hovered(true));
        let Some(mut window) = app.world_mut().get_mut::<Window>(window_id) else {
            panic!("missing window")
        };
        window.set_cursor_position(Some(Vec2::new(300., HEADER + 10.)));
        app.update();
        assert!(
            app.world_mut()
                .get_mut::<Window>(window_id)
                .is_some_and(|mut w| !w.internal.take_move_request())
        );
    }
}
