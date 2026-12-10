//! The Inspector's fields for a plugin kind, from the preinstalled city
//! plugin's `building` schema: what they show, and that editing one (even a
//! field the entity leaves out) changes the entity once.
use super::model;
use crate::{Session, View, editor_ui};
use bevy::prelude::default;
use mapper::{Command, Entity as MapEntity, EntityKind};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

fn building() -> MapEntity {
    let doc = mapper::generate::kind_doc("building").expect("the city plugin's building");
    let mut fields = doc.example.clone();
    fields["type"] = json!("building");
    MapEntity::new(
        "b1",
        "Block",
        EntityKind::from_value(fields).expect("a building"),
    )
}

fn find<'a>(fields: &'a [Value], label: &str) -> &'a Value {
    fields
        .iter()
        .find(|f| f["label"] == label)
        .unwrap_or_else(|| panic!("no {label} in {fields:?}"))
}

#[test]
fn a_plugin_kind_shows_its_schema_as_fields() {
    let made = model(&building());
    assert_eq!(made["title"], "Building");
    assert_eq!(made["plugin"], "city");
    let fields = made["fields"].as_array().unwrap();
    let facade = find(fields, "Facade");
    assert_eq!(facade["type"], "group");
    let floors = find(facade["fields"].as_array().unwrap(), "Floors");
    assert_eq!(floors["type"], "number");
    assert_eq!(floors["path"], "kind.facade.floors");
    assert_eq!(find(fields, "Footprint")["type"], "count");
    // Every field is something the Inspector draws.
    let known = [
        "number", "toggle", "choice", "text", "vector", "count", "group",
    ];
    for f in fields {
        assert!(known.contains(&f["type"].as_str().unwrap()), "{f}");
    }
    // Core kinds have none.
    let brush = MapEntity::new(
        "x",
        "x",
        EntityKind::from_value(json!({"type": "marker", "category": ""})).unwrap(),
    );
    assert!(model(&brush).is_null());
}

#[test]
fn editing_a_plugin_kind_field_writes_it_even_when_left_out() {
    let mut workspace = mapper::workspace::Workspace::new(None).expect("a workspace");
    workspace
        .edit(
            "You".into(),
            "Added".into(),
            vec![Command::Put { entity: building() }],
        )
        .expect("added");
    let shared = Arc::new(Mutex::new(workspace));
    let session = Session(shared.clone());
    let mut view = View {
        selected: Some("b1".into()),
        ..default()
    };
    let facade = |shared: &Arc<Mutex<mapper::workspace::Workspace>>| {
        let w = shared.lock().unwrap();
        match &w.editor.project.entities["b1"].kind {
            EntityKind::Custom { data, .. } => data.get("facade").cloned(),
            _ => None,
        }
    };
    let set =
        |view: &mut View, bind: &str, value: Value| editor_ui::change(&session, view, bind, &value);
    assert_eq!(
        set(&mut view, "selected.kind.facade.floors", json!(5)),
        Some(Ok(()))
    );
    assert_eq!(facade(&shared).unwrap()["floors"], 5);
    // A field the schema refuses is refused, and nothing changes.
    let refused = set(&mut view, "selected.kind.facade.floors", json!("many"));
    assert!(matches!(refused, Some(Err(_))), "{refused:?}");
    assert_eq!(facade(&shared).unwrap()["floors"], 5);
    // A field the entity left out is added.
    shared
        .lock()
        .unwrap()
        .editor
        .project
        .entities
        .get_mut("b1")
        .map(|e| {
            if let EntityKind::Custom { data, .. } = &mut e.kind {
                data.remove("facade");
            }
        });
    assert_eq!(
        set(&mut view, "selected.kind.facade.lit", json!(0.5)),
        Some(Ok(()))
    );
    assert_eq!(facade(&shared).unwrap()["lit"], 0.5);
}
