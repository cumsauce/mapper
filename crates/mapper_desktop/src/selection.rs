//! Selecting, outlining, duplicating, grouping and moving several objects.
//!
//! `View::selected` stays the primary object, which the Inspector and gizmo
//! follow. The rest of a selection is only valid while that primary is.

use super::*;
use bevy::camera::primitives::Aabb;

pub(super) fn chosen(view: &View) -> Vec<String> {
    let Some(primary) = &view.selected else {
        return vec![];
    };
    let mut ids = vec![primary.clone()];
    if view.also.0.as_ref() == Some(primary) {
        ids.extend(view.also.1.iter().filter(|id| *id != primary).cloned());
    }
    ids
}

/// Make `ids` the selection, the last one being primary.
pub(super) fn set(view: &mut View, mut ids: Vec<String>) {
    let primary = ids.pop();
    view.also = (primary.clone(), ids.into_iter().collect());
    view.selected = primary;
    let count = chosen(view).len();
    if count > 1 {
        view.status = format!("{count} selected · ⌘D duplicate · ⌘G group · X delete");
    }
    // Only described panels show the selection (outline, Inspector, status,
    // plugin tools): they are described again in place.
    view.redescribe = true;
}

/// In the viewport a click picks a whole group, and clicking one of its members
/// again picks that one. Option picks one member straight away.
pub(super) fn click(view: &mut View, project: &mapper::Project, hit: Option<String>) {
    let Some(hit) = hit else {
        if !view.additive {
            set(view, vec![]);
        }
        return;
    };
    let group = project.entities.get(&hit).and_then(|e| e.group.clone());
    let mut picked = match group.filter(|_| !view.single) {
        Some(group) => members(project, &group),
        None => vec![],
    };
    picked.retain(|id| *id != hit);
    picked.push(hit);
    pick(view, picked);
}

pub(super) fn members(project: &mapper::Project, group: &str) -> Vec<String> {
    project
        .entities
        .values()
        .filter(|e| e.group.as_deref() == Some(group))
        .map(|e| e.id.clone())
        .collect()
}

/// Select `picked`; with Shift or Command, add it to or remove it from the
/// selection instead.
pub(super) fn pick(view: &mut View, picked: Vec<String>) {
    if view.additive {
        let mut ids = chosen(view);
        let remove = picked.iter().all(|id| ids.contains(id));
        ids.retain(|id| !picked.contains(id));
        if !remove {
            ids.extend(picked);
        }
        set(view, ids);
    } else {
        set(view, picked);
    }
}

pub(super) fn modifiers(keys: Res<ButtonInput<KeyCode>>, mut view: ResMut<View>) {
    let additive = keys.any_pressed([
        KeyCode::ShiftLeft,
        KeyCode::ShiftRight,
        KeyCode::SuperLeft,
        KeyCode::SuperRight,
    ]);
    let single = keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]);
    if view.additive != additive || view.single != single {
        view.additive = additive;
        view.single = single;
    }
}

/// A cut with one target is that brush's child: listed under it, and moved,
/// copied and deleted with it.
pub(super) fn parent_of(entity: &MapEntity) -> Option<&str> {
    match &entity.kind {
        EntityKind::Brush {
            operation: BrushOperation::Subtract,
            targets,
            ..
        } if targets.len() == 1 => Some(&targets[0]),
        _ => None,
    }
}

/// The cuts that belong to any of `ids` but are not among them.
pub(super) fn children(project: &mapper::Project, ids: &[String]) -> Vec<MapEntity> {
    project
        .entities
        .values()
        .filter(|e| {
            !ids.contains(&e.id) && parent_of(e).is_some_and(|p| ids.iter().any(|id| id == p))
        })
        .cloned()
        .collect()
}

/// What moves along with a drag of `primary`: the rest of the selection and
/// every child cut.
pub(super) fn companions(view: &View, project: &mapper::Project, primary: &str) -> Vec<MapEntity> {
    let mut ids = chosen(view);
    if !ids.iter().any(|id| id == primary) {
        ids.push(primary.into());
    }
    let mut others: Vec<MapEntity> = ids
        .iter()
        .filter(|id| *id != primary)
        .filter_map(|id| project.entities.get(id).cloned())
        .collect();
    others.extend(children(project, &ids));
    others
}

