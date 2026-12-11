//! Every plugin is one thing: a manifest and its files. Some come inside
//! Mapper (preinstalled: on in every project unless the project turns them
//! off, updated with the app, never removed); the rest are installed in the
//! user's library and enabled per project. Past that nothing tells them
//! apart: the project's active plugins give every op, hook, report and
//! generator, whatever their source.
use super::{MANIFEST, Manifest, PluginHook, PluginOp, PluginReport, Settings, plain_id};
use crate::generate::Generator;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, OnceLock, RwLock},
};

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/builtin_files.rs"));
}

/// A plugin: its manifest and its files by path inside it.
#[derive(Debug)]
pub struct Plugin {
    pub manifest: Manifest,
    /// `.luau`, `.json`, `.md` and `.svg` files by path (`lib/road/axis.luau`).
    pub files: BTreeMap<String, String>,
    /// Binary assets (`.glb`) by path (`art/water_tank.glb`).
    pub assets: BTreeMap<String, Arc<[u8]>>,
    /// The folder it was read from; none for a preinstalled one.
    pub home: Option<PathBuf>,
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
    fn new(
        manifest: Manifest,
        files: BTreeMap<String, String>,
        assets: BTreeMap<String, Arc<[u8]>>,
        home: Option<PathBuf>,
    ) -> Self {
        Self {
            manifest,
            files,
            assets,
            home,
        }
    }

    /// Reads and checks the plugin in `home`.
    pub fn read(home: &Path) -> Result<Self, String> {
        let manifest = super::read(home)?;
        let mut assets = BTreeMap::new();
        walk_assets(home, home, &mut assets);
        Ok(Self::new(
            manifest,
            files(home),
            assets,
            Some(home.to_owned()),
        ))
    }

    pub fn id(&self) -> &str {
        &self.manifest.id
    }

    /// Ships inside Mapper.
    pub fn is_preinstalled(&self) -> bool {
        self.home.is_none()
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

    /// What the plugin adds, its scripts reaching `modules`.
    fn parts_with(&self, modules: BTreeMap<String, String>) -> Parts {
        {
            // A script the manifest names but the plugin lacks: preinstalled
            // plugins are checked by tests, installed ones when installed.
            let entry = |script: &str| self.file(script).map(str::to_owned).ok();
            let plugin = self.id().to_owned();
            let mut parts = Parts::default();
            for decl in &self.manifest.generators {
                let Some(entry_source) = entry(&decl.script) else {
                    continue;
                };
                let kind_validators = decl
                    .kind_docs
                    .iter()
                    .filter_map(|(kind, doc)| {
                        Some((kind.clone(), entry(doc.validate.as_deref()?)?))
                    })
                    .collect();
                parts.generators.push(Generator {
                    plugin: plugin.clone(),
                    kinds: decl.kinds.clone(),
                    entry: entry_source,
                    modules: modules.clone(),
                    per_entity: decl.per_entity,
                    shards: decl.shards,
                    docs: decl.kind_docs.clone(),
                    validator: decl.validate.as_deref().and_then(entry),
                    kind_validators,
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
        }
    }
}

/// The text files of the plugin folder `home`, by path inside it.
pub fn files(home: &Path) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    walk(home, home, &mut found);
    found
}

/// Whether a file of this name is a plugin's text file.
fn is_text(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|e| e.to_str()),
        Some("luau" | "json" | "svg" | "md")
    )
}

/// The binary assets (`.glb`) of a plugin folder, by path inside it.
fn walk_assets(root: &Path, dir: &Path, out: &mut BTreeMap<String, Arc<[u8]>>) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in read.flatten() {
        let path = entry.path();
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if path.is_dir() {
            walk_assets(root, &path, out);
        } else if path.extension().is_some_and(|e| e == "glb") {
            let (Ok(rest), Ok(bytes)) = (path.strip_prefix(root), std::fs::read(&path)) else {
                continue;
            };
            out.insert(rest.to_string_lossy().replace('\\', "/"), bytes.into());
        }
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
        } else if is_text(&path) {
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
        let mut assets: BTreeMap<&str, BTreeMap<String, Arc<[u8]>>> = BTreeMap::new();
        for (name, bytes) in embedded::ASSETS {
            if let Some((plugin, rest)) = name.split_once('/') {
                assets
                    .entry(plugin)
                    .or_default()
                    .insert(rest.to_owned(), Arc::from(*bytes));
            }
        }
        by_plugin
            .into_iter()
            .filter_map(|(plugin, files)| {
                files.get(MANIFEST)?;
                let manifest = super::layout::assemble(&files)
                    .unwrap_or_else(|e| panic!("preinstalled plugin `{plugin}`: {e}"));
                let assets = assets.remove(plugin).unwrap_or_default();
                Some(Arc::new(Plugin::new(manifest, files, assets, None)))
            })
            .collect()
    })
}

