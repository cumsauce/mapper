//! Plugins: folders of Luau tools with a manifest. They are installed once for
//! the user and enabled per project, so a project can name plugins but never
//! bring code with it. See `docs/plugins.md`.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Component, Path, PathBuf},
};

pub const MANIFEST: &str = "plugin.json";
pub const PROJECT_FILE: &str = "mapper.project.json";
/// All of a plugin's sources together.
const SIZE: u64 = 16 << 20;
/// The largest icon a plugin may ship.
pub const ICON_SIZE: u64 = 256 << 10;
/// The registration format this build reads.
pub const API: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// Names the install folder and is what projects record.
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub about: String,
    /// The registration format (`contributes`) the plugin is written for.
    #[serde(default = "api")]
    pub api: u32,
    /// A PNG or SVG file in the plugin folder, shown in Settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Plugins this one needs in use: their modules are `require("@id/...")`
    /// and their kinds and ops are there. A project cannot turn one off while
    /// a plugin in use depends on it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub depends: Vec<String>,
    /// The version of the data its kinds store. When a map was last saved
    /// with an older one, the `migrate` hook brings its entities up to date
    /// as the map opens.
    #[serde(default = "first_schema")]
    pub schema: u32,
    /// Data files (`keep_clear.json`) whose keys are entity kinds that other
    /// plugins define. A key no plugin in use defines is reported as a
    /// problem, as the file would otherwise do nothing without a word.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kind_data: Vec<String>,
    #[serde(default)]
    pub tools: Vec<Tool>,
    /// Where the editor offers the tools: buttons, strips, sections, menus.
    #[serde(default, skip_serializing_if = "Contributes::is_empty")]
    pub contributes: Contributes,
    /// A `.luau` file returning the plugin's UI instead: a function per
    /// place (toolbar, inspector, world, menus) that returns
    /// described UI (see the plugins guide). It runs only in the editor
    /// window, when the editor redraws.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui: Option<String>,
    /// Scripts that build the entity kinds this plugin defines.
    #[serde(default)]
    pub generators: Vec<GeneratorDecl>,
    /// Shaping ops this plugin adds, run with `shape_map` like core ones.
    #[serde(default)]
    pub ops: Vec<OpDecl>,
    /// Read-only reports on the map in this plugin's terms, run with
    /// `plugin_report`.
    #[serde(default)]
    pub reports: Vec<ReportDecl>,
    /// Scripts run after core edits, so the plugin can tidy what they leave.
    #[serde(default, skip_serializing_if = "Hooks::is_empty")]
    pub hooks: Hooks,
}

/// A plugin's hooks: `.luau` files in its folder, run in the op sandbox.
#[derive(Clone, Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Hooks {
    /// Returns `function(deleted: {Entity}, group: string?) -> {ShapeOp}?`,
    /// run after every `delete` op with the entities it removed (as they
    /// were) and the group it was given. The ops it returns, and its own
    /// map edits, belong to the same change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deleted: Option<String>,
    /// Returns `function(entity: Entity, from: number) -> Entity?`, run on
    /// each entity of the plugin's kinds in a map saved with schema `from`
    /// older than the plugin's: it returns the entity as this schema stores
    /// it, or nil to keep it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub migrate: Option<String>,
}

impl Hooks {
    pub fn is_empty(&self) -> bool {
        self.deleted.is_none() && self.migrate.is_none()
    }
}

fn api() -> u32 {
    API
}

fn first_schema() -> u32 {
    1
}

impl Manifest {
    /// What the plugin puts in the editor (see [`ui::placements`]).
    pub fn placements(&self) -> Contributes {
        ui::placements(&self.tools, &self.contributes)
    }
}

/// A report written in Luau: `script` returns `function(args)`, which reads
/// the map through `map` and the generators' results through `generated`,
/// and returns a table.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReportDecl {
    /// Its name, as `report` in `plugin_report`.
    pub id: String,
    /// A `.luau` file in the plugin folder.
    pub script: String,
    /// What it tells, for `describe_op`.
    #[serde(default)]
    pub about: String,
}

