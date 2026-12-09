//! Drawing roads into the network, shaping terrain to them and finding the
//! city blocks they enclose.
use super::{Furniture, RoadProfile, draw::*, road};
use crate::{Entity, EntityKind, Project};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// Roads this far apart in height cross without meeting.
const CLEAR: f32 = 3.;

/// A road to add, by the points it should pass.
pub struct Drawn<'a> {
    pub id: &'a str,
    pub points: &'a [V3],
    pub profile: RoadProfile,
    pub radius: f32,
    pub spiral: f32,
    pub furniture: &'a [Furniture],
    /// Join what lies this close.
    pub snap: f32,
    /// Take the points' heights from the terrain.
    pub drape: bool,
    /// Steepest rise over run between points.
    pub max_grade: Option<f32>,
}

fn flat(p: V3) -> V2 {
    [p[0], p[2]]
}

/// A road's control points: its nodes and the PIs between them.
fn path(project: &Project, entity: &Entity) -> Option<Vec<V3>> {
    let EntityKind::Road { from, to, via, .. } = &entity.kind else {
        return None;
    };
    let node = |id: &str| Some(project.entities.get(id)?.transform.translation);
    let mut points = vec![node(from)?];
    points.extend(via.iter().copied());
    points.push(node(to)?);
    Some(points)
}

/// Where `p` falls nearest on a path: distance, segment plus fraction and
/// the point there.
fn nearest(path: &[V3], p: V2) -> (f32, f32, V3) {
    let mut best = (f32::INFINITY, 0., path[0]);
    for (i, w) in path.windows(2).enumerate() {
        let (a, b) = (flat(w[0]), flat(w[1]));
        let ab = sub(b, a);
        let t = (dot(sub(p, a), ab) / dot(ab, ab).max(1e-9)).clamp(0., 1.);
        let q: V3 = std::array::from_fn(|k| w[0][k] + (w[1][k] - w[0][k]) * t);
        let d = length(sub(p, flat(q)));
        if d < best.0 {
            best = (d, i as f32 + t, q);
        }
    }
    best
}

fn unused(project: &Project, base: &str) -> String {
    (1..)
        .map(|n| format!("{base}-{n}"))
        .find(|id| !project.entities.contains_key(id))
        .unwrap()
}

fn node_near(project: &Project, p: V3, snap: f32) -> Option<String> {
    project
        .entities
        .values()
        .filter(|e| matches!(e.kind, EntityKind::RoadNode { .. }))
        .map(|e| {
            let at = e.transform.translation;
            (length(sub(flat(at), flat(p))), (at[1] - p[1]).abs(), e)
        })
        .filter(|(d, height, _)| *d <= snap && *height < CLEAR)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, _, e)| e.id.clone())
}

fn add_node(project: &mut Project, base: &str, p: V3, touched: &mut BTreeSet<String>) -> String {
    let id = unused(project, &format!("{base}-node"));
    let mut node = Entity::new(
        id.clone(),
        "Intersection",
        EntityKind::RoadNode {
            corner_radius: None,
            control: Default::default(),
            island_radius: None,
        },
    );
    node.transform.translation = p;
    project.entities.insert(id.clone(), node);
    touched.insert(id.clone());
    id
}

/// Cuts any road running through the node at `id` into two there.
fn split(project: &mut Project, id: &str, snap: f32, touched: &mut BTreeSet<String>) {
    let at = project.entities[id].transform.translation;
    let through: Vec<(Entity, Vec<V3>, f32)> = project
        .entities
        .values()
        .filter_map(|e| {
            let points = path(project, e)?;
            let EntityKind::Road { from, to, .. } = &e.kind else {
                return None;
            };
            let (d, t, q) = nearest(&points, flat(at));
            let ends = [points[0], points[points.len() - 1]]
                .iter()
                .any(|end| length(sub(flat(*end), flat(q))) <= snap);
            (from != id && to != id && d <= snap && !ends && (q[1] - at[1]).abs() < CLEAR)
                .then(|| (e.clone(), points, t))
        })
        .collect();
    for (road, points, t) in through {
        let cut = t.floor() as usize;
        let keep = |p: &&V3| length(sub(flat(**p), flat(at))) > snap;
        let before: Vec<V3> = points[1..=cut].iter().filter(keep).copied().collect();
        let after: Vec<V3> = points[cut + 1..points.len() - 1]
            .iter()
            .filter(keep)
            .copied()
            .collect();
        let mut first = road.clone();
        let mut second = road.clone();
        second.id = unused(project, &road.id);
        if let EntityKind::Road { to, via, .. } = &mut first.kind {
            *to = id.to_owned();
            *via = before;
        }
        if let EntityKind::Road { from, via, .. } = &mut second.kind {
            *from = id.to_owned();
            *via = after;
        }
        for entity in [first, second] {
            touched.insert(entity.id.clone());
            project.entities.insert(entity.id.clone(), entity);
        }
    }
}

