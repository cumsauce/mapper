//! Button actions, shortcuts and new objects.

use super::dialogs::{Ask, lock};
use super::*;

/// Mapper maps, for the open and save dialogs.
const MAP: (&str, &[&str]) = ("Mapper map", &["map"]);

/// Runs on the main thread: ⌘O and ⌘S open native file dialogs, which on
/// macOS deadlock when opened from a worker thread.
pub(super) fn history_shortcuts(
    _main_thread: bevy::ecs::system::NonSendMarker,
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

/// What a button's action does: a Settings step, or anything else through
/// [`run_action`]. Inviting is what starts sharing; a map is private until
/// then, so the first invite starts the network.
pub(super) fn perform(
    action: &Action,
    session: &Session,
    network: Option<&Network>,
    view: &mut View,
    commands: &mut Commands,
) -> Result<(), String> {
    if let Action::Settings(step) = action {
        settings::run(step, session, view);
        return Ok(());
    }
    view.status.clear();
    let started = match action {
        Action::Invite(_) if network.is_none() => Some(Network(
            mapper_network::Collaboration::host(session.0.clone())?,
        )),
        _ => None,
    };
    let result = run_action(action, session, network.or(started.as_ref()), view);
    if let Some(started) = started {
        commands.insert_resource(started);
    }
    result
}

pub(super) fn run_action(
    action: &Action,
    session: &Session,
    network: Option<&Network>,
    view: &mut View,
) -> Result<(), String> {
    let mut workspace = session.0.lock().map_err(|e| e.to_string())?;
    if !matches!(action, Action::PluginFlyout(..)) {
        view.plugin_flyout = None;
    }
    if !matches!(action, Action::Flyout(_)) {
        view.flyout = None;
    }
    match action {
        Action::Settings(_) => {}
        Action::Plugin(plugin, tool) => {
            let selection = crate::selection::chosen(view);
            let set = view.plugin_args.get(&(plugin.clone(), tool.clone()));
            view.status = plugins::run(&mut workspace, plugin, tool, set, &selection)?;
        }
        Action::PluginBind(id, path, value) => {
            view.status = match plugins::bind(&mut workspace, id, path, value.clone()) {
                Ok(()) => String::new(),
                Err(error) => error,
            };
            view.ui_generation = None;
        }
        Action::PluginPick(plugin, tool) => {
            // The active tool decides what the view does; picking it again
            // goes back to moving things.
            let picked = (plugin.clone(), tool.clone());
            if view.plugin_active.as_ref() == Some(&picked) {
                view.plugin_active = None;
                view.tool = ObjectTool::Transform;
            } else {
                view.plugin_active = Some(picked);
                view.tool = ObjectTool::Plugin;
            }
            view.plugin_press = None;
            view.brush = None;
            view.pending_entity = None;
            view.drag = None;
        }
        Action::Run(op) => {
            let selected = view.selected.clone();
            let said = runs::act(&mut workspace, &mut view.runs, selected.as_deref(), op)?;
            if !said.is_empty() {
                view.status = said;
                if !matches!(op, runs::Op::Update(_)) {
                    selection::set(view, Vec::new());
                }
            }
        }
        Action::PluginFlyout(plugin, tool) => {
            let key = (plugin.clone(), tool.clone());
            view.plugin_flyout = (view.plugin_flyout.as_ref() != Some(&key)).then_some(key);
        }
        Action::New => {
            workspace.create("Untitled".into())?;
            selection::set(view, Vec::new());
        }
        Action::Open => view.asking.push(Ask::file(MAP, |path, session, _, view| {
            lock(session)?.open(path)?;
            selection::set(view, Vec::new());
            Ok(())
        })),
        Action::Save if workspace.path.is_some() => {
            workspace.save(None)?;
            view.status = "Map saved".into();
        }
        Action::Save => view.asking.push(
            Ask::save("level.map", |path, session, _, view| {
                lock(session)?.save(Some(path))?;
                view.status = "Map saved".into();
                Ok(())
            })
            .only(MAP),
        ),
        Action::Export => {
            // Only a saved map has a folder its assets are found in.
            workspace.root()?;
            view.asking.push(
                Ask::save("level.bsn", |path, session, _, view| {
                    let (project, root) = {
                        let workspace = lock(session)?;
                        (
                            workspace.editor.project.clone(),
                            workspace.root()?.to_owned(),
                        )
                    };
                    mapper::export::export_project(&project, &root, &path)
                        .map_err(|e| e.to_string())?;
                    view.status = format!("Exported {}", path.display());
                    Ok(())
                })
                .only(("Bevy scene", &["bsn"])),
            );
        }
        Action::Flyout(name) => {
            view.flyout = (view.flyout.as_ref() != Some(name)).then(|| name.clone());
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
                    view.redescribe = true;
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
                    body: Default::default(),
                },
            ));
            view.tool = ObjectTool::Entity;
        }
        Action::LoadDefinitions => view.asking.push(Ask::file(
            ("Entity definitions", &["json"]),
            |path, session, _, _| {
                let definitions = mapper::definitions::Definitions::load(&path)?;
                lock(session)?.set_definitions("You".into(), Some(definitions))
            },
        )),
        Action::SetEntityChoice(choice) => {
            view.entity_choice = choice.clone();
            arm_entity(view, &workspace)?;
        }
        Action::SetLightType(light_type) => {
            // Choosing a type also picks lights.
            view.entity_choice = EntityChoice::Light;
            view.light_type = *light_type;
            arm_entity(view, &workspace)?;
        }
        Action::AssignModel => {
            let ask = pick_model(&workspace, network, |kind, session, view| {
                let mut workspace = lock(session)?;
                let draft = view
                    .pending_entity
                    .clone()
                    .filter(|entity| !entity.components.is_empty());
                let is_draft = draft.is_some();
                let Some(mut entity) = draft.or_else(|| selected_entity(view, &workspace)) else {
                    return Ok(());
                };
                entity.kind = kind;
                if is_draft {
                    view.pending_entity = Some(entity);
                    return Ok(());
                }
                workspace.edit(
                    "You".into(),
                    format!("Assigned a model to {}", entity.name),
                    vec![Command::Put { entity }],
                )
            })?;
            view.asking.push(ask);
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
            let agent = *agent;
            view.asking.push(Ask::save(
                "mapper-invite.json",
                move |path, _, network, view| {
                    // The save dialog has already confirmed replacing a file.
                    if path.exists() {
                        std::fs::remove_file(&path).map_err(|e| e.to_string())?;
                    }
                    network
                        .ok_or("Sharing is not running")?
                        .0
                        .new_invite(agent, &path)?;
                    view.status = format!("Invite saved to {}", path.display());
                    Ok(())
                },
            ));
        }
        Action::ObjectTool(tool) => {
            view.tool = *tool;
            view.plugin_active = None;
            view.plugin_press = None;
            view.brush = None;
            view.pending_entity = None;
            view.drag = None;
            if *tool == ObjectTool::Entity {
                arm_entity(view, &workspace)?;
            }
        }
        Action::ResetFace => materials::reset_face(view, &mut workspace)?,
        Action::Snap => view.snap = !view.snap,
        Action::EnableGridSnap => view.snap = true,
        Action::SetShading(shading) => view.shading = *shading,
        Action::AddSun => {
            let sun = new_sun(&workspace.editor.project.world)?;
            selection::set(view, vec![sun.id.clone()]);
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
        }
        Action::PluginTab(plugin) => {
            view.tab = SidebarTab::Plugin;
            view.plugin_tab = Some(plugin.clone());
        }
        Action::UiFlag(owner, flag) => {
            let key = (owner.clone(), flag.clone());
            if !view.ui_flags.remove(&key) {
                view.ui_flags.insert(key);
            }
        }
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
            let ask = pick_model(&workspace, network, |kind, _, view| {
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
                Ok(())
            })?;
            view.asking.push(ask);
        }
        Action::EditInModeler | Action::LinkSource => modeler_source(action, view, &mut workspace)?,
    }
    Ok(())
}

