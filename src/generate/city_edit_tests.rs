//! The road editing ops: `road_remove`, `road_split`, `road_join` and
//! `road_edit`.
use super::city_tests::*;
use crate::{Editor, EntityKind, shaping};
use serde_json::{Map, Value, json};

/// A plugin entity's kind data.
fn data(editor: &Editor, id: &str) -> Map<String, Value> {
    let entity = editor
        .project
        .entities
        .get(id)
        .unwrap_or_else(|| panic!("no entity {id}"));
    let EntityKind::Custom { data, .. } = &entity.kind else {
        panic!("{id} is not a plugin kind");
    };
    data.clone()
}

/// The IDs of every entity of a plugin kind, sorted.
fn ids_of(editor: &Editor, kind: &str) -> Vec<String> {
    editor
        .project
        .entities
        .values()
        .filter(|e| matches!(&e.kind, EntityKind::Custom { kind: k, .. } if k == kind))
        .map(|e| e.id.clone())
        .collect()
}

/// The intersection at plan `[x, z]`.
fn node_at(editor: &Editor, x: f32, z: f32) -> String {
    ids_of(editor, "road_node")
        .into_iter()
        .find(|id| {
            let t = editor.project.entities[id].transform.translation;
            (t[0] - x).abs() < 0.1 && (t[2] - z).abs() < 0.1
        })
        .unwrap_or_else(|| panic!("no intersection at {x}, {z}"))
}

/// The error `ops` stop with.
fn fails(editor: &Editor, ops: Value) -> String {
    let ops: Vec<shaping::ShapeOp> = serde_json::from_value(ops).unwrap();
    shaping::apply(&editor.project, &ops).unwrap_err()
}

#[test]
fn removing_a_crossing_road_rejoins_the_one_it_crossed() {
    let mut editor = roads(json!([
        road("a", json!([[-50, 0, 0], [50, 0, 0]])),
        road("b", json!([[0, 0, -50], [0, 0, 50]])),
    ]));
    assert_eq!(ids_of(&editor, "road").len(), 4);
    let (west, east) = (node_at(&editor, -50., 0.), node_at(&editor, 50., 0.));
    shape(
        &mut editor,
        json!([{"op": "road_remove", "ids": ["b-1", "b-2"]}]),
    );
    assert_eq!(ids_of(&editor, "road"), vec!["a-1".to_string()]);
    let mut nodes = vec![west.clone(), east.clone()];
    nodes.sort();
    assert_eq!(ids_of(&editor, "road_node"), nodes);
    let a = data(&editor, "a-1");
    assert_eq!(a["from"], json!(west));
    assert_eq!(a["to"], json!(east));
    let network = network(&editor.project);
    assert_eq!(network.roads.len(), 1);
    assert!(network.warnings.is_empty(), "{:?}", network.warnings);
}

#[test]
fn split_then_join_gives_back_one_road() {
    let mut editor = roads(json!([road("a", json!([[-50, 0, 0], [50, 0, 0]]))]));
    let before = data(&editor, "a-1");
    shape(
        &mut editor,
        json!([{"op": "road_split", "id": "a-1", "at": [10, 0], "control": "stop"}]),
    );
    let node = node_at(&editor, 10., 0.);
    assert_eq!(data(&editor, &node)["control"], json!("stop"));
    // The second piece is named after the first, as `road` splits roads.
    assert_eq!(ids_of(&editor, "road"), vec!["a-1", "a-1-1"]);
    assert_eq!(data(&editor, "a-1")["to"], json!(node));
    assert_eq!(data(&editor, "a-1-1")["from"], json!(node));
    assert_eq!(data(&editor, "a-1-1")["to"], before["to"]);
    assert_eq!(network(&editor.project).roads.len(), 2);
    shape(&mut editor, json!([{"op": "road_join", "at": [10, 0]}]));
    assert_eq!(ids_of(&editor, "road"), vec!["a-1"]);
    assert!(!editor.project.entities.contains_key(&node));
    let after = data(&editor, "a-1");
    assert_eq!(after["from"], before["from"]);
    assert_eq!(after["to"], before["to"]);
    let network = network(&editor.project);
    assert_eq!(network.roads.len(), 1);
    assert!(network.warnings.is_empty(), "{:?}", network.warnings);
}