/// The preinstalled plugin `id`, if one is.
pub fn preinstalled_plugin(id: &str) -> Option<&'static Arc<Plugin>> {
    preinstalled().iter().find(|p| p.id() == id)
}

/// The plugins a project with `settings` uses: the preinstalled ones it does
/// not turn off, then those it enables from `library`, in order. A library
/// plugin cannot take a preinstalled one's id (`install` refuses it), and
/// plugins that cannot be read are left out.
pub fn enabled(library: Option<&Path>, settings: &Settings) -> Vec<Arc<Plugin>> {
    enabled_or_why(library, settings).0
}

/// [`enabled`], and why each enabled plugin that is left out could not be read.
pub fn enabled_or_why(
    library: Option<&Path>,
    settings: &Settings,
) -> (Vec<Arc<Plugin>>, Vec<String>) {
    let mut problems = Vec::new();
    let mut found: Vec<Arc<Plugin>> = preinstalled()
        .iter()
        .filter(|p| !settings.disabled.contains(p.id()))
        .cloned()
        .collect();
    if let Some(library) = library {
        for id in settings.plugins.iter().filter(|id| plain_id(id)) {
            if preinstalled_plugin(id).is_some() {
                continue;
            }
            match Plugin::read(&library.join(id)) {
                Ok(plugin) => found.push(Arc::new(plugin)),
                Err(e) => problems.push(format!("plugin `{id}` is left out: {e}")),
            }
        }
    }
    (found, problems)
}

/// Data files by name: each an object, merged by key.
pub type Data = BTreeMap<String, serde_json::Map<String, serde_json::Value>>;

/// The plugins in use, and what they add. Two plugins may not add the same
/// kind, op or report: the later one's is left out and the clash is one of
/// the set's [`Active::problems`]. Keys of data files merge, a later
/// plugin's (an installed one, after the preinstalled) replacing an
/// earlier's.
pub struct Active {
    pub plugins: Vec<Arc<Plugin>>,
    /// What each plugin adds, in the order of `plugins`, its scripts
    /// reaching its own modules and its dependencies' (`@id/...`).
    parts: Vec<Parts>,
    /// The modules each plugin's scripts reach, by plugin.
    modules: BTreeMap<String, Arc<BTreeMap<String, String>>>,
    /// Each generator with the hash of its scripts, for the cache.
    generators: Vec<(Generator, u64)>,
    /// The plugins' JSON data files (all but the manifest) merged by name.
    data: Data,
    /// What is wrong with the set: a plugin left out for a missing
    /// dependency, a clash, a data file that does not parse.
    pub problems: Vec<String>,
}

/// The ids a plugin depends on, through its dependencies too, nearest first.
fn needs<'a>(plugin: &'a Plugin, by_id: &BTreeMap<&str, &'a Arc<Plugin>>) -> Vec<&'a str> {
    let mut found: Vec<&str> = Vec::new();
    let mut next: Vec<&str> = plugin.manifest.depends.iter().map(String::as_str).collect();
    while let Some(id) = next.pop() {
        if found.contains(&id) || id == plugin.id() {
            continue;
        }
        found.push(id);
        if let Some(dep) = by_id.get(id) {
            next.extend(dep.manifest.depends.iter().map(String::as_str));
        }
    }
    found
}

