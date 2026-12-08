//! A way over a terrain at a gentle grade: a least-cost path whose cost grows
//! with slope and turning, after Galin et al., "Procedural generation of
//! roads" (2010), favoring ground that already has a road.
use super::draw::*;
use crate::{EntityKind, Project};
use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap},
};

/// Steps to neighbours, in order round the compass.
const MOVES: [[i32; 2]; 16] = [
    [1, 0],
    [2, 1],
    [1, 1],
    [1, 2],
    [0, 1],
    [-1, 2],
    [-1, 1],
    [-2, 1],
    [-1, 0],
    [-2, -1],
    [-1, -1],
    [-1, -2],
    [0, -1],
    [1, -2],
    [1, -1],
    [2, -1],
];
const NONE: usize = MOVES.len();

fn simplify(points: &[V3], tolerance: f32, out: &mut Vec<V3>) {
    let (a, b) = (points[0], points[points.len() - 1]);
    let (p, q) = ([a[0], a[2]], [b[0], b[2]]);
    let line = unit(sub(q, p));
    let worst = (1..points.len().saturating_sub(1))
        .map(|i| (cross(line, sub([points[i][0], points[i][2]], p)).abs(), i))
        .max_by(|a, b| a.0.total_cmp(&b.0));
    match worst {
        Some((far, i)) if far > tolerance => {
            simplify(&points[..=i], tolerance, out);
            simplify(&points[i..], tolerance, out);
        }
        _ => out.push(b),
    }
}

