//! Stunt pieces: surfaces swept along a path that a road cannot take. Each is
//! authored with its entry at the origin, heading +Z.
use super::{Stunt, draw::*};
use crate::{Entity, geometry::transformed};
use std::f32::consts::{FRAC_PI_2, TAU};

const THICK: f32 = 0.3;

fn plus(a: V3, b: V3, s: f32) -> V3 {
    std::array::from_fn(|i| a[i] + b[i] * s)
}

/// A slab with its top through `grid` (rows along the path, columns across)
/// and each top point's normal.
fn slab(grid: &[Vec<(V3, V3)>], top: &str, trim: &str, out: &mut Drawing) {
    let under = |(p, n): (V3, V3)| plus(p, n, -THICK);
    for rows in grid.windows(2) {
        let (a, b) = (&rows[0], &rows[1]);
        for i in 0..a.len() - 1 {
            let n = a[i].1;
            out.quad(top, [a[i].0, a[i + 1].0, b[i + 1].0, b[i].0], n);
            out.quad(
                trim,
                [under(a[i]), under(a[i + 1]), under(b[i + 1]), under(b[i])],
                n.map(|v| -v),
            );
        }
        let last = a.len() - 1;
        for (edge, inward) in [(0, 1), (last, last - 1)] {
            let outward = std::array::from_fn(|k| a[edge].0[k] - a[inward].0[k]);
            out.quad(
                trim,
                [under(a[edge]), under(b[edge]), b[edge].0, a[edge].0],
                outward,
            );
        }
    }
    let rows = grid.len() - 1;
    for (end, inward) in [(0, 1), (rows, rows - 1)] {
        let (a, b) = (&grid[end], &grid[inward]);
        let outward: V3 = std::array::from_fn(|k| a[0].0[k] - b[0].0[k]);
        for i in 0..a.len() - 1 {
            out.quad(
                trim,
                [under(a[i]), under(a[i + 1]), a[i + 1].0, a[i].0],
                outward,
            );
        }
    }
}

pub fn build(entity: &Entity, stunt: &Stunt, out: &mut Vec<Entity>) {
    // Rows along the path, as points and normals in local space.
    let rows = |count: usize, row: &dyn Fn(f32) -> Vec<(V3, V3)>| -> Vec<Vec<(V3, V3)>> {
        (0..=count).map(|i| row(i as f32 / count as f32)).collect()
    };
    let strip = |center: V3, side: V3, normal: V3, width: f32| {
        vec![
            (plus(center, side, -width / 2.), normal),
            (plus(center, side, width / 2.), normal),
        ]
    };
    let (grid, material, trim) = match stunt {
        Stunt::Kicker {
            width,
            length,
            height,
            material,
            trim,
        } => {
            let grid = rows(24, &|t| {
                let slope = 2. * height * t / length;
                let k = 1. / slope.hypot(1.);
                strip(
                    [0., height * t * t, length * t],
                    [1., 0., 0.],
                    [0., k, -slope * k],
                    *width,
                )
            });
            (grid, material, trim)
        }
        Stunt::Loop {
            width,
            radius,
            shift,
            material,
            trim,
        } => {
            // Sideways by `shift` over the turn, so the exit clears the way in.
            let shift = shift.unwrap_or(width + 1.);
            let grid = rows(72, &|t| {
                let (sin, cos) = (TAU * t).sin_cos();
                let x = shift * t * t * (3. - 2. * t);
                strip(
                    [x, radius * (1. - cos), radius * sin],
                    [1., 0., 0.],
                    [0., cos, -sin],
                    *width,
                )
            });
            (grid, material, trim)
        }
        Stunt::Corkscrew {
            width,
            length,
            radius,
            turns,
            material,
            trim,
        } => {
            let count = (48. * turns.abs()).ceil().max(24.) as usize;
            let grid = rows(count, &|t| {
                let (sin, cos) = (TAU * turns * t * t * (3. - 2. * t)).sin_cos();
                strip(
                    [radius * sin, radius * (1. - cos), length * t],
                    [cos, sin, 0.],
                    [-sin, cos, 0.],
                    *width,
                )
            });
            (grid, material, trim)
        }
        Stunt::HalfPipe {
            length,
            radius,
            flat,
            material,
            trim,
        } => {
            let across: Vec<(f32, f32, V3)> = (0..=12)
                .map(|i| {
                    let a = FRAC_PI_2 * (1. - i as f32 / 12.);
                    let (sin, cos) = a.sin_cos();
                    (
                        -flat / 2. - radius * sin,
                        radius * (1. - cos),
                        [sin, cos, 0.],
                    )
                })
                .chain((0..=12).map(|i| {
                    let (sin, cos) = (FRAC_PI_2 * i as f32 / 12.).sin_cos();
                    (
                        flat / 2. + radius * sin,
                        radius * (1. - cos),
                        [-sin, cos, 0.],
                    )
                }))
                .collect();
            let count = (length / 4.).ceil().max(1.) as usize;
            let grid = rows(count, &|t| {
                across
                    .iter()
                    .map(|&(x, y, n)| ([x, y, length * t], n))
                    .collect()
            });
            (grid, material, trim)
        }
    };
    // Into the world.
    let t = &entity.transform;
    let origin = transformed([0.; 3], t);
    let grid: Vec<Vec<(V3, V3)>> = grid
        .into_iter()
        .map(|row| {
            row.into_iter()
                .map(|(p, n)| {
                    let p = transformed(p, t);
                    let tip = transformed(n, t);
                    let n: V3 = std::array::from_fn(|i| tip[i] - origin[i]);
                    let size = n.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-6);
                    (p, n.map(|v| v / size))
                })
                .collect()
        })
        .collect();
    let mut drawing = Drawing::default();
    slab(&grid, material, trim, &mut drawing);
    drawing.weather(&entity.id, 0.4, 0., &[]);
    out.extend(drawing.entities(entity));
}