/// Where segments `a` and `b` cross, as fractions along each.
fn crossing(a: [V2; 2], b: [V2; 2]) -> Option<[f32; 2]> {
    let (r, s) = (sub(a[1], a[0]), sub(b[1], b[0]));
    let denom = cross(r, s);
    if denom.abs() < 1e-6 {
        return None;
    }
    let q = sub(b[0], a[0]);
    let (t, u) = (cross(q, s) / denom, cross(q, r) / denom);
    ((0. ..=1.).contains(&t) && (0. ..=1.).contains(&u)).then_some([t, u])
}

/// Moves heights until no step is steeper than `limit`, sharing each excess
/// between its two ends so cut balances fill.
fn ease(points: &mut [V3], limit: f32, fixed: [bool; 2]) {
    let last = points.len() - 1;
    let held = |i: usize| (i == 0 && fixed[0]) || (i == last && fixed[1]);
    for _ in 0..2000 {
        let mut moved = false;
        for i in 0..last {
            let rise = points[i + 1][1] - points[i][1];
            let run = length(sub(flat(points[i + 1]), flat(points[i])));
            let excess = rise.abs() - limit * run;
            if excess <= 0.01 || (held(i) && held(i + 1)) {
                continue;
            }
            let share = match (held(i), held(i + 1)) {
                (true, _) => 0.,
                (_, true) => 1.,
                _ => 0.5,
            };
            points[i][1] += excess * share * rise.signum();
            points[i + 1][1] -= excess * (1. - share) * rise.signum();
            moved = true;
        }
        if !moved {
            break;
        }
    }
}

