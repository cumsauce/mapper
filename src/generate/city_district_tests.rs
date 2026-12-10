//! The districts `city_fill` lays out (plaza, waterfront, suburb, parking with
//! car parks), water's surface and draped lots.
use super::city_tests::*;
use crate::{Command, Editor, Project, generate::lower, geometry::evaluate};
use serde_json::{Value, json};

/// A square block between four streets `half` meters out, running on 30 m.
fn block(half: i64) -> Editor {
    let reach = half + 30;
    let grid: Vec<Value> = [-half, half]
        .iter()
        .flat_map(|&v| {
            [
                json!({"op": "road", "id": format!("x{v}"), "points": [[-reach, 0, v], [reach, 0, v]]}),
                json!({"op": "road", "id": format!("z{v}"), "points": [[v, 0, -reach], [v, 0, reach]]}),
            ]
        })
        .collect();
    roads(Value::Array(grid))
}

fn fill(editor: &mut Editor, district: &str, extra: Value) {
    let mut op = json!({"op": "city_fill", "id": "d", "district": district, "seed": 3});
    op.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    shape(editor, json!([op]));
}

fn put(editor: &mut Editor, entity: Value) {
    let command: Command =
        serde_json::from_value(json!({"command": "put", "entity": entity})).unwrap();
    editor.apply(vec![command]).unwrap();
}

/// Water across the top of the ±50 block, a meter under the streets.
fn water(editor: &mut Editor) {
    put(
        editor,
        json!({"id": "water", "name": "water", "revision": 0,
            "transform": {"translation": [0, 0, 0], "rotation": [0, 0, 0], "scale": [1, 1, 1]},
            "kind": {"type": "ground", "surface": "water",
                "outline": [[-90, -1, 20], [90, -1, 20], [90, -1, 75], [-90, -1, 75]]}}),
    );
}

#[test]
fn a_plaza_is_paved_round_a_fountain_or_monument() {
    let mut editor = block(50);
    fill(&mut editor, "plaza", json!({}));
    let found = luau(
        &editor.project,
        r#"
        local squares, features, benches, trees = 0, 0, 0, 0
        for _, e in map.list("ground") do
            if e.group == "d" and e.kind.surface == "plaza" then
                squares += 1
                for _, item in e.kind.items or {} do
                    if item.kind == "fountain" or item.kind == "monument" then features += 1 end
                    if item.kind == "bench" then benches += 1 end
                    if item.kind == "tree" then trees += 1 end
                end
            end
        end
        return { squares = squares, features = features, benches = benches, trees = trees }
        "#,
    );
    assert_eq!(found["squares"], 1, "{found}");
    assert_eq!(found["features"], 1, "{found}");
    assert!(found["benches"].as_u64().unwrap() >= 3, "{found}");
    assert!(found["trees"].as_u64().unwrap() >= 4, "{found}");
    let (lowered, warnings) = lower(&editor.project);
    assert!(warnings.is_empty(), "{warnings:?}");
    evaluate(&lowered).unwrap();
}

#[test]
fn a_waterfront_walls_off_the_water_behind_a_promenade() {
    let mut editor = block(50);
    water(&mut editor);
    fill(&mut editor, "waterfront", json!({}));
    let found = luau(
        &editor.project,
        r#"
        local quay, buildings, beyond = nil, 0, 0
        for _, e in map.list("ground") do
            if e.group == "d" then
                for _, item in e.kind.items or {} do
                    if item.kind == "quay" then quay = item end
                end
                -- Nothing of the block's but the quay reaches the water.
                for _, p in e.kind.outline do
                    if p[3] > 20 then beyond += 1 end
                end
            end
        end
        for _, e in map.list("building") do
            if e.group == "d" then buildings += 1 end
        end
        return { quay = quay, buildings = buildings, beyond = beyond }
        "#,
    );
    let quay = &found["quay"];
    assert!(quay.is_object(), "{found}");
    // Along the water's edge, the water on its right (+z).
    let (a, b) = (&quay["at"], &quay["to"]);
    for p in [a, b] {
        let z = p[1].as_f64().unwrap();
        assert!((12.0..20.0).contains(&z), "{found}");
    }
    assert!(a[0].as_f64().unwrap() < b[0].as_f64().unwrap(), "{found}");
    assert!(quay["size"].as_f64().unwrap() >= 1.0, "{found}");
    assert!(found["buildings"].as_u64().unwrap() >= 3, "{found}");
    assert_eq!(found["beyond"], 0, "{found}");
    evaluate(&editor.project).unwrap();
}

