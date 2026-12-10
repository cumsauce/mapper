//! Where an entity lies on the plan, for `ctx.near`: the world bounds of
//! every point its kind's data holds (`[x, z]` or `[x, y, z]` lists of
//! numbers, under its transform). Plugin kinds are plain data, so this reads
//! any of them; a list of two or three numbers that is not a point only
//! widens the bounds, so a reader may get an entity more, never one less.
//! The entities its kind's `links` fields name add their own positions.
use crate::{Entity, Project, geometry::transformed};
use serde_json::Value;

/// `[min x, min z, max x, max z]` in the world, or `None` without points.
/// `links` are the kind's fields naming other entities in `project`.
pub(crate) fn plan_bounds(e: &Entity, project: &Project, links: &[String]) -> Option<[f64; 4]> {
    // A plugin kind serializes only as part of its entity.
    let kind = serde_json::to_value(e).ok()?.get("kind")?.clone();
    let mut out: Option<[f64; 4]> = None;
    let mut grow = |q: [f32; 3]| {
        let (x, z) = (f64::from(q[0]), f64::from(q[2]));
        let b = out.get_or_insert([x, z, x, z]);
        *b = [b[0].min(x), b[1].min(z), b[2].max(x), b[3].max(z)];
    };
    let mut seen = false;
    walk(&kind, &mut |p| {
        seen = true;
        grow(transformed(p, &e.transform));
    });
    for other in linked(&kind, project, links) {
        seen = true;
        grow(other.transform.translation);
    }
    // An entity whose kind holds no points stands at its origin.
    if !seen {
        grow(transformed([0., 0., 0.], &e.transform));
    }
    out
}

/// The entities the `links` fields of a kind's data name.
pub(crate) fn linked<'p>(kind: &Value, project: &'p Project, links: &[String]) -> Vec<&'p Entity> {
    let mut out = Vec::new();
    for field in links {
        let ids: Vec<&str> = match kind.get(field) {
            Some(Value::String(id)) => vec![id],
            Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).collect(),
            _ => vec![],
        };
        out.extend(ids.into_iter().filter_map(|id| project.entities.get(id)));
    }
    out
}

/// The `links` of `kind`'s declaration.
pub(crate) fn links_of(kind: &str) -> Vec<String> {
    super::kind_doc(kind).map(|d| d.links).unwrap_or_default()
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
        let project = crate::Project::new("t");
        assert_eq!(
            super::plan_bounds(&e, &project, &[]),
            Some([0., 0., 10., 8.])
        );
    }

    #[test]
    fn linked_entities_widen_the_bounds() {
        let entity = |id: &str, kind: serde_json::Value, at: [f32; 3]| -> crate::Entity {
            serde_json::from_value(serde_json::json!({
                "id": id, "name": id, "revision": 0,
                "transform": {"translation": at, "rotation": [0,0,0], "scale": [1,1,1]},
                "kind": kind,
            }))
            .unwrap()
        };
        let mut project = crate::Project::new("t");
        for (id, at) in [("n1", [0., 0., 0.]), ("n2", [100., 0., 40.])] {
            project.entities.insert(
                id.into(),
                entity(id, serde_json::json!({"type": "node"}), at),
            );
        }
        let road = entity(
            "r",
            serde_json::json!({"type": "road", "from": "n1", "to": "n2", "via": [[50., 0., -10.]]}),
            [0.; 3],
        );
        let links = ["from".to_owned(), "to".to_owned()];
        assert_eq!(
            super::plan_bounds(&road, &project, &links),
            Some([0., -10., 100., 40.])
        );
    }
}
