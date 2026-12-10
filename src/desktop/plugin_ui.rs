//! Plugin tools in the editor's chrome, as the editor's view state sees
//! them: the enabled plugins, the settings set for their tools, their modes
//! and menu entries. What they draw is described UI (`plugin_view.rs`); the
//! map's side (running tools, bound edits) is `plugins.rs`.
use super::*;
use mapper::plugin;

pub use super::plugin_script::{UiScript, Where};

/// One enabled plugin: its tools, where it places them, and its `ui`
/// script, which replaces `contributes` when it has one.
#[derive(Clone)]
pub struct Entry {
    pub(super) plugin: String,
    pub(super) tools: Vec<plugin::Tool>,
    pub(super) at: plugin::Contributes,
    pub(super) ui: Option<UiScript>,
    /// Images its tools use as icons, by the name elements give them
    /// (`<plugin>/<file>`).
    pub(super) icons: Vec<(String, plugin_icon::Source)>,
}

impl Entry {
    pub(super) fn tool(&self, id: &str) -> Option<&plugin::Tool> {
        self.tools.iter().find(|t| t.id == id)
    }

    /// The icon name of a tool's button: an editor icon, else one of the
    /// plugin's images, else the generic part.
    pub(super) fn icon(&self, tool: &plugin::Tool) -> String {
        match &tool.icon {
            Some(icon) if is_image(icon) => format!("{}/{icon}", self.plugin),
            Some(icon) => icon.clone(),
            None => "part".into(),
        }
    }
}

/// Whether an icon names an image file rather than an editor icon.
pub(super) fn is_image(icon: &str) -> bool {
    let lower = icon.to_ascii_lowercase();
    lower.ends_with(".svg") || lower.ends_with(".png")
}

pub fn shown(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(v) => v.clone(),
        serde_json::Value::Array(p) => p
            .iter()
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join(", "),
        serde_json::Value::Null => String::new(),
        v => v.to_string(),
    }
}

/// The value a setting has now: what was set here, else its default.
pub fn current(
    view: &View,
    plugin: &str,
    tool: &plugin::Tool,
    param: &plugin::Param,
) -> serde_json::Value {
    view.plugin_args
        .get(&(plugin.to_owned(), tool.id.clone()))
        .and_then(|set| set.get(&param.id))
        .unwrap_or(&param.default)
        .clone()
}

/// Remember a setting for the next run of the tool, and redraw.
pub fn set(view: &mut View, plugin: &str, tool: &str, param: &str, value: serde_json::Value) {
    view.plugin_args
        .entry((plugin.to_owned(), tool.to_owned()))
        .or_default()
        .insert(param.to_owned(), value);
    view.ui_generation = None;
}

/// The modes plugins add: label, plugin, mode.
pub fn modes(view: &View) -> Vec<(String, String, String)> {
    view.plugin_tools
        .iter()
        .flat_map(|e| {
            e.at.modes
                .iter()
                .map(move |m| (m.name.clone(), e.plugin.clone(), m.id.clone()))
        })
        .collect()
}

/// The name of the chosen plugin mode.
pub fn mode_name(view: &View) -> Option<String> {
    let (plugin, mode) = view.plugin_mode.as_ref()?;
    modes(view)
        .into_iter()
        .find(|m| &m.1 == plugin && &m.2 == mode)
        .map(|m| m.0)
}

/// Menu entries: label and action. A `ui` script's menu function returns
/// buttons; their labels and actions are the entries.
pub fn menu(view: &View, which: &str) -> Vec<(String, Action)> {
    let mut entries = Vec::new();
    for entry in &view.plugin_tools {
        let Some(script) = &entry.ui else {
            entries.extend(entry.at.menus.iter().filter(|m| m.menu == which).map(|m| {
                (
                    m.label.clone(),
                    Action::Plugin(entry.plugin.clone(), m.tool.clone()),
                )
            }));
            continue;
        };
        let ctx = plugin_view::context(view, entry, None, &plugin_view::Facts::default());
        let made = script.place(
            Where::Menu(which),
            &ctx,
            &plugin_view::settings(view, entry),
        );
        for button in made.unwrap_or_default() {
            let label = button.props.get("label").and_then(|l| l.as_str());
            let action = button.props.get("action").and_then(|a| a.as_str());
            if let (Some(label), Some(Ok(action))) = (
                label,
                action.map(|a| plugin_view::action_of(&entry.plugin, a)),
            ) {
                entries.push((label.to_owned(), action));
            }
        }
    }
    entries
}
