//! The bar over the viewport (`ui/viewbar.luau`: mode, snapping, shading)
//! and the tool strips at its left edge (`ui/tools.luau`: the object tools
//! and the chosen tool's options), as described UI. This module makes their
//! data (`ctx.viewbar`, `ctx.tools`) and reads their `editor:` actions:
//!
//! - `mode:object`, `mode:<plugin>:<mode>`: the editing mode;
//! - `flyout:<mode | snap | shading | shape | light | type>`: a tool's flyout, open or shut;
//! - `snap`, `grid_snap`: snapping on and off, and grid snapping on;
//! - `shading:<shaded | lit | fullbright | wireframe>`;
//! - `tool:<transform | brush | entity>`: an object tool;
//! - `entity_choice:entity`, `entity_choice:template:<id>`, `light:<point | spot |
//!   directional | rect>`: what the entity tool places.
use super::*;
use serde_json::{Value, json};

/// The shadings, by name, label and icon, in menu order.
const SHADINGS: [(Shading, &str, &str, &str); 4] = [
    (Shading::Shaded, "shaded", "Shaded", "cube"),
    (Shading::Lit, "lit", "Lit", "light"),
    (Shading::Fullbright, "fullbright", "Fullbright", "contrast"),
    (Shading::Wireframe, "wireframe", "Wireframe", "edge"),
];

/// The light types, by name, label and icon, in menu order.
const LIGHTS: [(LightType, &str, &str, &str); 4] = [
    (LightType::Point, "point", "Point", "light"),
    (LightType::Spot, "spot", "Spot", "cone"),
    (LightType::Directional, "directional", "Directional", "sun"),
    (LightType::Rect, "rect", "Rect", "square"),
];

/// One menu entry: `{ label, action, on, icon }`.
fn entry(label: &str, action: &str, on: bool, icon: Option<&str>) -> Value {
    json!({ "label": label, "action": format!("editor:{action}"), "on": on, "icon": icon })
}

/// The viewport bar's data: the mode and its choices, snapping, shading.
pub fn viewbar(view: &View) -> Value {
    let modes: Vec<Value> = std::iter::once(entry(
        "Object",
        "mode:object",
        view.plugin_mode.is_none(),
        None,
    ))
    .chain(
        plugins::modes(view)
            .into_iter()
            .map(|(name, plugin, mode)| {
                let on = view.plugin_mode.as_ref() == Some(&(plugin.clone(), mode.clone()));
                entry(&name, &format!("mode:{plugin}:{mode}"), on, None)
            }),
    )
    .collect();
    let shading = SHADINGS
        .iter()
        .find(|s| s.0 == view.shading)
        .map_or("cube", |s| s.3);
    json!({
        "flyout": view.flyout,
        "mode": plugins::mode_name(view).unwrap_or_else(|| "Object".into()),
        "modes": modes,
        "snap": view.snap,
        "snaps": [entry("Grid · 0.5 m", "grid_snap", view.snap, Some("grid"))],
        "shading": shading,
        "shadings": SHADINGS
            .iter()
            .map(|(s, name, label, icon)| {
                entry(label, &format!("shading:{name}"), view.shading == *s, Some(icon))
            })
            .collect::<Vec<_>>(),
    })
}

/// The tool strips' data: the object tools (outside a plugin mode), and the
/// chosen tool's options: brush shapes, or what the entity tool places.
pub fn tools(view: &View, workspace: &mapper::workspace::Workspace) -> Value {
    let tool = |label: &str, icon: &str, name: &str, which: ObjectTool| json!({ "label": label, "icon": icon, "action": format!("editor:tool:{name}"), "on": view.tool == which });
    let object = view.plugin_mode.is_none();
    let tools = if object {
        vec![
            tool("Transform", "move", "transform", ObjectTool::Transform),
            tool("Draw brush", "cube", "brush", ObjectTool::Brush),
            tool("Add entity", "diamond", "entity", ObjectTool::Entity),
        ]
    } else {
        Vec::new()
    };
    let chosen = match view.tool {
        ObjectTool::Brush => "brush",
        ObjectTool::Entity => "entity",
        ObjectTool::Transform | ObjectTool::Plugin => "",
    };
    // Only box brushes exist so far.
    let shapes = [
        ("Box", "cube", true),
        ("Cylinder", "cylinder", false),
        ("Wedge", "wedge", false),
        ("Sphere", "sphere", false),
    ]
    .map(|(label, icon, ready)| {
        json!({ "label": label, "icon": icon, "on": ready, "ready": ready,
                "action": if ready { "editor:tool:brush" } else { "" } })
    });
    let light = view.entity_choice == EntityChoice::Light;
    let lights: Vec<Value> = LIGHTS
        .iter()
        .map(|(t, name, label, icon)| {
            entry(
                label,
                &format!("light:{name}"),
                light && view.light_type == *t,
                Some(icon),
            )
        })
        .collect();
    let light_icon = LIGHTS
        .iter()
        .find(|l| l.0 == view.light_type)
        .map_or("light", |l| l.3);
    // Types from loaded project definitions get their own menu.
    let templates: Vec<Value> = workspace
        .editor
        .project
        .definitions
        .iter()
        .flat_map(|d| &d.templates)
        .map(|t| {
            let on = view.entity_choice == EntityChoice::Template(t.id.clone());
            entry(
                &t.label,
                &format!("entity_choice:template:{}", t.id),
                on,
                Some("part"),
            )
        })
        .collect();
    json!({
        "flyout": view.flyout,
        "object": object,
        "tools": tools,
        "tool": chosen,
        "shapes": shapes,
        "entity": view.entity_choice == EntityChoice::Entity,
        "light": light,
        "light_icon": light_icon,
        "lights": lights,
        "templates": templates,
        "template": matches!(view.entity_choice, EntityChoice::Template(_)),
    })
}

/// What one of these places' actions does.
pub fn action(name: &str) -> Option<Action> {
    if let Some(mode) = name.strip_prefix("mode:") {
        return Some(Action::PluginMode(match mode {
            "object" => None,
            _ => {
                let (plugin, mode) = mode.split_once(':')?;
                Some((plugin.into(), mode.into()))
            }
        }));
    }
    if let Some(flyout) = name.strip_prefix("flyout:") {
        return Some(Action::Flyout(flyout.into()));
    }
    if let Some(shading) = name.strip_prefix("shading:") {
        let (shading, ..) = SHADINGS.iter().find(|s| s.1 == shading)?;
        return Some(Action::SetShading(*shading));
    }
    if let Some(light) = name.strip_prefix("light:") {
        let (light, ..) = LIGHTS.iter().find(|l| l.1 == light)?;
        return Some(Action::SetLightType(*light));
    }
    if let Some(id) = name.strip_prefix("entity_choice:template:") {
        return Some(Action::SetEntityChoice(EntityChoice::Template(id.into())));
    }
    Some(match name {
        "snap" => Action::Snap,
        "grid_snap" => Action::EnableGridSnap,
        "tool:transform" => Action::ObjectTool(ObjectTool::Transform),
        "tool:brush" => Action::ObjectTool(ObjectTool::Brush),
        "tool:entity" => Action::ObjectTool(ObjectTool::Entity),
        "entity_choice:entity" => Action::SetEntityChoice(EntityChoice::Entity),
        _ => return None,
    })
}
