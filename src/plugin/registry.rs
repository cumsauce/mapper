//! Every plugin is one thing: a manifest and its files. Some come inside
//! Mapper (preinstalled: on in every project unless the project turns them
//! off, updated with the app, never removed); the rest are installed in the
//! user's library and enabled per project. Past that nothing tells them
//! apart: the project's active plugins give every op, hook, report and
//! generator, whatever their source.
use super::{
    MANIFEST, Manifest, PluginHook, PluginOp, PluginReport, ReportDecl, Settings, plain_id,
};
use crate::generate::Generator;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, OnceLock, RwLock},
};

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/builtin_files.rs"));
}

/// A plugin: its manifest and its text files by path inside it.
#[derive(Debug)]
pub struct Plugin {
    pub manifest: Manifest,
    /// `.luau`, `.json` and `.svg` files by path (`lib/road/axis.luau`).
    pub files: BTreeMap<String, String>,
    /// Ships inside Mapper.
    pub preinstalled: bool,
    /// The folder it was read from; none for a preinstalled one.
    pub home: Option<PathBuf>,
    parts: OnceLock<Parts>,
}

/// What a plugin adds, ready to run.
#[derive(Debug, Default)]
struct Parts {
    generators: Vec<Generator>,
    ops: Vec<PluginOp>,
    reports: Vec<PluginReport>,
    hooks: Vec<PluginHook>,
}

impl Plugin {
    fn new(manifest: Manifest, files: BTreeMap<String, String>, home: Option<PathBuf>) -> Self {
        Self {
            manifest,
            files,
            preinstalled: home.is_none(),
            home,
            parts: OnceLock::new(),
        }
    }

    /// Reads and checks the plugin in `home`.
    pub fn read(home: &Path) -> Result<Self, String> {
        let manifest = super::read(home)?;
        let mut files = BTreeMap::new();
        walk(home, home, &mut files);
        Ok(Self::new(manifest, files, Some(home.to_owned())))
    }

    pub fn id(&self) -> &str {
        &self.manifest.id
    }

    /// The file at `path` inside the plugin.
    pub fn file(&self, path: &str) -> Result<&str, String> {
        self.files
            .get(path)
            .map(String::as_str)
            .ok_or_else(|| format!("plugin `{}` has no `{path}`", self.id()))
    }

    /// What `require` reaches: `lib/**.luau` by path without `lib/` and
    /// `.luau` (`road/axis`).
    pub fn modules(&self) -> BTreeMap<String, String> {
        self.files
            .iter()
            .filter_map(|(name, text)| {
                let module = name.strip_prefix("lib/")?.strip_suffix(".luau")?;
                Some((module.to_owned(), text.clone()))
            })
            .collect()
    }

    /// The JSON data files at its top (all but the manifest), by file name.
    pub fn data(&self) -> impl Iterator<Item = (&str, &str)> {
        self.files
            .iter()
            .filter(|(name, _)| !name.contains('/') && name.ends_with(".json") && *name != MANIFEST)
            .map(|(name, text)| (name.as_str(), text.as_str()))
    }

    fn parts(&self) -> &Parts {
        self.parts.get_or_init(|| {
            // A script the manifest names but the plugin lacks: preinstalled
            // plugins are checked by tests, installed ones when installed.
            let entry = |script: &str| self.file(script).map(str::to_owned).ok();
            let modules = self.modules();
            let plugin = self.id().to_owned();
            let mut parts = Parts::default();
            for decl in &self.manifest.generators {
                let Some(entry_source) = entry(&decl.script) else {
                    continue;
                };
                parts.generators.push(Generator {
                    plugin: plugin.clone(),
                    kinds: decl.kinds.clone(),
                    entry: entry_source,
                    modules: modules.clone(),
                    per_entity: decl.per_entity,
                    docs: decl.kind_docs.clone(),
                    validator: decl.validate.as_deref().and_then(entry),
                    exports: decl.exports.clone(),
                });
            }
            for decl in &self.manifest.reports {
                let Some(source) = entry(&decl.script) else {
                    continue;
                };
                parts.reports.push(PluginReport {
                    plugin: plugin.clone(),
                    decl: decl.clone(),
                    source,
                    modules: modules.clone(),
                });
            }
            for decl in &self.manifest.ops {
                let Some(source) = entry(&decl.script) else {
                    continue;
                };
                parts.ops.push(PluginOp {
                    plugin: plugin.clone(),
                    decl: decl.clone(),
                    source,
                    modules: modules.clone(),
                });
            }
            if let Some(source) = self.manifest.hooks.deleted.as_deref().and_then(entry) {
                parts.hooks.push(PluginHook {
                    plugin: plugin.clone(),
                    source,
                    modules,
                });
            }
            parts
        })
    }

