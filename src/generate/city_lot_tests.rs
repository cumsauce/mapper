//! Tests for the city plugin (lot): parking bays and walks the ground
//! generator publishes, addresses `city_fill` writes, curved quays and the
//! suburb refill.
#![allow(unused_imports)]
use super::city_tests::*;
use crate::{Command, Editor, Project, generate::lower_data, geometry::evaluate};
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

fn fill(editor: &mut Editor, district: &str) {
    shape(
        editor,
        json!([{"op": "city_fill", "id": "d", "district": district, "seed": 3}]),
    );
}

fn put(editor: &mut Editor, entity: Value) {
    let command: Command =
        serde_json::from_value(json!({"command": "put", "entity": entity})).unwrap();
    editor.apply(vec![command]).unwrap();
}

fn f(v: &Value) -> f64 {
    v.as_f64().unwrap()
}

/// Plan distance from `p` to the polyline `line`.
fn to_line(p: [f64; 2], line: &[[f64; 2]]) -> f64 {
    line.windows(2)
        .map(|w| {
            let (a, b) = (w[0], w[1]);
            let d = [b[0] - a[0], b[1] - a[1]];
            let t = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]))
                .clamp(0., 1.);
            ((a[0] + d[0] * t - p[0]).powi(2) + (a[1] + d[1] * t - p[1]).powi(2)).sqrt()
        })
        .fold(f64::MAX, f64::min)
}

#[test]
fn a_parking_lot_publishes_its_bays_with_an_aisle_behind_each() {
    let mut editor = block(28);
    fill(&mut editor, "parking");
    let data = lower_data(&editor.project);
    let bays: Vec<&Value> = data
        .get("parking")
        .and_then(|p| p.as_array())
        .map(|list| list.iter().filter(|b| b["kind"] == "lot").collect())
        .unwrap_or_default();
    assert!(bays.len() >= 8, "{}", bays.len());
    for bay in &bays {
        assert!((f(&bay["size"][0]) - 2.6).abs() < 1e-4, "{bay}");
        assert!((f(&bay["size"][1]) - 5.).abs() < 1e-4, "{bay}");
        assert!(bay["owner"].as_str().unwrap().starts_with("d-"), "{bay}");
        let (at, access) = (&bay["at"], &bay["access"]);
        let heading = f(&bay["heading"]).to_radians();
        let back = [f(&access[0]) - f(&at[0]), f(&access[2]) - f(&at[2])];
        let gap = back[0].hypot(back[1]);
        assert!((2.3..5.7).contains(&gap), "{bay}");
        // The car drives in nose first: the aisle lies behind it.
        assert!(
            back[0] * heading.sin() + back[1] * heading.cos() < -2.,
            "{bay}"
        );
    }
}

