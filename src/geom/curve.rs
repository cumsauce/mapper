//! `curve`: an alignment through points, as civil engineers lay out a road, a
//! rail or a river: straights joined by clothoid transitions and arcs, then
//! graded with vertical parabolas and banked. Heavy numeric work, so it is
//! Rust; what it follows and what rides on it are the plugin's.
//!
//! In Luau (`curve` global):
//!
//! - `curve.new(points, radius, spiral)` returns `{stations, length,
//!   min_radius, pi, handle}`. `stations` is a list of `{s, p = {x, z}, y,
//!   d = {x, z}, tilt, lift}`; `handle` is what the other calls work on.
//!   Treat `stations` as read-only.
//! - `curve.sample(c, s)` is one station; `curve.span(c, from, to)` the
//!   stations from `from` to `to` with one at each end.
//! - `curve.grade(c, heights, {head, tail})` and `curve.bank(c, degrees,
//!   reach, {head, tail})` change it in place (refreshing `c.stations`).
//! - `curve.clone(c)` is an independent copy; `curve.max_grade(c)`.
use mlua::{AnyUserData, Lua, Table, UserData};

use crate::generate::draw::{add, cross, dot, length, scale, sub, unit};
use std::f32::consts::PI;

type V2 = [f32; 2];

/// Longest step between samples of an axis.
const STEP: f32 = 4.;

/// Widest gap allowed between a curve and its chords.
const SAG: f32 = 0.02;

/// Length of the vertical curves.
const CREST: f32 = 20.;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Station {
    s: f32,
    p: V2,
    y: f32,
    d: V2,
    tilt: f32,
    lift: f32,
}

/// An alignment: straights, clothoids and arcs through points, with grades and banking.
#[derive(Debug, Clone)]
struct Curve {
    stations: Vec<Station>,
    length: f32,
    min_radius: f32,
    pi: Vec<f32>,
}

impl UserData for Curve {}

