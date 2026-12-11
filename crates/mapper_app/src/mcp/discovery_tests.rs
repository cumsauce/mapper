use super::*;

#[test]
fn examples_use_the_authoritative_command_schema() {
    for kind in [
        "put",
        "delete",
        "brush",
        "mesh_patch",
        "terrain",
        "linked_prop",
        "light",
        "collider",
        "marker",
        "instance",
        "road_node",
        "road",
        "stunt",
        "building",
        "ground",
    ] {
        let result = describe_operation(Some(kind)).unwrap_or_else(|error| panic!("{error}"));
        let command: Command = serde_json::from_value(result["example"].clone())
            .unwrap_or_else(|error| panic!("{kind}: {error}"));
        if let Command::Put { entity } = command {
            let mut project = Project::new("example");
            project.entities.insert(entity.id.clone(), entity);
            assert!(project.validate().is_ok(), "invalid {kind} example");
            assert!(result["entity_kind_schema"].is_object());
        }
        assert!(result.get("command_schema").is_some());
    }
    assert!(describe_operation(None).is_ok());
    assert!(describe_operation(Some("unknown")).is_err());
}

#[test]
fn city_ops_are_listed_with_their_arguments() {
    let city = [
        "road",
        "road_junction",
        "road_interchange",
        "road_route",
        "road_conform",
        "city_fill",
        "river",
        "building_interior",
        "weathering",
    ];
    let catalog = describe_operation(None).unwrap();
    for op in city {
        assert!(
            catalog["plugin_ops"]
                .as_array()
                .unwrap()
                .contains(&json!(op)),
            "{op}"
        );
        let described = describe_operation(Some(op)).unwrap();
        let about = if op == "road" {
            &described["shape_op"]
        } else {
            &described
        };
        let owner = if matches!(op, "river" | "plant") {
            "nature"
        } else {
            "city"
        };
        assert_eq!(about["plugin"], owner, "{op}");
        assert!(!about["description"].as_str().unwrap().is_empty(), "{op}");
        assert!(about["op_schema"]["properties"]["op"].is_object(), "{op}");
    }
    let schema = serde_json::to_value(schemars::schema_for!(ShapeMap)).unwrap();
    let text = schema.to_string();
    for op in city.iter().chain(&["terrain_create", "drop"]) {
        assert!(text.contains(&format!("\"const\":\"{op}\"")), "{op}");
    }
    // An op nobody provides is refused with the usual error.
    let ops: Vec<mapper::shaping::ShapeOp> =
        serde_json::from_value(json!([{"op": "road_teleport", "id": "x"}])).unwrap();
    let error = mapper::shaping::apply(&Project::new("t"), &ops).unwrap_err();
    assert!(
        error.starts_with("op 0: unknown variant `road_teleport`, expected one of")
            && error.contains("`terrain_create`")
            && error.contains("`road`"),
        "{error}"
    );
    // A known op with bad fields keeps serde's message.
    let bad = serde_json::from_value::<mapper::shaping::ShapeOp>(json!({"op": "terrain_create"}));
    assert!(bad.unwrap_err().to_string().contains("missing field"));
}
