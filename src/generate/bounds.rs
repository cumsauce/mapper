//! Where an entity lies on the plan, for `ctx.near`: the world bounds of
//! every point its kind's data holds (`[x, z]` or `[x, y, z]` lists of
//! numbers, under its transform). Plugin kinds are plain data, so this reads
//! any of them; a list of two or three numbers that is not a point only
//! widens the bounds, so a reader may get an entity more, never one less.
use crate::{Entity, geometry::transformed};
use serde_json::Value;

/// `[min x, min z, max x, max z]` in the world, or `None` without points.
pub(crate) fn plan_bounds(e: &Entity) -> Option<[f64; 4]> {
    // A plugin kind serializes only as part of its entity.
    let kind = serde_json::to_value(e).ok()?.get("kind")?.clone();
    let mut out: Option<[f64; 4]> = None;
    let mut add = |p: [f32; 3]| {
        let q = transformed(p, &e.transform);
        let (x, z) = (f64::from(q[0]), f64::from(q[2]));
        let b = out.get_or_insert([x, z, x, z]);
        *b = [b[0].min(x), b[1].min(z), b[2].max(x), b[3].max(z)];
    };
    walk(&kind, &mut add);
    let mut seen = false;
    walk(&kind, &mut |_| seen = true);
    // An entity whose kind holds no points stands at its origin.
    if !seen {
        add([0., 0., 0.]);
    }
    out
}

fn walk(value: &Value, add: &mut impl FnMut([f32; 3])) {
    match value {
        Value::Array(items) => {
            let numbers: Option<Vec<f32>> =
                items.iter().map(|v| v.as_f64().map(|x| x as f32)).collect();
            match numbers.as_deref() {
                Some(&[x, z]) => add([x, 0., z]),
                Some(&[x, y, z]) => add([x, y, z]),
                _ => items.iter().for_each(|v| walk(v, add)),
            }
        }
        Value::Object(map) => map.values().for_each(|v| walk(v, add)),
        _ => {}
    }
}

/// Whether two plan bounds meet.
pub(crate) fn meet(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_plugin_kind_has_the_bounds_of_its_points() {
        let e: crate::Entity = serde_json::from_value(serde_json::json!({
            "id": "a", "name": "a", "revision": 0,
            "transform": {"translation": [0,0,0], "rotation": [0,0,0], "scale": [1,1,1]},
            "kind": {"type": "building", "footprint": [[0, 0], [10, 0], [10, 8], [0, 8]]},
        }))
        .unwrap();
        assert_eq!(super::plan_bounds(&e), Some([0., 0., 10., 8.]));
    }
}
