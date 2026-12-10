//! Booleans and offsets of plan regions bounded by rings: union, difference
//! and intersection of two sets of rings, growing or shrinking a set by a
//! distance (Clipper2, through Manifold's cross sections), and triangles
//! filling a ring with holes. Each ring given
//! fills its inside whichever way it is wound, and overlapping rings merge.
//! Results come back as outer rings wound counter-clockwise (positive
//! `geo.area`) and holes wound clockwise.
use manifold_csg::{CrossSection, FillRule, JoinType, OpType, triangulate_polygons};
use mlua::{Lua, Table};

pub(crate) const LUAU: &[crate::api::Luau] = &[
    crate::api::luau(
        "geo.boolean",
        "(a: {Ring}, b: {Ring}, op: \"union\" | \"difference\" | \"intersection\") -> {Ring}",
        "The union, difference (a less b) or intersection of two sets of rings: outer rings counter-clockwise, holes clockwise.",
    ),
    crate::api::luau(
        "geo.offset",
        "(rings: {Ring}, by: number, join: (\"round\" | \"miter\" | \"square\")?) -> {Ring}",
        "Rings grown by `by` meters (shrunk when negative), corners round unless `join` says: outer rings counter-clockwise, holes clockwise.",
    ),
    crate::api::luau(
        "geo.fill",
        "(ring: Ring, holes: {Ring}?) -> {{number}}",
        "Triangles filling a ring less its holes, as one-based indices into the ring's corners followed by each hole's.",
    ),
];

/// Corners of a round join per full turn.
const ROUND: i32 = 64;

pub(crate) fn section(rings: &[Vec<[f32; 2]>]) -> CrossSection {
    let polygons: Vec<Vec<[f64; 2]>> = rings
        .iter()
        .filter(|r| r.len() >= 3)
        .map(|r| r.iter().map(|p| [p[0] as f64, p[1] as f64]).collect())
        .collect();
    if polygons.is_empty() {
        return CrossSection::empty();
    }
    CrossSection::from_polygons_with_fill_rule(&polygons, FillRule::NonZero)
}

pub(crate) fn rings(section: &CrossSection) -> Vec<Vec<[f32; 2]>> {
    section
        .to_polygons()
        .into_iter()
        .filter(|r| r.len() >= 3)
        .map(|r| r.into_iter().map(|p| [p[0] as f32, p[1] as f32]).collect())
        .collect()
}

pub(crate) fn boolean(
    a: &[Vec<[f32; 2]>],
    b: &[Vec<[f32; 2]>],
    op: &str,
) -> Result<Vec<Vec<[f32; 2]>>, String> {
    let op = match op {
        "union" => OpType::Add,
        "difference" => OpType::Subtract,
        "intersection" => OpType::Intersect,
        other => {
            return Err(format!(
                "no boolean `{other}`: union, difference or intersection"
            ));
        }
    };
    Ok(rings(&section(a).boolean(&section(b), op)))
}

pub(crate) fn offset(
    rings_: &[Vec<[f32; 2]>],
    by: f32,
    join: Option<&str>,
) -> Result<Vec<Vec<[f32; 2]>>, String> {
    let join = match join.unwrap_or("round") {
        "round" => JoinType::Round,
        "miter" => JoinType::Miter,
        "square" => JoinType::Square,
        other => return Err(format!("no join `{other}`: round, miter or square")),
    };
    let grown = section(rings_).offset(by as f64, join, 2.0, ROUND);
    Ok(rings(&grown))
}

fn signed(ring: &[[f32; 2]]) -> f32 {
    let n = ring.len();
    (0..n)
        .map(|i| ring[i][0] * ring[(i + 1) % n][1] - ring[(i + 1) % n][0] * ring[i][1])
        .sum::<f32>()
}

/// Triangles filling `ring` less `holes`: indices (from 0) into the ring's
/// corners followed by each hole's, in the order given.
pub(crate) fn fill(ring: &[[f32; 2]], holes: &[Vec<[f32; 2]>]) -> Result<Vec<[usize; 3]>, String> {
    if ring.len() < 3 {
        return Err("fill needs a ring of at least three corners".into());
    }
    // The outline counter-clockwise and the holes clockwise; `given` maps
    // each corner handed on back to its index as given.
    let mut polygons = Vec::new();
    let mut given = Vec::new();
    let mut offset = 0;
    for (k, r) in std::iter::once(ring)
        .chain(holes.iter().map(|h| h.as_slice()))
        .enumerate()
    {
        if r.len() >= 3 {
            let flip = (signed(r) > 0.) != (k == 0);
            let order: Vec<usize> = if flip {
                (0..r.len()).rev().collect()
            } else {
                (0..r.len()).collect()
            };
            polygons.push(
                order
                    .iter()
                    .map(|&i| [r[i][0] as f64, r[i][1] as f64])
                    .collect::<Vec<_>>(),
            );
            given.extend(order.iter().map(|&i| offset + i));
        }
        offset += r.len();
    }
    let found = triangulate_polygons(&polygons, 1e-9).unwrap_or_default();
    Ok(found
        .into_iter()
        .map(|t| t.map(|i| given[i as usize]))
        .collect())
}

