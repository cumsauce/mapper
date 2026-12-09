//! Roads. A road is authored as two intersections and the points of
//! intersection (PIs) between them. Its axis is the civil engineering
//! alignment of straights, clothoid transitions and arcs; its heights are
//! straight grades joined by parabolas. Where roads meet, each leg is cut
//! back until the corners fit a curb return of the wanted radius, as in
//! Cura et al., "StreetGen" (2018, arXiv 1801.05741).
use super::{
    Anchor, Control, Furniture, Merge, Placement, RoadProfile, Shape, Side,
    draw::*,
    paint::{self, Sheet},
};
use crate::{Entity, EntityKind, Project, Transform};
use mapper_terrain::surface::{self, MARKS, Mark, noise};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    f32::consts::{PI, TAU},
};

/// Longest step between samples of an axis.
const STEP: f32 = 4.;
/// Widest gap allowed between a curve and its chords.
const SAG: f32 = 0.02;
/// Length of the vertical curves.
const CREST: f32 = 20.;
/// Thickness of the road deck seen from the side.
const DEPTH: f32 = 0.4;
/// Repeat of the dashed lines.
const DASHES: f32 = 9.;
const CROSSWALK: f32 = 3.;
/// Distance from an intersection to the far side of its stop line.
const STOP: f32 = 4.8;
/// A road this far over the ground stands on piers.
const PIER_FROM: f32 = 3.;

/// A point of an axis: where it is, which way it heads and how far along.
#[derive(Debug, Clone, Copy)]
pub struct Station {
    pub s: f32,
    pub p: V2,
    pub y: f32,
    pub d: V2,
    /// Fall per meter to the right, and the rise that keeps the low edge down.
    pub tilt: f32,
    pub lift: f32,
}

impl Station {
    /// A point `offset` to the right of the axis and `up` from the surface.
    pub fn point(&self, offset: f32, up: f32) -> V3 {
        at(
            add(self.p, scale(right(self.d), offset)),
            self.y + self.lift - offset * self.tilt + up,
        )
    }
}

#[derive(Debug, Clone)]
pub struct Axis {
    pub stations: Vec<Station>,
    pub length: f32,
    /// Tightest curve actually built; infinite on a straight road.
    pub min_radius: f32,
    /// Distance along the axis of each PI.
    pi: Vec<f32>,
}

impl Axis {
    /// The horizontal alignment through `points`, wanting curves of `radius`
    /// entered and left by clothoids `spiral` long.
    pub fn new(points: &[V2], radius: f32, spiral: f32) -> Self {
        let mut flat = vec![points[0]];
        let mut min_radius = f32::INFINITY;
        let mut marks = Vec::new();
        let mut run = 0.;
        fn push(flat: &mut Vec<V2>, run: &mut f32, p: V2) {
            let step = length(sub(p, *flat.last().unwrap()));
            if step > 1e-3 {
                *run += step;
                flat.push(p);
            }
        }
        for i in 1..points.len() - 1 {
            let (before, here, after) = (points[i - 1], points[i], points[i + 1]);
            let (d1, d2) = (unit(sub(here, before)), unit(sub(after, here)));
            let turn = cross(d1, d2).atan2(dot(d1, d2));
            let delta = turn.abs();
            if delta < 0.01 || delta > PI - 0.05 {
                push(&mut flat, &mut run, here);
                marks.push(run);
                continue;
            }
            let mut r = radius.max(0.5);
            let mut ls = spiral.clamp(0., r * delta * 0.9);
            // Tangent length of a spiral, arc, spiral corner.
            let shift = ls * ls / (24. * r);
            let k = ls / 2. - ls.powi(3) / (240. * r * r);
            let tangent = (r + shift) * (delta / 2.).tan() + k;
            // Neighbouring corners share a leg half each.
            let room = |a: V2, b: V2, end: bool| length(sub(b, a)) * if end { 0.95 } else { 0.5 };
            let free = room(before, here, i == 1).min(room(here, after, i == points.len() - 2));
            let fit = (free / tangent).min(1.);
            r *= fit;
            ls *= fit;
            let tangent = tangent * fit;
            min_radius = min_radius.min(r);
            let start = sub(here, scale(d1, tangent));
            push(&mut flat, &mut run, start);
            let arc = r * delta - ls;
            let total = arc + 2. * ls;
            let step = (8. * SAG * r).sqrt().min(STEP);
            let count = (total / step).ceil().max(2.) as usize;
            let curvature = |s: f32| {
                let ramp = if ls > 0. {
                    (s / ls).min((total - s) / ls).clamp(0., 1.)
                } else {
                    1.
                };
                ramp / r * turn.signum()
            };
            let mut heading = d1[1].atan2(d1[0]);
            let mut p = start;
            let fine = 8;
            let h = total / (count * fine) as f32;
            let from = run;
            for n in 0..count * fine {
                let s = (n as f32 + 0.5) * h;
                let mid = heading + curvature(s) * h / 2.;
                p = add(p, scale([mid.cos(), mid.sin()], h));
                heading += curvature(s) * h;
                if (n + 1) % fine == 0 {
                    push(&mut flat, &mut run, p);
                }
            }
            marks.push(from + total / 2.);
        }
        push(&mut flat, &mut run, points[points.len() - 1]);
        let mut stations: Vec<Station> = Vec::new();
        let mut s = 0.;
        for (i, &p) in flat.iter().enumerate() {
            let ahead = flat.get(i + 1).map(|&q| unit(sub(q, p)));
            let behind = (i > 0).then(|| unit(sub(p, flat[i - 1])));
            let d = unit(add(
                ahead.or(behind).unwrap_or([1., 0.]),
                behind.or(ahead).unwrap_or([1., 0.]),
            ));
            if i > 0 {
                s += length(sub(p, flat[i - 1]));
            }
            stations.push(Station {
                s,
                p,
                y: 0.,
                d,
                tilt: 0.,
                lift: 0.,
            });
        }
        Axis {
            length: s,
            stations,
            min_radius,
            pi: marks,
        }
    }

    pub fn sample(&self, s: f32) -> Station {
        let s = s.clamp(0., self.length);
        let next = self
            .stations
            .partition_point(|x| x.s < s)
            .clamp(1, self.stations.len() - 1);
        let (a, b) = (self.stations[next - 1], self.stations[next]);
        let t = ((s - a.s) / (b.s - a.s).max(1e-6)).clamp(0., 1.);
        Station {
            s,
            p: add(a.p, scale(sub(b.p, a.p), t)),
            y: a.y + (b.y - a.y) * t,
            d: unit(add(scale(a.d, 1. - t), scale(b.d, t))),
            tilt: a.tilt + (b.tilt - a.tilt) * t,
            lift: a.lift + (b.lift - a.lift) * t,
        }
    }

    /// Tilts the surface into the curves: fully at a radius of 40 m or less,
    /// easing in over 20 m and level within `ends` of each end.
    fn bank(&mut self, degrees: f32, reach: f32, [head, tail]: [f32; 2]) {
        if degrees <= 0. {
            return;
        }
        let curve = |s: f32| {
            let (a, b) = (self.sample(s - 2.), self.sample(s + 2.));
            cross(a.d, b.d).atan2(dot(a.d, b.d)) / (b.s - a.s).max(0.5)
        };
        let rolls: Vec<f32> = self
            .stations
            .iter()
            .map(|x| {
                let mean: f32 = (-5..=5)
                    .map(|k| (curve(x.s + k as f32 * 2.) * 40.).clamp(-1., 1.))
                    .sum::<f32>()
                    / 11.;
                let near = ((x.s - head) / 10.)
                    .min((self.length - tail - x.s) / 10.)
                    .clamp(0., 1.);
                mean * near * degrees.to_radians()
            })
            .collect();
        for (x, roll) in self.stations.iter_mut().zip(rolls) {
            // Positive curves turn right, so the left side rises.
            x.tilt = roll.tan();
            x.lift = reach * x.tilt.abs();
        }
    }

    /// Heights: level through each end's intersection, then straight grades
    /// through the PI heights, rounded by parabolas.
    fn grade(&mut self, heights: &[f32], [head, tail]: [f32; 2]) {
        let end = (self.length - tail).max(head);
        let mut knots = vec![(0., heights[0]), (head, heights[0])];
        for (i, &s) in self.pi.iter().enumerate() {
            if s > head && s < end {
                knots.push((s, heights[i + 1]));
            }
        }
        let last = heights[heights.len() - 1];
        knots.extend([(end, last), (self.length.max(end), last)]);
        knots.dedup_by(|b, a| b.0 - a.0 < 1e-3);
        let mut all: Vec<f32> = self.stations.iter().map(|x| x.s).collect();
        let mut s = 0.;
        while s < self.length {
            all.push(s);
            s += STEP;
        }
        all.sort_by(f32::total_cmp);
        all.dedup_by(|a, b| (*a - *b).abs() < 0.05);
        let slope = |i: usize| {
            let (a, b) = (knots[i], knots[i + 1]);
            (b.1 - a.1) / (b.0 - a.0).max(1e-3)
        };
        let height = |s: f32| {
            let i = knots
                .partition_point(|k| k.0 < s)
                .clamp(1, knots.len().max(2) - 1)
                - 1;
            let mut y = knots[i].1 + slope(i) * (s - knots[i].0);
            for k in 1..knots.len() - 1 {
                let half = (CREST / 2.)
                    .min((knots[k].0 - knots[k - 1].0) / 2.)
                    .min((knots[k + 1].0 - knots[k].0) / 2.);
                let from = knots[k].0 - half;
                if half > 0.01 && s > from && s < knots[k].0 + half {
                    let (g1, g2) = (slope(k - 1), slope(k));
                    y = knots[k].1
                        + g1 * (s - knots[k].0)
                        + (g2 - g1) * (s - from).powi(2) / (4. * half);
                }
            }
            y
        };
        self.stations = all
            .into_iter()
            .map(|s| {
                let mut x = self.sample(s);
                x.y = height(s);
                x
            })
            .collect();
    }