/// The selected entity, as it is in the map.
fn selected_entity(view: &View, workspace: &mapper::workspace::Workspace) -> Option<MapEntity> {
    view.selected
        .as_ref()
        .and_then(|id| workspace.editor.project.entities.get(id))
        .cloned()
}

/// Switches the selected brush between add and cut, renaming a default name
/// and, for a cut, parenting it to the brush around it.
pub(super) fn set_brush_operation(
    next: BrushOperation,
    view: &View,
    workspace: &mut mapper::workspace::Workspace,
) -> Result<(), String> {
    let next = &next;
    if let Some(mut entity) = selected_entity(view, workspace)
        && let EntityKind::Brush {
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
    Ok(())
}

/// Links a Modeler source to the selected model, or opens the linked one.
fn modeler_source(
    action: &Action,
    view: &mut View,
    workspace: &mut mapper::workspace::Workspace,
) -> Result<(), String> {
    let Some(mut entity) = selected_entity(view, workspace) else {
        return Ok(());
    };
    let EntityKind::LinkedProp { asset, source, .. } = &mut entity.kind else {
        return Ok(());
    };
    let root = workspace
        .root()?
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if matches!(action, Action::LinkSource) {
        let within = root.clone();
        view.asking.push(
            Ask::file(
                ("Modeler source", &["json"]),
                move |path, session, _, view| {
                    let mut workspace = lock(session)?;
                    let Some(mut entity) = selected_entity(view, &workspace) else {
                        return Ok(());
                    };
                    let EntityKind::LinkedProp { source, .. } = &mut entity.kind else {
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
                    )
                },
            )
            .within(&within),
        );
    } else if let Some(source) = source {
        if view.bridge.is_some() {
            return Err("A linked Modeler edit is already open.".into());
        }
        let bridge = Bridge::open(&root, source, asset)?;
        view.bridge = Some((root, Mutex::new(bridge)));
        view.status = "Opened linked source in Modeler".into();
    }
    Ok(())
}

/// Asks for a model file for the open map, then hands `then` the linked
/// prop it makes. Guests upload a GLB to the host.
fn pick_model(
    workspace: &mapper::workspace::Workspace,
    network: Option<&Network>,
    then: impl FnOnce(EntityKind, &Session, &mut View) -> Result<(), String> + Send + Sync + 'static,
) -> Result<Ask, String> {
    if network.is_some_and(|network| !network.0.is_host()) {
        return Ok(Ask::file(
            ("GLB model", &["glb"]),
            |path, session, network, view| {
                let asset = network.ok_or("Not connected")?.0.import_glb(&path)?;
                then(
                    EntityKind::LinkedProp {
                        asset,
                        source: None,
                        body: Default::default(),
                    },
                    session,
                    view,
                )
            },
        ));
    }
    let root = workspace
        .root()
        .map_err(|_| "Save the map before importing linked assets.")?
        .to_owned();
    let within = root.clone();
    Ok(
        Ask::file(("glTF", &["gltf", "glb"]), move |path, session, _, view| {
            let path = path.canonicalize().map_err(|e| e.to_string())?;
            let root = root.canonicalize().map_err(|e| e.to_string())?;
            let asset = path
                .strip_prefix(&root)
                .map_err(|_| "Choose an asset inside this map’s project folder.")?
                .to_owned();
            let source = asset.with_extension("model.json");
            let source = root.join(&source).is_file().then_some(source);
            then(
                EntityKind::LinkedProp {
                    asset,
                    source,
                    body: Default::default(),
                },
                session,
                view,
            )
        })
        .within(&within),
    )
}

/// Build the entity the next viewport click places.
pub(super) fn arm_entity(
    view: &mut View,
    workspace: &mapper::workspace::Workspace,
) -> Result<(), String> {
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
pub(super) fn daylight_sun(entity: &mut MapEntity, world: &mapper::World) {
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

pub(super) fn has_sun(project: &mapper::Project) -> bool {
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
pub(super) fn is_daylight_sun(entity: &MapEntity, strength: f32) -> bool {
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
pub(super) fn new_sun(world: &mapper::World) -> Result<MapEntity, String> {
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

pub(super) fn new_object(kind: AddKind) -> Result<MapEntity, String> {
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