/// A shaping op written in Luau: `{"op": id, ...args}` runs `script`, which
/// returns `function(args)` and edits the map through `map`.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpDecl {
    /// The op's name, as `op` in `shape_map`. Core ops keep theirs.
    pub id: String,
    /// A `.luau` file in the plugin folder returning `function(args)`.
    pub script: String,
    /// What it does, for `describe_op`.
    #[serde(default)]
    pub about: String,
    /// A JSON Schema object for its arguments, used by `describe_op`, the
    /// `shape_map` schema and to check calls.
    #[serde(default)]
    pub params_schema: Value,
}

/// A script that builds entities of some kinds; see `docs/generators.md`.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GeneratorDecl {
    /// A `.luau` file in the plugin folder returning `function(ctx)`.
    pub script: String,
    /// The `type` values it builds.
    pub kinds: Vec<String>,
    /// Each entity builds on its own, so it runs (and is cached) per entity.
    #[serde(default)]
    pub per_entity: bool,
    /// The script splits its work: it runs [`crate::generate::SHARDS`] times
    /// side by side, `ctx.shard()` giving each run its `index, count`, and
    /// their outputs are joined in shard order and cached as one.
    #[serde(default)]
    pub shards: bool,
    /// What each kind is, for `describe_op`, checks and export.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub kind_docs: BTreeMap<String, KindDoc>,
    /// A `.luau` file returning `function(kind, data)`, which returns what is
    /// wrong with an entity's data or nil. It runs after the kind's schema,
    /// for what a schema cannot say, sandboxed and with no map access.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub validate: Option<String>,
    /// Files export writes from the named results the generator publishes
    /// with `ctx.out.data`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exports: Vec<ExportDecl>,
}

/// A file of generated data that export writes beside the map.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExportDecl {
    /// The file's name after the map's: `lanes.json` becomes `city.lanes.json`.
    pub file: String,
    /// The results it holds, each a key of the JSON object written. A missing
    /// one is an empty list. Nothing is written when the first is empty.
    pub data: Vec<String>,
}

/// What a plugin says about one of its entity kinds.
#[derive(Clone, Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KindDoc {
    /// What it is and how to use it, for `describe_op`.
    #[serde(default)]
    pub about: String,
    /// A JSON Schema object for the entity's fields (all but `type`). Every
    /// entity written is checked against it, and the `default` of each field
    /// left out is filled in when an entity is read.
    #[serde(default)]
    pub schema: Value,
    /// The fields of an example entity, for `describe_op`.
    #[serde(default)]
    pub example: Value,
    /// Solid in a game without colliders of its own: export adds what it
    /// builds to the collision mesh.
    #[serde(default)]
    pub solid: bool,
    /// Field values an entity of a solid kind is not solid with: each field
    /// named, and the values of it that leave the entity out.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub solid_unless: BTreeMap<String, Vec<Value>>,
    /// A simpler level export draws from this far away (see [`Far`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub far: Option<Far>,
    /// Fields that name other entities by ID (a string or a list of them)
    /// whose positions are part of where this one lies, such as a road's end
    /// nodes: `ctx.near` counts them in its bounds, and a cached read of it
    /// is stale when one of them changes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<String>,
    /// A `.luau` file returning `function(data, kind)` for this kind alone,
    /// run instead of the generator's `validate`. A plugin laid out by kind
    /// has `kinds/<kind>.luau` here when the file exists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub validate: Option<String>,
}

/// The distant level of detail of what a kind builds. Export draws it past
/// `from_m` meters from the middle of what one entity builds: the patches its
/// generator emitted with detail `far`, and the rest but `near` ones,
/// simplified.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Far {
    /// Distance, in meters, from which the simpler level is drawn.
    pub from_m: f32,
    /// How far, in meters, a corner may move from the surface it was on.
    pub error_m: f32,
    /// Pieces whose bounding box is smaller across than this are left out.
    #[serde(default)]
    pub smallest_m: f32,
}

/// Whether `script` is a `.luau` file inside `folder`.
fn script_in(folder: &Path, script: &str) -> bool {
    let script = Path::new(script);
    script
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
        && script.extension().is_some_and(|e| e == "luau")
        && folder.join(script).is_file()
}