pub(crate) fn add(lua: &Lua, geo: &Table) -> mlua::Result<()> {
    geo.set(
        "fill",
        lua.create_function(
            |_, (ring, holes): (Vec<[f32; 2]>, Option<Vec<Vec<[f32; 2]>>>)| {
                let found =
                    fill(&ring, &holes.unwrap_or_default()).map_err(mlua::Error::runtime)?;
                Ok(found
                    .into_iter()
                    .map(|t| t.map(|i| i + 1).to_vec())
                    .collect::<Vec<Vec<usize>>>())
            },
        )?,
    )?;
    geo.set(
        "boolean",
        lua.create_function(
            |_, (a, b, op): (Vec<Vec<[f32; 2]>>, Vec<Vec<[f32; 2]>>, String)| {
                boolean(&a, &b, &op).map_err(mlua::Error::runtime)
            },
        )?,
    )?;
    geo.set(
        "offset",
        lua.create_function(
            |_, (rings_, by, join): (Vec<Vec<[f32; 2]>>, f32, Option<String>)| {
                offset(&rings_, by, join.as_deref()).map_err(mlua::Error::runtime)
            },
        )?,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(ring: &[[f32; 2]]) -> f32 {
        let n = ring.len();
        (0..n)
            .map(|i| ring[i][0] * ring[(i + 1) % n][1] - ring[(i + 1) % n][0] * ring[i][1])
            .sum::<f32>()
            / 2.
    }

    fn square(x0: f32, z0: f32, x1: f32, z1: f32) -> Vec<[f32; 2]> {
        // Clockwise, to show winding does not matter.
        vec![[x0, z0], [x0, z1], [x1, z1], [x1, z0]]
    }

    #[test]
    fn a_difference_leaves_what_the_second_does_not_cover() {
        let out = boolean(
            &[square(0., 0., 10., 10.)],
            &[square(5., -1., 11., 11.)],
            "difference",
        )
        .unwrap();
        assert_eq!(out.len(), 1);
        assert!((area(&out[0]) - 50.).abs() < 1e-3, "{out:?}");
    }

    #[test]
    fn a_ring_cut_out_of_the_middle_is_a_clockwise_hole() {
        let out = boolean(
            &[square(0., 0., 10., 10.)],
            &[square(4., 4., 6., 6.)],
            "difference",
        )
        .unwrap();
        let mut areas: Vec<f32> = out.iter().map(|r| area(r)).collect();
        areas.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(areas.len(), 2);
        assert!((areas[0] + 4.).abs() < 1e-3 && (areas[1] - 100.).abs() < 1e-3);
    }

    #[test]
    fn union_and_intersection_of_overlapping_squares() {
        let (a, b) = ([square(0., 0., 2., 2.)], [square(1., 1., 3., 3.)]);
        let u = boolean(&a, &b, "union").unwrap();
        let i = boolean(&a, &b, "intersection").unwrap();
        assert!((area(&u[0]) - 7.).abs() < 1e-3);
        assert!((area(&i[0]) - 1.).abs() < 1e-3);
        assert!(boolean(&a, &b, "xor").is_err());
    }

    #[test]
    fn a_fill_leaves_the_hole_empty() {
        let outer = square(0., 0., 10., 10.);
        let hole = vec![[4., 4.], [6., 4.], [6., 6.], [4., 6.]];
        let all: Vec<[f32; 2]> = outer.iter().chain(hole.iter()).copied().collect();
        let tris = fill(&outer, &[hole]).unwrap();
        let covered: f32 = tris
            .iter()
            .map(|t| signed(&[all[t[0]], all[t[1]], all[t[2]]]).abs() / 2.)
            .sum();
        assert!((covered - 96.).abs() < 1e-3, "{covered}");
        for t in &tris {
            let c = [0, 1].map(|a| (all[t[0]][a] + all[t[1]][a] + all[t[2]][a]) / 3.);
            assert!(!(c[0] > 4. && c[0] < 6. && c[1] > 4. && c[1] < 6.), "{t:?}");
        }
    }

    #[test]
    fn an_offset_keeps_its_distance_round_the_corners() {
        let out = offset(&[square(0., 0., 10., 10.)], 2., None).unwrap();
        assert_eq!(out.len(), 1);
        for p in &out[0] {
            // Every point is 2 m from the square.
            let dx = (p[0] - p[0].clamp(0., 10.)).abs();
            let dz = (p[1] - p[1].clamp(0., 10.)).abs();
            assert!(((dx * dx + dz * dz).sqrt() - 2.).abs() < 0.02, "{p:?}");
        }
        let shrunk = offset(&[square(0., 0., 10., 10.)], -2., Some("miter")).unwrap();
        assert!((area(&shrunk[0]) - 36.).abs() < 1e-2);
    }
}