/// `after` and its child cuts, carried along from where `before` was.
pub(super) fn carried(
    project: &mapper::Project,
    before: &MapEntity,
    after: MapEntity,
) -> Vec<MapEntity> {
    let quat = |r: [f32; 3]| Quat::from_euler(EulerRot::XYZ, r[0], r[1], r[2]);
    let (from, to) = (&before.transform, &after.transform);
    let turn = quat(to.rotation) * quat(from.rotation).inverse();
    let factor = Vec3::from_array(to.scale) / Vec3::from_array(from.scale);
    let mut all = vec![after.clone()];
    if from != to {
        for mut child in children(project, std::slice::from_ref(&after.id)) {
            let offset =
                Vec3::from_array(child.transform.translation) - Vec3::from_array(from.translation);
            child.transform.translation =
                (Vec3::from_array(to.translation) + turn * (offset * factor)).to_array();
            if to.rotation != from.rotation {
                let (x, y, z) = (turn * quat(child.transform.rotation)).to_euler(EulerRot::XYZ);
                child.transform.rotation = [x, y, z];
            }
            child.transform.scale = (Vec3::from_array(child.transform.scale) * factor).to_array();
            all.push(child);
        }
    }
    all
}

fn entities(view: &View, project: &mapper::Project) -> Vec<MapEntity> {
    chosen(view)
        .iter()
        .filter_map(|id| project.entities.get(id).cloned())
        .collect()
}

fn unused_group(project: &mapper::Project, stem: &str) -> String {
    let used = |name: &str| {
        project
            .entities
            .values()
            .any(|e| e.group.as_deref() == Some(name))
    };
    (1..)
        .map(|n| format!("{stem} {n}"))
        .find(|name| !used(name))
        .unwrap_or_else(|| stem.into())
}

/// Copies one meter along X and Z. Copied groups become new groups.
fn copies(source: &[MapEntity], project: &mapper::Project) -> Result<Vec<MapEntity>, String> {
    let mut groups = std::collections::BTreeMap::new();
    let mut ids = std::collections::BTreeMap::new();
    let mut out = Vec::new();
    for original in source {
        let mut copy = original.clone();
        copy.id = new_object(AddKind::Entity)?.id;
        ids.insert(original.id.clone(), copy.id.clone());
        copy.revision = 0;
        copy.transform.translation[0] += 1.;
        copy.transform.translation[2] += 1.;
        if let Some(group) = &original.group {
            copy.group = Some(
                groups
                    .entry(group.clone())
                    .or_insert_with(|| unused_group(project, "Group"))
                    .clone(),
            );
        }
        out.push(copy);
    }
    // A copied cut keeps cutting the copies of its targets.
    for copy in &mut out {
        if let EntityKind::Brush { targets, .. } = &mut copy.kind {
            for target in targets {
                if let Some(new) = ids.get(target) {
                    *target = new.clone();
                }
            }
        }
    }
    Ok(out)
}

fn put(
    workspace: &mut mapper::workspace::Workspace,
    description: &str,
    entities: Vec<MapEntity>,
) -> Result<(), String> {
    let commands = entities
        .into_iter()
        .map(|entity| Command::Put { entity })
        .collect();
    workspace.edit("You".into(), description.into(), commands)
}

fn insert(
    view: &mut View,
    workspace: &mut mapper::workspace::Workspace,
    source: &[MapEntity],
) -> Result<(), String> {
    if source.is_empty() {
        return Ok(());
    }
    let added = copies(source, &workspace.editor.project)?;
    // Copied cuts stay unselected, following their copied brush.
    let ids = added
        .iter()
        .filter(|e| parent_of(e).is_none_or(|p| !added.iter().any(|a| a.id == p)))
        .map(|e| e.id.clone())
        .collect();
    put(workspace, "Duplicated", added)?;
    set(view, ids);
    Ok(())
}