/// Adds a road through the points, meeting the roads and intersections it
/// crosses or ends on. Returns the IDs of the entities it made or changed.
pub fn draw_road(project: &mut Project, road: Drawn) -> Result<BTreeSet<String>, String> {
    if road.points.len() < 2 {
        return Err("a road needs at least two points".into());
    }
    if project.entities.contains_key(road.id)
        || project.entities.contains_key(&format!("{}-1", road.id))
    {
        return Err(format!("`{}` is already in use", road.id));
    }
    let mut points = road.points.to_vec();
    if road.drape {
        for p in &mut points {
            p[1] = road::ground(project, flat(*p)).unwrap_or(p[1]);
        }
    }
    if let Some(limit) = road.max_grade {
        // Ends already meeting something keep its height.
        let held = |p: V3| {
            node_near(project, p, road.snap.max(0.1)).is_some()
                || project
                    .entities
                    .values()
                    .filter_map(|e| path(project, e))
                    .any(|other| nearest(&other, flat(p)).0 <= road.snap.max(0.1))
        };
        let fixed = [held(points[0]), held(points[points.len() - 1])];
        ease(&mut points, limit * 0.95, fixed);
    }
    let snap = road.snap.max(0.1);
    // Stops along the new road: segment plus fraction, and the point.
    let mut stops: Vec<(f32, V3)> = Vec::new();
    for end in [0, points.len() - 1] {
        let mut p = points[end];
        let onto = project
            .entities
            .values()
            .filter_map(|e| path(project, e))
            .map(|other| nearest(&other, flat(p)))
            .filter(|(d, _, q)| *d <= snap && (q[1] - p[1]).abs() < CLEAR)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some(id) = node_near(project, p, snap) {
            p = project.entities[&id].transform.translation;
        } else if let Some((_, _, q)) = onto {
            p = q;
        }
        points[end] = p;
        stops.push((end as f32, p));
    }
    for entity in project.entities.values() {
        let Some(other) = path(project, entity) else {
            continue;
        };
        for (i, w) in points.windows(2).enumerate() {
            for o in other.windows(2) {
                let Some([t, u]) = crossing([flat(w[0]), flat(w[1])], [flat(o[0]), flat(o[1])])
                else {
                    continue;
                };
                let mine = w[0][1] + (w[1][1] - w[0][1]) * t;
                let theirs = o[0][1] + (o[1][1] - o[0][1]) * u;
                if (mine - theirs).abs() >= CLEAR {
                    continue;
                }
                let p = std::array::from_fn(|k| o[0][k] + (o[1][k] - o[0][k]) * u);
                stops.push((i as f32 + t, p));
            }
        }
    }
    // Existing intersections the new road runs over.
    for entity in project.entities.values() {
        if matches!(entity.kind, EntityKind::RoadNode { .. }) {
            let p = entity.transform.translation;
            let (d, t, q) = nearest(&points, flat(p));
            if d <= snap && (q[1] - p[1]).abs() < CLEAR {
                stops.push((t, p));
            }
        }
    }
    stops.sort_by(|a, b| a.0.total_cmp(&b.0));
    let ends = [stops[0], stops[stops.len() - 1]];
    stops.retain(|(_, p)| {
        ends.iter()
            .all(|(_, end)| p == end || length(sub(flat(*p), flat(*end))) > snap)
    });
    stops.dedup_by(|b, a| length(sub(flat(a.1), flat(b.1))) <= snap);
    let mut touched = BTreeSet::new();
    let ids: Vec<String> = stops
        .iter()
        .map(|&(_, p)| {
            let id = node_near(project, p, snap)
                .unwrap_or_else(|| add_node(project, road.id, p, &mut touched));
            split(project, &id, snap, &mut touched);
            id
        })
        .collect();
    for (n, pair) in stops.windows(2).enumerate() {
        if ids[n] == ids[n + 1] {
            continue;
        }
        let (from, to) = (pair[0].0, pair[1].0);
        let via: Vec<V3> = points
            .iter()
            .enumerate()
            .filter(|(i, p)| {
                let i = *i as f32;
                i > from
                    && i < to
                    && [pair[0].1, pair[1].1]
                        .iter()
                        .all(|end| length(sub(flat(**p), flat(*end))) > snap)
            })
            .map(|(_, p)| *p)
            .collect();
        let id = unused(project, road.id);
        let entity = Entity::new(
            id.clone(),
            "Road",
            EntityKind::Road {
                from: ids[n].clone(),
                to: ids[n + 1].clone(),
                via,
                profile: road.profile.clone(),
                radius: road.radius,
                spiral: road.spiral,
                furniture: road.furniture.to_vec(),
                merge: None,
            },
        );
        project.entities.insert(id.clone(), entity);
        touched.insert(id);
    }
    Ok(touched)
}

