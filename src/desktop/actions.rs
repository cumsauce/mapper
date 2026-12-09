//! Button actions, shortcuts and new objects.

use super::*;

pub(super) fn history_shortcuts(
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

pub(super) fn activate(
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

pub(super) fn run_action(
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

/// Pick a model file for the open map. Guests upload a GLB to the host.
pub(super) fn pick_model(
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