/// Reads and checks the plugin in `folder`.
pub fn read(folder: &Path) -> Result<Manifest, String> {
    let files = registry::files(folder);
    let manifest = layout::assemble(&files)
        .map_err(|e| format!("{}: {e}", folder.join(MANIFEST).display()))?;
    if !plain_id(&manifest.id) {
        return Err("a plugin id is lowercase letters, digits, `-`, `_` and `.`".into());
    }
    if manifest.api != API {
        return Err(format!(
            "this Mapper reads plugin api {API}, not {}",
            manifest.api
        ));
    }
    if let Some(icon) = &manifest.icon {
        check_icon(folder, icon)?;
    }
    if let Some(script) = manifest.ui.as_ref().filter(|s| !script_in(folder, s)) {
        return Err(format!("ui: no script `{script}`"));
    }
    if let Some(script) = [&manifest.hooks.deleted, &manifest.hooks.migrate]
        .into_iter()
        .flatten()
        .find(|s| !script_in(folder, s))
    {
        return Err(format!("hooks: no script `{script}`"));
    }
    if let Some(id) = manifest
        .depends
        .iter()
        .find(|d| !plain_id(d) || **d == manifest.id)
    {
        return Err(format!("depends: `{id}` is not another plugin's id"));
    }
    let mut ops = BTreeSet::new();
    for op in &manifest.ops {
        if !plain_id(&op.id) || op.id.contains(['-', '.']) || !ops.insert(&op.id) {
            return Err(format!("op id `{}` is invalid or repeated", op.id));
        }
        if crate::shaping::is_core(&op.id) {
            return Err(format!("op `{}` is a core op", op.id));
        }
        if !script_in(folder, &op.script) {
            return Err(format!("op `{}`: no script `{}`", op.id, op.script));
        }
        if !(op.params_schema.is_null() || op.params_schema.is_object()) {
            return Err(format!("op `{}`: params_schema is an object", op.id));
        }
    }
    for generator in &manifest.generators {
        if !script_in(folder, &generator.script) {
            return Err(format!("generator: no script `{}`", generator.script));
        }
        if let Some(script) = generator
            .validate
            .as_ref()
            .filter(|s| !script_in(folder, s))
        {
            return Err(format!("generator: no validate script `{script}`"));
        }
        if let Some(kind) = generator
            .kind_docs
            .keys()
            .find(|k| !generator.kinds.contains(k))
        {
            return Err(format!("kind_docs names `{kind}`, which is not in kinds"));
        }
        for (kind, doc) in &generator.kind_docs {
            if !(doc.schema.is_null() || doc.schema.is_object()) {
                return Err(format!("kind `{kind}`: schema is an object"));
            }
            if let Some(script) = doc.validate.as_ref().filter(|s| !script_in(folder, s)) {
                return Err(format!("kind `{kind}`: no validate script `{script}`"));
            }
            if let Some(far) = doc.far {
                let ok = |v: f32| v.is_finite() && v >= 0.;
                if !(ok(far.from_m) && ok(far.error_m) && ok(far.smallest_m))
                    || far.from_m == 0.
                    || far.error_m == 0.
                {
                    return Err(format!(
                        "kind `{kind}`: far needs positive from_m and error_m"
                    ));
                }
            }
        }
    }
    let mut tools = BTreeSet::new();
    for tool in &manifest.tools {
        if !plain_id(&tool.id) || !tools.insert(&tool.id) {
            return Err(format!("tool id `{}` is invalid or repeated", tool.id));
        }
        // Described UI binds `entity.<path>` to the selection.
        if tool.id == "entity" {
            return Err("`entity` is not a tool id: it names the selection".into());
        }
        if let Some(script) = tool.script.as_ref().filter(|s| !script_in(folder, s)) {
            return Err(format!("tool `{}`: no script `{script}`", tool.id));
        }
        // An icon is a kit icon's name, or an image in the plugin.
        if let Some(icon) = tool.icon.as_ref().filter(|i| image_ext(Path::new(i))) {
            check_icon(folder, icon).map_err(|e| format!("tool `{}`: {e}", tool.id))?;
        }
        let mut params = BTreeSet::new();
        for param in &tool.params {
            if !params.insert(&param.id) {
                return Err(format!("tool `{}` repeats `{}`", tool.id, param.id));
            }
            if (param.kind == ParamKind::Choice) == param.options.is_empty() {
                return Err(format!("`{}`: only a choice has options", param.id));
            }
            param
                .check(&param.default)
                .map_err(|e| format!("tool `{}` default: {e}", tool.id))?;
        }
    }
    ui::check(&manifest.tools, &manifest.contributes)?;
    Ok(manifest)
}