/// Levels a terrain under the roads and eases it back over `margin` meters.
/// Roads well above the ground are bridges and leave it alone.
pub fn conform(project: &mut Project, terrain: &str, margin: f32) -> Result<(), String> {
    let network = road::Network::new(project);
    // Corridor pieces: ends, half width.
    let mut pieces: Vec<(V3, V3, f32)> = Vec::new();
    for r in &network.roads {
        let half = r.profile.width() / 2. + r.profile.sidewalk + 0.5;
        for w in r.axis.stations.windows(2) {
            pieces.push((at(w[0].p, w[0].y), at(w[1].p, w[1].y), half));
        }
        // A ramp's far end is not a node; its lane runs on beside the road.
        for (id, setback) in [r.from, r.to].into_iter().zip(r.setback) {
            let Some(node) = network.nodes.get(id) else {
                continue;
            };
            let p = at(node.p, node.y);
            let reach = (setback + r.profile.sidewalk).max(node.reach());
            pieces.push((p, p, half.max(reach)));
        }
        for slip in [r.slip, r.branch].into_iter().flatten() {
            let host = &network.roads[slip.host];
            let [first, last] = slip.span();
            let out = slip.side * (host.profile.width() + r.profile.width()) / 2.;
            let points: Vec<V3> = host
                .axis
                .span(first.max(0.), last.min(host.axis.length))
                .iter()
                .map(|x| at(add(x.p, scale(right(x.d), out)), x.y))
                .collect();
            for w in points.windows(2) {
                pieces.push((w[0], w[1], half));
            }
        }
    }
    let entity = project
        .entities
        .get_mut(terrain)
        .ok_or_else(|| format!("no entity `{terrain}`"))?;
    let t = entity.transform.clone();
    let EntityKind::Terrain {
        width,
        depth,
        spacing,
        heights,
        ..
    } = &mut entity.kind
    else {
        return Err(format!("`{terrain}` is not a terrain"));
    };
    if t.rotation != [0.; 3] {
        return Err("rotated terrain cannot be conformed".into());
    }
    let (w, d) = (*width as usize, *depth as usize);
    let step = [*spacing * t.scale[0], *spacing * t.scale[2]];
    let margin = margin.max(0.);
    // Strongest pull at each sample, and the height it pulls to.
    let mut pull = vec![(0_f32, 0_f32); w * d];
    for (a, b, half) in pieces {
        let reach = half + margin;
        let range = |low: f32, high: f32, origin: f32, step: f32, count: usize| {
            let first = ((low - reach - origin) / step).floor().max(0.) as usize;
            let last = ((high + reach - origin) / step).ceil().max(-1.);
            first..((last + 1.) as usize).min(count)
        };
        let xs = range(a[0].min(b[0]), a[0].max(b[0]), t.translation[0], step[0], w);
        let zs = range(a[2].min(b[2]), a[2].max(b[2]), t.translation[2], step[1], d);
        for k in zs {
            for i in xs.clone() {
                let p = [
                    t.translation[0] + i as f32 * step[0],
                    t.translation[2] + k as f32 * step[1],
                ];
                let (distance, _, q) = nearest(&[a, b], p);
                let ground = t.translation[1] + heights[k * w + i] * t.scale[1];
                if distance > reach || q[1] - ground > CLEAR {
                    continue;
                }
                let x = ((distance - half) / margin.max(1e-3)).clamp(0., 1.);
                let weight = 1. - x * x * (3. - 2. * x);
                let target = q[1] - 0.1;
                let best = &mut pull[k * w + i];
                if weight > best.0 || (weight == best.0 && target < best.1) {
                    *best = (weight, target);
                }
            }
        }
    }
    for (height, (weight, target)) in heights.iter_mut().zip(pull) {
        let local = (target - t.translation[1]) / t.scale[1];
        *height += (local - *height) * weight;
    }
    Ok(())
}

/// Ground enclosed by roads, inside their sidewalks.
#[derive(Debug, Serialize)]
pub struct Block {
    /// `[x, z]` corners, usable as a building footprint.
    pub corners: Vec<V2>,
    pub area_m2: f32,
    /// Mean height of the surrounding intersections.
    pub y: f32,
    pub roads: Vec<String>,
}

pub fn blocks(project: &Project) -> Vec<Block> {
    // Each road twice, once each way: tail, head, points, back of sidewalk.
    let mut darts: Vec<(&str, &str, Vec<V3>, f32, &str)> = Vec::new();
    for entity in project.entities.values() {
        let EntityKind::Road {
            from, to, profile, ..
        } = &entity.kind
        else {
            continue;
        };
        let Some(points) = path(project, entity) else {
            continue;
        };
        let half = profile.width() / 2. + profile.sidewalk;
        let back: Vec<V3> = points.iter().rev().copied().collect();
        darts.push((from, to, points, half, &entity.id));
        darts.push((to, from, back, half, &entity.id));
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
    let mut blocks = Vec::new();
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
                let half = darts[i].3;
                darts[i]
                    .2
                    .windows(2)
                    .map(move |w| (flat(w[0]), flat(w[1]), half))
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
        let roads: BTreeSet<&str> = face.iter().map(|&i| darts[i].4).collect();
        let y = face.iter().map(|&i| darts[i].2[0][1]).sum::<f32>() / face.len() as f32;
        blocks.push(Block {
            corners,
            area_m2: size,
            y,
            roads: roads.into_iter().map(str::to_owned).collect(),
        });
    }
    blocks.sort_by(|a, b| b.area_m2.total_cmp(&a.area_m2));
    blocks
}

