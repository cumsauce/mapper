//! `terrain.contour`: where a terrain lies below a height, as plan rings
//! (marching squares over its heightfield, each cell's low part joined with
//! its neighbours'), for shores, lakes and flood plains.
use super::rings::{rings, section};
use crate::script::State;
use crate::{EntityKind, Project};
use manifold_csg::{CrossSection, FillRule};
use mlua::{Scope, Table};

pub(crate) const LUAU: &[crate::api::Luau] = &[crate::api::luau(
    "terrain.contour",
    "(terrain: string, level: number, area: {Ring}?) -> {Ring}",
    "Where a terrain lies below `level`, as rings (within `area` if given): outer rings counter-clockwise, holes clockwise.",
)];

/// The plan rings where terrain `id` lies below `level`, within `area`.
pub(crate) fn contour(
    project: &Project,
    id: &str,
    level: f32,
    area: Option<&[Vec<[f32; 2]>]>,
) -> Result<Vec<Vec<[f32; 2]>>, String> {
    let entity = project
        .entities
        .get(id)
        .ok_or_else(|| format!("no entity `{id}`"))?;
    let EntityKind::Terrain {
        width,
        depth,
        spacing,
        heights,
        ..
    } = &entity.kind
    else {
        return Err(format!("`{id}` is not a terrain"));
    };
    let t = &entity.transform;
    if t.rotation != [0.; 3] {
        return Err(format!(
            "`{id}` is turned; contours need an unturned terrain"
        ));
    }
    let (w, d) = (*width as usize, *depth as usize);
    if w < 2 || d < 2 {
        return Ok(Vec::new());
    }
    let step = [spacing * t.scale[0], spacing * t.scale[2]];
    let at = |i: usize, k: usize| {
        [
            t.translation[0] + i as f32 * step[0],
            t.translation[2] + k as f32 * step[1],
        ]
    };
    let below = |i: usize, k: usize| {
        t.translation[1] + heights.get(k * w + i).copied().unwrap_or(0.) * t.scale[1] - level
    };
    // Only the cells under the area's bounds.
    let (mut i0, mut i1, mut k0, mut k1) = (0, w - 1, 0, d - 1);
    if let Some(area) = area {
        let points = area.iter().flatten();
        let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
        for p in points {
            lo = [lo[0].min(p[0]), lo[1].min(p[1])];
            hi = [hi[0].max(p[0]), hi[1].max(p[1])];
        }
        if lo[0] > hi[0] {
            return Ok(Vec::new());
        }
        let cell =
            |v: f32, o: f32, s: f32, n: usize| (((v - o) / s).floor().max(0.) as usize).min(n - 1);
        i0 = cell(lo[0], t.translation[0], step[0], w);
        i1 = cell(hi[0], t.translation[0], step[0], w) + 1;
        k0 = cell(lo[1], t.translation[2], step[1], d);
        k1 = cell(hi[1], t.translation[2], step[1], d) + 1;
        i1 = i1.min(w - 1);
        k1 = k1.min(d - 1);
    }
    let mut cells: Vec<Vec<[f64; 2]>> = Vec::new();
    for k in k0..k1 {
        for i in i0..i1 {
            let corners = [(i, k), (i + 1, k), (i + 1, k + 1), (i, k + 1)];
            let values = corners.map(|(i, k)| below(i, k));
            if values.iter().all(|v| *v >= 0.) {
                continue;
            }
            let mut poly = Vec::new();
            for c in 0..4 {
                let (a, b) = (values[c], values[(c + 1) % 4]);
                let (pa, pb) = (
                    at(corners[c].0, corners[c].1),
                    at(corners[(c + 1) % 4].0, corners[(c + 1) % 4].1),
                );
                if a < 0. {
                    poly.push([pa[0] as f64, pa[1] as f64]);
                }
                if (a < 0.) != (b < 0.) {
                    let f = a / (a - b);
                    poly.push([
                        (pa[0] + (pb[0] - pa[0]) * f) as f64,
                        (pa[1] + (pb[1] - pa[1]) * f) as f64,
                    ]);
                }
            }
            if poly.len() >= 3 {
                cells.push(poly);
            }
        }
    }
    if cells.is_empty() {
        return Ok(Vec::new());
    }
    let mut low = CrossSection::from_polygons_with_fill_rule(&cells, FillRule::NonZero);
    if let Some(area) = area {
        low = low.intersection(&section(area));
    }
    Ok(rings(&low))
}

/// Sets `terrain.contour` on the script sandbox's `terrain` table.
pub(crate) fn add<'scope, 'env, 'p>(
    scope: &'scope Scope<'scope, 'env>,
    state: &'env State<'p>,
    terrain: &Table,
) -> mlua::Result<()> {
    terrain.set(
        "contour",
        scope.create_function(
            |_, (id, level, area): (String, f32, Option<Vec<Vec<[f32; 2]>>>)| {
                let state = state.borrow();
                contour(state.0, &id, level, area.as_deref()).map_err(mlua::Error::runtime)
            },
        )?,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Editor, Project};
    use serde_json::json;

    /// A 21 x 21 terrain on 2 m, a bowl whose floor is 10 m under its rim.
    fn bowl() -> Project {
        let mut heights = Vec::new();
        for k in 0..21 {
            for i in 0..21 {
                let (x, z) = (i as f32 * 2. - 20., k as f32 * 2. - 20.);
                heights.push(((x * x + z * z).sqrt() - 10.).min(10.));
            }
        }
        let mut editor = Editor::new(Project::new("c")).unwrap();
        let command = serde_json::from_value(json!({"command": "put", "entity": {
            "id": "land", "name": "land", "revision": 0,
            "transform": {"translation": [-20, 0, -20], "rotation": [0, 0, 0], "scale": [1, 1, 1]},
            "kind": {"type": "terrain", "width": 21, "depth": 21, "spacing": 2, "heights": heights}}}))
        .unwrap();
        editor.apply(vec![command]).unwrap();
        editor.project
    }

    #[test]
    fn a_bowl_under_its_rim_level_is_a_round_ring() {
        let project = bowl();
        let found = contour(&project, "land", 0., None).unwrap();
        assert_eq!(found.len(), 1, "{found:?}");
        for p in &found[0] {
            let r = (p[0] * p[0] + p[1] * p[1]).sqrt();
            assert!((r - 10.).abs() < 0.6, "{p:?} is {r} m out");
        }
        let n = found[0].len();
        let area: f32 = (0..n)
            .map(|i| {
                found[0][i][0] * found[0][(i + 1) % n][1]
                    - found[0][(i + 1) % n][0] * found[0][i][1]
            })
            .sum::<f32>()
            / 2.;
        assert!(area > 0., "outer rings run counter-clockwise");
    }

    #[test]
    fn an_area_clips_the_contour() {
        let project = bowl();
        let area = vec![vec![[0., -20.], [20., -20.], [20., 20.], [0., 20.]]];
        let found = contour(&project, "land", 0., Some(&area)).unwrap();
        assert_eq!(found.len(), 1);
        assert!(found[0].iter().all(|p| p[0] >= -1e-3), "{found:?}");
        assert!(contour(&project, "land", -20., None).unwrap().is_empty());
        assert!(contour(&project, "nope", 0., None).is_err());
    }
}
