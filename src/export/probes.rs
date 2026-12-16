//! Where a game should sample a map's indirect light and reflections: `<map>.probes.json`.
//!
//! Placement follows what people and cars travel on, from the map's exported lanes and walks, so
//! it needs no authoring and follows hills. Only positions are decided here; the light at them
//! depends on the game's sun and sky, so the game bakes it.
//!
//! - `cell` is the size of a cell of a lattice that starts at the origin (m, x y z).
//! - `columns` are `[i, k, j0, j1]`: cells `j0..=j1` upward in the column at `i` (x), `k` (z).
//! - `reflections` are points for reflection cubemaps, at about a driver's roof height.

use serde_json::{Value, json};
use std::collections::BTreeMap;

const CELL: [f32; 3] = [4.0, 3.0, 4.0];
/// How far to the side of a lane or walk the cells reach (m).
const SIDE: f32 = 14.0;
/// How far below and above the path they reach (m).
const BELOW: f32 = 3.0;
const ABOVE: f32 = 21.0;
/// Meters between reflection points along a lane, and their height over it.
const REFLECT_EVERY: f32 = 20.0;
const REFLECT_UP: f32 = 1.8;

fn point(v: &Value) -> Option<[f32; 3]> {
    let v = v.as_array()?;
    Some([
        v.first()?.as_f64()? as f32,
        v.get(1)?.as_f64()? as f32,
        v.get(2)?.as_f64()? as f32,
    ])
}

/// The placement for a map's `lanes.json` and `walks.json`, or `None` if it has neither.
pub fn placement(lanes: Option<&[u8]>, walks: Option<&[u8]>) -> Option<Vec<u8>> {
    let parse = |bytes: Option<&[u8]>| {
        bytes
            .and_then(|b| serde_json::from_slice::<Value>(b).ok())
            .unwrap_or(Value::Null)
    };
    let (lanes, walks) = (parse(lanes), parse(walks));
    let roads: Vec<Vec<[f32; 3]>> = lanes["lanes"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|lane| {
            lane["points"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(point)
                .collect()
        })
        .collect();
    let paths: Vec<Vec<[f32; 3]>> = walks["walks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|walk| Some(vec![point(&walk["a"])?, point(&walk["b"])?]))
        .collect();

    let mut columns: BTreeMap<(i32, i32), (i32, i32)> = BTreeMap::new();
    let mut mark = |p: [f32; 3]| {
        let cells = |v: f32, axis: usize| (v / CELL[axis]).floor() as i32;
        let (j0, j1) = (cells(p[1] - BELOW, 1), cells(p[1] + ABOVE, 1));
        for i in cells(p[0] - SIDE, 0)..=cells(p[0] + SIDE, 0) {
            for k in cells(p[2] - SIDE, 2)..=cells(p[2] + SIDE, 2) {
                let span = columns.entry((i, k)).or_insert((j0, j1));
                *span = (span.0.min(j0), span.1.max(j1));
            }
        }
    };
    let mut reflections: Vec<[f32; 3]> = Vec::new();
    // Reflection points by the square of side `REFLECT_EVERY` they are in, to keep them apart.
    let mut taken: BTreeMap<(i32, i32, i32), ()> = BTreeMap::new();
    for (line, road) in roads
        .iter()
        .map(|l| (l, true))
        .chain(paths.iter().map(|l| (l, false)))
    {
        for pair in line.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let length = a
                .iter()
                .zip(&b)
                .map(|(a, b)| (a - b) * (a - b))
                .sum::<f32>()
                .sqrt();
            let steps = (length / 2.0).ceil().max(1.0) as usize;
            for step in 0..=steps {
                let t = step as f32 / steps as f32;
                let p: [f32; 3] = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
                mark(p);
                let square = p.map(|v| (v / REFLECT_EVERY).floor() as i32);
                if road
                    && taken
                        .insert((square[0], square[1], square[2]), ())
                        .is_none()
                {
                    reflections
                        .push([p[0], p[1] + REFLECT_UP, p[2]].map(|v| (v * 100.0).round() / 100.0));
                }
            }
        }
    }
    if columns.is_empty() {
        return None;
    }
    let columns: Vec<[i32; 4]> = columns
        .into_iter()
        .map(|((i, k), (j0, j1))| [i, k, j0, j1])
        .collect();
    serde_json::to_vec(
        &json!({ "version": 1, "cell": CELL, "columns": columns, "reflections": reflections }),
    )
    .ok()
}

#[cfg(test)]
mod tests {
    #[test]
    fn follows_a_climbing_road() {
        let lanes = br#"{"lanes":[{"points":[[0,0,0],[100,30,0]]}]}"#;
        let out: serde_json::Value =
            serde_json::from_slice(&super::placement(Some(lanes), None).unwrap()).unwrap();
        let columns = out["columns"].as_array().unwrap();
        let top = |i: i64| {
            columns.iter().find(|c| c[0] == i && c[1] == 0).unwrap()[3]
                .as_i64()
                .unwrap()
        };
        assert!(top(24) > top(0) + 6);
        assert!(out["reflections"].as_array().unwrap().len() >= 5);
        assert!(super::placement(None, None).is_none());
    }
}
