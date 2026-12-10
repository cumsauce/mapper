//! The Settings dialog: this project's name and which plugins it uses, and
//! the plugins installed for this user. Edits are staged; Done keeps them and
//! closing any other way asks first.
use super::*;
use mapper::plugin;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Project,
    Plugins,
}

#[derive(Clone)]
pub enum Do {
    Open(Page),
    Page(Page),
    Close,
    Done,
    /// Answer the question being asked: no.
    Keep,
    /// Answer it: yes.
    Confirm,
    More,
    Reload,
    Reveal,
    Select(String),
    Check(String),
    Add,
    AddZip,
    Remove,
    Undo,
}

enum Question {
    Discard,
}

pub struct State {
    page: Page,
    /// The folder that holds the project file, once the map is saved.
    folder: Option<PathBuf>,
    library: PathBuf,
    installed: BTreeMap<String, plugin::Manifest>,
    problems: Vec<String>,
    name: String,
    enabled: BTreeSet<String>,
    saved: (String, BTreeSet<String>),
    selected: Option<String>,
    asking: Option<Question>,
    /// The plugin just removed, and whether this project used it.
    removed: Option<(String, bool)>,
    more: bool,
}

impl State {
    fn dirty(&self) -> bool {
        (&self.name, &self.enabled) != (&self.saved.0, &self.saved.1)
    }

    fn reload(&mut self) {
        (self.installed, self.problems) = plugin::installed(&self.library);
        for shipped in plugin::registry::preinstalled() {
            self.installed
                .entry(shipped.id().to_owned())
                .or_insert_with(|| shipped.manifest.clone());
        }
    }
}

fn open(session: &Session, page: Page) -> Result<State, String> {
    let folder = session
        .0
        .lock()
        .map_err(|e| e.to_string())?
        .root()
        .ok()
        .map(PathBuf::from);
    let (name, enabled) = match &folder {
        Some(folder) => {
            let (root, settings) = plugin::project(folder)?;
            let name = if settings.name.is_empty() {
                root.file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
            } else {
                settings.name
            };
            let preinstalled = plugin::registry::preinstalled()
                .iter()
                .map(|p| p.id().to_owned())
                .filter(|id| !settings.disabled.contains(id));
            (
                name,
                settings
                    .plugins
                    .iter()
                    .cloned()
                    .chain(preinstalled)
                    .collect(),
            )
        }
        None => (String::new(), BTreeSet::new()),
    };
    let library = plugin::library()?;
    let mut state = State {
        page,
        folder,
        library,
        installed: BTreeMap::new(),
        problems: Vec::new(),
        saved: (name.clone(), enabled.clone()),
        name,
        enabled,
        selected: None,
        asking: None,
        removed: None,
        more: false,
    };
    state.reload();
    Ok(state)
}

fn reveal(path: &Path) {
    let _ = std::fs::create_dir_all(path);
    let tool = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(tool).arg(path).spawn();
}