    /// Stations from `from` to `to`, with one at each end.
    pub(super) fn span(&self, from: f32, to: f32) -> Vec<Station> {
        let mut out = vec![self.sample(from)];
        out.extend(
            self.stations
                .iter()
                .copied()
                .filter(|x| x.s > from + 0.05 && x.s < to - 0.05),
        );
        out.push(self.sample(to));
        out
    }

    pub fn max_grade(&self) -> f32 {
        self.stations
            .windows(2)
            .map(|w| ((w[1].y - w[0].y) / (w[1].s - w[0].s).max(0.05)).abs())
            .fold(0., f32::max)
    }
}

pub struct Road<'a> {
    pub entity: &'a Entity,
    pub from: &'a str,
    pub to: &'a str,
    pub profile: &'a RoadProfile,
    pub furniture: &'a [Furniture],
    pub axis: Axis,
    /// How far each end is cut back for its intersection.
    pub setback: [f32; 2],
    pub slip: Option<Slip>,
}

/// A ramp's lane alongside the road it joins.
#[derive(Debug, Clone, Copy)]
pub struct Slip {
    /// Index of the road joined.
    pub host: usize,
    /// Where on its axis the ramp arrives.
    pub s: f32,
    /// Right (1) or left (-1) of the host.
    pub side: f32,
    /// Which way along the host the lane runs from there.
    pub way: f32,
    pub lane: f32,
    pub taper: f32,
    pub exit: bool,
}

impl Slip {
    /// Host stations the slip lane covers, in order.
    pub fn span(&self) -> [f32; 2] {
        let end = self.s + self.way * (self.lane + self.taper);
        [self.s.min(end), self.s.max(end)]
    }
}

/// One road arriving at an intersection, heading away from it.
#[derive(Clone, Copy)]
struct Leg {
    road: usize,
    end: usize,
    d: V2,
    half: f32,
    sidewalk: f32,
    curb: f32,
    radius: f32,
}

pub struct Node<'a> {
    pub entity: &'a Entity,
    pub p: V2,
    pub y: f32,
    pub control: Control,
    /// Outer radius of a roundabout's carriageway.
    ring: f32,
    island: f32,
    legs: Vec<Leg>,
}

impl Node<'_> {
    /// How far a roundabout spreads from its center.
    pub fn reach(&self) -> f32 {
        self.ring
    }

    pub fn degree(&self) -> usize {
        self.legs.len()
    }
}

pub struct Network<'a> {
    pub roads: Vec<Road<'a>>,
    pub nodes: BTreeMap<&'a str, Node<'a>>,
    pub warnings: Vec<String>,
}

/// Angle from leg `a` to leg `b` in the direction of a's right side.
fn between(a: V2, b: V2) -> f32 {
    cross(a, b).atan2(dot(a, b)).rem_euclid(TAU)
}

/// Where two leg edges meet, as distances along each leg. The edges lie `wa`
/// to the right of leg a and `wb` to the left of leg b.
fn meet(theta: f32, wa: f32, wb: f32) -> [f32; 2] {
    let (sin, cos) = theta.sin_cos();
    [(wb + wa * cos) / sin, (wa + wb * cos) / sin]
}

impl<'a> Network<'a> {
    pub fn new(project: &'a Project) -> Self {
        let mut nodes: BTreeMap<&str, Node> = project
            .entities
            .values()
            .filter(|e| matches!(e.kind, EntityKind::RoadNode { .. }) && !e.hidden)
            .map(|entity| {
                let [x, y, z] = entity.transform.translation;
                let (control, island) = match entity.kind {
                    EntityKind::RoadNode {
                        control,
                        island_radius,
                        ..
                    } => (control, island_radius.unwrap_or(8.)),
                    _ => (Control::None, 8.),
                };
                let node = Node {
                    entity,
                    p: [x, z],
                    y,
                    control,
                    ring: 0.,
                    island,
                    legs: Vec::new(),
                };
                (entity.id.as_str(), node)
            })
            .collect();
        let mut roads = Vec::new();
        let mut warnings = Vec::new();
        let mut heights = Vec::new();
        let mut ramps: Vec<(&Entity, &Merge)> = Vec::new();
        for entity in project.entities.values().filter(|e| !e.hidden) {
            let EntityKind::Road {
                from,
                to,
                via,
                profile,
                radius,
                spiral,
                furniture,
                merge,
            } = &entity.kind
            else {
                continue;
            };
            if let Some(merge) = merge {
                ramps.push((entity, merge));
                continue;
            }
            let (Some(a), Some(b)) = (nodes.get(from.as_str()), nodes.get(to.as_str())) else {
                warnings.push(format!(
                    "{}: its road_node ends `{from}` and `{to}` must both exist",
                    entity.id
                ));
                continue;
            };
            let mut points = vec![a.p];
            points.extend(via.iter().map(|v| [v[0], v[2]]));
            points.push(b.p);
            if points.windows(2).any(|w| length(sub(w[1], w[0])) < 0.5) {
                warnings.push(format!("{}: points closer than 0.5 m", entity.id));
                continue;
            }
            let axis = Axis::new(&points, *radius, *spiral);
            if axis.min_radius < *radius * 0.99 {
                warnings.push(format!(
                    "{}: curves tightened to {:.1} m to fit between its points",
                    entity.id, axis.min_radius
                ));
            }
            let mut ys = vec![a.y];
            ys.extend(via.iter().map(|v| v[1]));
            ys.push(b.y);
            heights.push(ys);
            roads.push(Road {
                entity,
                from,
                to,
                profile,
                furniture,
                axis,
                setback: [0.; 2],
                slip: None,
            });
        }
        // Ramps hang off roads whose heights are already known, so grade
        // those first with level ends of their own.
        let plain = roads.len();
        let mut grades: Vec<Axis> = roads.iter().map(|r| r.axis.clone()).collect();
        for (axis, ys) in grades.iter_mut().zip(&heights) {
            axis.grade(ys, [0.; 2]);
        }
        for (entity, merge) in ramps {
            let EntityKind::Road {
                from,
                to,
                via,
                profile,
                radius,
                spiral,
                furniture,
                ..
            } = &entity.kind
            else {
                continue;
            };
            let Some(a) = nodes.get(from.as_str()) else {
                warnings.push(format!("{}: no road_node `{from}`", entity.id));
                continue;
            };
            let target = [merge.at[0], merge.at[2]];
            // The nearest road passing by the merge point.
            let nearest = grades[..plain]
                .iter()
                .enumerate()
                .flat_map(|(i, axis)| axis.stations.iter().map(move |x| (i, *x)))
                .map(|(i, x)| (length(sub(x.p, target)), i, x))
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let Some((_, host, x)) = nearest.filter(|n| n.0 < 40.) else {
                warnings.push(format!("{}: no road near its merge point", entity.id));
                continue;
            };
            let main = roads[host].profile;
            if main.sidewalk > 0. {
                warnings.push(format!(
                    "{}: joins a road with sidewalks, which the slip lane overlaps",
                    entity.id
                ));
            }
            let side = if cross(x.d, sub(a.p, x.p)) >= 0. {
                1.
            } else {
                -1.
            };
            // Forward traffic keeps to the right, and the lane runs on
            // downstream of a joining ramp and upstream of a leaving one.
            let way = if merge.exit { -side } else { side };
            let heading = scale(x.d, way);
            let end = add(
                x.p,
                scale(right(x.d), side * (main.width() + profile.width()) / 2.),
            );
            let lead = (length(sub(end, a.p)) * 0.5).max(5.);
            let bend = sub(end, scale(heading, lead));
            let mut points = vec![a.p];
            points.extend(via.iter().map(|v| [v[0], v[2]]));
            points.extend([bend, end]);
            if points.windows(2).any(|w| length(sub(w[1], w[0])) < 0.5) {
                warnings.push(format!("{}: points closer than 0.5 m", entity.id));
                continue;
            }
            let axis = Axis::new(&points, *radius, *spiral);
            let mut ys = vec![a.y];
            ys.extend(via.iter().map(|v| v[1]));
            ys.extend([(a.y + x.y) / 2., x.y]);
            heights.push(ys);
            roads.push(Road {
                entity,
                from,
                to,
                profile,
                furniture,
                axis,
                setback: [0.; 2],
                slip: Some(Slip {
                    host,
                    s: x.s,
                    side,
                    way,
                    lane: merge.lane,
                    taper: merge.taper,
                    exit: merge.exit,
                }),
            });
        }
        for (index, road) in roads.iter().enumerate() {
            let profile = road.profile;
            let length = road.axis.length;
            // The first straight gives each leg's direction.
            let reach = 1_f32.min(length / 2.);
            for (end, (id, s)) in [(road.from, reach), (road.to, length - reach)]
                .into_iter()
                .enumerate()
            {
                // A ramp's far end names a road, not a node.
                if end == 1 && road.slip.is_some() {
                    continue;
                }
                let node = nodes.get_mut(id).unwrap();
                let radius = match node.entity.kind {
                    EntityKind::RoadNode { corner_radius, .. } => corner_radius,
                    _ => None,
                };
                node.legs.push(Leg {
                    road: index,
                    end,
                    d: unit(sub(road.axis.sample(s).p, node.p)),
                    half: profile.width() / 2.,
                    sidewalk: profile.sidewalk,
                    curb: profile.curb_height,
                    radius: radius.unwrap_or(profile.corner_radius),
                });
            }
        }
        for node in nodes.values_mut() {
            node.legs
                .sort_by(|a, b| a.d[1].atan2(a.d[0]).total_cmp(&b.d[1].atan2(b.d[0])));
            let n = node.legs.len();
            if n < 2 {
                continue;
            }
            if node.control == Control::Roundabout {
                let widest = node.legs.iter().map(|l| l.half).fold(0., f32::max);
                node.ring = node.island + widest.max(5.);
                for leg in &node.legs {
                    // Room to flare into the circle.
                    let setback = &mut roads[leg.road].setback[leg.end];
                    *setback = node.ring + 5.;
                }
                continue;
            }
            for i in 0..n {
                let (a, b) = (node.legs[i], node.legs[(i + 1) % n]);
                let theta = between(a.d, b.d);
                if theta < 0.2 {
                    warnings.push(format!(
                        "{}: two roads leave less than 12 degrees apart",
                        node.entity.id
                    ));
                }
                if theta >= PI - 0.05 || theta < 0.2 {
                    continue;
                }
                let corner = meet(theta, a.half, b.half);
                let outer = meet(theta, a.half + a.sidewalk, b.half + b.sidewalk);
                let fillet = a.radius.min(b.radius) / (theta / 2.).tan();
                for (leg, k) in [(a, 0), (b, 1)] {
                    let need = (corner[k] + fillet).max(outer[k]);
                    let setback = &mut roads[leg.road].setback[leg.end];
                    *setback = setback.max(need);
                }
            }
            // A wider road continuing straight on still needs a transition.
            if n == 2 && (node.legs[0].half - node.legs[1].half).abs() > 0.01 {
                let taper = (node.legs[0].half - node.legs[1].half).abs() * 4.;
                for leg in &node.legs {
                    let setback = &mut roads[leg.road].setback[leg.end];
                    *setback = setback.max(taper);
                }
            }
        }
        for (road, ys) in roads.iter_mut().zip(heights) {
            let total: f32 = road.setback.iter().sum();
            let usable = road.axis.length - 0.5;
            if total > usable {
                warnings.push(format!(
                    "{}: {:.1} m long but its intersections need {total:.1} m",
                    road.entity.id, road.axis.length
                ));
                road.setback = road.setback.map(|v| v * usable.max(0.) / total);
            }
            road.axis.grade(&ys, road.setback);
            let reach = road.profile.width() / 2. + road.profile.sidewalk;
            road.axis.bank(road.profile.bank, reach, road.setback);
        }
        Network {
            roads,
            nodes,
            warnings,
        }
    }