/// Whether `name` is an image a plugin may ship as its icon.
fn image_ext(name: &Path) -> bool {
    name.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("png") || e.eq_ignore_ascii_case("svg"))
}

fn check_icon(folder: &Path, icon: &str) -> Result<(), String> {
    let path = Path::new(icon);
    if !path
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
        || !image_ext(path)
    {
        return Err(format!(
            "icon `{icon}` is a .png or .svg file in the plugin"
        ));
    }
    let meta = std::fs::metadata(folder.join(path))
        .ok()
        .filter(|m| m.is_file())
        .ok_or_else(|| format!("no icon file `{icon}`"))?;
    if meta.len() > ICON_SIZE {
        return Err(format!("icon `{icon}` is over {} KB", ICON_SIZE >> 10));
    }
    Ok(())
}

/// Where this user's plugins are installed.
pub fn library() -> Result<PathBuf, String> {
    let set = |name| std::env::var_os(name).filter(|v| !v.is_empty());
    let data = set("FRIENDSLOP_DATA_DIR")
        .map(PathBuf::from)
        .or_else(|| {
            let data = if cfg!(target_os = "macos") {
                "Library/Application Support"
            } else {
                ".local/share"
            };
            set("HOME").map(|home| PathBuf::from(home).join(data))
        })
        .ok_or("no home directory to keep plugins in")?;
    Ok(data.join("friendslop/mapper/plugins"))
}

/// Installed plugins by id, and why any folder was left out.
pub fn installed(library: &Path) -> (BTreeMap<String, Manifest>, Vec<String>) {
    let mut found = BTreeMap::new();
    let mut problems = Vec::new();
    for entry in std::fs::read_dir(library).into_iter().flatten().flatten() {
        let path = entry.path();
        if !path.is_dir() || entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        match read(&path) {
            Ok(manifest) if entry.file_name() == manifest.id.as_str() => {
                found.insert(manifest.id.clone(), manifest);
            }
            Ok(manifest) => problems.push(format!(
                "{} holds plugin `{}`; reinstall it",
                path.display(),
                manifest.id
            )),
            Err(error) => problems.push(error),
        }
    }
    (found, problems)
}

/// Copies the manifest, scripts, data and doc files, `.glb` assets and small
/// images. Links and other
/// files are left behind.
fn copy(from: &Path, to: &Path, room: &mut u64) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("{}: {e}", from.display());
    std::fs::create_dir_all(to).map_err(fail)?;
    for entry in std::fs::read_dir(from).map_err(fail)? {
        let entry = entry.map_err(fail)?;
        let kind = entry.file_type().map_err(fail)?;
        let path = entry.path();
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        if kind.is_dir() {
            copy(&path, &to.join(&name), room)?;
        } else if kind.is_file()
            && (name == MANIFEST
                || path
                    .extension()
                    .is_some_and(|e| e == "luau" || e == "json" || e == "md" || e == "glb")
                || (image_ext(&path) && entry.metadata().map_err(fail)?.len() <= ICON_SIZE))
        {
            let size = entry.metadata().map_err(fail)?.len();
            *room = room
                .checked_sub(size)
                .ok_or("a plugin's files are limited to 16 MB")?;
            std::fs::copy(&path, to.join(&name)).map_err(fail)?;
        }
    }
    Ok(())
}