pub fn run(action: &Do, session: &Session, view: &mut View) {
    if let Do::Open(page) = action {
        match open(session, *page) {
            Ok(state) => view.settings = Some(state),
            Err(error) => view.status = error,
        }
        return;
    }
    let Some(state) = view.settings.as_mut() else {
        return;
    };
    let mut close = false;
    match action {
        Do::Open(_) => {}
        Do::Page(page) => {
            state.page = *page;
            state.asking = None;
            state.more = false;
        }
        Do::Close => {
            if state.dirty() {
                state.asking = Some(Question::Discard);
            } else {
                close = true;
            }
        }
        Do::Keep => state.asking = None,
        Do::Done => {
            if let Some(folder) = &state.folder {
                let kept = plugin::project(folder).map(|(_, mut s)| {
                    s.name = state.name.clone();
                    // Preinstalled plugins are on unless turned off; the
                    // rest are off unless turned on.
                    let shipped = |id: &String| shipped_plugin(id).is_some();
                    s.plugins = state
                        .enabled
                        .iter()
                        .filter(|id| !shipped(id))
                        .cloned()
                        .collect();
                    s.disabled = plugin::registry::preinstalled()
                        .iter()
                        .map(|p| p.id().to_owned())
                        .filter(|id| !state.enabled.contains(id))
                        .collect();
                    s
                });
                match kept.and_then(|s| plugin::save(folder, s)) {
                    Ok(_) => {
                        plugin::registry::refresh(folder);
                        close = true;
                    }
                    Err(error) => view.status = error,
                }
            } else {
                close = true;
            }
        }
        Do::Confirm => match state.asking.take() {
            Some(Question::Discard) => close = true,
            None => {}
        },
        Do::More => state.more = !state.more,
        Do::Reload => {
            state.more = false;
            state.reload();
        }
        Do::Reveal => {
            state.more = false;
            reveal(&state.library);
        }
        Do::Select(id) => state.selected = Some(id.clone()),
        Do::Check(id) => {
            if state.folder.is_some() && !state.enabled.remove(id) {
                state.enabled.insert(id.clone());
            }
        }
        Do::Add | Do::AddZip => {
            // Installs what was chosen into the dialog's library, if it is
            // still open.
            let install = |from: PathBuf, _: &Session, _: Option<&Network>, view: &mut View| {
                let Some(state) = view.settings.as_mut() else {
                    return Ok(());
                };
                let manifest = plugin::install(&state.library, &from)?;
                state.selected = Some(manifest.id);
                state.reload();
                Ok(())
            };
            view.asking.push(if matches!(action, Do::Add) {
                super::dialogs::Ask::folder(install)
            } else {
                super::dialogs::Ask::file(("Plugin zip", &["zip"]), install)
            });
        }
        Do::Remove => {
            if let Some(id) = state.selected.clone() {
                match plugin::remove(&state.library, &id) {
                    Ok(()) => {
                        let used = state.enabled.remove(&id);
                        // It also leaves this project's file right away.
                        if let Some(folder) = &state.folder {
                            let _ = plugin::enable(&state.library, folder, &id, false);
                            state.saved.1.remove(&id);
                        }
                        state.removed = Some((id, used));
                        state.selected = None;
                        state.reload();
                    }
                    Err(error) => view.status = error,
                }
            }
        }
        Do::Undo => {
            if let Some((id, used)) = state.removed.take() {
                match plugin::restore(&state.library, &id) {
                    Ok(()) => {
                        if used && let Some(folder) = &state.folder {
                            let _ = plugin::enable(&state.library, folder, &id, true);
                            state.enabled.insert(id.clone());
                            state.saved.1.insert(id.clone());
                        }
                        state.selected = Some(id);
                        state.reload();
                    }
                    Err(error) => view.status = error,
                }
            }
        }
    }
    if close {
        view.settings = None;
    }
}

/// What `ui/settings.luau` draws, as `ctx.settings`.
pub fn model(state: &State) -> serde_json::Value {
    use serde_json::json;
    let plugins: Vec<_> = state
        .installed
        .values()
        .map(|m| {
            let shipped = shipped_plugin(&m.id).is_some();
            json!({
                "id": m.id,
                "name": m.name,
                "meta": if shipped { "preinstalled".to_owned() } else { m.version.clone() },
                "selected": state.selected.as_deref() == Some(&m.id),
                "checked": state.enabled.contains(&m.id),
                "checkable": state.folder.is_some(),
                "icon": icon_name(m),
            })
        })
        .collect();
    let selected = state
        .selected
        .as_ref()
        .and_then(|id| state.installed.get(id))
        .map(|m| {
            let tools: Vec<&str> = m.tools.iter().map(|t| t.name.as_str()).collect();
            json!({
                "id": m.id,
                "name": m.name,
                "about": m.about,
                "tools": tools,
                "icon": icon_name(m),
            })
        });
    json!({
        "page": match state.page {
            Page::Project => "project",
            Page::Plugins => "plugins",
        },
        "saved": state.folder.is_some(),
        "project": state.folder.as_ref().map(|folder| json!({
            "file": plugin::PROJECT_FILE,
            "folder": folder.display().to_string(),
        })),
        "name": state.name,
        "plugins": plugins,
        "can_remove": state
            .selected
            .as_ref()
            .is_some_and(|id| shipped_plugin(id).is_none()),
        "removed": state.removed.as_ref().map(|(id, used)| json!({ "id": id, "used": used })),
        "selected": selected,
        "problems": state.problems,
        "asking": state.asking.as_ref().map(|question| match question {
            Question::Discard => "discard",
        }),
        "more": state.more,
    })
}