    pub(super) fn build(
        &self,
        project: &Project,
        out: &mut Vec<Entity>,
        placements: &mut Vec<Placement>,
    ) {
        for (index, road) in self.roads.iter().enumerate() {
            let mut drawing = Drawing::default();
            // Lines break where slip lanes join.
            let openings: Vec<(f32, [f32; 2])> = self
                .roads
                .iter()
                .filter_map(|r| r.slip)
                .filter(|slip| slip.host == index)
                .map(|slip| (slip.side, slip.span()))
                .collect();
            section(road, self.ends(road), &openings, &mut drawing);
            if let Some(slip) = road.slip {
                slip_lane(&self.roads[slip.host], road, slip, &mut drawing);
            }
            piers(project, road, &mut drawing);
            // The driving surface is already a texture of its own.
            drawing.weather(
                &road.entity.id,
                road.profile.weather,
                road.profile.grain,
                &[],
            );
            out.extend(drawing.entities(road.entity));
            furnish(road, out, placements);
        }
        for node in self.nodes.values() {
            let mut drawing = Drawing::default();
            self.junction(node, &mut drawing);
            let worn = node
                .legs
                .iter()
                .map(|l| self.roads[l.road].profile)
                .max_by(|a, b| a.width().total_cmp(&b.width()));
            if let Some(p) = worn {
                drawing.weather(&node.entity.id, p.weather, p.grain, &[]);
            }
            self.controls(node, &mut drawing, placements);
            out.extend(drawing.entities(node.entity));
        }
    }

    /// How each end of a road meets its intersection.
    fn ends(&self, road: &Road) -> [End; 2] {
        [road.from, road.to].map(|id| match self.nodes.get(id) {
            Some(node) if node.degree() >= 3 || node.control != Control::None => {
                if node.control == Control::Roundabout {
                    End::Yield
                } else {
                    End::Stop
                }
            }
            _ => End::Open,
        })
    }

    /// Signals, signs and roundabout islands.
    fn controls(&self, node: &Node, drawing: &mut Drawing, placements: &mut Vec<Placement>) {
        if node.degree() < 2 {
            return;
        }
        let y = node.y;
        let widest = node
            .legs
            .iter()
            .max_by(|a, b| a.half.total_cmp(&b.half))
            .unwrap();
        let profile = self.roads[widest.road].profile;
        if node.control == Control::Roundabout {
            let circle =
                |radius: f32, angle: f32| add(node.p, scale([angle.cos(), angle.sin()], radius));
            let island: Vec<V2> = (0..48)
                .map(|i| circle(node.island, i as f32 / 48. * TAU))
                .collect();
            let top = y + profile.curb_height.max(0.15);
            drawing.floor(&profile.paving, &island, top);
            for i in 0..island.len() {
                let (a, b) = (island[i], island[(i + 1) % island.len()]);
                let out = sub(scale(add(a, b), 0.5), node.p);
                drawing.wall(&profile.curb, a, b, [y, top], out);
            }
            return;
        }
        if !matches!(node.control, Control::Signals | Control::Stop) {
            return;
        }
        const POLE: &str = "#2b2f33";
        for leg in &node.legs {
            let road = &self.roads[leg.road];
            // Only approaches with traffic arriving.
            let arriving = if leg.end == 0 {
                road.profile.lanes_back
            } else {
                road.profile.lanes_forward
            };
            if arriving == 0 {
                continue;
            }
            let setback = road.setback[leg.end];
            // The driver's right, arriving along -d.
            let kerb = scale(right(leg.d), -1.);
            let foot = add(
                add(node.p, scale(leg.d, setback + 0.3)),
                scale(kerb, leg.half + 0.5),
            );
            let mut block = |center: V2, size: [f32; 3], low: f32, color: &str| {
                let corner = |a: f32, b: f32| {
                    add(
                        center,
                        add(
                            scale(leg.d, a * size[2] / 2.),
                            scale(kerb, b * size[0] / 2.),
                        ),
                    )
                };
                let ring = [
                    corner(-1., -1.),
                    corner(1., -1.),
                    corner(1., 1.),
                    corner(-1., 1.),
                ];
                for i in 0..4 {
                    let (a, b) = (ring[i], ring[(i + 1) % 4]);
                    let out = sub(scale(add(a, b), 0.5), center);
                    drawing.wall(color, a, b, [low, low + size[1]], out);
                }
                drawing.floor(color, &ring, low + size[1]);
            };
            let prefab = if node.control == Control::Stop {
                &road.profile.sign_prefab
            } else {
                &road.profile.signal_prefab
            };
            if let Some(prefab) = prefab {
                placements.push(Placement {
                    id: format!("{}#s{}-{}", node.entity.id, leg.road, leg.end),
                    prefab: prefab.clone(),
                    pivot: None,
                    transform: Transform {
                        translation: at(foot, y),
                        rotation: [0., leg.d[0].atan2(leg.d[1]), 0.],
                        scale: [1.; 3],
                    },
                    hidden: false,
                    group: node.entity.group.clone(),
                });
                continue;
            }
            if node.control == Control::Stop {
                block(foot, [0.08, 2.1, 0.08], y, POLE);
                block(foot, [0.75, 0.75, 0.05], y + 2.1, "#b3261e");
                continue;
            }
            block(foot, [0.2, 5.8, 0.2], y, POLE);
            let reach = leg.half * 0.5 + 0.5;
            let arm = sub(foot, scale(kerb, reach / 2.));
            block(arm, [reach, 0.12, 0.12], y + 5.6, POLE);
            let head = sub(foot, scale(kerb, reach));
            block(head, [0.36, 1.05, 0.3], y + 4.65, POLE);
            for (n, color) in ["#d0342c", "#e0a526", "#2fa65a"].into_iter().enumerate() {
                let lamp = add(head, scale(leg.d, 0.17));
                block(lamp, [0.22, 0.22, 0.04], y + 5.38 - n as f32 * 0.32, color);
            }
        }
    }