impl Active {
    pub fn new(plugins: Vec<Arc<Plugin>>) -> Self {
        let mut problems = Vec::new();
        // A plugin whose dependency is not in use is left out, and so is
        // whatever depends on it in turn.
        let mut plugins = plugins;
        loop {
            let ids: std::collections::BTreeSet<String> =
                plugins.iter().map(|p| p.id().to_owned()).collect();
            let before = plugins.len();
            plugins.retain(
                |p| match p.manifest.depends.iter().find(|d| !ids.contains(*d)) {
                    Some(missing) => {
                        problems.push(format!(
                        "plugin `{}` is left out: it depends on `{missing}`, which is not in use",
                        p.id()
                    ));
                        false
                    }
                    None => true,
                },
            );
            if plugins.len() == before {
                break;
            }
        }
        let by_id: BTreeMap<&str, &Arc<Plugin>> = plugins.iter().map(|p| (p.id(), p)).collect();
        let mut modules = BTreeMap::new();
        for plugin in &plugins {
            let mut reach = plugin.modules();
            for id in std::iter::once(plugin.id()).chain(needs(plugin, &by_id)) {
                if let Some(dep) = by_id.get(id) {
                    for (name, source) in dep.modules() {
                        reach.insert(format!("@{id}/{name}"), source);
                    }
                }
            }
            modules.insert(plugin.id().to_owned(), Arc::new(reach));
        }
        let mut parts: Vec<Parts> = plugins
            .iter()
            .map(|p| p.parts_with((*modules[p.id()]).clone()))
            .collect();
        // Clashes: the first plugin keeps the name.
        let mut kinds = BTreeMap::new();
        let mut ops = BTreeMap::new();
        let mut reports = BTreeMap::new();
        for (plugin, part) in plugins.iter().zip(parts.iter_mut()) {
            let id = plugin.id().to_owned();
            for generator in &mut part.generators {
                generator.kinds.retain(|kind| match kinds.get(kind) {
                    Some(first) => {
                        problems.push(format!(
                            "kind `{kind}` of plugin `{id}` clashes with plugin `{first}`'s and is left out"
                        ));
                        false
                    }
                    None => {
                        kinds.insert(kind.clone(), id.clone());
                        true
                    }
                });
            }
            part.generators.retain(|g| !g.kinds.is_empty());
            part.ops.retain(|op| match ops.get(&op.decl.id) {
                Some(first) => {
                    problems.push(format!(
                        "op `{}` of plugin `{id}` clashes with plugin `{first}`'s and is left out; call it `{id}/{}`",
                        op.decl.id, op.decl.id
                    ));
                    // Still reachable by its full name.
                    true
                }
                None => {
                    ops.insert(op.decl.id.clone(), id.clone());
                    true
                }
            });
            part.reports.retain(|r| match reports.get(&r.decl.id) {
                Some(first) => {
                    problems.push(format!(
                        "report `{}` of plugin `{id}` clashes with plugin `{first}`'s; call it `{id}/{}`",
                        r.decl.id, r.decl.id
                    ));
                    true
                }
                None => {
                    reports.insert(r.decl.id.clone(), id.clone());
                    true
                }
            });
        }
        let mut data = Data::new();
        for plugin in &plugins {
            for (name, text) in plugin.data() {
                match serde_json::from_str(text) {
                    Ok(serde_json::Value::Object(set)) => {
                        data.entry(name.to_owned()).or_default().extend(set);
                    }
                    Ok(_) => problems.push(format!(
                        "plugin `{}`: data file `{name}` is not a JSON object",
                        plugin.id()
                    )),
                    Err(e) => {
                        problems.push(format!("plugin `{}`: data file `{name}`: {e}", plugin.id()))
                    }
                }
            }
        }
        // A kind-keyed data file naming a kind no plugin in use defines.
        let defined: std::collections::BTreeSet<String> = plugins
            .iter()
            .flat_map(|p| p.manifest.generators.iter().flat_map(|g| g.kinds.clone()))
            .collect();
        for plugin in &plugins {
            for name in &plugin.manifest.kind_data {
                for key in data.get(name).into_iter().flat_map(|d| d.keys()) {
                    if !defined.contains(key) {
                        problems.push(format!(
                            "plugin `{}`: `{name}` names kind `{key}`, which no plugin in use defines",
                            plugin.id()
                        ));
                    }
                }
            }
        }
        // Data files are read by generators too: a change runs them again.
        let data_hash = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            serde_json::to_string(&data)
                .unwrap_or_default()
                .hash(&mut h);
            h.finish()
        };
        let generators = parts
            .iter()
            .flat_map(|p| p.generators.iter())
            .map(|g| {
                (
                    g.clone(),
                    crate::generate::script_hash(g) ^ data_hash.rotate_left(17),
                )
            })
            .collect();
        Self {
            plugins,
            parts,
            modules,
            generators,
            data,
            problems,
        }
    }

    /// The set a plugin's tests run with: it and the plugins it depends on,
    /// preinstalled or from the user's library.
    pub fn for_test(plugin: Arc<Plugin>) -> Self {
        let library = super::library().ok();
        let mut found: Vec<Arc<Plugin>> = Vec::new();
        let mut next: Vec<String> = plugin.manifest.depends.clone();
        while let Some(id) = next.pop() {
            if found.iter().any(|p| p.id() == id) || id == plugin.id() {
                continue;
            }
            let dep = preinstalled_plugin(&id).cloned().or_else(|| {
                let library = library.as_deref()?;
                Plugin::read(&library.join(&id)).ok().map(Arc::new)
            });
            if let Some(dep) = dep {
                next.extend(dep.manifest.depends.iter().cloned());
                found.push(dep);
            }
        }
        // Dependencies first, so the plugin's own names never win a clash.
        found.reverse();
        found.push(plugin);
        Self::new(found)
    }

    pub fn plugin(&self, id: &str) -> Option<&Arc<Plugin>> {
        self.plugins.iter().find(|p| p.id() == id)
    }

    /// The modules plugin `id`'s scripts reach: its own (`road/axis`), and
    /// its dependencies' and its own as `@id/road/axis`.
    pub fn modules(&self, id: &str) -> BTreeMap<String, String> {
        self.modules
            .get(id)
            .map(|m| (**m).clone())
            .unwrap_or_default()
    }

    /// The problems with plugin `id` in this set.
    pub fn problems_of(&self, id: &str) -> Vec<&str> {
        let mark = format!("`{id}`");
        self.problems
            .iter()
            .filter(|p| p.contains(&mark))
            .map(String::as_str)
            .collect()
    }

    pub fn generators(&self) -> impl Iterator<Item = &(Generator, u64)> {
        self.generators.iter()
    }

    pub fn ops(&self) -> impl Iterator<Item = &PluginOp> {
        self.parts.iter().flat_map(|p| p.ops.iter())
    }

    /// The op `id`, or `plugin/id` to pick one plugin's. A bare name is the
    /// first plugin's that adds it.
    pub fn op(&self, id: &str) -> Option<&PluginOp> {
        let (plugin, id) = id.split_once('/').map_or((None, id), |(p, o)| (Some(p), o));
        self.ops()
            .find(|o| o.decl.id == id && plugin.is_none_or(|p| p == o.plugin))
    }

    pub fn reports(&self) -> impl Iterator<Item = &PluginReport> {
        self.parts.iter().flat_map(|p| p.reports.iter())
    }

    /// The report `id`, or `plugin/id` to pick one plugin's.
    pub fn report(&self, id: &str) -> Option<&PluginReport> {
        let (plugin, id) = id.split_once('/').map_or((None, id), |(p, r)| (Some(p), r));
        self.reports()
            .find(|r| r.decl.id == id && plugin.is_none_or(|p| p == r.plugin))
    }

    pub fn hooks(&self) -> impl Iterator<Item = &PluginHook> {
        self.parts.iter().flat_map(|p| p.hooks.iter())
    }

    /// The binary asset `@plugin/path` of a plugin in use.
    pub fn asset(&self, name: &str) -> Option<Arc<[u8]>> {
        let (plugin, path) = name.strip_prefix('@')?.split_once('/')?;
        self.plugin(plugin)?.assets.get(path).cloned()
    }

    /// The kinds the generators build, with their plugin, in order.
    pub fn kinds(&self) -> Vec<(String, String)> {
        self.generators
            .iter()
            .flat_map(|(g, _)| g.kinds.iter().map(|k| (k.clone(), g.plugin.clone())))
            .collect()
    }

    /// The merged data file `name` (`roads.json`), or empty.
    pub fn data(&self, name: &str) -> serde_json::Map<String, serde_json::Value> {
        self.data.get(name).cloned().unwrap_or_default()
    }

    /// Every merged data file.
    pub fn data_files(&self) -> &Data {
        &self.data
    }
}