/// The point `distance` along a path from its point nearest `from`, towards
/// the side `toward`.
fn along(points: &[V3], from: V2, toward: V2, distance: f32) -> Option<V3> {
    let (_, t, mut here) = nearest(points, from);
    let cut = t.floor() as usize;
    let ahead: Vec<V3> = points[(cut + 1).min(points.len())..].to_vec();
    let behind: Vec<V3> = points[..=cut].iter().rev().copied().collect();
    let way = [ahead, behind].into_iter().find(|way| {
        way.first()
            .is_some_and(|p| dot(sub(flat(*p), from), toward) > 0.)
    })?;
    let mut left = distance;
    for next in way {
        let step = length(sub(flat(next), flat(here)));
        if step >= left {
            let t = left / step.max(1e-6);
            return Some(std::array::from_fn(|k| here[k] + (next[k] - here[k]) * t));
        }
        left -= step;
        here = next;
    }
    None
}

/// Where two roads pass over each other: the point, and each one's direction
/// and height there.
fn meeting(main: &[V3], other: &[V3]) -> Result<(V2, V2, (V2, f32, f32)), String> {
    let (center, d, e, mine, theirs) = main
        .windows(2)
        .find_map(|w| {
            other.windows(2).find_map(|o| {
                let [t, u] = crossing([flat(w[0]), flat(w[1])], [flat(o[0]), flat(o[1])])?;
                let mine = w[0][1] + (w[1][1] - w[0][1]) * t;
                let theirs = o[0][1] + (o[1][1] - o[0][1]) * u;
                let center = add(flat(w[0]), scale(sub(flat(w[1]), flat(w[0])), t));
                let d = unit(sub(flat(w[1]), flat(w[0])));
                let e = unit(sub(flat(o[1]), flat(o[0])));
                Some((center, d, e, mine, theirs))
            })
        })
        .ok_or("the two roads do not cross")?;
    if (mine - theirs).abs() < CLEAR {
        return Err(format!(
            "an interchange needs the roads at least {CLEAR} m apart in height where they cross"
        ));
    }
    Ok((center, d, (e, mine, theirs)))
}

/// One ramp each way round every corner of two highways: an outer one for the
/// turn to the driver's right and a loop for the turn to the left.
pub fn cloverleaf(
    project: &mut Project,
    id: &str,
    highway: &str,
    cross_road: &str,
    radius: f32,
) -> Result<BTreeSet<String>, String> {
    if !(25. ..=150.).contains(&radius) {
        return Err("loop_radius is 25 to 150 m".into());
    }
    let get = |name: &str| {
        let entity = project
            .entities
            .get(name)
            .ok_or_else(|| format!("no road `{name}`"))?;
        let points = path(project, entity)
            .ok_or_else(|| format!("`{name}` is not a road between intersections"))?;
        let EntityKind::Road { profile, .. } = &entity.kind else {
            return Err(format!("`{name}` is not a road"));
        };
        Ok((name.to_owned(), points, profile.clone()))
    };
    let (a, b) = (get(highway)?, get(cross_road)?);
    let (center, d, (e, ha, hb)) = meeting(&a.1, &b.1)?;
    let ramp = RoadProfile {
        lanes_forward: 1,
        lanes_back: 0,
        lane_width: 4.,
        sidewalk: 0.,
        median: 0.,
        parking: 0.,
        bike: 0.,
        turn_lane: 0.,
        ..a.2.clone()
    };
    let wide = ramp.width();
    let mut ramps = Vec::new();
    for (source, other, t, along_other, hs, hd) in [
        (&a, &b, d, e, ha, hb),
        (&a, &b, scale(d, -1.), e, ha, hb),
        (&b, &a, e, d, hb, ha),
        (&b, &a, scale(e, -1.), d, hb, ha),
    ] {
        // The way a right turn leaves along the other road.
        let r = if dot(along_other, right(t)) >= 0. {
            along_other
        } else {
            scale(along_other, -1.)
        };
        let out = |road: &RoadProfile| (road.width() + wide) / 2.;
        let (here, there) = (out(&source.2), out(&other.2));
        let (cx, cy) = (there + radius, here + radius);
        // The outer ramp clears the loop in its corner.
        let big = cx + cy + radius * 1.42 + 20.;
        let reach = big + 40.;
        for (road, toward) in [(source, scale(t, -1.)), (other, r), (other, scale(r, -1.))] {
            if along(&road.1, center, toward, reach + 100.).is_none() {
                return Err(format!(
                    "`{}` needs {:.0} m each side of the crossing for this loop_radius",
                    road.0,
                    reach + 100.
                ));
            }
        }
        let p = |x: f32, y: f32| add(center, add(scale(t, x), scale(r, y)));
        let right_turn = (
            p(-reach, here),
            vec![p(-(big - there), here), p(-there, big - here)],
            p(-there, reach),
            [60., 40.],
            60.,
        );
        let loop_turn = (
            p(cx, here),
            vec![
                p(cx + radius, here),
                p(cx + radius, cy + radius),
                p(there, cy + radius),
            ],
            p(there, cy),
            [20., 20.],
            radius,
        );
        for (from, via, to, [lane, taper], bend) in [right_turn, loop_turn] {
            // Height falls or climbs evenly along the way.
            let mut line = vec![from];
            line.extend(&via);
            line.push(to);
            let total: f32 = line.windows(2).map(|w| length(sub(w[1], w[0]))).sum();
            let mut run = 0.;
            let via: Vec<V3> = line
                .windows(2)
                .take(via.len())
                .map(|w| {
                    run += length(sub(w[1], w[0]));
                    at(w[1], hs + (hd - hs) * run / total)
                })
                .collect();
            ramps.push(EntityKind::Road {
                from: source.0.clone(),
                to: other.0.clone(),
                via,
                profile: ramp.clone(),
                radius: bend,
                spiral: 0.,
                furniture: Vec::new(),
                merge: Some(super::Merge {
                    at: at(to, hd),
                    exit: false,
                    lane,
                    taper,
                    leaves: Some(at(from, hs)),
                }),
            });
        }
    }
    let mut touched = BTreeSet::new();
    for kind in ramps {
        let name = unused(project, id);
        let entity = Entity::new(name.clone(), "Ramp", kind);
        project.entities.insert(name.clone(), entity);
        touched.insert(name);
    }
    Ok(touched)
}