    /// The pavement, corners and sidewalks of an intersection.
    fn junction(&self, node: &Node, drawing: &mut Drawing) {
        let n = node.legs.len();
        if n < 2 {
            return;
        }
        let y = node.y;
        let setback = |leg: &Leg| self.roads[leg.road].setback[leg.end];
        // A point `s` along a leg and `side` to its right.
        let on = |leg: &Leg, s: f32, side: f32| {
            add(add(node.p, scale(leg.d, s)), scale(right(leg.d), side))
        };
        let mut pavement: Vec<V2> = Vec::new();
        for i in 0..n {
            let (a, b) = (node.legs[i], node.legs[(i + 1) % n]);
            let theta = between(a.d, b.d);
            let mouth_a = on(&a, setback(&a), a.half);
            let mouth_b = on(&b, setback(&b), -b.half);
            let outer_a = on(&a, setback(&a), a.half + a.sidewalk);
            let outer_b = on(&b, setback(&b), -b.half - b.sidewalk);
            let straight = (theta - PI).abs() < 0.05 || !(0.2..=TAU - 0.2).contains(&theta);
            let miter = |wa: f32, wb: f32| on(&a, meet(theta, wa, wb)[0], wa);
            let (curb, outer) = if node.control == Control::Roundabout {
                let flare = |leg: &Leg, side: f32, half: f32, radius: f32, mouth: V2| {
                    // A curve from the road edge onto the circle.
                    let heading = leg.d[1].atan2(leg.d[0]);
                    let wide = (half / radius).min(0.95).asin();
                    let angle = heading + side * (wide + 4. / radius).min(theta * 0.45);
                    let onto = add(node.p, scale([angle.cos(), angle.sin()], radius));
                    let bend = on(leg, radius * wide.cos(), side * half);
                    let curve: Vec<V2> = (0..=6)
                        .map(|k| {
                            let t = k as f32 / 6.;
                            let u = 1. - t;
                            add(
                                add(scale(mouth, u * u), scale(bend, 2. * u * t)),
                                scale(onto, t * t),
                            )
                        })
                        .collect();
                    (curve, angle)
                };
                let ring = |wa: f32, wb: f32, radius: f32, from: V2, to: V2| {
                    let (mut line, start) = flare(&a, 1., wa, radius, from);
                    let (mut back, end) = flare(&b, -1., wb, radius, to);
                    let sweep = (end - start).rem_euclid(TAU);
                    let sweep = if sweep > theta { 0. } else { sweep };
                    let steps = (sweep / 0.15).ceil().max(1.) as usize;
                    line.extend((1..steps).map(|k| {
                        let angle = start + sweep * k as f32 / steps as f32;
                        add(node.p, scale([angle.cos(), angle.sin()], radius))
                    }));
                    back.reverse();
                    line.extend(back);
                    line
                };
                let sidewalk = a.sidewalk.max(b.sidewalk);
                (
                    ring(a.half, b.half, node.ring, mouth_a, mouth_b),
                    ring(
                        a.half + a.sidewalk,
                        b.half + b.sidewalk,
                        node.ring + sidewalk,
                        outer_a,
                        outer_b,
                    ),
                )
            } else if straight {
                (vec![mouth_a, mouth_b], vec![outer_a, outer_b])
            } else if theta < PI {
                let radius = a.radius.min(b.radius);
                let tangent = radius / (theta / 2.).tan();
                let corner = miter(a.half, b.half);
                let (from, to) = (
                    add(corner, scale(a.d, tangent)),
                    add(corner, scale(b.d, tangent)),
                );
                let center = add(from, scale(right(a.d), radius));
                let (u, v) = (sub(from, center), sub(to, center));
                let sweep = cross(u, v).atan2(dot(u, v));
                let steps = (sweep.abs() * (radius / (8. * SAG)).sqrt())
                    .ceil()
                    .clamp(1., 24.) as usize;
                let mut curb = vec![mouth_a];
                curb.extend((0..=steps).map(|k| {
                    let (sin, cos) = (sweep * k as f32 / steps as f32).sin_cos();
                    add(center, [u[0] * cos - u[1] * sin, u[0] * sin + u[1] * cos])
                }));
                curb.push(mouth_b);
                let bend = miter(a.half + a.sidewalk, b.half + b.sidewalk);
                (curb, vec![outer_a, bend, outer_b])
            } else {
                let bezier = |p: V2, c: V2, q: V2| -> Vec<V2> {
                    (0..=10)
                        .map(|k| {
                            let t = k as f32 / 10.;
                            let u = 1. - t;
                            add(add(scale(p, u * u), scale(c, 2. * u * t)), scale(q, t * t))
                        })
                        .collect()
                };
                (
                    bezier(mouth_a, miter(a.half, b.half), mouth_b),
                    bezier(
                        outer_a,
                        miter(a.half + a.sidewalk, b.half + b.sidewalk),
                        outer_b,
                    ),
                )
            };
            let profile = self.roads[a.road].profile;
            let top = y + a.curb.max(b.curb);
            // A side without a sidewalk narrows the corner to nothing.
            let walk = a.sidewalk > 0. || b.sidewalk > 0.;
            let toward = |p: V2, q: V2, inward: bool| {
                let side = right(unit(sub(q, p)));
                let facing = dot(side, sub(node.p, scale(add(p, q), 0.5))) >= 0.;
                scale(side, if facing == inward { 1. } else { -1. })
            };
            if walk && a.sidewalk >= 2. * KERB && b.sidewalk >= 2. * KERB {
                let mut along = 0.;
                let rails: Vec<Rail> = (0..curb.len())
                    .map(|i| {
                        let (p, q) = (curb[i.saturating_sub(1)], curb[(i + 1).min(curb.len() - 1)]);
                        if i > 0 {
                            let d = sub(curb[i], curb[i - 1]);
                            along += dot(d, d).sqrt();
                        }
                        let back = add(curb[i], scale(toward(p, q, false), KERB));
                        Rail {
                            s: along,
                            foot: at(curb[i], y),
                            top: at(curb[i], top),
                            back: at(back, top),
                        }
                    })
                    .collect();
                let mut ring: Vec<V2> = rails.iter().map(|r| [r.back[0], r.back[2]]).collect();
                ring.extend(outer.iter().rev());
                drawing.floor(&profile.paving, &ring, top);
                let seed = paint::seed(&self.roads[a.road].entity.id) ^ 5;
                kerb(drawing, &profile.curb, &rails, profile.weather, seed);
            } else if walk {
                let mut ring = curb.clone();
                ring.extend(outer.iter().rev());
                drawing.floor(&profile.paving, &ring, top);
                for w in curb.windows(2) {
                    let face = toward(w[0], w[1], true);
                    drawing.wall(&profile.curb, w[0], w[1], [y, top], face);
                }
            }
            let (edge, height) = if walk { (&outer, top) } else { (&curb, y) };
            for w in edge.windows(2) {
                let face = toward(w[0], w[1], false);
                drawing.wall(&profile.curb, w[0], w[1], [y - DEPTH, height], face);
            }
            pavement.extend(curb);
        }
        // The widest road paves the intersection.
        let widest = node
            .legs
            .iter()
            .max_by(|a, b| a.half.total_cmp(&b.half))
            .unwrap();
        drawing.floor(&self.roads[widest.road].profile.asphalt, &pavement, y);
    }
}

/// How wide the stones along a kerb are, and how long.
const KERB: f32 = 0.15;
const STONE: f32 = 1.2;

/// A kerb's line at one place: the foot of its face, the corner above it, and
/// the back of the stone.
#[derive(Clone, Copy)]
struct Rail {
    s: f32,
    foot: V3,
    top: V3,
    back: V3,
}

/// Kerb stones along the rails. Age chips their corners, shifts them out of
/// line and lifts some; the joints between them are always there.
fn kerb(drawing: &mut Drawing, material: &str, rails: &[Rail], weather: f32, seed: u32) {
    let (Some(first), Some(last)) = (rails.first(), rails.last()) else {
        return;
    };
    // Where to cut: the rails, the joints, and often enough to show chips.
    let mut cuts: Vec<f32> = rails.iter().map(|r| r.s).collect();
    let mut stone = (first.s / STONE).ceil();
    while stone * STONE < last.s {
        let joint = stone * STONE;
        cuts.extend([joint - 0.015, joint, joint + 0.015]);
        stone += 1.;
    }
    if weather > 0. {
        let steps = ((last.s - first.s) / 0.25) as usize;
        cuts.extend((1..steps).map(|k| first.s + k as f32 * 0.25));
    }
    cuts.retain(|&s| s >= first.s && s <= last.s);
    cuts.sort_by(f32::total_cmp);
    cuts.dedup_by(|a, b| (*a - *b).abs() < 0.004);
    let mix = |a: V3, b: V3, t: f32| -> V3 { std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t) };
    let mut rail = 0;
    let section: Vec<[V3; 4]> = cuts
        .iter()
        .map(|&s| {
            while rail + 2 < rails.len() && rails[rail + 1].s < s {
                rail += 1;
            }
            let (a, b) = (rails[rail], rails[(rail + 1).min(rails.len() - 1)]);
            let t = ((s - a.s) / (b.s - a.s).max(1e-4)).clamp(0., 1.);
            let [foot, top, back] = [
                mix(a.foot, b.foot, t),
                mix(a.top, b.top, t),
                mix(a.back, b.back, t),
            ];
            let across: V3 = std::array::from_fn(|i| (back[i] - top[i]) / KERB);
            let joint = ((s / STONE).round() * STONE - s).abs() < 0.006;
            let bump = noise([s, 0.5], [0.22, 1.], seed);
            let chip = 0.012
                + weather * 0.09 * (bump - 0.62).max(0.) * 2.5
                + if joint { 0.02 } else { 0. };
            let shift = weather * 0.02 * (noise([s, 7.5], [0.9, 1.], seed) - 0.5);
            let lift = weather * 0.012 * noise([(s / STONE).floor(), 3.], [1., 1.], seed);
            let at = |p: V3, over: f32, up: f32| -> V3 {
                let mut q: V3 = std::array::from_fn(|i| p[i] + across[i] * over);
                q[1] += up;
                q
            };
            [
                at(foot, shift, 0.),
                at(top, shift, lift - chip),
                at(top, shift + chip, lift),
                at(back, 0., lift),
            ]
        })
        .collect();
    let road = {
        let r = rails[0];
        [r.top[0] - r.back[0], r.top[2] - r.back[2]]
    };
    for w in section.windows(2) {
        for i in 0..3 {
            let toward = [
                [road[0], 0., road[1]],
                [road[0], KERB, road[1]],
                [0., 1., 0.],
            ][i];
            drawing.quad(
                material,
                [w[0][i], w[1][i], w[1][i + 1], w[0][i + 1]],
                toward,
            );
        }
    }
}

