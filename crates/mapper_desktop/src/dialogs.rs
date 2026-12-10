//! Native file dialogs that leave the window running. An action asks for a
//! path by pushing an [`Ask`] onto `View::asking`: what to pick and what to
//! do with it. [`ask`] opens the dialog without waiting for it, and runs
//! the rest once a path is chosen (nothing, when the dialog is cancelled),
//! so the editor keeps drawing while a dialog is open.
use super::*;
use bevy::tasks::block_on;
use bevy::tasks::futures_lite::future::poll_once;
use std::future::Future;
use std::pin::Pin;

/// What an action does with the chosen path, given the editor as it is
/// when the dialog closes.
pub type Then = Box<
    dyn FnOnce(PathBuf, &Session, Option<&Network>, &mut View) -> Result<(), String> + Send + Sync,
>;

/// The kind of dialog.
#[derive(Clone, Copy)]
enum Pick {
    File,
    Folder,
    Save,
}

/// A path an action is waiting for.
pub struct Ask {
    pick: Pick,
    filter: Option<(&'static str, &'static [&'static str])>,
    name: Option<&'static str>,
    folder: Option<PathBuf>,
    then: Then,
}

impl Ask {
    fn new(
        pick: Pick,
        then: impl FnOnce(PathBuf, &Session, Option<&Network>, &mut View) -> Result<(), String>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        Self {
            pick,
            filter: None,
            name: None,
            folder: None,
            then: Box::new(then),
        }
    }

    /// An existing file, of the kind `filter` names (a label and extensions).
    pub fn file(
        filter: (&'static str, &'static [&'static str]),
        then: impl FnOnce(PathBuf, &Session, Option<&Network>, &mut View) -> Result<(), String>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        Self {
            filter: Some(filter),
            ..Self::new(Pick::File, then)
        }
    }

    /// An existing folder.
    pub fn folder(
        then: impl FnOnce(PathBuf, &Session, Option<&Network>, &mut View) -> Result<(), String>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        Self::new(Pick::Folder, then)
    }

    /// Where to save a file, suggesting `name`.
    pub fn save(
        name: &'static str,
        then: impl FnOnce(PathBuf, &Session, Option<&Network>, &mut View) -> Result<(), String>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        Self {
            name: Some(name),
            ..Self::new(Pick::Save, then)
        }
    }

    /// Only files of the kind `filter` names.
    pub fn only(mut self, filter: (&'static str, &'static [&'static str])) -> Self {
        self.filter = Some(filter);
        self
    }

    /// Opening in `folder`.
    pub fn within(mut self, folder: &Path) -> Self {
        self.folder = Some(folder.to_owned());
        self
    }
}

/// A dialog that is open.
type Open = Mutex<Pin<Box<dyn Future<Output = Option<rfd::FileHandle>> + Send>>>;

/// The dialogs that are open, and what each asked for.
#[derive(Resource, Default)]
pub struct Asking(Vec<(Open, Then)>);

/// The workspace, locked.
pub fn lock(
    session: &Session,
) -> Result<std::sync::MutexGuard<'_, mapper::workspace::Workspace>, String> {
    session.0.lock().map_err(|e| e.to_string())
}

/// Opens the dialogs actions asked for, and finishes those whose dialog
/// closed. On the main thread: macOS shows dialogs only from there.
pub fn ask(
    _main_thread: bevy::ecs::system::NonSendMarker,
    mut view: ResMut<View>,
    mut asking: ResMut<Asking>,
    session: Res<Session>,
    network: Option<Res<Network>>,
) {
    for asked in std::mem::take(&mut view.asking) {
        let mut dialog = rfd::AsyncFileDialog::new();
        if let Some((label, extensions)) = asked.filter {
            dialog = dialog.add_filter(label, extensions);
        }
        if let Some(name) = asked.name {
            dialog = dialog.set_file_name(name);
        }
        if let Some(folder) = &asked.folder {
            dialog = dialog.set_directory(folder);
        }
        let open: Pin<Box<dyn Future<Output = Option<rfd::FileHandle>> + Send>> = match asked.pick {
            Pick::File => Box::pin(dialog.pick_file()),
            Pick::Folder => Box::pin(dialog.pick_folder()),
            Pick::Save => Box::pin(dialog.save_file()),
        };
        asking.0.push((Mutex::new(open), asked.then));
    }
    let mut index = 0;
    while index < asking.0.len() {
        let closed = asking.0[index]
            .0
            .get_mut()
            .ok()
            .and_then(|open| block_on(poll_once(open.as_mut())));
        let Some(chosen) = closed else {
            index += 1;
            continue;
        };
        let (_, then) = asking.0.swap_remove(index);
        if let Some(file) = chosen {
            if let Err(error) = then(
                file.path().to_owned(),
                &session,
                network.as_deref(),
                &mut view,
            ) {
                view.status = error;
            }
            view.ui_generation = None;
        }
    }
}
