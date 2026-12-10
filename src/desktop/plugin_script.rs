//! A plugin's `ui` script: Luau that describes the plugin's part of the
//! editor with slopkit's `ui.*` functions. It returns a table of functions,
//! one per place:
//!
//! ```lua
//! return {
//!   toolbar = function(ctx) return ui.strip{ ui.tool{ ... } } end,
//!   inspector = function(entity, ctx) ... end,
//!   world = function(ctx) ... end,
//!   menus = { file = function(ctx) return { ui.button{ ... } } end },
//!   modes = { { id = "build", name = "Build houses" } },
//! }
//! ```
//!
//! The editor calls a place's function when it redraws, never per frame, in
//! a fresh sandbox with a small time and memory budget. What it returns is
//! plain data; the editor draws it and turns its actions into edits.
use mapper::api::{Luau, Sandbox, Shape, luau, shape};
use mapper::plugin;
use mlua::{Function, Lua, LuaSerdeExt, Table, Value, VmState, serde::SerializeOptions};
use slopkit::element::{self, Element};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

#[cfg_attr(not(test), allow(dead_code))] // Read by the reference tests.
/// What a `ui` script finds besides `ui.<kind>` for each element kind (see
/// [`mapper::api`]).
pub const LUAU: &[Luau] = &[
    luau(
        "ui.element",
        "(kind: string, props: {[string]: any}) -> Element",
        "An element of a kind by name, for a kind whose name is not a valid field.",
    ),
    luau(
        "require",
        "(name: string) -> any",
        "A module from the plugin's `lib` folder, loaded once.",
    ),
];

#[cfg_attr(not(test), allow(dead_code))] // Read by the reference tests.
/// Shapes `ui` scripts take and give.
pub const SHAPES: &[Shape] = &[
    shape(
        "Element",
        "{ type: string, key: string?, children: {Element}?, [string]: any }",
        "Described UI: a kind, its props and its children.",
    ),
    shape(
        "Children",
        "{ [number]: (Element | {Element} | false)? }",
        "An element's list part: its children. `nil` and `false` are skipped; a list counts as its items.",
    ),
    shape(
        "Made",
        "Element | {Element} | nil",
        "What a place's function returns.",
    ),
    shape(
        "UiScript",
        "{ toolbar: ((ctx: UiCtx) -> Made)?, inspector: ((entity: Entity, ctx: UiCtx) -> Made)?, world: ((ctx: UiCtx) -> Made)?, assets: ((ctx: UiCtx) -> Made)?, menus: { file: ((ctx: UiCtx) -> Made)?, view: ((ctx: UiCtx) -> Made)? }?, modes: {{ id: string, name: string }}? }",
        "What a `ui` script returns: a function per place. Annotate it (`local places: UiScript = {...}`) to have it checked.",
    ),
];

#[cfg_attr(not(test), allow(dead_code))] // Read by the reference tests.
/// The `ui` sandbox, with a constructor per element kind of `widgets`.
pub fn sandbox(widgets: &slopkit::element::Widgets) -> Sandbox {
    let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
    let mut items = Vec::new();
    let mut schemas = vec![
        mapper::api::schema::<mapper::Entity>("Entity"),
        mapper::api::schema::<mapper::World>("World"),
    ];
    for (kind, schema) in widgets.schemas() {
        let mut schema = serde_json::to_value(schema).unwrap_or_default();
        // A kind with no fields takes only children.
        if let Some(object) = schema.as_object_mut() {
            object
                .entry("properties")
                .or_insert_with(|| serde_json::json!({}));
        }
        let name = format!("{}{}Props", kind[..1].to_uppercase(), &kind[1..]);
        let doc = mapper::api::luau_type::doc_of(&schema);
        items.push(luau(
            leak(format!("ui.{kind}")),
            leak(format!("(props: {name} & Children) -> Element")),
            leak(doc.lines().next().unwrap_or_default().to_owned()),
        ));
        schemas.push((name, schema));
    }
    items.extend_from_slice(LUAU);
    items.extend_from_slice(super::plugin_view::CTX);
    let mut shapes = mapper::api::COMMON.to_vec();
    shapes.extend_from_slice(SHAPES);
    Sandbox {
        id: "ui",
        title: "Plugin ui scripts",
        about: "A plugin's `ui` script returns a function per place of the editor \
                (`UiScript`). The editor calls them when it redraws, each in a fresh \
                sandbox with a 250 ms limit; they describe UI and cannot change the \
                map. `require` reaches only the plugin's `lib` folder.",
        items,
        shapes,
        schemas,
    }
}

#[cfg_attr(not(test), allow(dead_code))] // Read by the reference tests.
/// The UI reference page: the sandbox and every element kind's props.
pub fn reference(widgets: &slopkit::element::Widgets) -> String {
    use mapper::api::reference;
    let mut out = format!(
        "# UI reference\n\n<!-- {} -->\n\nDescribed UI for plugin `ui` scripts. \
         The [plugins guide](../plugins.md#ui-scripts) explains places, actions and binds.\n\n",
        reference::GENERATED
    );
    out += &reference::sandbox_markdown(&sandbox(widgets));
    out += "## Elements\n\nEach `ui.<kind>{...}` takes these fields; its list part is its children.\n\n";
    for (kind, schema) in widgets.schemas() {
        let schema = serde_json::to_value(schema).unwrap_or_default();
        out += &format!("### `{kind}`\n\n{}", reference::fields_markdown(&schema));
    }
    out
}