/// The paving behind a kerb along the road, from `edge` to `far`, `side` being
/// the way from the kerb into the paving. An `outer` paving ends unevenly.
#[allow(clippy::too_many_arguments)]
fn paved(
    drawing: &mut Drawing,
    profile: &RoadProfile,
    seed: u32,
    stations: &[Station],
    [edge, far]: [f32; 2],
    side: f32,
    outer: bool,
) {
    let (curb, weather) = (profile.curb_height, profile.weather);
    let back = edge + KERB * side;
    let rails: Vec<Rail> = stations
        .iter()
        .map(|x| Rail {
            s: x.s,
            foot: x.point(edge, 0.),
            top: x.point(edge, curb),
            back: x.point(back, curb),
        })
        .collect();
    kerb(drawing, &profile.curb, &rails, weather, seed);
    if !outer {
        strip(drawing, &profile.paving, stations, [back, far], curb);
        return;
    }
    let (from, to) = (stations[0].s, stations[stations.len() - 1].s);
    // The ends stay put, to meet the intersection's corners.
    let reach = |s: f32| {
        let fade = ((s - from).min(to - s) / 1.5).clamp(0., 1.);
        far + side * weather * fade * 0.16 * (noise([s, 11.5], [0.35, 1.], seed) - 0.6)
    };
    for w in stations.windows(2) {
        let parts = if weather > 0. {
            ((w[1].s - w[0].s) / 0.35).ceil().max(1.) as usize
        } else {
            1
        };
        let at = |k: usize| {
            let t = k as f32 / parts as f32;
            let s = w[0].s + (w[1].s - w[0].s) * t;
            let point = |o: f32, up: f32| {
                let (a, b) = (w[0].point(o, up), w[1].point(o, up));
                std::array::from_fn::<f32, 3, _>(|i| a[i] + (b[i] - a[i]) * t)
            };
            let end = reach(s);
            let mut base = point(end, 0.);
            base[1] -= DEPTH;
            (point(back, curb), point(end, curb), base)
        };
        let toward = scale(right(w[0].d), side);
        for k in 0..parts {
            let (a, b) = (at(k), at(k + 1));
            drawing.quad(&profile.paving, [a.0, b.0, b.1, a.1], [0., 1., 0.]);
            drawing.quad(
                &profile.curb,
                [a.2, b.2, b.1, a.1],
                [toward[0], 0., toward[1]],
            );
        }
    }
}

/// A strip between two offsets to the right of the axis, `lift` above it.
fn strip(
    drawing: &mut Drawing,
    material: &str,
    stations: &[Station],
    [near, far]: [f32; 2],
    lift: f32,
) {
    for w in stations.windows(2) {
        let edge = |x: &Station, o: f32| x.point(o, lift);
        drawing.quad(
            material,
            [
                edge(&w[0], near),
                edge(&w[1], near),
                edge(&w[1], far),
                edge(&w[0], far),
            ],
            [0., 1., 0.],
        );
    }
}

/// A vertical face along the axis at an offset, facing right (1) or left (-1).
fn face(
    drawing: &mut Drawing,
    material: &str,
    stations: &[Station],
    offset: f32,
    [bottom, top]: [f32; 2],
    side: f32,
) {
    for w in stations.windows(2) {
        // Below the surface the sides reach the level base, so a banked road
        // stands on a solid wedge.
        let low = |x: &Station| {
            if bottom < 0. {
                at(add(x.p, scale(right(x.d), offset)), x.y + bottom)
            } else {
                x.point(offset, bottom)
            }
        };
        let toward = scale(right(w[0].d), side);
        drawing.quad(
            material,
            [
                low(&w[0]),
                low(&w[1]),
                w[1].point(offset, top),
                w[0].point(offset, top),
            ],
            [toward[0], 0., toward[1]],
        );
    }
}

/// How a road's end meets what is there.
#[derive(Clone, Copy, PartialEq)]
enum End {
    Open,
    /// A crosswalk and stop line.
    Stop,
    /// A crosswalk before a roundabout.
    Yield,
}

/// Which turn lane a road's approaches get: -1 left, 1 right.
fn pocket(profile: &RoadProfile) -> Option<f32> {
    if profile.turn_lane <= 0. {
        None
    } else if profile.median >= 2.5 {
        Some(-1.)
    } else {
        (profile.parking >= 2.2).then_some(1.)
    }
}

/// A slip lane's lines: dashed beside the through lanes, solid outside.
fn slip_surface(road: &Road) -> String {
    let profile = road.profile;
    if !profile.markings || !Sheet::accepts(&profile.asphalt) {
        return profile.asphalt.clone();
    }
    let half = profile.width() / 2.;
    let mut sheet = Sheet::new(&profile.asphalt);
    let mut dashed = paint::paint(&profile.white, [-half + 0.1, -half + 0.24], [0., 1e5]);
    dashed.repeat = [DASHES, 3., 0., 0.];
    let solid = paint::paint(&profile.white, [half - 0.27, half - 0.13], [0., 1e5]);
    sheet.recipe = surface::Recipe {
        width: profile.width(),
        lanes: vec![0.],
        age: profile.weather,
        grain: profile.grain,
        wear: profile.wear,
        seed: paint::seed(&road.entity.id) ^ 7,
        marks: vec![dashed, solid],
        ..Default::default()
    };
    sheet.material()
}

/// The lane of a ramp alongside the road it joins.
fn slip_lane(host: &Road, ramp: &Road, slip: Slip, drawing: &mut Drawing) {
    let half = host.profile.width() / 2.;
    let wide = ramp.profile.width();
    let total = slip.lane + slip.taper;
    let count = (total / STEP).ceil() as usize;
    let at_u = |u: f32| {
        let x = host.axis.sample(slip.s + slip.way * u);
        let w = wide * (1. - ((u - slip.lane) / slip.taper).clamp(0., 1.));
        let point = |offset: f32| add(x.p, scale(right(x.d), slip.side * offset));
        (x.y, point(half), point(half + w), right(x.d))
    };
    let material = slip_surface(ramp);
    for i in 0..count {
        let (a, b) = (
            at_u(total * i as f32 / count as f32),
            at_u(total * (i + 1) as f32 / count as f32),
        );
        // The outer edge is the sheet's right.
        let (inner, outer) = if slip.side > 0. {
            (-wide / 2., wide / 2.)
        } else {
            (wide / 2., -wide / 2.)
        };
        let v = |k: usize| total * k as f32 / count as f32;
        let corners = [at(a.1, a.0), at(b.1, b.0), at(b.2, b.0), at(a.2, a.0)];
        let uvs = [
            [inner, v(i)],
            [inner, v(i + 1)],
            [outer, v(i + 1)],
            [outer, v(i)],
        ];
        drawing.textured(&material, corners, uvs, [0., 1., 0.]);
        let out = scale(a.3, slip.side);
        drawing.quad(
            &ramp.profile.curb,
            [
                at(a.2, a.0 - DEPTH),
                at(b.2, b.0 - DEPTH),
                at(b.2, b.0),
                at(a.2, a.0),
            ],
            [out[0], 0., out[1]],
        );
    }
}

/// The part of a road between its intersections.
fn section(road: &Road, ends: [End; 2], openings: &[(f32, [f32; 2])], drawing: &mut Drawing) {
    let profile = road.profile;
    let axis = &road.axis;
    let [from, to] = [road.setback[0], axis.length - road.setback[1]];
    if to - from < 0.05 {
        return;
    }
    let all = axis.span(from, to);
    let half = profile.width() / 2.;
    let curb = profile.curb_height;
    for side in [-1., 1.] {
        let edge = half * side;
        let outer = (half + profile.sidewalk) * side;
        let top = if profile.sidewalk > 0. { curb } else { 0. };
        if profile.sidewalk >= 2. * KERB {
            let seed = paint::seed(&road.entity.id) ^ if side > 0. { 1 } else { 2 };
            paved(drawing, profile, seed, &all, [edge, outer], side, true);
            continue;
        }
        if profile.sidewalk > 0. {
            strip(drawing, &profile.paving, &all, [edge, outer], curb);
            face(drawing, &profile.curb, &all, edge, [0., curb], -side);
        }
        face(drawing, &profile.curb, &all, outer, [-DEPTH, top], side);
    }
    // Underside, seen from below a bridge.
    for w in all.windows(2) {
        let out = half + profile.sidewalk;
        let edge = |x: &Station, o: f32| at(add(x.p, scale(right(x.d), o)), x.y - DEPTH);
        drawing.quad(
            &profile.curb,
            [
                edge(&w[0], -out),
                edge(&w[1], -out),
                edge(&w[1], out),
                edge(&w[0], out),
            ],
            [0., -1., 0.],
        );
    }
    let crossings = ends.map(|e| e != End::Open);
    let pocket = pocket(profile).filter(|_| to - from > profile.turn_lane + 2. * STOP);
    // How much of the road before each end the turn lane takes.
    let taken = |end: usize| {
        if ends[end] == End::Stop && pocket.is_some() {
            profile.turn_lane
        } else {
            0.
        }
    };
    let median = profile.median / 2.;
    // Where the two directions divide, left to right.
    let divide = -half
        + profile.parking
        + profile.bike
        + profile.lanes_back as f32 * profile.lane_width
        + median;
    if profile.median > 0. {
        let cut = |end: usize| {
            let turning = if pocket == Some(-1.) { taken(end) } else { 0. };
            if crossings[end] { STOP + turning } else { 0. }
        };
        let island = axis.span(from + cut(0), (to - cut(1)).max(from));
        if island.last().unwrap().s > island[0].s + 0.5 {
            let [left, rightward] = [divide - median, divide + median];
            if median >= 2. * KERB {
                let seed = paint::seed(&road.entity.id);
                paved(
                    drawing,
                    profile,
                    seed ^ 3,
                    &island,
                    [left, divide],
                    1.,
                    false,
                );
                paved(
                    drawing,
                    profile,
                    seed ^ 4,
                    &island,
                    [rightward, divide],
                    -1.,
                    false,
                );
            } else {
                strip(drawing, &profile.paving, &island, [left, rightward], curb);
                face(drawing, &profile.curb, &island, left, [0., curb], -1.);
                face(drawing, &profile.curb, &island, rightward, [0., curb], 1.);
            }
        }
    }
    surface_of(road, ends, openings, drawing);
    sweeps(road, drawing);
    if profile.shoulder > 0. {
        verge(road, &all, drawing);
    }
}