/// Unpacks a plugin's `.zip` into a fresh folder in `library`. Only the
/// files [`copy`] keeps are read, and nothing leaves the folder.
fn unpack(library: &Path, zip: &Path) -> Result<PathBuf, String> {
    let file = std::fs::File::open(zip).map_err(|e| format!("{}: {e}", zip.display()))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("not a zip file: {e}"))?;
    let out = library.join(format!(".unzip.{}", uuid::Uuid::new_v4()));
    let mut room = SIZE;
    let result = (|| {
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).map_err(|e| e.to_string())?;
            // `enclosed_name` refuses absolute paths and `..`.
            let Some(path) = entry.enclosed_name() else {
                continue;
            };
            let hidden = path
                .components()
                .any(|c| c.as_os_str().to_string_lossy().starts_with('.'));
            let wanted = path.file_name().is_some_and(|n| {
                n == MANIFEST || Path::new(n).extension().is_some_and(|e| e == "json")
            }) || path
                .extension()
                .is_some_and(|e| e == "luau" || e == "md" || e == "glb")
                || (image_ext(&path) && entry.size() <= ICON_SIZE);
            if entry.is_dir() || hidden || !wanted || path.to_string_lossy().starts_with("__MACOSX")
            {
                continue;
            }
            room = room
                .checked_sub(entry.size())
                .ok_or("a plugin's files are limited to 16 MB")?;
            let to = out.join(&path);
            std::fs::create_dir_all(to.parent().unwrap_or(&out)).map_err(|e| e.to_string())?;
            let mut file = std::fs::File::create(&to).map_err(|e| e.to_string())?;
            std::io::copy(&mut std::io::Read::take(&mut entry, SIZE), &mut file)
                .map_err(|e| e.to_string())?;
        }
        // The plugin is at the top, or alone in one folder.
        if out.join(MANIFEST).is_file() {
            return Ok(out.clone());
        }
        let mut folders = std::fs::read_dir(&out)
            .map_err(|e| e.to_string())?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.join(MANIFEST).is_file());
        match (folders.next(), folders.next()) {
            (Some(folder), None) => Ok(folder),
            _ => Err("the zip needs one plugin.json, at its top or in one folder".into()),
        }
    })();
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&out);
    }
    result
}

/// Installs the plugin in `from` (a folder, or a `.zip` of one), replacing an
/// earlier install of its id.
pub fn install(library: &Path, from: &Path) -> Result<Manifest, String> {
    if from.is_file() {
        let folder = unpack(library, from)?;
        let result = install(library, &folder);
        let unzipped = folder
            .ancestors()
            .find(|dir| dir.parent() == Some(library))
            .unwrap_or(&folder);
        let _ = std::fs::remove_dir_all(unzipped);
        return result;
    }
    let manifest = read(from)?;
    if registry::preinstalled_plugin(&manifest.id).is_some() {
        return Err(format!(
            "`{}` is a preinstalled plugin's id; give the plugin another",
            manifest.id
        ));
    }
    let staging = library.join(format!(".{}.{}", manifest.id, uuid::Uuid::new_v4()));
    let result = copy(from, &staging, &mut { SIZE }).and_then(|()| {
        read(&staging)?;
        let target = library.join(&manifest.id);
        if target.exists() {
            std::fs::remove_dir_all(&target).map_err(|e| e.to_string())?;
        }
        std::fs::rename(&staging, &target).map_err(|e| e.to_string())
    });
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&staging);
    }
    registry::refresh_open();
    result.map(|()| manifest)
}

pub fn remove(library: &Path, id: &str) -> Result<(), String> {
    if !plain_id(id) || !library.join(id).is_dir() {
        return Err(format!("plugin `{id}` is not installed"));
    }
    // Kept in a hidden folder so a removal can be undone with `restore`.
    let trash = library.join(TRASH);
    std::fs::create_dir_all(&trash).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(trash.join(id));
    std::fs::rename(library.join(id), trash.join(id)).map_err(|e| e.to_string())?;
    registry::refresh_open();
    Ok(())
}

/// The merged object of data file `name` (such as `roads.json`) of the
/// plugins in use: each plugin's top-level JSON files but the manifest,
/// merged by key, the earlier plugin winning. A plugin's natives read their
/// data this way: the `city` plugin's road presets take a `roads.json`'s.
pub fn data_file(name: &str) -> serde_json::Map<String, Value> {
    registry::active().data(name)
}

/// Where removed plugins wait; `installed` ignores it.
const TRASH: &str = ".removed";

/// Bring back a plugin that `remove` took away.
pub fn restore(library: &Path, id: &str) -> Result<(), String> {
    let kept = library.join(TRASH).join(id);
    if !plain_id(id) || !kept.is_dir() || library.join(id).exists() {
        return Err(format!("plugin `{id}` cannot be restored"));
    }
    std::fs::rename(kept, library.join(id)).map_err(|e| e.to_string())
}

/// What a project folder says about itself. Maps in it and below share this.
#[derive(Clone, Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Settings {
    #[serde(default)]
    pub name: String,
    /// Ids of the installed plugins this project uses.
    #[serde(default)]
    pub plugins: BTreeSet<String>,
    /// Ids of the preinstalled plugins this project turns off.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub disabled: BTreeSet<String>,
    /// Kept so that a newer Mapper's settings survive an older one.
    #[serde(flatten)]
    pub other: BTreeMap<String, Value>,
}

