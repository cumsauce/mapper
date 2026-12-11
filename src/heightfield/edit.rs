//! Changing a terrain's heights: refining, editing, holes and folding.
use super::{Cell, Field, SIDE, Sample, TILE, TileKey, Tiles, snap, store::Tile, tile_indices};
use crate::EntityKind;
use std::collections::BTreeSet;

/// A terrain's heights, to change.
pub struct FieldMut<'a> {
    pub width: u32,
    pub depth: u32,
    pub spacing: f32,
    pub heights: &'a mut Vec<f32>,
    pub holes: &'a mut Vec<u32>,
    pub tiles: &'a mut Tiles,
}

impl<'a> FieldMut<'a> {
    pub fn of(kind: &'a mut EntityKind) -> Option<Self> {
        match kind {
            EntityKind::Terrain {
                width,
                depth,
                spacing,
                heights,
                holes,
                tiles,
                ..
            } if *width >= 2
                && *depth >= 2
                && heights.len() == (*width as usize) * (*depth as usize) =>
            {
                Some(Self {
                    width: *width,
                    depth: *depth,
                    spacing: *spacing,
                    heights,
                    holes,
                    tiles,
                })
            }
            _ => None,
        }
    }
    pub fn view(&self) -> Field<'_> {
        Field {
            width: self.width,
            depth: self.depth,
            spacing: self.spacing,
            heights: self.heights,
            holes: self.holes,
            tiles: self.tiles,
        }
    }
    /// The coarsest level whose samples are at most `spacing` apart.
    pub fn level_for(&self, spacing: f32) -> u8 {
        let view = self.view();
        (0..=view.deepest())
            .find(|&l| view.spacing_of(l) <= spacing * 1.0001)
            .unwrap_or(view.deepest())
    }
    /// The rectangle clamped to the terrain, or None when it misses it.
    fn clip(&self, lo: [f32; 2], hi: [f32; 2]) -> Option<([f32; 2], [f32; 2])> {
        let e = self.view().extent();
        let lo = [lo[0].max(0.), lo[1].max(0.)];
        let hi = [hi[0].min(e[0]), hi[1].min(e[1])];
        (lo[0] <= hi[0] && lo[1] <= hi[1]).then_some((lo, hi))
    }
    /// Adds tiles with samples at most `spacing` apart over the rectangle,
    /// sampled from the surface as drawn. Returns how many it added.
    pub fn refine(&mut self, lo: [f32; 2], hi: [f32; 2], spacing: f32) -> usize {
        self.refine_where(lo, hi, spacing, |_, _| true)
    }
    /// As [`Self::refine`], but new samples are a smooth (Catmull-Rom)
    /// curve through the coarser samples, by the share `smooth` gives at
    /// each point, instead of lying on the coarse triangles.
    pub fn refine_smooth(
        &mut self,
        lo: [f32; 2],
        hi: [f32; 2],
        spacing: f32,
        smooth: impl Fn([f32; 2]) -> f32,
    ) -> usize {
        self.refine_with(lo, hi, spacing, |_, _| true, smooth)
    }
    /// As [`Self::refine`], only the tiles whose rectangle `keep` accepts.
    pub fn refine_where(
        &mut self,
        lo: [f32; 2],
        hi: [f32; 2],
        spacing: f32,
        keep: impl Fn([f32; 2], [f32; 2]) -> bool,
    ) -> usize {
        self.refine_with(lo, hi, spacing, keep, |_| 0.)
    }
    fn refine_with(
        &mut self,
        lo: [f32; 2],
        hi: [f32; 2],
        spacing: f32,
        keep: impl Fn([f32; 2], [f32; 2]) -> bool,
        smooth: impl Fn([f32; 2]) -> f32,
    ) -> usize {
        let level = self.level_for(spacing);
        let Some((lo, hi)) = self.clip(lo, hi) else {
            return 0;
        };
        if level == 0 {
            return 0;
        }
        let (span, s) = {
            let v = self.view();
            (v.span(level), v.spacing_of(level))
        };
        let (x0, x1) = (
            (lo[0] / span).floor() as i32,
            ((hi[0] - 1e-4).max(lo[0]) / span).floor() as i32,
        );
        let (z0, z1) = (
            (lo[1] / span).floor() as i32,
            ((hi[1] - 1e-4).max(lo[1]) / span).floor() as i32,
        );
        let mut added = 0;
        for z in z0..=z1 {
            for x in x0..=x1 {
                let key = TileKey { level, x, z };
                let origin = [x as f32 * span, z as f32 * span];
                if self.tiles.get(key).is_some()
                    || !keep(origin, [origin[0] + span, origin[1] + span])
                {
                    continue;
                }
                let tile = {
                    let view = self.view();
                    let origin = [x as f32 * span, z as f32 * span];
                    let mut heights = Vec::with_capacity(SIDE * SIDE);
                    for b in 0..SIDE {
                        for a in 0..SIDE {
                            let p =
                                view.clamp([origin[0] + a as f32 * s, origin[1] + b as f32 * s]);
                            let flat = view.height(p).unwrap_or(0.);
                            let w = smooth(p).clamp(0., 1.);
                            heights.push(if w > 0. {
                                flat + (view.curved(p).unwrap_or(flat) - flat) * w
                            } else {
                                flat
                            });
                        }
                    }
                    let mut tile = Tile::new(heights);
                    for b in 0..TILE {
                        for a in 0..TILE {
                            let middle = [
                                origin[0] + (a as f32 + 0.5) * s,
                                origin[1] + (b as f32 + 0.5) * s,
                            ];
                            if view.contains(middle) && view.open(middle) {
                                tile.set_open(a, b, true);
                            }
                        }
                    }
                    tile
                };
                self.tiles.insert(key, tile);
                added += 1;
            }
        }
        added
    }
    /// Gives every sample of every level inside the rectangle the height `f`
    /// returns for it (given the terrain as it was before this edit).
    /// Returns how many samples changed.
    pub fn edit(
        &mut self,
        lo: [f32; 2],
        hi: [f32; 2],
        mut f: impl FnMut(&Field, Sample) -> f32,
    ) -> usize {
        let Some((lo, hi)) = self.clip(lo, hi) else {
            return 0;
        };
        let mut writes: Vec<(u8, i64, i64, f32)> = Vec::new();
        {
            let view = self.view();
            view.samples(lo, hi, &mut |sample| {
                let next = f(&view, sample);
                let next = if sample.level == 0 { next } else { snap(next) };
                if next != sample.h {
                    writes.push((sample.level, sample.i, sample.j, next));
                }
            });
        }
        let w = self.width as usize;
        for &(level, i, j, h) in &writes {
            if level == 0 {
                self.heights[j as usize * w + i as usize] = h;
                continue;
            }
            for x in tile_indices(i) {
                for z in tile_indices(j) {
                    if let Some(tile) = self.tiles.get_mut(TileKey { level, x, z }) {
                        let (a, b) = (
                            (i - i64::from(x) * TILE as i64) as usize,
                            (j - i64::from(z) * TILE as i64) as usize,
                        );
                        tile.heights[b * SIDE + a] = h;
                    }
                }
            }
        }
        writes.len()
    }
    /// Opens or closes the cells of every level inside the rectangle as `f`
    /// says (None leaves one as it is).
    pub fn set_holes(
        &mut self,
        lo: [f32; 2],
        hi: [f32; 2],
        mut f: impl FnMut(&Field, Cell) -> Option<bool>,
    ) {
        let Some((lo, hi)) = self.clip(lo, hi) else {
            return;
        };
        let mut changes: Vec<(u8, i64, i64, bool)> = Vec::new();
        {
            let view = self.view();
            for level in 0..=view.deepest() {
                if level > 0 && !view.tiles.has_level(level) {
                    continue;
                }
                let s = view.spacing_of(level);
                let cells_of = |a: f32, b: f32| ((a / s).floor() as i64, (b / s).floor() as i64);
                let (i0, i1) = cells_of(lo[0], hi[0]);
                let (j0, j1) = cells_of(lo[1], hi[1]);
                let (cols, rows) = (
                    (i64::from(self.width) - 1) << level,
                    (i64::from(self.depth) - 1) << level,
                );
                for j in j0.max(0)..=j1.min(rows - 1) {
                    for i in i0.max(0)..=i1.min(cols - 1) {
                        let corners = [(i, j), (i + 1, j), (i, j + 1), (i + 1, j + 1)]
                            .map(|(a, b)| view.sample(level, a, b));
                        let [Some(c0), Some(c1), Some(c2), Some(c3)] = corners else {
                            continue;
                        };
                        let middle = [(i as f32 + 0.5) * s, (j as f32 + 0.5) * s];
                        if let Some(open) = f(
                            &view,
                            Cell {
                                level,
                                i,
                                j,
                                middle,
                                corners: [c0, c1, c2, c3],
                            },
                        ) && open != view.cell_open(level, i, j)
                        {
                            changes.push((level, i, j, open));
                        }
                    }
                }
            }
        }
        let cells = i64::from(self.width) - 1;
        let mut base: BTreeSet<u32> = self.holes.iter().copied().collect();
        for (level, i, j, open) in changes {
            if level == 0 {
                let index = (j * cells + i) as u32;
                if open {
                    base.insert(index);
                } else {
                    base.remove(&index);
                }
                continue;
            }
            let key = TileKey {
                level,
                x: i.div_euclid(TILE as i64) as i32,
                z: j.div_euclid(TILE as i64) as i32,
            };
            if let Some(tile) = self.tiles.get_mut(key) {
                tile.set_open(
                    i.rem_euclid(TILE as i64) as usize,
                    j.rem_euclid(TILE as i64) as usize,
                    open,
                );
            }
        }
        *self.holes = base.into_iter().collect();
    }
    /// Folds back the tiles that add less than `tolerance` (in the
    /// terrain's own height units) to the surface drawn without them,
    /// finest first. A tile with open cells stays. Returns how many went.
    pub fn simplify(&mut self, tolerance: f32) -> usize {
        let mut keys: Vec<TileKey> = self.tiles.keys().collect();
        keys.sort_by_key(|k| std::cmp::Reverse(k.level));
        let mut removed = 0;
        for key in keys {
            let Some(tile) = self.tiles.get(key) else {
                continue;
            };
            if !tile.holes.is_empty() {
                continue;
            }
            let tile = self.tiles.remove(key).expect("tile was there");
            let view = self.view();
            let (s, span) = (view.spacing_of(key.level), view.span(key.level));
            let origin = [key.x as f32 * span, key.z as f32 * span];
            let adds = (0..SIDE).any(|b| {
                (0..SIDE).any(|a| {
                    let p = [origin[0] + a as f32 * s, origin[1] + b as f32 * s];
                    view.contains(p)
                        && view
                            .height(p)
                            .is_some_and(|h| (h - tile.height(a, b)).abs() > tolerance)
                })
            });
            if adds {
                self.tiles.levels |= 1 << key.level;
                self.tiles.map.insert(key, tile);
            } else {
                removed += 1;
            }
        }
        removed
    }
    /// Sets the surface to a grid of heights (`width` by `depth` samples
    /// from `lo`, `spacing` apart, row by row with X fastest): adds tiles as
    /// fine as the grid over it, then gives every sample of every level
    /// inside it the grid's height there (bilinear between its samples).
    /// Returns how many samples changed.
    pub fn write_grid(
        &mut self,
        lo: [f32; 2],
        spacing: f32,
        width: usize,
        depth: usize,
        heights: &[f32],
    ) -> Result<usize, String> {
        if width < 2 || depth < 2 || heights.len() != width * depth || !(spacing > 0.) {
            return Err(
                "give at least 2 by 2 heights, width times depth of them, a positive spacing apart"
                    .into(),
            );
        }
        if heights.iter().any(|h| !h.is_finite()) {
            return Err("heights must be finite".into());
        }
        let hi = [
            lo[0] + (width - 1) as f32 * spacing,
            lo[1] + (depth - 1) as f32 * spacing,
        ];
        self.refine(lo, hi, spacing);
        let at = |p: [f32; 2]| {
            let x = ((p[0] - lo[0]) / spacing).clamp(0., (width - 1) as f32);
            let z = ((p[1] - lo[1]) / spacing).clamp(0., (depth - 1) as f32);
            let (a, b) = ((x as usize).min(width - 2), (z as usize).min(depth - 2));
            let (fx, fz) = (x - a as f32, z - b as f32);
            let h = |a: usize, b: usize| heights[b * width + a];
            (h(a, b) * (1. - fx) + h(a + 1, b) * fx) * (1. - fz)
                + (h(a, b + 1) * (1. - fx) + h(a + 1, b + 1) * fx) * fz
        };
        Ok(self.edit(lo, hi, |_, sample| at(sample.p)))
    }
    /// Closes every open cell.
    pub fn clear_holes(&mut self) {
        self.holes.clear();
        let open: Vec<TileKey> = self
            .tiles
            .map
            .iter()
            .filter(|(_, t)| !t.holes.is_empty())
            .map(|(k, _)| *k)
            .collect();
        for key in open {
            if let Some(tile) = self.tiles.get_mut(key) {
                tile.holes.clear();
            }
        }
    }
}