/// A soft edge of uneven width that sinks under the levelled ground, so the
/// terrain meets the road along a ragged line.
fn verge(road: &Road, all: &[Station], drawing: &mut Drawing) {
    let profile = road.profile;
    let half = profile.width() / 2. + profile.sidewalk;
    let wide = |x: &Station, side: f32| {
        let wobble = (x.s * 0.9 + side).sin() * 0.25 + (x.s * 0.37 - side * 2.).sin() * 0.2;
        half + profile.shoulder * (1. + wobble)
    };
    let fine = road.axis.span(all[0].s, all[all.len() - 1].s);
    let steps = ((fine[fine.len() - 1].s - fine[0].s) / 1.5).ceil().max(1.) as usize;
    let points: Vec<Station> = (0..=steps)
        .map(|i| {
            let s = fine[0].s + (fine[fine.len() - 1].s - fine[0].s) * i as f32 / steps as f32;
            road.axis.sample(s)
        })
        .collect();
    for w in points.windows(2) {
        for side in [-1., 1.] {
            drawing.quad(
                &profile.curb,
                [
                    w[0].point(side * half, 0.),
                    w[1].point(side * half, 0.),
                    w[1].point(side * wide(&w[1], side), -0.18),
                    w[0].point(side * wide(&w[0], side), -0.18),
                ],
                [0., 1., 0.],
            );
        }
    }
}

/// The driving surface, with lane lines, turn arrows, stop lines and
/// crosswalks baked into its textures.
fn surface_of(road: &Road, ends: [End; 2], openings: &[(f32, [f32; 2])], drawing: &mut Drawing) {
    let profile = road.profile;
    let axis = &road.axis;
    let [from, to] = [road.setback[0], axis.length - road.setback[1]];
    let half = profile.width() / 2.;
    let plain = !profile.markings
        && profile.ruts == 0.
        && profile.grain == 0.
        && profile.weather == 0.
        && profile.layers.is_empty();
    if plain || !Sheet::accepts(&profile.asphalt) {
        strip(
            drawing,
            &profile.asphalt,
            &axis.span(from, to),
            [-half, half],
            0.,
        );
        return;
    }
    let crossings = ends.map(|e| e != End::Open);
    let pocket = pocket(profile).filter(|_| to - from > profile.turn_lane + 2. * STOP);
    let taken = |end: usize| {
        if ends[end] == End::Stop && pocket.is_some() {
            profile.turn_lane
        } else {
            0.
        }
    };
    let median = profile.median / 2.;
    let divide = -half
        + profile.parking
        + profile.bike
        + profile.lanes_back as f32 * profile.lane_width
        + median;
    // Lines stop short of crosswalks.
    let lines_from = from + if crossings[0] { STOP } else { 0. };
    let lines_to = to - if crossings[1] { STOP } else { 0. };
    // Color, offset, width and whether dashed.
    let mut lines: Vec<(&str, f32, f32, bool)> = Vec::new();
    // Polygons of `[offset, s]` that appear once.
    let mut marks: Vec<(&str, Vec<V2>)> = Vec::new();
    let rect =
        |x: [f32; 2], s: [f32; 2]| vec![[x[0], s[0]], [x[1], s[0]], [x[1], s[1]], [x[0], s[1]]];
    if profile.markings {
        let two_way = profile.lanes_back > 0 && profile.lanes_forward > 0;
        if two_way && profile.median == 0. {
            lines.push((&profile.yellow, divide - 0.12, 0.1, false));
            lines.push((&profile.yellow, divide + 0.12, 0.1, false));
        }
        for (lanes, side) in [(profile.lanes_back, -1.), (profile.lanes_forward, 1.)] {
            for lane in 1..lanes {
                let offset = divide + side * (median + lane as f32 * profile.lane_width);
                lines.push((&profile.white, offset, 0.12, true));
            }
        }
        for side in [-1., 1.] {
            let inset = profile.parking + profile.bike;
            let offset = side * (half - inset.max(0.25));
            lines.push((&profile.white, offset, 0.12, false));
            if profile.bike > 0. && profile.parking > 0. {
                lines.push((&profile.white, side * (half - profile.parking), 0.12, false));
            }
        }
        for end in 0..2 {
            let along = |d: f32| if end == 0 { from + d } else { to - d };
            let span = |a: f32, b: f32| [along(a).min(along(b)), along(a).max(along(b))];
            // Arriving traffic runs backward at the start, forward at the end.
            let travel = if end == 1 { 1. } else { -1. };
            if let (Some(bend), true) = (pocket, taken(end) > 0.) {
                let length = taken(end);
                let center = if bend < 0. {
                    for (paint, x) in [
                        (&profile.yellow, divide - travel * median),
                        (&profile.white, divide + travel * median),
                    ] {
                        marks.push((paint, rect([x - 0.06, x + 0.06], span(STOP, STOP + length))));
                    }
                    divide
                } else {
                    travel * (half - profile.parking / 2.)
                };
                let tail = along(STOP + 7.);
                // The arrow's own frame: ahead, and out to the turn.
                let p =
                    |ahead: f32, out: f32| [center + travel * bend * out, tail + travel * ahead];
                for ring in [
                    vec![p(0., -0.1), p(2., -0.1), p(2., 0.1), p(0., 0.1)],
                    vec![p(1.7, 0.1), p(2., 0.1), p(2., 0.6), p(1.7, 0.6)],
                    vec![p(1.45, 0.5), p(2.25, 0.5), p(1.85, 1.1)],
                ] {
                    marks.push((&profile.white, ring));
                }
            }
            if !crossings[end] || to - from < STOP * 2. {
                continue;
            }
            let mut offset = -half + 0.4;
            while offset + 0.5 <= half - 0.3 {
                let zebra = span(0.8, 0.8 + CROSSWALK);
                marks.push((&profile.white, rect([offset, offset + 0.5], zebra)));
                offset += 1.;
            }
            // Across the lanes that arrive here.
            let inset = profile.parking + profile.bike;
            let across = if end == 1 {
                [divide + median, half - inset]
            } else {
                [-half + inset, divide - median]
            };
            if across[1] - across[0] <= 0.5 {
                continue;
            }
            if ends[end] == End::Stop {
                marks.push((&profile.white, rect(across, span(STOP - 0.4, STOP))));
            } else {
                // Give way: a dashed line where the circle begins.
                let mut x = across[0];
                while x < across[1] {
                    let dash = [x, (x + 0.5).min(across[1])];
                    marks.push((&profile.white, rect(dash, span(0.1, 0.45))));
                    x += 0.9;
                }
            }
        }
    }
    // Where traffic runs.
    let mut lanes = Vec::new();
    for (count, side) in [(profile.lanes_back, -1.), (profile.lanes_forward, 1.)] {
        for lane in 0..count {
            lanes.push(divide + side * (median + (lane as f32 + 0.5) * profile.lane_width));
        }
    }
    let mut sheet = Sheet::new(&profile.asphalt);
    let mut all: Vec<Mark> = Vec::new();
    for &(color, offset, width, dashed) in &lines {
        let x = [offset - width / 2., offset + width / 2.];
        let side = offset.signum();
        let edge = !dashed
            && (offset.abs() - (half - (profile.parking + profile.bike).max(0.25))).abs() < 0.01;
        // Edge lines break where slip lanes join.
        let mut gaps: Vec<[f32; 2]> = openings
            .iter()
            .filter(|o| edge && o.0 == side)
            .map(|o| o.1)
            .collect();
        gaps.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let mut s = lines_from;
        for gap in gaps.into_iter().chain([[lines_to, lines_to]]) {
            let stop = gap[0].min(lines_to);
            if stop > s {
                let mut mark = paint::paint(color, x, [s, stop]);
                if dashed {
                    mark.repeat = [DASHES, 3., 0., 0.];
                }
                all.push(mark);
            }
            s = s.max(gap[1]);
        }
    }
    for (color, ring) in &marks {
        // Marks are rectangles or triangles.
        let range = |k: usize| {
            ring.iter().fold([f32::MAX, f32::MIN], |r, p| {
                [r[0].min(p[k]), r[1].max(p[k])]
            })
        };
        let mut mark = paint::paint(color, range(0), range(1));
        if ring.len() == 3 {
            mark.kind = surface::TRIANGLE;
            mark.rect = [ring[0][0], ring[0][1], ring[1][0], ring[1][1]];
            mark.repeat = [ring[2][0], ring[2][1], 0., 0.];
        }
        all.push(mark);
    }
    all.extend(layers(profile, axis.length, &mut sheet));
    sheet.recipe = surface::Recipe {
        width: profile.width(),
        lanes: if profile.traffic_marks {
            lanes
        } else {
            Vec::new()
        },
        age: profile.weather,
        grain: profile.grain,
        rut: profile.ruts,
        wear: profile.wear,
        upright: false,
        seed: paint::seed(&road.entity.id),
        marks: Vec::new(),
    };
    // A surface holds so many layers; a long road with more is cut up.
    let mut spans = vec![[from, to]];
    let mut parts = Vec::new();
    while let Some([a, b]) = spans.pop() {
        let here: Vec<Mark> = all
            .iter()
            .filter(|m| {
                let [s0, s1] = if m.kind == surface::TRIANGLE {
                    let s = [m.rect[1], m.rect[3], m.repeat[1]];
                    [s[0].min(s[1]).min(s[2]), s[0].max(s[1]).max(s[2])]
                } else {
                    [m.rect[2], m.rect[3]]
                };
                s1 > a && s0 < b
            })
            .copied()
            .collect();
        if here.len() > MARKS && b - a > 4. {
            let middle = (a + b) / 2.;
            spans.extend([[a, middle], [middle, b]]);
        } else {
            parts.push((a, b, here));
        }
    }
    for (a, b, here) in parts {
        let mut part = sheet.clone();
        part.recipe.marks = here;
        let material = part.material();
        for pair in axis.span(a, b).windows(2) {
            drawing.textured(
                &material,
                [
                    pair[0].point(-half, 0.),
                    pair[1].point(-half, 0.),
                    pair[1].point(half, 0.),
                    pair[0].point(half, 0.),
                ],
                [
                    [-half, pair[0].s],
                    [-half, pair[1].s],
                    [half, pair[1].s],
                    [half, pair[0].s],
                ],
                [0., 1., 0.],
            );
        }
    }
}