/// The open project's folder and its plugins.
static ACTIVE: RwLock<Option<(Option<PathBuf>, Arc<Active>)>> = RwLock::new(None);

/// Counts changes to the process's plugins, so views know to redraw.
static CHANGES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

thread_local! {
    /// Plugins in use for one operation on this thread; see [`with_active`].
    static SCOPED: std::cell::RefCell<Option<Arc<Active>>> = const { std::cell::RefCell::new(None) };
}

/// Every preinstalled plugin in use together, built once.
pub fn every_preinstalled() -> Arc<Active> {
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

/// How many times the process's plugins have changed; a view that drew
/// with an older count draws again.
pub fn changes() -> u64 {
    CHANGES.load(std::sync::atomic::Ordering::Relaxed)
}

/// Puts back this thread's plugins when an operation ends, even by a panic.
struct Restore(Option<Arc<Active>>);

impl Drop for Restore {
    fn drop(&mut self) {
        let before = self.0.take();
        SCOPED.with(|s| *s.borrow_mut() = before);
    }
}

/// Runs `work` with `plugins` in use on this thread.
pub fn with_active<T>(plugins: Arc<Active>, work: impl FnOnce() -> T) -> T {
    let _restore = Restore(SCOPED.with(|s| s.replace(Some(plugins))));
    work()
}

/// Runs `work` with the plugins of the project holding `folder` in use on
/// this thread: what an edit, a report or a tool of that project runs with.
pub fn within<T>(folder: Option<&Path>, work: impl FnOnce() -> T) -> T {
    with_active(for_folder(folder), work)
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
    let (plugins, problems) = enabled_or_why(library, &settings);
    // Preinstalled plugins never change, so their set is built once.
    let all = every_preinstalled();
    if problems.is_empty()
        && plugins.len() == all.plugins.len()
        && plugins.iter().all(|p| p.is_preinstalled())
    {
        return all;
    }
    let mut active = Active::new(plugins);
    active.problems.splice(0..0, problems);
    Arc::new(active)
}

/// The project folder `folder` belongs to.
fn project_root(folder: &Path) -> PathBuf {
    super::project(folder)
        .map(|(root, _)| root)
        .unwrap_or_else(|_| folder.to_owned())
}

fn open_root() -> Option<PathBuf> {
    ACTIVE
        .read()
        .unwrap()
        .as_ref()
        .and_then(|(root, _)| root.clone())
}

/// Makes the plugins of the project holding `folder` the ones in use for
/// the process: when a map opens or is saved somewhere else.
pub fn activate(folder: Option<&Path>) {
    let found = for_folder(folder);
    for problem in &found.problems {
        eprintln!("plugins: {problem}");
    }
    *ACTIVE.write().unwrap() = Some((folder.map(project_root), found));
    CHANGES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// After the plugins of the project holding `folder` changed: if it is the
/// open project, its plugins are read again.
pub fn refresh(folder: &Path) {
    if open_root().as_deref() == Some(project_root(folder).as_path()) {
        activate(Some(folder));
    }
}

/// After plugins were installed or removed: the open project's are read again.
pub fn refresh_open() {
    if let Some(root) = open_root() {
        activate(Some(&root));
    }
}