    pub fn generators(&self) -> &[Generator] {
        &self.parts().generators
    }

    pub fn ops(&self) -> &[PluginOp] {
        &self.parts().ops
    }

    pub fn reports(&self) -> &[PluginReport] {
        &self.parts().reports
    }

    pub fn hooks(&self) -> &[PluginHook] {
        &self.parts().hooks
    }
}

/// The text files of a plugin folder, by path inside it.
fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, String>) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in read.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        if path.is_dir() {
            walk(root, &path, out);
        } else if matches!(
            path.extension().and_then(|e| e.to_str()),
            Some("luau" | "json" | "svg")
        ) {
            let (Ok(rest), Ok(text)) = (path.strip_prefix(root), std::fs::read_to_string(&path))
            else {
                continue;
            };
            out.insert(rest.to_string_lossy().replace('\\', "/"), text);
        }
    }
}

/// The plugins that ship inside Mapper.
pub fn preinstalled() -> &'static [Arc<Plugin>] {
    static SHIPPED: OnceLock<Vec<Arc<Plugin>>> = OnceLock::new();
    SHIPPED.get_or_init(|| {
        let mut by_plugin: BTreeMap<&str, BTreeMap<String, String>> = BTreeMap::new();
        for (name, text) in embedded::FILES {
            if let Some((plugin, rest)) = name.split_once('/') {
                by_plugin
                    .entry(plugin)
                    .or_default()
                    .insert(rest.to_owned(), (*text).to_owned());
            }
        }
        by_plugin
            .into_iter()
            .filter_map(|(plugin, files)| {
                let manifest = files.get(MANIFEST)?;
                let manifest: Manifest = serde_json::from_str(manifest)
                    .unwrap_or_else(|e| panic!("preinstalled plugin `{plugin}`: {e}"));
                Some(Arc::new(Plugin::new(manifest, files, None)))
            })
            .collect()
    })
}

/// The preinstalled plugin `id`, if one is.
pub fn preinstalled_plugin(id: &str) -> Option<&'static Arc<Plugin>> {
    preinstalled().iter().find(|p| p.id() == id)
}

/// The plugins a project with `settings` uses: the preinstalled ones it does
/// not turn off, then those it enables from `library`, in order. An enabled
/// library plugin with a preinstalled one's id takes its place. Plugins that
/// cannot be read are left out.
pub fn enabled(library: Option<&Path>, settings: &Settings) -> Vec<Arc<Plugin>> {
    let mut found: Vec<Arc<Plugin>> = Vec::new();
    let installed: Vec<Arc<Plugin>> = match library {
        Some(library) => settings
            .plugins
            .iter()
            .filter(|id| plain_id(id))
            .filter_map(|id| Plugin::read(&library.join(id)).ok())
            .filter(|p| settings.plugins.contains(p.id()))
            .map(Arc::new)
            .collect(),
        None => Vec::new(),
    };
    for plugin in preinstalled() {
        if settings.disabled.contains(plugin.id()) {
            continue;
        }
        match installed.iter().find(|p| p.id() == plugin.id()) {
            Some(own) => found.push(own.clone()),
            None => found.push(plugin.clone()),
        }
    }
    for plugin in installed {
        if !found.iter().any(|p| p.id() == plugin.id()) {
            found.push(plugin);
        }
    }
    found
}

/// The plugins in use, and what they add, in order: earlier ones win.
pub struct Active {
    pub plugins: Vec<Arc<Plugin>>,
    /// Each generator with the hash of its scripts, for the cache.
    generators: Vec<(Generator, u64)>,
}

impl Active {
    pub fn new(plugins: Vec<Arc<Plugin>>) -> Self {
        let generators = plugins
            .iter()
            .flat_map(|p| p.generators().iter().cloned())
            .map(|g| {
                let hash = crate::generate::script_hash(&g);
                (g, hash)
            })
            .collect();
        Self {
            plugins,
            generators,
        }
    }

    pub fn plugin(&self, id: &str) -> Option<&Arc<Plugin>> {
        self.plugins.iter().find(|p| p.id() == id)
    }

    pub fn generators(&self) -> impl Iterator<Item = &(Generator, u64)> {
        self.generators.iter()
    }

    pub fn ops(&self) -> impl Iterator<Item = &PluginOp> {
        self.plugins.iter().flat_map(|p| p.ops())
    }

    pub fn op(&self, id: &str) -> Option<&PluginOp> {
        self.ops().find(|o| o.decl.id == id)
    }