#[test]
fn plaza_walks_reach_the_block_edge_and_wear_the_paving() {
    let mut editor = block(50);
    fill(&mut editor, "plaza");
    let found = luau(
        &editor.project,
        r#"
        local ground
        for _, e in map.list("ground") do
            if e.group == "d" and e.kind.surface == "plaza" then ground = e end
        end
        local edge = {}
        for i, p in ground.kind.outline do edge[i] = p end
        edge[#edge + 1] = ground.kind.outline[1]
        local segments, outer, ends = 0, 0, {}
        for _, w in generated.data("walks") or {} do
            if w.owner == ground.id and w.kind == "plaza" then
                segments += 1
                table.insert(ends, w.a)
                table.insert(ends, w.b)
            end
        end
        local joined = 0
        for i, p in ends do
            if geo.nearest(edge, { p[1], p[3] }) < 0.5 then outer += 1 end
            for j, q in ends do
                if i ~= j and math.abs(p[1] - q[1]) < 0.05 and math.abs(p[3] - q[3]) < 0.05 then
                    joined += 1
                    break
                end
            end
        end
        return { id = ground.id, segments = segments, outer = outer, joined = joined, ends = #ends }
        "#,
    );
    assert!(found["segments"].as_u64().unwrap() >= 6, "{found}");
    // At least two entrances on the block's edge, where the sidewalk is.
    assert!(found["outer"].as_u64().unwrap() >= 2, "{found}");
    // Everything but the entrances and the benches' ends meets another walk.
    assert!(
        found["joined"].as_u64().unwrap() * 2 >= found["ends"].as_u64().unwrap(),
        "{found}"
    );
    let id = found["id"].as_str().unwrap();
    let scene = evaluate(&editor.project).unwrap();
    assert!(
        scene
            .meshes
            .iter()
            .filter(|m| m.entity_id == id)
            .filter_map(|m| m.material.as_deref())
            .any(|m| m.contains("\"paths\":[{")),
        "no trodden paths on the plaza"
    );
}

#[test]
fn city_fill_gives_each_building_an_address_on_its_street() {
    let mut editor = block(50);
    fill(&mut editor, "midtown");
    let found = luau(
        &editor.project,
        r#"
        local out = {}
        for _, e in map.list("building") do
            if e.group == "d" then
                local x, z = 0, 0
                local n = #e.kind.footprint
                for _, p in e.kind.footprint do
                    x += p[1] / n
                    z += p[2] / n
                end
                table.insert(out, { address = e.kind.address, x = x, z = z })
            end
        end
        return out
        "#,
    );
    let buildings = found.as_array().unwrap();
    assert!(buildings.len() >= 8, "{found}");
    let mut by_street: std::collections::BTreeMap<String, Vec<(f64, i64)>> = Default::default();
    for b in buildings {
        let address = &b["address"];
        let street = address["street"].as_str().unwrap().to_string();
        let number = address["number"].as_i64().unwrap();
        assert!(number > 0, "{b}");
        // Pieces of a split road are one street, named after the road.
        assert!(
            ["x-50", "x50", "z-50", "z50"].contains(&street.as_str()),
            "{b}"
        );
        let along = if street.starts_with('x') {
            f(&b["x"])
        } else {
            f(&b["z"])
        };
        by_street.entry(street).or_default().push((along, number));
    }
    assert!(by_street.len() >= 3, "{by_street:?}");
    for (street, mut houses) in by_street {
        // One block faces one side of each street: one parity, rising
        // along the road, never repeated.
        houses.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        let parity = houses[0].1 % 2;
        for pair in houses.windows(2) {
            assert!(pair[1].1 > pair[0].1, "{street}: {houses:?}");
        }
        assert!(
            houses.iter().all(|h| h.1 % 2 == parity),
            "{street}: {houses:?}"
        );
    }
}

#[test]
fn a_quay_follows_a_bent_river() {
    let mut editor = block(50);
    // The water's edge bends: z = 12 at x = 0, rising to 30 at x = ±90.
    let edge = [[-90., 30.], [0., 12.], [90., 30.]];
    put(
        &mut editor,
        json!({"id": "water", "name": "water", "revision": 0,
            "transform": {"translation": [0, 0, 0], "rotation": [0, 0, 0], "scale": [1, 1, 1]},
            "kind": {"type": "ground", "surface": "water",
                "outline": [[-90, -1, 30], [0, -1, 12], [90, -1, 30], [90, -1, 75], [-90, -1, 75]]}}),
    );
    fill(&mut editor, "waterfront");
    let found = luau(
        &editor.project,
        r#"
        local quays, walks = {}, 0
        for _, e in map.list("ground") do
            if e.group == "d" then
                for _, item in e.kind.items or {} do
                    if item.kind == "quay" then table.insert(quays, item) end
                end
                for _, w in e.kind.walks or {} do
                    if w.kind == "promenade" then walks += 1 end
                end
            end
        end
        return { quays = quays, walks = walks }
        "#,
    );
    let quays = found["quays"].as_array().unwrap();
    assert!(
        quays.len() >= 2,
        "a bent quay has more than one wall: {found}"
    );
    let (mut low, mut high) = (f64::MAX, f64::MIN);
    for quay in quays {
        let (a, b) = (&quay["at"], &quay["to"]);
        let (a, b) = ([f(&a[0]), f(&a[1])], [f(&b[0]), f(&b[1])]);
        // The water lies to the right of each wall (+z here).
        assert!(b[0] - a[0] > 0., "{quay}");
        for k in 0..=8 {
            let t = k as f64 / 8.;
            let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            let gap = to_line(p, &edge);
            // 1.5 m back from the water along the way to it, within the
            // simplification's tolerance.
            assert!((1.0..2.0).contains(&gap), "{p:?} is {gap} m from the water");
            low = low.min(p[0]);
            high = high.max(p[0]);
        }
    }
    assert!(low < -35. && high > 35., "{low} {high}");
    assert_eq!(found["walks"], 1, "{found}");
    evaluate(&editor.project).unwrap();
}

#[test]
fn a_suburb_refill_leaves_no_junction_of_two_roads() {
    let mut editor = block(80);
    let before = luau(
        &editor.project,
        r#"local ids = {} for _, e in map.list("road") do table.insert(ids, e.id) end table.sort(ids) return ids"#,
    );
    fill(&mut editor, "suburb");
    // Roads and nodes outside the fill, and nodes of degree two.
    let census = r#"
        local outside, two, streets = {}, 0, 0
        for _, e in map.list("road") do
            if e.group == "d" then streets += 1 else table.insert(outside, e.id) end
        end
        for _, n in map.list("road_node") do
            local legs = 0
            for _, r in map.list("road") do
                if r.kind.from == n.id then legs += 1 end
                if r.kind.to == n.id then legs += 1 end
            end
            if legs == 2 then two += 1 end
        end
        table.sort(outside)
        return { outside = outside, two = two, streets = streets }
    "#;
    let first = luau(&editor.project, census);
    assert!(first["streets"].as_u64().unwrap() >= 1, "{first}");
    assert_eq!(first["two"], 0, "{first}");
    // Clearing the fill joins the outer roads back as they were.
    let cleared = luau(
        &editor.project,
        &format!("require(\"lot/clear\")(\"d\")\n{census}"),
    );
    assert_eq!(cleared["outside"], before, "{cleared}");
    assert_eq!(cleared["two"], 0, "{cleared}");
    assert_eq!(cleared["streets"], 0, "{cleared}");
    fill(&mut editor, "suburb");
    let again = luau(&editor.project, census);
    assert_eq!(again["two"], 0, "{again}");
    assert_eq!(again["outside"], first["outside"], "{again}");
    assert_eq!(again["streets"], first["streets"], "{again}");
    evaluate(&editor.project).unwrap();
}

#[test]
fn a_car_parks_entry_and_the_sidewalks_meet_the_lots_aisles() {
    let mut editor = block(50);
    fill(&mut editor, "parking");
    let found = luau(
        &editor.project,
        r#"
        local function gap(p, a, b)
            local d = { b[1] - a[1], b[3] - a[3] }
            local q = { p[1] - a[1], p[3] - a[3] }
            local t = math.clamp((q[1] * d[1] + q[2] * d[2]) / math.max(d[1] * d[1] + d[2] * d[2], 1e-9), 0, 1)
            return math.sqrt((q[1] - d[1] * t) ^ 2 + (q[2] - d[2] * t) ^ 2)
        end
        local walks = generated.data("walks") or {}
        local aisles, sidewalks, doors = {}, {}, {}
        local garages = {}
        for _, e in map.list("building") do
            if e.group == "d" and e.kind.garage ~= nil then garages[e.id] = true end
        end
        for _, w in walks do
            if w.kind == "aisle" then table.insert(aisles, w) end
            if w.kind == "sidewalk" then table.insert(sidewalks, w) end
            if w.kind == "door" and garages[w.owner] then table.insert(doors, w) end
        end
        local worst = 0
        for _, door in doors do
            local near = math.huge
            for _, a in aisles do near = math.min(near, gap(door.b, a.a, a.b)) end
            worst = math.max(worst, near)
        end
        local linked = 0
        for _, a in aisles do
            for _, p in { a.a, a.b } do
                local near = math.huge
                for _, s in sidewalks do near = math.min(near, gap(p, s.a, s.b)) end
                if near < 3 then linked += 1 end
            end
        end
        return { aisles = #aisles, sidewalks = #sidewalks, doors = #doors, worst = worst, linked = linked }
        "#,
    );
    assert!(found["aisles"].as_u64().unwrap() >= 3, "{found}");
    assert!(found["sidewalks"].as_u64().unwrap() >= 1, "{found}");
    assert!(found["doors"].as_u64().unwrap() >= 1, "{found}");
    assert!(f(&found["worst"]) < 3., "{found}");
    assert!(found["linked"].as_u64().unwrap() >= 2, "{found}");
}