/// Handle a selection shortcut. `command` is Command or Control.
pub(super) fn shortcut(
    keys: &ButtonInput<KeyCode>,
    command: bool,
    view: &mut View,
    session: &Session,
) -> bool {
    let delete = !command && keys.any_just_pressed([KeyCode::Delete, KeyCode::KeyX]);
    let edit = command
        && keys.any_just_pressed([KeyCode::KeyC, KeyCode::KeyV, KeyCode::KeyD, KeyCode::KeyG]);
    if !delete && !edit {
        return false;
    }
    let Ok(mut workspace) = session.0.lock() else {
        return true;
    };
    let count = chosen(view).len();
    let mut selected = entities(view, &workspace.editor.project);
    selected.extend(children(&workspace.editor.project, &chosen(view)));
    let result = if delete {
        let commands: Vec<_> = selected
            .iter()
            .map(|e| Command::Delete { id: e.id.clone() })
            .collect();
        if commands.is_empty() {
            Ok(())
        } else {
            let result = workspace.edit("You".into(), "Deleted".into(), commands);
            if result.is_ok() {
                set(view, vec![]);
            }
            result
        }
    } else if keys.just_pressed(KeyCode::KeyC) {
        view.clipboard = selected;
        Ok(())
    } else if keys.just_pressed(KeyCode::KeyV) {
        let source = view.clipboard.clone();
        insert(view, &mut workspace, &source)
    } else if keys.just_pressed(KeyCode::KeyD) {
        insert(view, &mut workspace, &selected)
    } else {
        let ungroup = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
        if count < if ungroup { 1 } else { 2 } {
            Ok(())
        } else {
            let name = (!ungroup).then(|| unused_group(&workspace.editor.project, "Group"));
            let changed = selected
                .into_iter()
                .map(|mut entity| {
                    entity.group = name.clone();
                    entity
                })
                .collect();
            put(
                &mut workspace,
                if ungroup { "Ungrouped" } else { "Grouped" },
                changed,
            )
        }
    };
    if let Err(error) = result {
        view.status = error;
    }
    view.ui_generation = None;
    true
}

/// The middle of a selection of several objects, where its gizmo sits and what
/// it turns and scales about. One object, with its cuts, uses its own origin.
pub(super) fn center(view: &View, project: &mapper::Project) -> Option<Vec3> {
    let points: Vec<_> = entities(view, project)
        .iter()
        .map(|e| Vec3::from_array(e.transform.translation))
        .collect();
    (points.len() > 1).then(|| {
        let (min, max) = points.iter().fold((points[0], points[0]), |(min, max), p| {
            (min.min(*p), max.max(*p))
        });
        (min + max) / 2.
    })
}

/// Everything a drag changes. Several objects move, turn and scale about their
/// center along the gizmo's axes; one keeps its own origin and angles.
pub(super) fn dragged(drag: &Drag) -> Vec<MapEntity> {
    if let Some(pivot) = drag.pivot {
        return about(drag, pivot);
    }
    let mut primary = drag.entity.clone();
    let pivot = Vec3::from_array(primary.transform.translation);
    let quat = |r: [f32; 3]| Quat::from_euler(EulerRot::XYZ, r[0], r[1], r[2]);
    let before = quat(primary.transform.rotation);
    let mut factor = Vec3::ONE;
    match drag.mode {
        0 => primary.transform.translation = (pivot + drag.offset).to_array(),
        1 => primary.transform.rotation[drag.axis] += drag.value,
        _ => {
            let old = primary.transform.scale[drag.axis];
            let new = (old + drag.value).max(0.1);
            primary.transform.scale[drag.axis] = new;
            factor[drag.axis] = new / old;
        }
    }
    let turn = quat(primary.transform.rotation) * before.inverse();
    let mut all = vec![primary];
    for mut entity in drag.others.iter().cloned() {
        let at = Vec3::from_array(entity.transform.translation);
        let moved = match drag.mode {
            0 => at + drag.offset,
            1 => {
                let (x, y, z) = (turn * quat(entity.transform.rotation)).to_euler(EulerRot::XYZ);
                entity.transform.rotation = [x, y, z];
                pivot + turn * (at - pivot)
            }
            _ => {
                entity.transform.scale =
                    (Vec3::from_array(entity.transform.scale) * factor).to_array();
                pivot + (at - pivot) * factor
            }
        };
        entity.transform.translation = moved.to_array();
        all.push(entity);
    }
    all
}

fn about(drag: &Drag, pivot: Vec3) -> Vec<MapEntity> {
    let quat = |r: [f32; 3]| Quat::from_euler(EulerRot::XYZ, r[0], r[1], r[2]);
    std::iter::once(&drag.entity)
        .chain(&drag.others)
        .cloned()
        .map(|mut entity| {
            let at = Vec3::from_array(entity.transform.translation);
            let moved = match drag.mode {
                0 => at + drag.offset,
                1 => {
                    let turn = Quat::from_axis_angle(Vec3::AXES[drag.axis], drag.value);
                    let rotation = turn * quat(entity.transform.rotation);
                    let (x, y, z) = rotation.to_euler(EulerRot::XYZ);
                    entity.transform.rotation = [x, y, z];
                    pivot + turn * (at - pivot)
                }
                _ => {
                    let mut factor = Vec3::ONE;
                    factor[drag.axis] = (1. + drag.value).max(0.1);
                    entity.transform.scale =
                        (Vec3::from_array(entity.transform.scale) * factor).to_array();
                    pivot + (at - pivot) * factor
                }
            };
            entity.transform.translation = moved.to_array();
            entity
        })
        .collect()
}

