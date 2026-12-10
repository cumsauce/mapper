//! The sidebar's Scene tab as described UI. Its script (`ui/scene.luau`)
//! reads plain data this module makes (`ctx.scene`), and its `editor:`
//! actions and drops come back here:
//!
//! - actions `editor:tab:<scene | assets | world>`, `editor:select:<id>`,
//!   `editor:select_group:<group>`, `editor:fold:<key>` (key `g:<group>` for
//!   a group, `e:<id>` for a brush with cuts), `editor:visible:<id>`;
//! - drops: a dragged row's payload is its entity id, and a target is
//!   `group:<name>` (that group) or `group:` (ungrouped). Dragging a selected
//!   row takes the whole selection, and cuts go with their brush.
use super::*;
use serde_json::{Value, json};

/// The outline's data: `groups` (sorted, each with `name`, `open`,
/// `selected` when every member is, and its `objects`) and the ungrouped
/// `objects`. An object is `{ id, name, hidden, selected, group, open, cuts }`;
/// `cuts` are the cuts listed under it (those in its group), and `open`
/// whether they show. Plugin runs are records, not objects, so they are left
/// out.
pub fn model(view: &View, project: &mapper::Project) -> Value {
    let chosen = selection::chosen(view);
    let listed = |entity: &&MapEntity| {
        !matches!(entity.kind, EntityKind::PluginRun { .. }) && !nested(project, entity)
    };
    let mut names: Vec<&str> = project
        .entities
        .values()
        .filter(listed)
        .filter_map(|entity| entity.group.as_deref())
        .collect();
    names.sort_unstable();
    names.dedup();
    let groups: Vec<Value> = names
        .into_iter()
        .map(|group| {
            let all = selection::members(project, group)
                .iter()
                .all(|id| chosen.contains(id));
            let objects: Vec<Value> = project
                .entities
                .values()
                .filter(listed)
                .filter(|entity| entity.group.as_deref() == Some(group))
                .map(|entity| object(view, project, &chosen, entity))
                .collect();
            json!({
                "name": group,
                "open": !view.collapsed.contains(&format!("g:{group}")),
                "selected": all,
                "objects": objects,
            })
        })
        .collect();
    let objects: Vec<Value> = project
        .entities
        .values()
        .filter(listed)
        .filter(|entity| entity.group.is_none())
        .map(|entity| object(view, project, &chosen, entity))
        .collect();
    json!({ "groups": groups, "objects": objects })
}

/// One object of the outline, with the cuts listed under it.
fn object(view: &View, project: &mapper::Project, chosen: &[String], entity: &MapEntity) -> Value {
    let cuts: Vec<Value> = selection::children(project, std::slice::from_ref(&entity.id))
        .iter()
        .filter(|child| nested(project, child))
        .map(|child| object(view, project, chosen, child))
        .collect();
    json!({
        "id": entity.id,
        "name": entity.name,
        "hidden": entity.hidden,
        "selected": chosen.contains(&entity.id),
        "group": entity.group,
        "open": !view.collapsed.contains(&format!("e:{}", entity.id)),
        "cuts": cuts,
    })
}

/// Whether the outline lists `entity` under the brush it cuts.
fn nested(project: &mapper::Project, entity: &MapEntity) -> bool {
    selection::parent_of(entity)
        .and_then(|id| project.entities.get(id))
        .is_some_and(|parent| parent.group == entity.group)
}

/// The editor's action for the sidebar's `editor:<name>`; `None` when it is
/// not one of the sidebar's.
pub fn action(name: &str) -> Option<Action> {
    let (verb, arg) = name.split_once(':')?;
    Some(match verb {
        "tab" if arg.starts_with("plugin:") => Action::PluginTab(arg["plugin:".len()..].into()),
        "tab" => Action::Tab(match arg {
            "scene" => SidebarTab::Scene,
            "assets" => SidebarTab::Assets,
            "world" => SidebarTab::World,
            _ => return None,
        }),
        "select" => Action::Select(arg.into()),
        "select_group" => Action::SelectGroup(arg.into()),
        "fold" => Action::ToggleOutline(arg.into()),
        "visible" => Action::ToggleObject(arg.into()),
        _ => return None,
    })
}

/// A row (`drag`, an entity id) dropped on `drop` (`group:<name>`, or
/// `group:` for ungrouped): moved there as one undoable edit.
pub fn drop(session: &Session, view: &mut View, drag: &str, drop: &str) -> Result<(), String> {
    let group = match drop.strip_prefix("group:") {
        Some("") => None,
        Some(group) => Some(group),
        None => return Err(format!("`{drop}` is not a drop target (group:<name>)")),
    };
    let mut workspace = session.0.lock().map_err(|_| "the map is busy")?;
    let commands = outline::regroup(view, &workspace.editor.project, drag, group);
    if commands.is_empty() {
        return Ok(());
    }
    let description = match group {
        Some(group) => format!("Moved to {group}"),
        None => "Removed from group".into(),
    };
    workspace.edit("You".into(), description.clone(), commands)?;
    view.status = description;
    view.ui_generation = None;
    Ok(())
}