impl Curve {
    fn new(points: &[V2], radius: f32, spiral: f32) -> Self {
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
        for i in 1..points.len().saturating_sub(1) {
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
            let shift = ls * ls / (24. * r);
            let k = ls / 2. - ls.powi(3) / (240. * r * r);
            let tangent = (r + shift) * (delta / 2.).tan() + k;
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
        Curve {
            length: s,
            stations,
            min_radius,
            pi: marks,
        }
    }

    fn sample(&self, s: f32) -> Station {
        let s = s.clamp(0., self.length);
        if self.stations.len() < 2 {
            let mut x = self.stations[0];
            x.s = s;
            return x;
        }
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
            x.tilt = roll.tan();
            x.lift = reach * x.tilt.abs();
        }
    }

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
        // The plates' edges exactly, so the road's ends are not read
        // between stations.
        all.extend([head, end]);
        all.sort_by(f32::total_cmp);
        all.dedup_by(|a, b| (*a - *b).abs() < 0.05);
        let slope = |i: usize| {
            let (a, b) = (knots[i], knots[i + 1]);
            (b.1 - a.1) / (b.0 - a.0).max(1e-3)
        };
        let height = |s: f32| {
            if knots.len() < 2 {
                return knots[0].1;
            }
            let i = knots
                .partition_point(|k| k.0 < s)
                .clamp(1, knots.len().max(2) - 1)
                - 1;
            let mut y = knots[i].1 + slope(i) * (s - knots[i].0);
            for k in 1..knots.len() - 1 {
                // Where an intersection's flat plate begins the road meets
                // it at its height: a curve there would lift the road's
                // end over the plate, leaving a step.
                let at = knots[k].0;
                if (head > 0.01 && (at - head).abs() < 1e-3)
                    || (tail > 0.01 && (at - end).abs() < 1e-3)
                {
                    continue;
                }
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

    fn span(&self, from: f32, to: f32) -> Vec<Station> {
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

    fn max_grade(&self) -> f32 {
        self.stations
            .windows(2)
            .map(|w| ((w[1].y - w[0].y) / (w[1].s - w[0].s).max(0.05)).abs())
            .fold(0., f32::max)
    }
}

/// The `curve` natives (see [`crate::api`]).
pub(crate) const LUAU: &[crate::api::Luau] = &[
    crate::api::luau(
        "curve.new",
        "(points: {Vec2}, radius: number, spiral: number) -> Curve",
        "An alignment of straights, clothoids and arcs through plan points.",
    ),
    crate::api::luau(
        "curve.sample",
        "(axis: Curve, s: number) -> Station",
        "The alignment at a distance along it.",
    ),
    crate::api::luau(
        "curve.span",
        "(axis: Curve, from: number, to: number) -> {Station}",
        "The stations between two distances, with both ends.",
    ),
    crate::api::luau(
        "curve.grade",
        "(axis: Curve, heights: {number}, ends: {number}) -> ()",
        "Give the alignment heights at its points, easing over `ends` meters at each end.",
    ),
    crate::api::luau(
        "curve.bank",
        "(axis: Curve, degrees: number, reach: number, ends: {number}) -> ()",
        "Bank the alignment into its curves.",
    ),
    crate::api::luau(
        "curve.clone",
        "(axis: Curve) -> Curve",
        "A copy to change on its own.",
    ),
    crate::api::luau(
        "curve.max_grade",
        "(axis: Curve) -> number",
        "The steepest grade along the alignment, as rise over run.",
    ),
];

/// Shapes the `curve` natives take and give.
pub(crate) const SHAPES: &[crate::api::Shape] = &[
    crate::api::shape(
        "Station",
        "{ s: number, p: Vec2, y: number, d: Vec2, tilt: number, lift: number }",
        "A point of an alignment: distance along it, plan point, height, direction, bank and lift.",
    ),
    crate::api::shape(
        "Curve",
        "{ stations: {Station}, length: number, min_radius: number, pi: {number} }",
        "An alignment from `curve.new`; pass it back to the other `curve` functions.",
    ),
];

fn station(lua: &Lua, x: &Station) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    t.set("s", x.s)?;
    t.set("p", x.p)?;
    t.set("y", x.y)?;
    t.set("d", x.d)?;
    t.set("tilt", x.tilt)?;
    t.set("lift", x.lift)?;
    Ok(t)
}

fn stations(lua: &Lua, all: &[Station]) -> mlua::Result<Table> {
    let list = lua.create_table_with_capacity(all.len(), 0)?;
    for x in all {
        list.push(station(lua, x)?)?;
    }
    Ok(list)
}

fn table(lua: &Lua, line: Curve) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    t.set("stations", stations(lua, &line.stations)?)?;
    t.set("length", line.length)?;
    t.set("min_radius", line.min_radius)?;
    t.set("pi", line.pi.clone())?;
    t.set("handle", lua.create_userdata(line)?)?;
    Ok(t)
}

fn handle(axis: &Table) -> mlua::Result<AnyUserData> {
    axis.get::<AnyUserData>("handle")
        .map_err(|_| mlua::Error::runtime("not an axis from curve.new"))
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    let curve_table = lua.create_table()?;
    curve_table.set(
        "new",
        lua.create_function(|lua, (points, radius, spiral): (Vec<V2>, f32, f32)| {
            if points.is_empty() {
                return Err(mlua::Error::runtime("a curve needs a point"));
            }
            table(lua, Curve::new(&points, radius, spiral))
        })?,
    )?;
    curve_table.set(
        "sample",
        lua.create_function(|lua, (axis, s): (Table, f32)| {
            let line = handle(&axis)?;
            let line = line.borrow::<Curve>()?;
            station(lua, &line.sample(s))
        })?,
    )?;
    curve_table.set(
        "span",
        lua.create_function(|lua, (axis, from, to): (Table, f32, f32)| {
            let line = handle(&axis)?;
            let line = line.borrow::<Curve>()?;
            stations(lua, &line.span(from, to))
        })?,
    )?;
    curve_table.set(
        "grade",
        lua.create_function(|lua, (axis, heights, ends): (Table, Vec<f32>, [f32; 2])| {
            if heights.is_empty() {
                return Err(mlua::Error::runtime("grading needs heights"));
            }
            let line = handle(&axis)?;
            let mut line = line.borrow_mut::<Curve>()?;
            line.grade(&heights, ends);
            axis.set("stations", stations(lua, &line.stations)?)
        })?,
    )?;
    curve_table.set(
        "bank",
        lua.create_function(
            |lua, (axis, degrees, reach, ends): (Table, f32, f32, [f32; 2])| {
                let line = handle(&axis)?;
                let mut line = line.borrow_mut::<Curve>()?;
                line.bank(degrees, reach, ends);
                axis.set("stations", stations(lua, &line.stations)?)
            },
        )?,
    )?;
    curve_table.set(
        "clone",
        lua.create_function(|lua, axis: Table| {
            let line = handle(&axis)?;
            let copy = line.borrow::<Curve>()?.clone();
            table(lua, copy)
        })?,
    )?;
    curve_table.set(
        "max_grade",
        lua.create_function(|_, axis: Table| {
            let line = handle(&axis)?;
            let grade = line.borrow::<Curve>()?.max_grade();
            Ok(grade)
        })?,
    )?;
    lua.globals().set("curve", curve_table)
}
