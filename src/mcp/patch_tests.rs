use super::*;

fn map() -> Project {
    let mut project = Project::new("t");
    let mut entity = mapper::Entity::new(
        "lamp",
        "Lamp",
        mapper::EntityKind::Marker {
            category: "spawn".into(),
        },
    );
    entity.group = Some("Props".into());
    project.entities.insert(entity.id.clone(), entity);
    project
}

#[test]
fn a_patch_changes_only_what_it_names() {
    let patch = |set: Value| {
        expand_patches(
            &map(),
            vec![json!({"command": "patch", "id": "lamp", "set": set})],
        )
    };
    let commands = patch(json!({"transform": {"translation": [1, 2, 3]}, "group": null}));
    let Command::Put { entity } = &commands.unwrap()[0] else {
        panic!("not a put")
    };
    assert_eq!(entity.transform.translation, [1., 2., 3.]);
    assert_eq!(entity.transform.scale, [1.; 3]);
    assert_eq!((entity.name.as_str(), &entity.group), ("Lamp", &None));
    assert!(patch(json!({"transform": {"translatoin": [1, 2, 3]}})).is_err());
    assert!(patch(json!({"revision": 4})).is_err());
}

#[test]
fn inspect_filters_and_summarizes() {
    let filter = Inspect {
        summary: true,
        name: Some("LAM".into()),
        ..Default::default()
    };
    let (value, matched) = inspected_project(&map(), &filter).unwrap();
    assert_eq!(matched, 1);
    assert_eq!(value["entities"]["lamp"]["kind"], "marker");
    let none = Inspect {
        group: Some("Other".into()),
        ..Default::default()
    };
    assert_eq!(inspected_project(&map(), &none).unwrap().1, 0);
}