#[test]
fn editing_a_roads_points_snaps_it_and_keeps_its_id() {
    let mut editor = roads(json!([
        road("a", json!([[-50, 0, 0], [50, 0, 0]])),
        road("b", json!([[0, 0, -50], [0, 0, 50]])),
        {"op": "road", "id": "c", "preset": "avenue", "points": [[20, 0, 80], [80, 0, 80]]},
    ]));
    let old_start = node_at(&editor, 20., 80.);
    let south = node_at(&editor, 0., 50.);
    shape(
        &mut editor,
        json!([{"op": "road_edit", "id": "c-1", "points": [[1, 0, 52], [80, 0, 80]]}]),
    );
    let c = data(&editor, "c-1");
    assert_eq!(c["from"], json!(south));
    // Its old start is no longer used.
    assert!(!editor.project.entities.contains_key(&old_start));
    assert_eq!(c["profile"]["lanes_forward"].as_f64(), Some(2.));
    let roads = ids_of(&editor, "road");
    assert_eq!(roads.iter().filter(|id| id.starts_with('c')).count(), 1);
    // Fields alone change in place.
    shape(
        &mut editor,
        json!([{"op": "road_edit", "id": "c-1", "name": "Mill Lane", "preset": "street", "profile": {"parking": 2}}]),
    );
    let c = &editor.project.entities["c-1"];
    assert_eq!(c.name, "Mill Lane");
    let c = data(&editor, "c-1");
    assert_eq!(c["profile"]["lanes_forward"].as_f64(), Some(1.));
    assert_eq!(c["profile"]["parking"].as_f64(), Some(2.));
    let network = network(&editor.project);
    assert!(network.warnings.is_empty(), "{:?}", network.warnings);
}

#[test]
fn removing_a_highway_removes_its_ramps() {
    let mut editor = roads(json!([
        {"op": "road", "id": "hw", "preset": "highway", "points": [[-300, 0, 0], [300, 0, 0]]},
        {"op": "road", "id": "over", "points": [[0, 7, -150], [0, 7, 150]]},
        {"op": "road_interchange", "id": "x", "highway": "hw-1", "cross": "over-1"},
    ]));
    assert!(ids_of(&editor, "road").len() > 4);
    shape(&mut editor, json!([{"op": "road_remove", "ids": ["hw-1"]}]));
    // The ramps went, and the cross road is one road again.
    assert_eq!(ids_of(&editor, "road"), vec!["over-1"]);
    assert_eq!(ids_of(&editor, "road_node").len(), 2);
    let network = network(&editor.project);
    assert!(network.warnings.is_empty(), "{:?}", network.warnings);
}

#[test]
fn road_edits_refuse_what_they_cannot_do() {
    let mut editor = roads(json!([
        road("a", json!([[-50, 0, 0], [50, 0, 0]])),
        road("b", json!([[0, 0, 0], [0, 0, 50]])),
    ]));
    assert!(
        fails(&editor, json!([{"op": "road_remove", "ids": ["nope"]}])).contains("no road `nope`")
    );
    assert!(
        fails(
            &editor,
            json!([{"op": "road_split", "id": "nope", "at": [0, 0]}])
        )
        .contains("no road")
    );
    assert!(
        fails(
            &editor,
            json!([{"op": "road_edit", "id": "nope", "name": "x"}])
        )
        .contains("no road")
    );
    let three = fails(&editor, json!([{"op": "road_join", "at": [0, 0]}]));
    assert!(three.contains("3 road ends"), "{three}");
    // Removing the branch by where it is rejoins the road it left.
    shape(&mut editor, json!([{"op": "road_remove", "at": [0, 30]}]));
    assert_eq!(ids_of(&editor, "road"), vec!["a-1"]);
    assert_eq!(ids_of(&editor, "road_node").len(), 2);

    // Different profiles join only when forced.
    let mut editor = roads(json!([
        road("a", json!([[-50, 0, 0], [0, 0, 0]])),
        {"op": "road", "id": "c", "preset": "avenue", "points": [[0, 0, 0], [50, 0, 0]]},
    ]));
    let differ = fails(&editor, json!([{"op": "road_join", "at": [0, 0]}]));
    assert!(differ.contains("different profiles"), "{differ}");
    shape(
        &mut editor,
        json!([{"op": "road_join", "at": [0, 0], "force": true}]),
    );
    assert_eq!(ids_of(&editor, "road"), vec!["a-1"]);
    assert_eq!(
        data(&editor, "a-1")["profile"]["lanes_forward"].as_f64(),
        Some(1.)
    );
}