    pub fn reports(&self) -> impl Iterator<Item = &PluginReport> {
        self.plugins.iter().flat_map(|p| p.reports())
    }

    /// The report `id`, or `plugin/id` to pick one plugin's.
    pub fn report(&self, id: &str) -> Option<&PluginReport> {
        let (plugin, id) = id.split_once('/').map_or((None, id), |(p, r)| (Some(p), r));
        self.reports()
            .find(|r| r.decl.id == id && plugin.is_none_or(|p| p == r.plugin))
    }

    pub fn hooks(&self) -> impl Iterator<Item = &PluginHook> {
        self.plugins.iter().flat_map(|p| p.hooks())
    }

    /// The kinds the generators build, with their plugin, in order.
    pub fn kinds(&self) -> Vec<(String, String)> {
        self.generators
            .iter()
            .flat_map(|(g, _)| g.kinds.iter().map(|k| (k.clone(), g.plugin.clone())))
            .collect()
    }
}

/// The plugin of each report declaration, for listing.
pub fn report_decls(active: &Active) -> Vec<(String, ReportDecl)> {
    active
        .reports()
        .map(|r| (r.plugin.clone(), r.decl.clone()))
        .collect()
}

/// The open project's folder and its plugins.
static ACTIVE: RwLock<Option<(Option<PathBuf>, Arc<Active>)>> = RwLock::new(None);

thread_local! {
    /// Plugins in use for one operation on this thread; see [`with_active`].
    static SCOPED: std::cell::RefCell<Option<Arc<Active>>> = const { std::cell::RefCell::new(None) };
}

fn every_preinstalled() -> Arc<Active> {
    static ALL: OnceLock<Arc<Active>> = OnceLock::new();
    ALL.get_or_init(|| Arc::new(Active::new(preinstalled().to_vec())))
        .clone()
}

/// The plugins in use: those of an operation running on this thread, else
/// those of the open project, else every preinstalled one.
pub fn active() -> Arc<Active> {
    if let Some(scoped) = SCOPED.with(|s| s.borrow().clone()) {
        return scoped;
    }
    ACTIVE
        .read()
        .unwrap()
        .as_ref()
        .map(|(_, active)| active.clone())
        .unwrap_or_else(every_preinstalled)
}

/// Runs `work` with `plugins` in use on this thread.
pub fn with_active<T>(plugins: Arc<Active>, work: impl FnOnce() -> T) -> T {
    let before = SCOPED.with(|s| s.replace(Some(plugins)));
    let result = work();
    SCOPED.with(|s| *s.borrow_mut() = before);
    result
}

/// The plugins the project holding `folder` uses (every preinstalled one
/// for an unsaved map), from the user's library.
pub fn for_folder(folder: Option<&Path>) -> Arc<Active> {
    for_project(super::library().ok().as_deref(), folder)
}

/// [`for_folder`] with plugins installed in `library`.
pub fn for_project(library: Option<&Path>, folder: Option<&Path>) -> Arc<Active> {
    let Some(folder) = folder else {
        return every_preinstalled();
    };
    let settings = super::project(folder).map(|(_, s)| s).unwrap_or_default();
    let plugins = enabled(library, &settings);
    // Preinstalled plugins never change, so their set is built once.
    if plugins.iter().all(|p| p.preinstalled) {
        let all = every_preinstalled();
        if all.plugins.len() == plugins.len() {
            return all;
        }
    }
    Arc::new(Active::new(plugins))
}

/// The project folder `folder` belongs to.
fn project_root(folder: &Path) -> PathBuf {
    super::project(folder)
        .map(|(root, _)| root)
        .unwrap_or_else(|_| folder.to_owned())
}

/// Makes the plugins of the project holding `folder` the ones in use for
/// the process: when a map opens or is saved somewhere else.
pub fn activate(folder: Option<&Path>) {
    let found = for_folder(folder);
    *ACTIVE.write().unwrap() = Some((folder.map(project_root), found));
}

/// After the plugins of the project holding `folder` changed: if it is the
/// open project, its plugins are read again.
pub fn refresh(folder: &Path) {
    let open = ACTIVE
        .read()
        .unwrap()
        .as_ref()
        .and_then(|(root, _)| root.clone());
    if open.as_deref() == Some(project_root(folder).as_path()) {
        activate(Some(folder));
    }
}

/// After plugins were installed or removed: the open project's are read again.
pub fn refresh_open() {
    let open = ACTIVE
        .read()
        .unwrap()
        .as_ref()
        .and_then(|(root, _)| root.clone());
    if let Some(root) = open {
        activate(Some(&root));
    }
}
