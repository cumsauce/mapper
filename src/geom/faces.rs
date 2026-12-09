//! `geo.faces(edges)`: the faces a planar graph of curved edges encloses,
//! each pulled in by the inset of the edges around it.
//!
//! An edge is `{id, a, b, points, inset}`: node names `a` and `b`, the
//! `[x, y, z]` points from one to the other, and how far to move the face's
//! side in from the edge. Each face is `{corners, area_m2, y, ids}`: the
//! pulled-in `[x, z]` corners, their area, the mean height of the edges' first
//! points and the ids of the edges around it. Faces smaller than a square
//! meter, and the outside of the graph, are left out; the largest comes first.
use crate::{
    generate::draw::{V2, V3, add, area, cross, right, scale, sub, unit},
    script::{give, read},
};
use mlua::{Lua, Value};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
struct Edge {
    id: String,
    a: String,
    b: String,
    points: Vec<V3>,
    #[serde(default)]
    inset: f32,
}

#[derive(Serialize)]
struct Face {
    corners: Vec<V2>,
    area_m2: f32,
    y: f32,
    ids: Vec<String>,
}

fn flat(p: V3) -> V2 {
    [p[0], p[2]]
}

pub(super) fn faces(lua: &Lua, edges: Value) -> mlua::Result<Value> {
    let edges: Vec<Edge> = serde_json::from_value(read(lua, edges)?)
        .map_err(|e| mlua::Error::runtime(e.to_string()))?;
    if edges.iter().any(|e| e.points.len() < 2) {
        return Err(mlua::Error::runtime("an edge needs two points"));
    }
    give(lua, &walk(&edges))
}

fn walk(edges: &[Edge]) -> Vec<Face> {
    // Each edge twice, once each way: tail, head, points, inset, id.
    let mut darts: Vec<(&str, &str, Vec<V3>, f32, &str)> = Vec::new();
    for edge in edges {
        let back: Vec<V3> = edge.points.iter().rev().copied().collect();
        darts.push((&edge.a, &edge.b, edge.points.clone(), edge.inset, &edge.id));
        darts.push((&edge.b, &edge.a, back, edge.inset, &edge.id));
    }
    let angle = |dart: usize| {
        let d = sub(flat(darts[dart].2[1]), flat(darts[dart].2[0]));
        d[1].atan2(d[0])
    };
    let mut out: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, dart) in darts.iter().enumerate() {
        out.entry(dart.0).or_default().push(i);
    }
    for list in out.values_mut() {
        list.sort_by(|&a, &b| angle(a).total_cmp(&angle(b)));
    }
    let mut seen = vec![false; darts.len()];
    let mut found = Vec::new();
    for start in 0..darts.len() {
        let mut face = Vec::new();
        let mut dart = start;
        while !seen[dart] {
            seen[dart] = true;
            face.push(dart);
            let ring = &out[darts[dart].1];
            let twin = ring.iter().position(|&x| x == dart ^ 1).unwrap_or(0);
            dart = ring[(twin + ring.len() - 1) % ring.len()];
        }
        // Segments around the face with their inset.
        let sides: Vec<(V2, V2, f32)> = face
            .iter()
            .flat_map(|&i| {
                let inset = darts[i].3;
                darts[i]
                    .2
                    .windows(2)
                    .map(move |w| (flat(w[0]), flat(w[1]), inset))
            })
            .collect();
        let raw: Vec<V2> = sides.iter().map(|s| s.0).collect();
        if raw.len() < 3 || area(&raw) <= 1. {
            continue;
        }
        let corners: Vec<V2> = (0..sides.len())
            .map(|i| {
                let (a, b, wa) = sides[(i + sides.len() - 1) % sides.len()];
                let (c, d, wb) = sides[i];
                let (u, v) = (unit(sub(b, a)), unit(sub(d, c)));
                let (p, q) = (add(b, scale(right(u), wa)), add(c, scale(right(v), wb)));
                let denom = cross(u, v);
                if denom.abs() < 0.05 {
                    q
                } else {
                    add(p, scale(u, cross(sub(q, p), v) / denom))
                }
            })
            .collect();
        let size = area(&corners);
        if size <= 1. || size > area(&raw) {
            continue;
        }
        let ids: BTreeSet<&str> = face.iter().map(|&i| darts[i].4).collect();
        let y = face.iter().map(|&i| darts[i].2[0][1]).sum::<f32>() / face.len() as f32;
        found.push(Face {
            corners,
            area_m2: size,
            y,
            ids: ids.into_iter().map(str::to_owned).collect(),
        });
    }
    found.sort_by(|a, b| b.area_m2.total_cmp(&a.area_m2));
    found
}