/// A profile's own layers, in surface meters.
fn layers(profile: &RoadProfile, length: f32, sheet: &mut Sheet) -> Vec<Mark> {
    let half = profile.width() / 2.;
    profile
        .layers
        .iter()
        .map(|layer| {
            let across = |x: f32| match layer.from {
                Anchor::Center => x,
                Anchor::Left => x - half,
                Anchor::Right => half - x,
            };
            let along = |s: f32| if s < 0. { length + s } else { s };
            let x = layer
                .across
                .map_or([-half, half], |[a, b]| [across(a), across(b)]);
            let s = layer.along.map_or([0., 1e5], |[a, b]| [along(a), along(b)]);
            let color = layer.color.as_deref().and_then(paint::rgb);
            let [r, g, b] = color.unwrap_or([0.; 3]);
            let [ps, on_s] = layer.every_along.unwrap_or([0.; 2]);
            let [px, on_x] = layer.every_across.unwrap_or([0.; 2]);
            let mut mark = Mark {
                kind: match layer.shape {
                    Shape::Rect => surface::RECT,
                    Shape::Ellipse => surface::ELLIPSE,
                    Shape::Triangle => surface::TRIANGLE,
                },
                rect: [
                    x[0].min(x[1]),
                    x[0].max(x[1]),
                    s[0].min(s[1]),
                    s[0].max(s[1]),
                ],
                repeat: [ps, on_s, px, on_x],
                color: [r, g, b, color.map_or(0., |_| layer.opacity.clamp(0., 1.))],
                height: layer.height,
                roughness: layer.roughness.unwrap_or(-1.),
                metallic: layer.metallic,
                slot: layer
                    .material
                    .as_deref()
                    .and_then(|m| sheet.slot(m))
                    .unwrap_or(-1),
                slant: layer.slant,
                wears: layer.wears,
            };
            if let (Shape::Triangle, Some(p)) = (layer.shape, layer.points) {
                mark.rect = [
                    across(p[0][0]),
                    along(p[0][1]),
                    across(p[1][0]),
                    along(p[1][1]),
                ];
                mark.repeat = [across(p[2][0]), along(p[2][1]), 0., 0.];
            }
            mark
        })
        .collect()
}

/// The profile's box sections along the road.
fn sweeps(road: &Road, drawing: &mut Drawing) {
    let axis = &road.axis;
    let [from, to] = [road.setback[0], axis.length - road.setback[1]];
    for sweep in &road.profile.sweeps {
        let [period, on] = sweep.every.unwrap_or([to - from, to - from]);
        let mut start = from;
        let mut count = 0;
        while start < to - 0.01 && count < 5000 {
            let stations = axis.span(start, (start + on).min(to));
            let x = [
                sweep.across - sweep.width / 2.,
                sweep.across + sweep.width / 2.,
            ];
            let corner = |s: &Station, (i, up): (usize, f32)| s.point(x[i], up);
            let (low, high) = (sweep.bottom, sweep.height);
            let material = &sweep.material;
            for w in stations.windows(2) {
                let side = right(w[0].d);
                let faces = [
                    ([(0, high), (1, high)], [0., 1., 0.]),
                    ([(0, low), (1, low)], [0., -1., 0.]),
                    ([(0, low), (0, high)], [-side[0], 0., -side[1]]),
                    ([(1, low), (1, high)], [side[0], 0., side[1]]),
                ];
                for ([a, b], toward) in faces {
                    drawing.quad(
                        material,
                        [
                            corner(&w[0], a),
                            corner(&w[0], b),
                            corner(&w[1], b),
                            corner(&w[1], a),
                        ],
                        toward,
                    );
                }
            }
            for (station, way) in [(stations[0], -1.), (stations[stations.len() - 1], 1.)] {
                drawing.quad(
                    material,
                    [(0, low), (1, low), (1, high), (0, high)].map(|c| corner(&station, c)),
                    [station.d[0] * way, 0., station.d[1] * way],
                );
            }
            start += period.max(0.2);
            count += 1;
        }
    }
}

/// The highest terrain under a point.
pub fn ground(project: &Project, p: V2) -> Option<f32> {
    project
        .entities
        .values()
        .filter_map(|e| {
            let EntityKind::Terrain {
                width,
                depth,
                spacing,
                heights,
                ..
            } = &e.kind
            else {
                return None;
            };
            let t = &e.transform;
            if e.hidden || t.rotation != [0.; 3] {
                return None;
            }
            let x = (p[0] - t.translation[0]) / (spacing * t.scale[0]);
            let z = (p[1] - t.translation[2]) / (spacing * t.scale[2]);
            let (w, d) = (*width as usize, *depth as usize);
            if x < 0. || z < 0. || x > (w - 1) as f32 || z > (d - 1) as f32 {
                return None;
            }
            let (i, k) = ((x as usize).min(w - 2), (z as usize).min(d - 2));
            let (fx, fz) = (x - i as f32, z - k as f32);
            let h = |i: usize, k: usize| heights.get(k * w + i).copied().unwrap_or(0.);
            let near = h(i, k) + (h(i + 1, k) - h(i, k)) * fx;
            let far = h(i, k + 1) + (h(i + 1, k + 1) - h(i, k + 1)) * fx;
            Some(t.translation[1] + (near + (far - near) * fz) * t.scale[1])
        })
        .reduce(f32::max)
}

fn piers(project: &Project, road: &Road, drawing: &mut Drawing) {
    let mut s = road.setback[0] + 10.;
    while s < road.axis.length - road.setback[1] - 5. {
        let x = road.axis.sample(s);
        s += 20.;
        let Some(floor) = ground(project, x.p) else {
            continue;
        };
        let top = x.y - DEPTH;
        if x.y - floor < PIER_FROM {
            continue;
        }
        let side = right(x.d);
        let across = (road.profile.width() / 2.).min(4.);
        let corner = |a: f32, b: f32| add(x.p, add(scale(x.d, a), scale(side, b)));
        let ring = [
            corner(-0.6, -across),
            corner(0.6, -across),
            corner(0.6, across),
            corner(-0.6, across),
        ];
        for i in 0..4 {
            let (a, b) = (ring[i], ring[(i + 1) % 4]);
            let out = sub(scale(add(a, b), 0.5), x.p);
            drawing.wall(&road.profile.curb, a, b, [floor - 0.2, top], out);
        }
    }
}

fn furnish(road: &Road, out: &mut Vec<Entity>, placements: &mut Vec<Placement>) {
    for (n, item) in road.furniture.iter().enumerate() {
        let sides: &[f32] = match item.side {
            Side::Left => &[-1.],
            Side::Right => &[1.],
            Side::Both => &[-1., 1.],
        };
        for &side in sides {
            let mut s = road.setback[0] + item.spacing / 2.;
            let mut count = 0;
            while s < road.axis.length - road.setback[1] && count < 2000 {
                let x = road.axis.sample(s);
                let offset = side * (road.profile.width() / 2. + item.offset);
                let facing = scale(right(x.d), -side);
                let raised = if road.profile.sidewalk > 0. && item.offset >= 0. {
                    road.profile.curb_height
                } else {
                    0.
                };
                let transform = Transform {
                    translation: x.point(offset, raised),
                    rotation: [0., facing[0].atan2(facing[1]) + item.yaw, 0.],
                    scale: [1.; 3],
                };
                let id = format!("{}#f{n}-{}-{count}", road.entity.id, (side > 0.) as u8);
                if let Some(prefab) = &item.prefab {
                    placements.push(Placement {
                        id,
                        prefab: prefab.clone(),
                        pivot: item.pivot,
                        transform,
                        hidden: false,
                        group: road.entity.group.clone(),
                    });
                } else if let Some(asset) = &item.asset {
                    let mut prop = Entity::new(
                        id,
                        road.entity.name.clone(),
                        EntityKind::LinkedProp {
                            asset: asset.clone(),
                            source: None,
                        },
                    );
                    prop.transform = transform;
                    out.push(prop);
                }
                s += item.spacing.max(0.5);
                count += 1;
            }
        }
    }
}