/// White around what a click would select, orange around the selection.
pub(super) fn outlines(
    mut gizmos: Gizmos<TransformGizmos>,
    session: Res<Session>,
    view: Res<View>,
    bounds: Query<(Entity, &Aabb, &GlobalTransform)>,
    drawings: Query<&MapDraw>,
    parents: Query<&ChildOf>,
) {
    let Ok(workspace) = session.0.lock() else {
        return;
    };
    let selected = chosen(&view);
    let hovered = view.hovered.iter().filter(|id| !selected.contains(id));
    let orange = Color::srgb(1., 0.69, 0.28);
    let marks = selected
        .iter()
        .map(|id| (id, orange))
        .chain(hovered.map(|id| (id, Color::srgba(1., 1., 1., 0.7))));
    let dragging: Vec<MapEntity> = view.drag.as_ref().map(dragged).unwrap_or_default();
    for (id, color) in marks {
        let Some(entity) = dragging
            .iter()
            .find(|e| &e.id == id)
            .or_else(|| workspace.editor.project.entities.get(id))
            .filter(|e| !e.hidden)
        else {
            continue;
        };
        // A brush draws its authored box, so cuts can be outlined too.
        if let EntityKind::Brush { size, .. } = &entity.kind {
            let mut box_ = to_transform(entity);
            box_.scale *= Vec3::from_array(*size);
            gizmos.cube(box_, color);
            continue;
        }
        let mut min = Vec3::MAX;
        let mut max = Vec3::MIN;
        for (mesh, aabb, transform) in &bounds {
            let mut current = mesh;
            let owner = loop {
                if let Ok(draw) = drawings.get(current) {
                    break draw.0.as_ref();
                }
                let Ok(parent) = parents.get(current) else {
                    break None;
                };
                current = parent.parent();
            };
            if owner != Some(id) {
                continue;
            }
            for corner in 0..8 {
                let sign = Vec3::new(
                    if corner & 1 == 0 { -1. } else { 1. },
                    if corner & 2 == 0 { -1. } else { 1. },
                    if corner & 4 == 0 { -1. } else { 1. },
                );
                let point = transform.transform_point(Vec3::from(
                    aabb.center + Vec3A::from(sign) * aabb.half_extents,
                ));
                min = min.min(point);
                max = max.max(point);
            }
        }
        let (center, size) = if min.x <= max.x {
            ((min + max) * 0.5, max - min + Vec3::splat(0.04))
        } else {
            (
                Vec3::from_array(entity.transform.translation),
                Vec3::splat(0.4),
            )
        };
        gizmos.cube(Transform::from_translation(center).with_scale(size), color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(session: &Session, view: &mut View, command: bool, keys: &[KeyCode]) {
        let mut input = ButtonInput::default();
        for key in keys {
            input.press(*key);
        }
        assert!(shortcut(&input, command, view, session));
    }

    #[test]
    fn group_duplicate_copy_paste_and_delete_a_selection() {
        let mut workspace = mapper::workspace::Workspace::new(None).unwrap();
        for id in ["a", "b"] {
            let entity = MapEntity::new(
                id,
                id,
                EntityKind::Marker {
                    category: "test".into(),
                },
            );
            put(&mut workspace, "Added", vec![entity]).unwrap();
        }
        let session = Session(std::sync::Arc::new(Mutex::new(workspace)));
        let mut view = View::default();
        let count = |session: &Session| session.0.lock().unwrap().editor.project.entities.len();

        set(&mut view, vec!["a".into(), "b".into()]);
        press(&session, &mut view, true, &[KeyCode::KeyG]);
        // A viewport click picks the group, and Option-click one member.
        let project = session.0.lock().unwrap().editor.project.clone();
        set(&mut view, vec![]);
        click(&mut view, &project, Some("a".into()));
        assert_eq!(chosen(&view).len(), 2);
        view.single = true;
        click(&mut view, &project, Some("a".into()));
        assert_eq!(chosen(&view), ["a"]);
        view.single = false;
        click(&mut view, &project, Some("a".into()));

        press(&session, &mut view, true, &[KeyCode::KeyD]);
        assert_eq!(count(&session), 4);
        assert_eq!(chosen(&view).len(), 2);
        {
            let workspace = session.0.lock().unwrap();
            let copy = &workspace.editor.project.entities[view.selected.as_ref().unwrap()];
            assert_ne!(copy.group, project.entities["a"].group);
            assert!(copy.group.is_some());
        }
        press(&session, &mut view, true, &[KeyCode::KeyC]);
        press(&session, &mut view, true, &[KeyCode::KeyV]);
        assert_eq!(count(&session), 6);
        press(
            &session,
            &mut view,
            true,
            &[KeyCode::ShiftLeft, KeyCode::KeyG],
        );
        {
            let workspace = session.0.lock().unwrap();
            assert!(
                chosen(&view)
                    .iter()
                    .all(|id| workspace.editor.project.entities[id].group.is_none())
            );
        }
        press(&session, &mut view, false, &[KeyCode::KeyX]);
        assert_eq!(count(&session), 4);
        assert!(chosen(&view).is_empty());
    }

    #[test]
    fn a_cut_follows_the_brush_it_cuts() {
        let brush = |id: &str, operation, targets: &[&str]| {
            let mut entity = MapEntity::new(
                id,
                id,
                EntityKind::Brush {
                    operation,
                    size: [2.; 3],
                    material: None,
                    targets: targets.iter().map(|t| t.to_string()).collect(),
                    mapping: Default::default(),
                    faces: Default::default(),
                    shape: Default::default(),
                },
            );
            entity.transform.translation = [0., 1., 0.];
            entity
        };
        let wall = brush("wall", BrushOperation::Add, &[]);
        let mut hole = brush("hole", BrushOperation::Add, &[]);
        adopt(&mut hole, &mapper::Project::new("empty"), Vec3::Y);
        assert!(parent_of(&hole).is_none());
        let mut project = mapper::Project::new("test");
        project.entities.insert("wall".into(), wall.clone());
        let mut hole = brush("hole", BrushOperation::Subtract, &[]);
        adopt(&mut hole, &project, Vec3::Y);
        assert_eq!(parent_of(&hole), Some("wall"));
        project.entities.insert("hole".into(), hole);

        let mut moved = wall.clone();
        moved.transform.translation[0] = 3.;
        let all = carried(&project, &wall, moved);
        assert_eq!(all[1].transform.translation, [3., 1., 0.]);

        let mut workspace = mapper::workspace::Workspace::new(None).unwrap();
        put(
            &mut workspace,
            "Added",
            project.entities.values().cloned().collect(),
        )
        .unwrap();
        let session = Session(std::sync::Arc::new(Mutex::new(workspace)));
        let mut view = View::default();
        set(&mut view, vec!["wall".into()]);
        press(&session, &mut view, true, &[KeyCode::KeyD]);
        {
            let workspace = session.0.lock().unwrap();
            let entities = &workspace.editor.project.entities;
            assert_eq!(entities.len(), 4);
            let copy = view.selected.clone().unwrap();
            assert_eq!(
                entities
                    .values()
                    .filter(|e| parent_of(e) == Some(&copy))
                    .count(),
                1
            );
        }
        press(&session, &mut view, false, &[KeyCode::KeyX]);
        assert_eq!(session.0.lock().unwrap().editor.project.entities.len(), 2);
    }

    #[test]
    fn turning_a_selection_orbits_the_primary() {
        let marker = |id: &str, x: f32| {
            let mut entity = MapEntity::new(
                id,
                id,
                EntityKind::Marker {
                    category: "test".into(),
                },
            );
            entity.transform.translation = [x, 0., 0.];
            entity
        };
        let mut workspace = mapper::workspace::Workspace::new(None).unwrap();
        let mut drag = Drag {
            pivot: None,
            base: workspace.edit_base(),
            entity: marker("a", 0.),
            others: vec![marker("b", 2.)],
            start: Vec3::ZERO,
            offset: Vec3::ZERO,
            mode: 1,
            axis: 1,
            cursor: Vec2::ZERO,
            value: std::f32::consts::FRAC_PI_2,
        };
        let turned = Vec3::from_array(dragged(&drag)[1].transform.translation);
        assert!(turned.distance(Vec3::new(0., 0., -2.)) < 1e-4, "{turned}");
        // About the middle of the two, both swing round.
        drag.pivot = Some(Vec3::X);
        let all = dragged(&drag);
        let at = |i: usize| Vec3::from_array(all[i].transform.translation);
        assert!(at(0).distance(Vec3::new(1., 0., 1.)) < 1e-4, "{}", at(0));
        assert!(at(1).distance(Vec3::new(1., 0., -1.)) < 1e-4, "{}", at(1));
    }
}
