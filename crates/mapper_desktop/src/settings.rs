//! The Settings dialog: this project's name and which plugins it uses, and
//! the plugins installed for this user. Edits are staged; Done keeps them and
//! closing any other way asks first.
use super::{dialog, *};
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

#[derive(Component)]
pub struct NameInput;

impl State {
    fn dirty(&self) -> bool {
        (&self.name, &self.enabled) != (&self.saved.0, &self.saved.1)
    }

    fn reload(&mut self) {
        (self.installed, self.problems) = plugin::installed(&self.library);
        for shipped in mapper::generate::builtin_plugins() {
            self.installed
                .insert(shipped.manifest.id.clone(), shipped.manifest.clone());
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
            (name, settings.plugins)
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
                    s.plugins = state.enabled.clone();
                    s
                });
                match kept.and_then(|s| plugin::save(folder, s)) {
                    Ok(_) => close = true,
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
            let dialog = rfd::FileDialog::new();
            let picked = if matches!(action, Do::Add) {
                dialog.pick_folder()
            } else {
                dialog.add_filter("Plugin zip", &["zip"]).pick_file()
            };
            if let Some(from) = picked {
                match plugin::install(&state.library, &from) {
                    Ok(manifest) => {
                        state.selected = Some(manifest.id);
                        state.reload();
                    }
                    Err(error) => view.status = error,
                }
            }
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

/// The dialog, drawn over the editor while it is open.
pub fn spawn(root: &mut ChildSpawnerCommands, state: &State) {
    let act = |d: Do| Action::Settings(d);
    let page = |label: &str, p: Page| (label.to_owned(), act(Do::Page(p)), state.page == p);
    let ask = state.asking.as_ref().map(|question| match question {
        Question::Discard => dialog::Ask {
            text: "You have unsaved changes.".into(),
            cancel: ("Keep editing".into(), act(Do::Keep)),
            confirm: ("Discard".into(), act(Do::Confirm)),
            header: true,
        },
    });
    let secondary = if state.page == Page::Plugins {
        vec![
            ("Install from zip…".to_owned(), act(Do::AddZip)),
            ("Reload plugins".to_owned(), act(Do::Reload)),
            ("Open plugins folder".to_owned(), act(Do::Reveal)),
        ]
    } else {
        Vec::new()
    };
    let shell = dialog::Shell {
        title: "Settings".into(),
        pages: vec![
            page("Project", Page::Project),
            page("Plugins", Page::Plugins),
        ],
        secondary,
        more_open: state.more,
        more: act(Do::More),
        primary: ("Done".into(), act(Do::Done)),
        close: act(Do::Close),
        ask,
    };
    dialog::spawn(root, shell, |body| match state.page {
        Page::Project => project_page(body, state),
        Page::Plugins => plugins_page(body, state),
    });
}

fn project_page(body: &mut ChildSpawnerCommands, state: &State) {
    let Some(folder) = &state.folder else {
        text(body, "Save the map to give it a project.", 12., ds::DIM);
        return;
    };
    dialog::field(
        body,
        "Name",
        (
            NameInput,
            ds::text_field(),
            EditableText::new(&state.name),
            TextFont {
                font_size: FontSize::Px(12.),
                ..default()
            },
            TextColor(ds::FG),
            Node {
                width: px(260),
                min_height: px(27),
                padding: UiRect::axes(px(8), px(5)),
                border_radius: BorderRadius::all(px(4)),
                ..default()
            },
            BackgroundColor(ds::FIELD),
        ),
    );
    text(
        body,
        format!(
            "Saved in {} in {} and shared by every map there. More project settings will appear here.",
            plugin::PROJECT_FILE,
            folder.display()
        ),
        12.,
        ds::DIM,
    );
}

fn plugins_page(body: &mut ChildSpawnerCommands, state: &State) {
    let note = if state.folder.is_some() {
        "Installed for you and available in every project. Tick the ones to use in this one."
    } else {
        "Installed for you. Save the map to choose which ones this project uses."
    };
    text(body, note, 12., ds::DIM);
    let rows = state
        .installed
        .values()
        .map(|m| dialog::Row {
            label: m.name.clone(),
            meta: if builtin(&m.id).is_some() {
                "built in".into()
            } else {
                m.version.clone()
            },
            selected: state.selected.as_deref() == Some(&m.id),
            select: Action::Settings(Do::Select(m.id.clone())),
            icon: Some(icon_file(state, m)),
            check: state
                .folder
                .as_ref()
                .filter(|_| builtin(&m.id).is_none())
                .map(|_| {
                    (
                        state.enabled.contains(&m.id),
                        Action::Settings(Do::Check(m.id.clone())),
                    )
                }),
        })
        .collect();
    dialog::list(
        body,
        rows,
        "No plugins installed. Use + to install one from a folder, or More for a zip.",
        Some(Action::Settings(Do::Add)),
        state
            .selected
            .as_ref()
            .filter(|id| builtin(id).is_none())
            .map(|_| Action::Settings(Do::Remove)),
    );
    if let Some((id, _)) = &state.removed {
        body.spawn(Node {
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            ..default()
        })
        .with_children(|row| {
            text(row, format!("Removed {id}."), 12., ds::DIM);
            dialog::secondary(row, "Undo", Action::Settings(Do::Undo));
        });
    }
    if let Some(plugin) = state
        .selected
        .as_ref()
        .and_then(|id| state.installed.get(id))
    {
        body.spawn(Node {
            align_items: AlignItems::Center,
            column_gap: px(8),
            ..default()
        })
        .with_children(|head| {
            super::plugin_icon::spawn(head, icon_file(state, plugin), 32.);
            text(head, plugin.name.to_uppercase(), 11., ds::DIM);
        });
        if !plugin.about.is_empty() {
            text(body, &plugin.about, 12., ds::FG);
        }
        let tools: Vec<&str> = plugin.tools.iter().map(|t| t.name.as_str()).collect();
        text(body, format!("Tools: {}", tools.join(", ")), 12., ds::DIM);
    }
    for problem in &state.problems {
        text(body, problem, 11., ds::BAD);
    }
}

/// The plugin's icon file in the library, if it names one.
fn icon_file(state: &State, plugin: &plugin::Manifest) -> Option<super::plugin_icon::Source> {
    use super::plugin_icon::Source;
    let icon = plugin.icon.as_ref()?;
    if let Some(shipped) = builtin(&plugin.id) {
        return shipped.files.get(icon).cloned().map(Source::Svg);
    }
    Some(Source::File(state.library.join(&plugin.id).join(icon)))
}

/// The plugin of this id that ships inside Mapper, if it is one.
fn builtin(id: &str) -> Option<&'static mapper::generate::Builtin> {
    mapper::generate::builtin_plugins()
        .iter()
        .find(|b| b.manifest.id == id)
}

/// Keeps the staged name in step with the field.
pub fn name_input(inputs: Query<&EditableText, With<NameInput>>, mut view: ResMut<View>) {
    let Ok(input) = inputs.single() else {
        return;
    };
    if let Some(state) = view.settings.as_mut()
        && state.name != input.value().to_string()
    {
        state.name = input.value().to_string();
    }
}

/// Escape closes the dialog like its X.
pub fn escape(keys: Res<ButtonInput<KeyCode>>, session: Res<Session>, mut view: ResMut<View>) {
    if keys.just_pressed(KeyCode::Escape) && view.settings.is_some() {
        run(&Do::Close, &session, &mut view);
        view.ui_generation = None;
    }
}
