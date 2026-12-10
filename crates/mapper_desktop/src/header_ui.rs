//! The title bar as described UI. Its script (`ui/header.luau`) reads plain
//! data this module makes (`ctx.header`): the project title and breadcrumb,
//! the File, View and Settings menus (plugins' File and View entries
//! included) and the people on the map. Its buttons send these `editor:`
//! actions:
//!
//! - `open`, `save`, `export`, `load_definitions`, `new_map`: File;
//! - `grid`, `camera:<perspective | orthographic>`, `reset_camera`: View;
//! - `presence`, `invite`, `invite_agent`: Settings (the dialog's pages are
//!   `settings:open:<project | plugins>`, see `settings::action`);
//! - `follow:<participant>`, `more_participants`: the avatars;
//! - `plugin:<plugin>:<action>`: a plugin's menu entry, its action read as
//!   that plugin's (`run:<tool>`, `mode:<mode>`, ...).
use super::*;
use serde_json::{Value, json};

/// Avatars shown before the rest fold into a "+N" button.
const AVATARS: usize = 3;

/// The title bar's data. `network` is the session's link to others, if any;
/// nothing in the bar depends on it yet.
pub fn model(
    view: &View,
    workspace: &mapper::workspace::Workspace,
    _network: Option<&Network>,
) -> Value {
    // The project this map belongs to, when it has a name.
    let project = workspace
        .root()
        .ok()
        .and_then(|folder| mapper::plugin::project(folder).ok())
        .map(|(_, settings)| settings.name)
        .filter(|name| !name.is_empty());
    let file = workspace
        .path
        .as_deref()
        .and_then(Path::file_name)
        .map(|name| name.to_string_lossy().into_owned());
    let shown = if view.show_all_participants {
        usize::MAX
    } else {
        AVATARS
    };
    let participants: Vec<Value> = view
        .participants
        .iter()
        .take(shown)
        .map(|p| {
            json!({
                "id": p.id,
                "name": p.name,
                "initials": initials(&p.name),
                "agent": p.agent,
                "following": view.follow.as_deref() == Some(p.id.as_str()),
                // Picks the avatar's colour, the same for a person every time.
                "seed": p
                    .id
                    .bytes()
                    .fold(0_u32, |n, b| n.wrapping_mul(31).wrapping_add(u32::from(b))),
                "action": format!("editor:follow:{}", p.id),
            })
        })
        .collect();
    json!({
        "title": project_title(workspace),
        "name": workspace.editor.project.name,
        "dirty": workspace.dirty(),
        "project": project,
        "file": file,
        "menus": menus(view),
        "presence": view.show_presence,
        "participants": participants,
        "more": view.participants.len().saturating_sub(AVATARS),
        "show_all": view.show_all_participants,
    })
}

/// Up to two letters of a name, upper case: "Ada Lovelace" is "AL".
fn initials(name: &str) -> String {
    name.split_whitespace()
        .take(2)
        .filter_map(|word| word.chars().next())
        .collect::<String>()
        .to_uppercase()
}

/// One menu entry: `{ label, action, on, shortcut }`; `on` marks a setting
/// that is on.
fn item(label: &str, action: &str, on: bool) -> Value {
    json!({ "label": label, "action": format!("editor:{action}"), "on": on })
}

/// A menu entry with its key: `mac` on macOS, `other` elsewhere.
fn keyed(label: &str, action: &str, mac: &str, other: &str) -> Value {
    let mut entry = item(label, action, false);
    entry["shortcut"] = (if cfg!(target_os = "macos") {
        mac
    } else {
        other
    })
    .into();
    entry
}

/// The bar's menus, `{ label, items }` each, in order.
fn menus(view: &View) -> Value {
    let plugin = |which| {
        menu_items(view, which)
            .into_iter()
            .map(|(label, action)| json!({ "label": label, "action": action, "on": false }))
    };
    let file: Vec<Value> = [
        keyed("Open…", "open", "⌘O", "Ctrl+O"),
        keyed("Save", "save", "⌘S", "Ctrl+S"),
        keyed("Export BSN…", "export", "⇧⌘E", "Ctrl+Shift+E"),
        item("Load entity definitions…", "load_definitions", false),
        item("New map…", "new_map", false),
    ]
    .into_iter()
    .chain(plugin("file"))
    .collect();
    let perspective = view.camera_mode == CameraMode::Perspective;
    let view_items: Vec<Value> = [
        item("Show grid", "grid", view.show_grid),
        item("Perspective", "camera:perspective", perspective),
        item("Orthographic", "camera:orthographic", !perspective),
        item("Reset camera", "reset_camera", false),
    ]
    .into_iter()
    .chain(plugin("view"))
    .collect();
    let settings = [
        item("Show agent presence", "presence", view.show_presence),
        item("Project settings…", "settings:open:project", false),
        item("Plugins…", "settings:open:plugins", false),
        item("Invite…", "invite", false),
        item("Invite agent…", "invite_agent", false),
    ];
    json!([
        { "label": "File", "items": file },
        { "label": "View", "items": view_items },
        { "label": "Settings", "items": settings },
    ])
}

/// Plugins' entries in a menu (`file` or `view`): label, and the editor
/// action that runs it (`editor:plugin:<plugin>:<action>`). A `ui` script's
/// menu function returns buttons; their labels and actions are the entries.
pub fn menu_items(view: &View, which: &str) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    for entry in &view.plugin_tools {
        let action = |a: &str| format!("editor:plugin:{}:{a}", entry.plugin);
        let Some(script) = &entry.ui else {
            entries.extend(
                entry
                    .at
                    .menus
                    .iter()
                    .filter(|m| m.menu == which)
                    .map(|m| (m.label.clone(), action(&format!("run:{}", m.tool)))),
            );
            continue;
        };
        let ctx = plugin_view::context(view, entry, None, &plugin_view::Facts::default());
        let made = script.place(
            plugins::Where::Menu(which),
            &ctx,
            &plugin_view::settings(view, entry),
        );
        for button in made.unwrap_or_default() {
            let label = button.props.get("label").and_then(|l| l.as_str());
            let act = button.props.get("action").and_then(|a| a.as_str());
            // Only entries the plugin could run are listed, as before.
            if let (Some(label), Some(act)) = (label, act)
                && plugin_view::action_of(&entry.plugin, act).is_ok()
            {
                entries.push((label.to_owned(), action(act)));
            }
        }
    }
    entries
}

/// The editor's action for a title bar `editor:<name>`; `None` for a name
/// that is not the bar's.
pub fn action(name: &str) -> Option<Action> {
    if let Some(id) = name.strip_prefix("follow:") {
        return Some(Action::Follow(id.into()));
    }
    if let Some(rest) = name.strip_prefix("plugin:") {
        let (plugin, act) = rest.split_once(':')?;
        return plugin_view::action_of(plugin, act).ok();
    }
    Some(match name {
        "open" => Action::Open,
        "save" => Action::Save,
        "export" => Action::Export,
        "load_definitions" => Action::LoadDefinitions,
        "new_map" => Action::New,
        "grid" => Action::Grid,
        "camera:perspective" => Action::CameraMode(CameraMode::Perspective),
        "camera:orthographic" => Action::CameraMode(CameraMode::Orthographic),
        "reset_camera" => Action::ResetCamera,
        "presence" => Action::Presence,
        "invite" => Action::Invite(false),
        "invite_agent" => Action::Invite(true),
        "more_participants" => Action::MoreParticipants,
        _ => return None,
    })
}