/// The project a map's folder belongs to: the nearest folder at or above it
/// with a project file, or else the folder itself.
pub fn project(folder: &Path) -> Result<(PathBuf, Settings), String> {
    let Some(root) = folder
        .ancestors()
        .find(|dir| dir.join(PROJECT_FILE).is_file())
    else {
        return Ok((folder.to_owned(), Settings::default()));
    };
    let at = root.join(PROJECT_FILE);
    let text = std::fs::read_to_string(&at).map_err(|e| format!("{}: {e}", at.display()))?;
    let settings = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", at.display()))?;
    Ok((root.to_owned(), settings))
}

/// Turns a plugin on or off for the project that `folder` belongs to:
/// preinstalled ones are on unless turned off, installed ones off unless
/// turned on. The process's plugins follow. A plugin is not turned off while
/// another in use depends on it, nor on when what it adds clashes with a
/// plugin in use or a plugin it depends on is not in use.
pub fn enable(library: &Path, folder: &Path, id: &str, on: bool) -> Result<Settings, String> {
    let (_, mut settings) = project(folder)?;
    let before = registry::enabled(Some(library), &settings);
    if !on
        && let Some(user) = before
            .iter()
            .find(|p| p.manifest.depends.iter().any(|d| d == id))
    {
        return Err(format!(
            "plugin `{}` depends on `{id}`: turn it off first",
            user.id()
        ));
    }
    if registry::preinstalled_plugin(id).is_some() {
        if on {
            settings.disabled.remove(id);
        } else {
            settings.disabled.insert(id.to_owned());
        }
    } else if on {
        if !installed(library).0.contains_key(id) {
            return Err(format!("plugin `{id}` is not installed"));
        }
        settings.plugins.insert(id.to_owned());
    } else {
        settings.plugins.remove(id);
    }
    if on {
        let after = registry::Active::new(registry::enabled(Some(library), &settings));
        let old = registry::Active::new(before);
        let new: Vec<&String> = after
            .problems
            .iter()
            .filter(|p| !old.problems.contains(p))
            .collect();
        if !new.is_empty() {
            let list: Vec<&str> = new.iter().map(|s| s.as_str()).collect();
            return Err(format!(
                "plugin `{id}` is not turned on: {}",
                list.join("; ")
            ));
        }
    }
    let saved = save(folder, settings)?;
    registry::refresh(folder);
    Ok(saved)
}

/// Whether the project with `settings` uses plugin `id`.
pub fn is_enabled(settings: &Settings, id: &str) -> bool {
    match registry::preinstalled_plugin(id) {
        Some(_) => !settings.disabled.contains(id),
        None => settings.plugins.contains(id),
    }
}

/// Writes the project settings for the project that `folder` belongs to.
pub fn save(folder: &Path, mut settings: Settings) -> Result<Settings, String> {
    let (root, _) = project(folder)?;
    if settings.name.is_empty() {
        settings.name = root
            .file_name()
            .map_or_else(Default::default, |n| n.to_string_lossy().into_owned());
    }
    let text = serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())?;
    std::fs::write(root.join(PROJECT_FILE), text + "\n").map_err(|e| e.to_string())?;
    Ok(settings)
}

/// A plugin's `ui` script and the modules it may `require`.
pub type UiScript = (String, BTreeMap<String, String>);

/// A tool ready to run: a script run like any tool's, with `args` and `run`.
/// An `op` tool's is a script that runs its op through `map.shape`, so it
/// takes the path a `shape_map` op does and its run is recorded the same.
pub struct Call {
    pub source: String,
    pub modules: BTreeMap<String, String>,
    pub args: Value,
}

