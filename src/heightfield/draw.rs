//! Drawing a terrain: its mesh, plan pieces cut along its triangles, and
//! one grid for export.
use super::{Field, Quick, on_cell};
use std::collections::HashMap;

/// A terrain's mesh in its own units: positions, the slope at each (as
/// `[-dh/dx, 1, -dh/dz]`), and triangles.
#[derive(Default)]
pub struct Mesh {
    pub positions: Vec<[f32; 3]>,
    pub slopes: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
}

impl Field<'_> {
    /// The drawn mesh, every level at its own spacing, open cells left out.
    pub fn mesh(&self) -> Mesh {
        let mut mesh = Mesh::default();
        let mut index: HashMap<u64, u32, std::hash::BuildHasherDefault<Quick>> = HashMap::default();
        let mut vertex = |mesh: &mut Mesh, level: u8, i: i64, j: i64| -> u32 {
            let key =
                (u64::from(level) << 56) | ((i as u64 & 0xff_ffff) << 28) | (j as u64 & 0xfff_ffff);
            *index.entry(key).or_insert_with(|| {
                let s = self.spacing_of(level);
                mesh.positions
                    .push([i as f32 * s, self.vertex(level, i, j), j as f32 * s]);
                mesh.slopes.push([0.; 3]);
                (mesh.positions.len() - 1) as u32
            })
        };
        let mut cells = Vec::new();
        self.cells([0., 0.], self.extent(), &mut |level, i, j| {
            cells.push((level, i, j))
        });
        for (level, i, j) in cells {
            if self.cell_open(level, i, j) {
                continue;
            }
            let a = vertex(&mut mesh, level, i, j);
            let b = vertex(&mut mesh, level, i + 1, j);
            let c = vertex(&mut mesh, level, i, j + 1);
            let d = vertex(&mut mesh, level, i + 1, j + 1);
            mesh.indices.extend([a, c, b, b, c, d]);
        }
        // Each vertex leans as the faces round it do, weighted by their area.
        for t in mesh.indices.as_chunks::<3>().0 {
            let [a, b, c] = [t[0], t[1], t[2]].map(|v| mesh.positions[v as usize]);
            let (u, v) = (
                [b[0] - a[0], b[1] - a[1], b[2] - a[2]],
                [c[0] - a[0], c[1] - a[1], c[2] - a[2]],
            );
            let n = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            // Up, whichever way the face winds.
            let n = if n[1] < 0. { [-n[0], -n[1], -n[2]] } else { n };
            for v in t {
                let slope = &mut mesh.slopes[*v as usize];
                for k in 0..3 {
                    slope[k] += n[k];
                }
            }
        }
        for slope in &mut mesh.slopes {
            *slope = if slope[1] > 1e-12 {
                [slope[0] / slope[1], 1., slope[2] / slope[1]]
            } else {
                [0., 1., 0.]
            };
        }
        mesh
    }

    /// Plan triangles filling `ring` less `holes` (in the terrain's own
    /// units), cut along the triangles the terrain is drawn as, so each lies
    /// over one of them. Parts off the terrain are cut along its base grid.
    pub fn pieces(
        &self,
        ring: &[[f32; 2]],
        holes: &[Vec<[f32; 2]>],
    ) -> Result<Vec<[[f32; 2]; 3]>, String> {
        let triangles = crate::geom::rings::fill(ring, holes)?;
        let corners: Vec<[f32; 2]> = ring.iter().chain(holes.iter().flatten()).copied().collect();
        let mut out = Vec::new();
        for t in triangles {
            let tri = [corners[t[0]], corners[t[1]], corners[t[2]]];
            let lo = [
                tri.iter().map(|p| p[0]).fold(f32::MAX, f32::min),
                tri.iter().map(|p| p[1]).fold(f32::MAX, f32::min),
            ];
            let hi = [
                tri.iter().map(|p| p[0]).fold(f32::MIN, f32::max),
                tri.iter().map(|p| p[1]).fold(f32::MIN, f32::max),
            ];
            let s = self.spacing;
            let (i0, i1) = ((lo[0] / s).floor() as i64, (hi[0] / s).floor() as i64);
            let (j0, j1) = ((lo[1] / s).floor() as i64, (hi[1] / s).floor() as i64);
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let piece = box_cut(&tri, i as f32 * s, j as f32 * s, s);
                    if piece.len() >= 3 {
                        self.piece_tree(0, i, j, piece, &mut out);
                    }
                }
            }
        }
        Ok(out)
    }
    fn piece_tree(
        &self,
        level: u8,
        i: i64,
        j: i64,
        piece: Vec<[f32; 2]>,
        out: &mut Vec<[[f32; 2]; 3]>,
    ) {
        let s = self.spacing_of(level);
        let middle = [(i as f32 + 0.5) * s, (j as f32 + 0.5) * s];
        let inside = level > 0 || self.contains(middle);
        let drawn = if inside { self.drawn_level(middle) } else { 0 };
        if drawn <= level || self.plain(level, i, j) {
            // The two triangles the cell is drawn as: u + w below and above
            // i + j + 1, in cells.
            let diagonal = (i + j + 1) as f32 * s;
            for keep_below in [true, false] {
                let half = half_cut(&piece, |p| p[0] + p[1] - diagonal, keep_below);
                fan(&half, out);
            }
            return;
        }
        for (di, dj) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let (ci, cj) = (i * 2 + di, j * 2 + dj);
            let child = box_cut(&piece, ci as f32 * s / 2., cj as f32 * s / 2., s / 2.);
            if child.len() >= 3 {
                self.piece_tree(level + 1, ci, cj, child, out);
            }
        }
    }

    /// Whether every finer sample inside a cell lies on the two triangles
    /// the cell itself would be drawn as, so the finer levels add nothing
    /// there (refined but never edited).
    fn plain(&self, level: u8, i: i64, j: i64) -> bool {
        let corners =
            [(i, j), (i + 1, j), (i, j + 1), (i + 1, j + 1)].map(|(a, b)| self.sample(level, a, b));
        let [Some(c0), Some(c1), Some(c2), Some(c3)] = corners else {
            return false;
        };
        for deeper in (level + 1..=self.deepest()).filter(|&l| self.tiles.has_level(l)) {
            let f = 1_i64 << (deeper - level);
            for b in 0..=f {
                for a in 0..=f {
                    if let Some(h) = self.sample(deeper, i * f + a, j * f + b) {
                        let flat =
                            on_cell(c0, c1, c2, c3, a as f32 / f as f32, b as f32 / f as f32);
                        if (h - flat).abs() > 0.004 {
                            return false;
                        }
                    }
                }
            }
        }
        true
    }

    /// The drawn surface sampled on one grid at the finest spacing drawn
    /// anywhere: `(width, depth, spacing, heights, open cells)`, as the base
    /// grid's fields are.
    pub fn resampled(&self) -> (u32, u32, f32, Vec<f32>, Vec<u32>) {
        self.resampled_within(u32::MAX)
    }

    /// [`Self::resampled`] at the finest level whose grid has at most `side`
    /// samples a side, for a texture that cannot be larger.
    pub fn resampled_within(&self, side: u32) -> (u32, u32, f32, Vec<f32>, Vec<u32>) {
        let fits = |level: u8| {
            let factor = 1_u64 << level;
            (u64::from(self.width) - 1) * factor < u64::from(side)
                && (u64::from(self.depth) - 1) * factor < u64::from(side)
        };
        if self.tiles.is_empty() || !fits(1) {
            return (
                self.width,
                self.depth,
                self.spacing,
                self.heights.to_vec(),
                self.holes.to_vec(),
            );
        }
        let finest = (1..=self.deepest())
            .rev()
            .find(|&l| self.tiles.has_level(l))
            .unwrap_or(0);
        let level = (1..=finest).rev().find(|&l| fits(l)).unwrap_or(0);
        let factor = 1_u32 << level;
        let (w, d) = ((self.width - 1) * factor + 1, (self.depth - 1) * factor + 1);
        let s = self.spacing_of(level);
        let mut heights = Vec::with_capacity((w * d) as usize);
        for j in 0..d {
            for i in 0..w {
                let p = [i as f32 * s, j as f32 * s];
                heights.push(self.height(p).unwrap_or(0.));
            }
        }
        let mut holes = Vec::new();
        for j in 0..d - 1 {
            for i in 0..w - 1 {
                if self.open([(i as f32 + 0.5) * s, (j as f32 + 0.5) * s]) {
                    holes.push(j * (w - 1) + i);
                }
            }
        }
        (w, d, s, heights, holes)
    }
}