const TIME: Duration = Duration::from_millis(250);
const MEMORY: usize = 64 << 20;

/// A part of the editor a script describes.
pub enum Where<'a> {
    Toolbar,
    /// The Inspector, with the selected entity as a map holds it (none only
    /// for the editor's own Inspector).
    Inspector(Option<&'a serde_json::Value>),
    World,
    Assets,
    /// A menu by name: `file`, `view`.
    Menu(&'a str),
}

#[derive(Clone, Debug)]
pub struct UiScript {
    pub source: String,
    pub modules: BTreeMap<String, String>,
}

fn give(lua: &Lua, value: &impl serde::Serialize) -> mlua::Result<Value> {
    let json = serde_json::to_value(value).map_err(mlua::Error::external)?;
    let options = SerializeOptions::new()
        .serialize_none_to_null(false)
        .serialize_unit_to_null(false);
    lua.to_value_with(&json, options)
}

impl UiScript {
    /// A sandbox with `ui` and `require`, and the table the script returns.
    fn load(&self) -> mlua::Result<(Lua, Table)> {
        let lua = Lua::new();
        lua.set_memory_limit(MEMORY)?;
        let started = Instant::now();
        lua.set_interrupt(move |_| {
            if started.elapsed() > TIME {
                Err(mlua::Error::runtime("the ui script ran for too long"))
            } else {
                Ok(VmState::Continue)
            }
        });
        let globals = lua.globals();
        globals.set("ui", element::lua::module(&lua)?)?;
        let loaded = lua.create_table()?;
        let modules = self.modules.clone();
        globals.set(
            "require",
            lua.create_function(move |lua, name: String| {
                let known: Value = loaded.get(name.as_str())?;
                if !known.is_nil() {
                    return Ok(known);
                }
                let source = modules
                    .get(&name)
                    .ok_or_else(|| mlua::Error::runtime(format!("no module `{name}`")))?;
                let made: Value = lua.load(source).set_name(name.as_str()).eval()?;
                loaded.set(name, made.clone())?;
                Ok(made)
            })?,
        )?;
        let places: Table = lua.load(&self.source).set_name("ui").eval()?;
        Ok((lua, places))
    }

    /// The modes the script names (`modes = { {id=, name=} }`).
    pub fn modes(&self) -> Result<Vec<plugin::Mode>, String> {
        let (lua, places) = self.load().map_err(|e| message(&e))?;
        let modes: Value = places.get("modes").map_err(|e| message(&e))?;
        if modes.is_nil() {
            return Ok(Vec::new());
        }
        #[derive(serde::Deserialize)]
        struct Named {
            id: String,
            name: String,
        }
        let named: Vec<Named> = lua.from_value(modes).map_err(|e| format!("modes: {e}"))?;
        Ok(named
            .into_iter()
            .map(|m| plugin::Mode {
                id: m.id,
                name: m.name,
                tools: Vec::new(),
            })
            .collect())
    }

    /// What the script puts in a place; nothing if it has no function there.
    /// `ctx` is plain data; `settings` are the controls `ctx.setting(bind)`
    /// hands out.
    pub fn place(
        &self,
        at: Where,
        ctx: &serde_json::Value,
        settings: &BTreeMap<String, Element>,
    ) -> Result<Vec<Element>, String> {
        self.run(at, ctx, settings).map_err(|e| message(&e))?
    }

    fn run(
        &self,
        at: Where,
        ctx: &serde_json::Value,
        settings: &BTreeMap<String, Element>,
    ) -> mlua::Result<Result<Vec<Element>, String>> {
        let (lua, places) = self.load()?;
        let function: Option<Function> = match at {
            Where::Menu(menu) => match places.get::<Option<Table>>("menus")? {
                Some(menus) => menus.get(menu)?,
                None => None,
            },
            Where::Toolbar => places.get("toolbar")?,
            Where::Inspector(_) => places.get("inspector")?,
            Where::World => places.get("world")?,
            Where::Assets => places.get("assets")?,
        };
        let Some(function) = function else {
            return Ok(Ok(Vec::new()));
        };
        let context: Table = match give(&lua, ctx)? {
            Value::Table(t) => t,
            _ => lua.create_table()?,
        };
        let controls = lua.create_table()?;
        for (bind, control) in settings {
            controls.set(bind.as_str(), give(&lua, control)?)?;
        }
        context.set(
            "setting",
            lua.create_function(move |_, bind: String| {
                let found: Value = controls.get(bind.as_str())?;
                if found.is_nil() {
                    return Err(mlua::Error::runtime(format!("no setting `{bind}`")));
                }
                Ok(found)
            })?,
        )?;
        let made: Value = match at {
            Where::Inspector(Some(entity)) => function.call((give(&lua, entity)?, context))?,
            Where::Inspector(None) => function.call((Value::Nil, context))?,
            _ => function.call(context)?,
        };
        Ok(element::lua::elements(&lua, made))
    }
}

/// The text of an error, without the wrapping of callbacks and tracebacks.
fn message(error: &mlua::Error) -> String {
    match error {
        mlua::Error::CallbackError { cause, .. } => message(cause),
        mlua::Error::RuntimeError(text) => text
            .split("\nstack traceback")
            .next()
            .unwrap_or_default()
            .to_owned(),
        mlua::Error::WithContext { cause, .. } => message(cause),
        other => other.to_string(),
    }
}