/// Resolves a tool the project has enabled and fills in its parameters. An
/// `op` tool runs `{"op": "<plugin>/<op>", ...args}`, its `id` (when the op
/// takes one) the run's name and its `seed` drawn from the run's seed.
pub fn call(
    library: &Path,
    folder: &Path,
    plugin: &str,
    tool: &str,
    args: &Value,
) -> Result<Call, String> {
    if !plain_id(plugin) {
        return Err(format!("`{plugin}` is not a plugin id"));
    }
    let active = registry::for_project(Some(library), Some(folder));
    let found = active
        .plugin(plugin)
        .ok_or_else(|| format!("plugin `{plugin}` is not enabled for this project"))?;
    let (tool, filled) = fill_args(&found.manifest, tool, args)?;
    let source = match (&tool.script, &tool.op) {
        (Some(script), None) => found.file(script)?.to_owned(),
        (None, Some(op)) => {
            let (owner, name) = ui::op_of(op, plugin);
            let decl = active
                .op(&format!("{owner}/{name}"))
                .ok_or_else(|| format!("tool `{}`: no op `{op}`", tool.id))?
                .decl
                .clone();
            let takes = |arg: &str| decl.params_schema.pointer(&format!("/properties/{arg}"));
            let quoted = |text: &str| Value::String(text.to_owned()).to_string();
            let mut source = format!(
                "local op = {{ op = {} }}\nfor key, value in pairs(args) do\n\top[key] = value\nend\n",
                quoted(&format!("{owner}/{name}"))
            );
            if takes("id").is_some() {
                source += &format!("op.id = run or {}\n", quoted(&tool.id));
            }
            if takes("seed").is_some() {
                source += "op.seed = math.random(0, 1000000)\n";
            }
            source + "map.shape(op)\n"
        }
        _ => return Err(format!("tool `{}` needs a script or an op", tool.id)),
    };
    Ok(Call {
        source,
        modules: active.modules(plugin),
        args: filled,
    })
}

/// A plugin's `ui` script and the modules it may `require`, if it has one.
pub fn ui_script(plugin: &registry::Plugin) -> Result<Option<UiScript>, String> {
    let Some(script) = &plugin.manifest.ui else {
        return Ok(None);
    };
    let modules = registry::active().modules(plugin.id());
    let modules = if modules.is_empty() {
        plugin.modules()
    } else {
        modules
    };
    Ok(Some((plugin.file(script)?.to_owned(), modules)))
}

/// The tool and its checked settings, with defaults for those not given.
/// An optional setting left unset is left out.
fn fill_args<'a>(
    manifest: &'a Manifest,
    tool: &str,
    args: &Value,
) -> Result<(&'a Tool, Value), String> {
    let plugin = &manifest.id;
    let found = manifest
        .tools
        .iter()
        .find(|t| t.id == tool)
        .ok_or_else(|| format!("plugin `{plugin}` has no tool `{tool}`"))?;
    let given = match args {
        Value::Null => Default::default(),
        Value::Object(map) => map.clone(),
        _ => return Err("`args` is an object".into()),
    };
    if let Some(unknown) = given
        .keys()
        .find(|k| !found.params.iter().any(|p| &p.id == *k))
    {
        return Err(format!("tool `{tool}` has no parameter `{unknown}`"));
    }
    let mut filled = serde_json::Map::new();
    for param in &found.params {
        let value = given.get(&param.id).unwrap_or(&param.default);
        param.check(value)?;
        if !value.is_null() {
            filled.insert(param.id.clone(), value.clone());
        }
    }
    Ok((found, Value::Object(filled)))
}

/// An op ready to run: its declaration, entry script and modules.
#[derive(Clone, Debug)]
pub struct PluginOp {
    pub plugin: String,
    pub decl: OpDecl,
    pub source: String,
    pub modules: BTreeMap<String, String>,
}

/// A report ready to run: its declaration, entry script and modules.
#[derive(Clone, Debug)]
pub struct PluginReport {
    pub plugin: String,
    pub decl: ReportDecl,
    pub source: String,
    pub modules: BTreeMap<String, String>,
}

/// A `deleted` hook ready to run: its plugin, script and modules.
#[derive(Clone, Debug)]
pub struct PluginHook {
    pub plugin: String,
    pub source: String,
    pub modules: BTreeMap<String, String>,
}

pub mod assets;
pub mod layout;
pub mod migrate;
pub mod registry;
pub mod run;
pub mod schema;
pub mod ui;

use ui::plain_id;
pub use ui::{
    Bound, Contributes, FieldRef, MenuItem, Param, ParamKind, Place, Section, Strip, Tool,
    ToolbarEntry,
};

#[cfg(test)]
mod tests;