/// A drivable path, for traffic and navigation.
#[derive(Debug, Clone, Serialize)]
pub struct Lane {
    /// The road, or the intersection a turn crosses.
    pub on: String,
    pub points: Vec<V3>,
    /// Lanes this one continues into, by index.
    pub next: Vec<usize>,
    /// For a lane across an intersection: `left`, `through`, `right` or
    /// `u_turn`. For a turn lane: the turn it is for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub turn: Option<&'static str>,
    /// The lane a turn lane or a ramp branches from or merges into.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub beside: Option<usize>,
}

/// An approach to an intersection.
#[derive(Clone, Copy)]
struct Arrival {
    lane: usize,
    road: usize,
    /// 0 for the lane by the median.
    rank: u32,
    lanes: u32,
    /// A turn lane of this intersection's, and whether it has one at all.
    only: Option<&'static str>,
    pocket: Option<&'static str>,
}

/// Traffic signals: which roads go together.
#[derive(Debug, Serialize)]
pub struct Signal {
    pub node: String,
    pub phases: [Vec<String>; 2],
}

fn turn(from: V3, to: V3) -> &'static str {
    let (a, b) = ([from[0], from[2]], [to[0], to[2]]);
    let angle = cross(a, b).atan2(dot(a, b));
    if angle.abs() < 0.6 {
        "through"
    } else if angle.abs() > 2.8 {
        "u_turn"
    } else if angle > 0. {
        "right"
    } else {
        "left"
    }
}

impl Network<'_> {
    /// Lane center lines and the turns that join them at intersections.
    pub fn lanes(&self) -> Vec<Lane> {
        let mut lanes: Vec<Lane> = Vec::new();
        let mut arriving: BTreeMap<&str, Vec<Arrival>> = BTreeMap::new();
        let mut leaving: BTreeMap<&str, Vec<(usize, usize)>> = BTreeMap::new();
        // Outermost lane each way of every road, for ramps to join.
        let mut outer: BTreeMap<(usize, bool), usize> = BTreeMap::new();
        let mut ramps: Vec<(usize, Slip)> = Vec::new();
        for (r, road) in self.roads.iter().enumerate() {
            let profile = road.profile;
            let [from, to] = [road.setback[0], road.axis.length - road.setback[1]];
            if to - from < 0.05 {
                continue;
            }
            let line = |offset: f32, from: f32, to: f32| -> Vec<V3> {
                road.axis
                    .span(from, to)
                    .iter()
                    .map(|x| x.point(offset, 0.))
                    .collect()
            };
            if let Some(slip) = road.slip {
                // One lane, towards the main road or away from it.
                let mut points = line(0., from, to);
                if slip.exit {
                    points.reverse();
                }
                let index = lanes.len();
                if slip.exit {
                    arriving.entry(road.from).or_default().push(Arrival {
                        lane: index,
                        road: r,
                        rank: 0,
                        lanes: 1,
                        only: None,
                        pocket: None,
                    });
                } else {
                    leaving.entry(road.from).or_default().push((index, r));
                }
                ramps.push((index, slip));
                lanes.push(Lane {
                    on: road.entity.id.clone(),
                    points,
                    next: Vec::new(),
                    turn: None,
                    beside: None,
                });
                continue;
            }
            let ends = self.ends(road);
            let divide = -profile.width() / 2.
                + profile.parking
                + profile.bike
                + profile.lanes_back as f32 * profile.lane_width
                + profile.median / 2.;
            for (count, side) in [(profile.lanes_forward, 1.), (profile.lanes_back, -1.)] {
                let (mut start, mut end) = (road.from, road.to);
                let far = if side > 0. { 1 } else { 0 };
                if side < 0. {
                    std::mem::swap(&mut start, &mut end);
                }
                let extra = pocket(profile).filter(|_| {
                    count > 0 && ends[far] == End::Stop && to - from > profile.turn_lane + 2. * STOP
                });
                let name = extra.map(|bend| if bend < 0. { "left" } else { "right" });
                let mut first = None;
                for rank in 0..count {
                    let offset = divide
                        + side * (profile.median / 2. + (rank as f32 + 0.5) * profile.lane_width);
                    let mut points = line(offset, from, to);
                    if side < 0. {
                        points.reverse();
                    }
                    let index = lanes.len();
                    first.get_or_insert(index);
                    outer.insert((r, side > 0.), index);
                    leaving.entry(start).or_default().push((index, r));
                    arriving.entry(end).or_default().push(Arrival {
                        lane: index,
                        road: r,
                        rank,
                        lanes: count,
                        only: None,
                        pocket: name,
                    });
                    lanes.push(Lane {
                        on: road.entity.id.clone(),
                        points,
                        next: Vec::new(),
                        turn: None,
                        beside: None,
                    });
                }
                let (Some(bend), Some(name), Some(first)) = (extra, name, first) else {
                    continue;
                };
                let offset = if bend < 0. {
                    divide
                } else {
                    side * (profile.width() / 2. - profile.parking / 2.)
                };
                let near = if side > 0. {
                    [to - profile.turn_lane, to]
                } else {
                    [from, from + profile.turn_lane]
                };
                let mut points = line(offset, near[0], near[1]);
                if side < 0. {
                    points.reverse();
                }
                let beside = if bend < 0. {
                    first
                } else {
                    first + count as usize - 1
                };
                arriving.entry(end).or_default().push(Arrival {
                    lane: lanes.len(),
                    road: r,
                    rank: if bend < 0. { 0 } else { count - 1 },
                    lanes: count,
                    only: Some(name),
                    pocket: Some(name),
                });
                lanes.push(Lane {
                    on: road.entity.id.clone(),
                    points,
                    next: Vec::new(),
                    turn: Some(name),
                    beside: Some(beside),
                });
            }
        }
        for (index, slip) in ramps {
            // Forward traffic is on the right of the host.
            lanes[index].beside = outer.get(&(slip.host, slip.side > 0.)).copied();
        }
        let heading = |points: &[V3], from: usize| -> V3 {
            std::array::from_fn(|k| points[from + 1][k] - points[from][k])
        };
        for (id, node) in &self.nodes {
            for a in arriving.get(id).into_iter().flatten() {
                let count = lanes[a.lane].points.len();
                let din = heading(&lanes[a.lane].points, count - 2);
                let p = *lanes[a.lane].points.last().unwrap();
                let ways: Vec<(usize, &str)> = leaving
                    .get(id)
                    .into_iter()
                    .flatten()
                    // No turning back, except at a dead end.
                    .filter(|(_, to)| *to != a.road || node.degree() == 1)
                    .map(|&(b, _)| (b, turn(din, heading(&lanes[b].points, 0))))
                    .collect();
                let allowed = |way: &str| match a.only {
                    Some(only) => way == only,
                    None if node.control == Control::Roundabout || node.degree() < 3 => true,
                    None => match way {
                        "left" => a.rank == 0 && a.pocket != Some("left"),
                        "right" => a.rank + 1 == a.lanes && a.pocket != Some("right"),
                        _ => true,
                    },
                };
                let mut chosen: Vec<_> = ways.iter().filter(|w| allowed(w.1)).collect();
                // A lane with nowhere it may go may go anywhere.
                if chosen.is_empty() && a.only.is_none() {
                    chosen = ways.iter().collect();
                }
                for &(b, way) in chosen {
                    let q = lanes[b].points[0];
                    let points = if node.control == Control::Roundabout && node.ring > 0. {
                        // Anticlockwise seen from above: falling angles.
                        let radius = (node.ring + node.island) / 2.;
                        let angle = |v: V3| (v[2] - node.p[1]).atan2(v[0] - node.p[0]);
                        let start = angle(p) - 0.25;
                        let sweep = (start - (angle(q) + 0.25)).rem_euclid(TAU);
                        let steps = (sweep / 0.3).ceil().max(1.) as usize;
                        let mut points = vec![p];
                        points.extend((0..=steps).map(|k| {
                            let a = start - sweep * k as f32 / steps as f32;
                            at(add(node.p, scale([a.cos(), a.sin()], radius)), node.y)
                        }));
                        points.push(q);
                        points
                    } else {
                        (0..=8)
                            .map(|k| {
                                let t = k as f32 / 8.;
                                let u = 1. - t;
                                let c = at(node.p, node.y);
                                std::array::from_fn(|i| {
                                    u * u * p[i] + 2. * u * t * c[i] + t * t * q[i]
                                })
                            })
                            .collect()
                    };
                    let index = lanes.len();
                    lanes[a.lane].next.push(index);
                    lanes.push(Lane {
                        on: (*id).to_owned(),
                        points,
                        next: vec![b],
                        turn: Some(way),
                        beside: None,
                    });
                }
            }
        }
        lanes
    }

    /// Two phases at each signal: the roads in line with the first, and the
    /// rest.
    pub fn signals(&self) -> Vec<Signal> {
        self.nodes
            .iter()
            .filter(|(_, n)| n.control == Control::Signals && n.degree() >= 2)
            .map(|(id, node)| {
                let mut phases = [Vec::new(), Vec::new()];
                for leg in &node.legs {
                    let phase = usize::from(dot(leg.d, node.legs[0].d).abs() < 0.7);
                    phases[phase].push(self.roads[leg.road].entity.id.clone());
                }
                Signal {
                    node: (*id).to_owned(),
                    phases,
                }
            })
            .collect()
    }
}