/// A convex polygon cut to one side of the line where `f` is 0.
fn half_cut(poly: &[[f32; 2]], f: impl Fn([f32; 2]) -> f32, keep_below: bool) -> Vec<[f32; 2]> {
    let mut out = Vec::new();
    let side = |p: [f32; 2]| if keep_below { -f(p) } else { f(p) };
    for k in 0..poly.len() {
        let (a, b) = (poly[k], poly[(k + 1) % poly.len()]);
        let (da, db) = (side(a), side(b));
        if da >= 0. {
            out.push(a);
        }
        if (da >= 0.) != (db >= 0.) {
            let t = da / (da - db);
            out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
    }
    out
}

/// A convex polygon cut to the square at `(x, z)`, `s` a side.
fn box_cut(poly: &[[f32; 2]], x: f32, z: f32, s: f32) -> Vec<[f32; 2]> {
    let mut p = half_cut(poly, |q| q[0] - x, false);
    p = half_cut(&p, |q| q[0] - (x + s), true);
    p = half_cut(&p, |q| q[1] - z, false);
    half_cut(&p, |q| q[1] - (z + s), true)
}

fn fan(poly: &[[f32; 2]], out: &mut Vec<[[f32; 2]; 3]>) {
    for k in 1..poly.len().saturating_sub(1) {
        let (a, b, c) = (poly[0], poly[k], poly[k + 1]);
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area.abs() > 1e-7 {
            out.push([a, b, c]);
        }
    }
}
