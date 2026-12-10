//! Interiors, built by the `city` plugin's generator, through `lower`.

/// Materials of the handrails and the placeholder furniture.
const RAIL: &str = "#4d4033";
const WOOD: &str = "#8c6a48";
use crate::{Command, Editor, Entity, EntityKind, Project, generate::lower};
use serde_json::{Value, json};

fn house(interior: Value, floors: u32) -> Command {
    serde_json::from_value(json!({"command": "put", "entity": {
        "id": "h", "name": "h", "revision": 0, "group": "block",
        "transform": {"translation": [0, 0, 0], "rotation": [0, 0, 0], "scale": [1, 1, 1]},
        "kind": {"type": "building", "interior": interior,
            "footprint": [[-8, -7], [8, -7], [8, 7], [-8, 7]],
            "facade": {"floors": floors, "shopfront": false}}}}))
    .unwrap()
}

fn built(interior: Value, floors: u32) -> (Vec<(String, Entity)>, Vec<String>) {
    let mut editor = Editor::new(Project::new("t")).unwrap();
    editor.apply(vec![house(interior, floors)]).unwrap();
    let (lowered, warnings) = lower(&editor.project);
    crate::geometry::evaluate(&lowered).unwrap();
    let mut parts: Vec<_> = lowered
        .entities
        .iter()
        .map(|(id, e)| (id.clone(), e.clone()))
        .collect();
    parts.sort_by(|a, b| a.0.cmp(&b.0));
    (parts, warnings)
}

fn is(e: &Entity, material: &str) -> bool {
    matches!(&e.kind, EntityKind::MeshPatch { material: Some(m), .. } if m == material)
}

/// How many vertices of the building are drawn in `material`.
fn vertices(parts: &[(String, Entity)], material: &str) -> usize {
    parts
        .iter()
        .filter(|(_, e)| is(e, material))
        .map(|(_, e)| match &e.kind {
            EntityKind::MeshPatch { vertices, .. } => vertices.len(),
            _ => 0,
        })
        .sum()
}

/// Everything not drawn in `material`, by what it is rather than by id.
fn without<'a>(parts: &'a [(String, Entity)], material: &str) -> Vec<&'a EntityKind> {
    parts
        .iter()
        .filter(|(_, e)| !is(e, material))
        .map(|(_, e)| &e.kind)
        .collect()
}

#[test]
fn handrails_follow_the_stair_only_when_asked() {
    let (plain, warnings) = built(json!({}), 3);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(vertices(&plain, RAIL), 0);
    let (railed, warnings) = built(json!({"handrails": true}), 3);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(vertices(&railed, RAIL) > 200);
    let rail = railed.iter().find(|(_, e)| is(e, RAIL));
    assert_eq!(rail.unwrap().1.group.as_deref(), Some("block"));
    // Nothing else changed. Patches are numbered in the order their
    // materials were first drawn, so the rails shift the numbers of those
    // after them: compare them in any order.
    let (a, b) = (without(&plain, RAIL), without(&railed, RAIL));
    assert_eq!(a.len(), b.len());
    for kind in &a {
        assert!(b.contains(kind), "{kind:?}");
    }
}

#[test]
fn furniture_fills_rooms_without_cutting_any_off() {
    let (bare, _) = built(json!({}), 2);
    assert_eq!(vertices(&bare, WOOD), 0);
    let (furnished, warnings) = built(json!({"furniture": true, "handrails": true}), 2);
    // No room or stair became unreachable.
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(vertices(&furnished, WOOD) >= 3 * 24);
    assert_eq!(
        without(&bare, WOOD).len() + 2,
        furnished.len(),
        "only the wood and the rails are new"
    );
}

#[test]
fn furniture_keeps_every_route_open_in_a_tight_plan() {
    // Two rooms 1.9 m wide each side of a wall, and a door by the corner a
    // bed would take: whatever is placed, both can still be reached.
    let plan = json!({"furniture": true, "plans": [{
        "walls": [{"from": [0.25, 4], "to": [15.75, 4], "doors": [1.2]},
                  {"from": [2.5, 4], "to": [2.5, 13.75], "doors": [5]}],
        "rooms": [[8, 2], [1.4, 9], [8, 9]]}]});
    let (parts, warnings) = built(plan, 1);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(vertices(&parts, WOOD) > 0);
}

#[test]
fn the_same_interior_builds_the_same_building() {
    let one = json!({"furniture": true, "handrails": true});
    let (a, _) = built(one.clone(), 3);
    let (b, _) = built(one, 3);
    assert_eq!(a, b);
}