#[test]
fn a_suburb_branches_cul_de_sacs_lined_with_houses() {
    let mut editor = block(80);
    fill(&mut editor, "suburb", json!({}));
    let found = luau(
        &editor.project,
        r#"
        local streets, ends, single, houses = 0, 0, 0, 0
        for _, e in map.list("road") do
            if e.group == "d" then streets += 1 end
        end
        for _, e in map.list("road_node") do
            if e.group == "d" and e.kind.control == "turnaround" then
                ends += 1
                local legs = 0
                for _, r in map.list("road") do
                    if r.kind.from == e.id or r.kind.to == e.id then legs += 1 end
                end
                if legs == 1 then single += 1 end
            end
        end
        for _, e in map.list("building") do
            if e.group == "d" then houses += 1 end
        end
        return { streets = streets, ends = ends, single = single, houses = houses }
        "#,
    );
    assert!(found["streets"].as_u64().unwrap() >= 1, "{found}");
    assert!(found["ends"].as_u64().unwrap() >= 1, "{found}");
    assert_eq!(found["ends"], found["single"], "{found}");
    assert!(found["houses"].as_u64().unwrap() >= 12, "{found}");
    evaluate(&editor.project).unwrap();
    // Filling again replaces the streets rather than adding to them.
    fill(&mut editor, "suburb", json!({}));
    let again = luau(
        &editor.project,
        r#"local n = 0 for _, e in map.list("road") do if e.group == "d" then n += 1 end end return n"#,
    );
    assert_eq!(again, found["streets"]);
}

#[test]
fn a_large_parking_block_gets_a_car_park_and_a_small_one_does_not() {
    let garages = |half: i64| {
        let mut editor = block(half);
        fill(&mut editor, "parking", json!({}));
        let n = luau(
            &editor.project,
            r#"local n = 0 for _, e in map.list("building") do if e.kind.garage ~= nil then n += 1 end end return n"#,
        );
        n.as_u64().unwrap()
    };
    assert_eq!(garages(50), 1);
    assert_eq!(garages(28), 0);
}

#[test]
fn draping_changes_no_layout_off_a_terrain() {
    for district in ["downtown", "midtown", "houses", "industrial", "park"] {
        let layout = |drape: bool| {
            let mut editor = block(50);
            fill(&mut editor, district, json!({"drape": drape, "lit": 0.4}));
            luau(
                &editor.project,
                r#"
                local out, draped = {}, 0
                for _, e in map.list() do
                    if e.group == "d" then
                        local k = e.kind
                        if k.drape then draped += 1 end
                        table.insert(out, { id = e.id, type = k.type, y = e.transform.translation[2],
                            footprint = k.footprint, outline = k.outline, floors = k.facade and k.facade.floors })
                    end
                end
                table.sort(out, function(a, b) return a.id < b.id end)
                return { layout = out, draped = draped }
                "#,
            )
        };
        let (on, off) = (layout(true), layout(false));
        assert_eq!(on["layout"], off["layout"], "{district}");
        assert_eq!(off["draped"], 0, "{district}");
        assert!(on["draped"].as_u64().unwrap() > 0, "{district}");
        // Houses keep their yards, a building each.
        if district == "houses" {
            let types: Vec<&str> = on["layout"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| e["type"].as_str().unwrap())
                .collect();
            assert!(types.iter().filter(|t| **t == "building").count() > 3);
        }
    }
}

#[test]
fn water_is_a_rippled_surface_not_a_flat_color() {
    let mut editor = Editor::new(Project::new("w")).unwrap();
    water(&mut editor);
    let scene = evaluate(&editor.project).unwrap();
    let materials: Vec<&str> = scene
        .meshes
        .iter()
        .filter(|m| m.entity_id == "water")
        .filter_map(|m| m.material.as_deref())
        .collect();
    assert!(!materials.is_empty());
    assert!(
        materials
            .iter()
            .all(|m| m.starts_with("surface:") && m.contains("\"marks\":[{")),
        "{materials:?}"
    );
    assert!(!materials.contains(&"#2d566bd0"));
}

#[test]
fn a_draped_lot_follows_the_slope_inside_its_outline() {
    let mut editor = hill_block();
    shape(
        &mut editor,
        json!([{"op": "city_fill", "id": "m", "district": "houses", "seed": 4, "level": false}]),
    );
    let project = &editor.project;
    let scene = evaluate(project).unwrap();
    let points: Vec<[f32; 3]> = scene
        .meshes
        .iter()
        .filter(|m| m.entity_id == "m-1")
        .flat_map(|m| m.positions.clone())
        .collect();
    assert!(points.len() > 100, "{}", points.len());
    let low = points.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
    let high = points.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
    assert!(high - low > 1., "{low} {high}");
    // Away from its edges it lies its lift over the terrain.
    let crate::EntityKind::Custom { data, .. } = &project.entities["m-1"].kind else {
        panic!("not a ground");
    };
    let ring: Vec<[f32; 2]> = data["outline"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| [p[0].as_f64().unwrap() as f32, p[2].as_f64().unwrap() as f32])
        .collect();
    let edge = |p: [f32; 2]| {
        (0..ring.len())
            .map(|i| {
                let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                let d = [b[0] - a[0], b[1] - a[1]];
                let t = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1])
                    / (d[0] * d[0] + d[1] * d[1]).max(1e-6))
                .clamp(0., 1.);
                ((a[0] + d[0] * t - p[0]).powi(2) + (a[1] + d[1] * t - p[1]).powi(2)).sqrt()
            })
            .fold(f32::MAX, f32::min)
    };
    let mut checked = 0;
    for p in &points {
        if edge([p[0], p[2]]) > 3.5 {
            let ground = crate::geometry::ground(project, [p[0], p[2]]).unwrap();
            assert!((p[1] - (ground + 0.08)).abs() < 0.05, "{p:?} over {ground}");
            checked += 1;
        }
    }
    assert!(checked > 50, "{checked}");
}