/// Ramps of a diamond interchange where the `cross` road passes over or under
/// the `highway`. Ramps leave the highway `reach` meters before the crossing,
/// rejoin it as far after, and meet the cross road `spread` meters out.
pub fn interchange(
    project: &mut Project,
    id: &str,
    highway: &str,
    cross_road: &str,
    reach: f32,
    spread: f32,
) -> Result<BTreeSet<String>, String> {
    let get = |name: &str| {
        let entity = project
            .entities
            .get(name)
            .ok_or_else(|| format!("no road `{name}`"))?;
        path(project, entity).ok_or_else(|| format!("`{name}` is not a road between intersections"))
    };
    let (main, other) = (get(highway)?, get(cross_road)?);
    let (center, d, _) = meeting(&main, &other)?;
    let EntityKind::Road { profile, .. } = &project.entities[highway].kind else {
        return Err(format!("`{highway}` is not a road"));
    };
    let half = profile.width() / 2.;
    let ramp = RoadProfile {
        lanes_forward: 1,
        lanes_back: 0,
        lane_width: 4.,
        sidewalk: 0.,
        median: 0.,
        parking: 0.,
        bike: 0.,
        turn_lane: 0.,
        ..profile.clone()
    };
    let mut points = Vec::new();
    for side in [1., -1.] {
        let out = scale(right(d), side);
        let p = along(&other, center, out, spread)
            .ok_or("the cross road is too short on one side for `spread`")?;
        points.push((side, p));
    }
    let mut touched = BTreeSet::new();
    for (side, p) in points {
        let node =
            node_near(project, p, 3.).unwrap_or_else(|| add_node(project, id, p, &mut touched));
        split(project, &node, 3., &mut touched);
        let travel = scale(d, side);
        for exit in [true, false] {
            let station = scale(travel, if exit { -reach } else { reach });
            let on_axis = add(center, station);
            let (_, _, q) = nearest(&main, on_axis);
            let name = unused(project, id);
            let entity = Entity::new(
                name.clone(),
                if exit { "Off ramp" } else { "On ramp" },
                EntityKind::Road {
                    from: node.clone(),
                    to: highway.to_owned(),
                    via: Vec::new(),
                    profile: ramp.clone(),
                    radius: 60.,
                    spiral: 20.,
                    furniture: Vec::new(),
                    merge: Some(super::Merge {
                        at: at(add(on_axis, scale(right(d), side * (half + 2.))), q[1]),
                        exit,
                        lane: 60.,
                        taper: 40.,
                        leaves: None,
                    }),
                },
            );
            project.entities.insert(name.clone(), entity);
            touched.insert(name);
        }
    }
    Ok(touched)
}