/// The control points of a road from `from` to `to`.
pub fn find(
    project: &Project,
    terrain: &str,
    from: V2,
    to: V2,
    max_grade: f32,
    water: Option<f32>,
) -> Result<Vec<V3>, String> {
    let entity = project
        .entities
        .get(terrain)
        .ok_or_else(|| format!("no entity `{terrain}`"))?;
    let EntityKind::Terrain {
        width,
        depth,
        spacing,
        heights,
        ..
    } = &entity.kind
    else {
        return Err(format!("`{terrain}` is not a terrain"));
    };
    let t = &entity.transform;
    if !(0.01..=0.5).contains(&max_grade) {
        return Err("max_grade is 0.01 to 0.5".into());
    }
    let span = [
        (*width - 1) as f32 * spacing * t.scale[0],
        (*depth - 1) as f32 * spacing * t.scale[2],
    ];
    let cell = (spacing * t.scale[0]).max(5.);
    let size = span.map(|s| (s / cell).floor() as i32 + 1);
    let height = |p: V2| -> f32 {
        let (w, d) = (*width as usize, *depth as usize);
        let x = ((p[0] - t.translation[0]) / (spacing * t.scale[0])).clamp(0., (w - 1) as f32);
        let z = ((p[1] - t.translation[2]) / (spacing * t.scale[2])).clamp(0., (d - 1) as f32);
        let (i, k) = ((x as usize).min(w - 2), (z as usize).min(d - 2));
        let (fx, fz) = (x - i as f32, z - k as f32);
        let h = |i: usize, k: usize| heights[k * w + i];
        let near = h(i, k) + (h(i + 1, k) - h(i, k)) * fx;
        let far = h(i, k + 1) + (h(i + 1, k + 1) - h(i, k + 1)) * fx;
        t.translation[1] + (near + (far - near) * fz) * t.scale[1]
    };
    let place = |c: [i32; 2]| {
        [
            t.translation[0] + c[0] as f32 * cell,
            t.translation[2] + c[1] as f32 * cell,
        ]
    };
    let cell_of = |p: V2| -> Result<[i32; 2], String> {
        let c = [
            ((p[0] - t.translation[0]) / cell).round() as i32,
            ((p[1] - t.translation[2]) / cell).round() as i32,
        ];
        ((0..size[0]).contains(&c[0]) && (0..size[1]).contains(&c[1]))
            .then_some(c)
            .ok_or_else(|| format!("({:.0}, {:.0}) is off the terrain", p[0], p[1]))
    };
    let (start, goal) = (cell_of(from)?, cell_of(to)?);
    let roads = super::road::Network::new(project);
    let built: std::collections::HashSet<[i32; 2]> = roads
        .roads
        .iter()
        .flat_map(|r| &r.axis.stations)
        .filter_map(|x| cell_of(x.p).ok())
        .collect();
    type State = ([i32; 2], usize);
    let mut best: HashMap<State, (f32, State)> = HashMap::new();
    let origin: State = (start, NONE);
    best.insert(origin, (0., origin));
    // Costs are kept as millimeters so the queue can order them.
    let mut queue = BinaryHeap::new();
    queue.push(Reverse((0_u64, 0_u64, start, NONE)));
    let mut end = None;
    while let Some(Reverse((_, spent, here, heading))) = queue.pop() {
        if here == goal {
            end = Some((here, heading));
            break;
        }
        let cost = best[&(here, heading)].0;
        if spent > (cost * 1000.) as u64 {
            continue;
        }
        for (next_heading, step) in MOVES.iter().enumerate() {
            // Turns of at most 60 degrees.
            let turn = if heading == NONE {
                0
            } else {
                let d = heading.abs_diff(next_heading);
                d.min(MOVES.len() - d)
            };
            if turn > 2 {
                continue;
            }
            let next = [here[0] + step[0], here[1] + step[1]];
            if !(0..size[0]).contains(&next[0]) || !(0..size[1]).contains(&next[1]) {
                continue;
            }
            let (a, b) = (place(here), place(next));
            let run = length(sub(b, a));
            let middle = scale(add(a, b), 0.5);
            let (ha, hm, hb) = (height(a), height(middle), height(b));
            let grade = ((hm - ha).abs().max((hb - hm).abs())) / (run / 2.);
            if grade > max_grade || water.is_some_and(|w| hm < w || hb < w) {
                continue;
            }
            let slope = grade / max_grade;
            let reuse = if built.contains(&next) { 0.5 } else { 1. };
            let total =
                cost + run * (1. + 3. * slope * slope) * reuse + (turn * turn) as f32 * cell;
            let state = (next, next_heading);
            if best.get(&state).is_none_or(|known| total < known.0) {
                best.insert(state, (total, (here, heading)));
                let left = length(sub(place(goal), b)) * 0.5;
                queue.push(Reverse((
                    ((total + left) * 1000.) as u64,
                    (total * 1000.) as u64,
                    next,
                    next_heading,
                )));
            }
        }
    }
    let mut state = end.ok_or("no way there within that grade; raise max_grade or move an end")?;
    let mut path = Vec::new();
    loop {
        let p = place(state.0);
        path.push(at(p, height(p)));
        if state == origin {
            break;
        }
        state = best[&state].1;
    }
    path.reverse();
    let first = path[0];
    let mut points = vec![first];
    simplify(&path, cell * 1.2, &mut points);
    let last = points.len() - 1;
    points[0] = at(from, height(from));
    points[last] = at(to, height(to));
    // Ease the heights so no leg is steeper than allowed.
    for pass in 0..8 {
        let order: Vec<usize> = if pass % 2 == 0 {
            (1..last).collect()
        } else {
            (1..last).rev().collect()
        };
        for i in order {
            let limit = |j: usize| {
                let run = length(sub(
                    [points[i][0], points[i][2]],
                    [points[j][0], points[j][2]],
                ));
                [
                    points[j][1] - run * max_grade,
                    points[j][1] + run * max_grade,
                ]
            };
            let (a, b) = (limit(i - 1), limit(i + 1));
            let (low, high) = (a[0].max(b[0]), a[1].min(b[1]));
            points[i][1] = if low <= high {
                points[i][1].clamp(low, high)
            } else {
                (low + high) / 2.
            };
        }
    }
    Ok(points)
}