/// The step a `settings:<do>` or `settings:<do>:<plugin id>` action names.
pub fn action(name: &str) -> Option<Do> {
    let rest = name.strip_prefix("settings:")?;
    let page = |p: &str| match p {
        "project" => Some(Page::Project),
        "plugins" => Some(Page::Plugins),
        _ => None,
    };
    if let Some((step, arg)) = rest.split_once(':') {
        return match step {
            "open" => page(arg).map(Do::Open),
            "page" => page(arg).map(Do::Page),
            "select" => Some(Do::Select(arg.to_owned())),
            "check" => Some(Do::Check(arg.to_owned())),
            _ => None,
        };
    }
    Some(match rest {
        "close" => Do::Close,
        "done" => Do::Done,
        "keep" => Do::Keep,
        "confirm" => Do::Confirm,
        "more" => Do::More,
        "reload" => Do::Reload,
        "reveal" => Do::Reveal,
        "add" => Do::Add,
        "add_zip" => Do::AddZip,
        "remove" => Do::Remove,
        "undo" => Do::Undo,
        _ => return None,
    })
}

/// Stages an edit of a `settings.` field; `None` for other binds.
pub fn change(
    view: &mut View,
    bind: &str,
    value: &serde_json::Value,
) -> Option<Result<(), String>> {
    if bind != "settings.name" {
        return None;
    }
    let Some(state) = view.settings.as_mut() else {
        return Some(Err("Settings is not open".into()));
    };
    let Some(name) = value.as_str() else {
        return Some(Err("The name must be text".into()));
    };
    // Only staged: the field already shows it, so nothing is redrawn.
    state.name = name.to_owned();
    Some(Ok(()))
}

/// The plugin icons the dialog names, for the host to load into
/// `slopkit::element::ImageIcons` before drawing it.
pub fn icons(state: &State) -> Vec<(String, super::plugin_icon::Source)> {
    state
        .installed
        .values()
        .filter_map(|m| Some((icon_name(m)?, icon_file(state, m)?)))
        .collect()
}

/// The name an item gives a plugin's icon. It starts with `editor/` so the
/// editor's script keeps it as is.
fn icon_name(plugin: &plugin::Manifest) -> Option<String> {
    let icon = plugin.icon.as_ref()?;
    Some(format!("editor/settings/{}/{icon}", plugin.id))
}

/// The plugin's icon file in the library, if it names one.
fn icon_file(state: &State, plugin: &plugin::Manifest) -> Option<super::plugin_icon::Source> {
    use super::plugin_icon::Source;
    let icon = plugin.icon.as_ref()?;
    if let Some(shipped) = shipped_plugin(&plugin.id) {
        return shipped.files.get(icon).cloned().map(Source::Svg);
    }

    Some(Source::File(state.library.join(&plugin.id).join(icon)))
}

/// The plugin of this id that ships inside Mapper, if it is one.
fn shipped_plugin(id: &str) -> Option<&'static plugin::registry::Plugin> {
    plugin::registry::preinstalled_plugin(id).map(|p| p.as_ref())
}

/// Escape closes the dialog like its X.
pub fn escape(keys: Res<ButtonInput<KeyCode>>, session: Res<Session>, mut view: ResMut<View>) {
    if keys.just_pressed(KeyCode::Escape) && view.settings.is_some() {
        run(&Do::Close, &session, &mut view);
        view.ui_generation = None;
    }
}
