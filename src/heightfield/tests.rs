use super::*;

fn terrain(width: u32, depth: u32, spacing: f32) -> EntityKind {
    EntityKind::Terrain {
        width,
        depth,
        spacing,
        heights: (0..width * depth)
            .map(|i| (i % width) as f32 * 0.5)
            .collect(),
        material: None,
        layers: vec![],
        holes: vec![],
        tiles: Tiles::default(),
    }
}

#[test]
fn refining_keeps_the_surface_and_edits_reach_every_level() {
    let mut kind = terrain(33, 33, 4.);
    let before: Vec<f32> = (0..50)
        .map(|k| {
            Field::of(&kind)
                .unwrap()
                .height([k as f32 * 2.37, 40. + k as f32])
                .unwrap()
        })
        .collect();
    let mut field = FieldMut::of(&mut kind).unwrap();
    assert!(field.refine([10., 10.], [60., 60.], 0.5) > 0);
    let view = field.view();
    assert_eq!(view.drawn_level([20., 20.]), 3);
    for (k, h) in before.iter().enumerate() {
        let after = view.height([k as f32 * 2.37, 40. + k as f32]).unwrap();
        assert!((after - h).abs() < 0.01, "{after} against {h}");
    }
    let changed = field.edit([20., 20.], [30., 30.], |_, s| s.h + 1.);
    assert!(changed > 400, "{changed}");
    let view = field.view();
    let lifted = view.height([25.3, 25.1]).unwrap();
    assert!((lifted - (25.3 / 8. + 1.)).abs() < 0.01, "{lifted}");
    // The base grid followed.
    assert!((view.level_height(0, [24., 24.]).unwrap() - (3. + 1.)).abs() < 1e-4);
}

#[test]
fn tiles_survive_storage_exactly() {
    let mut kind = terrain(33, 33, 4.);
    let mut field = FieldMut::of(&mut kind).unwrap();
    field.refine([0., 0.], [40., 40.], 1.);
    field.edit([0., 0.], [40., 40.], |_, s| {
        s.h + (s.p[0] * 0.31).sin() * 3.
    });
    field.set_holes([8., 8.], [9.5, 9.5], |_, c| Some(c.level > 0));
    let json = serde_json::to_string(&kind).unwrap();
    let back: EntityKind = serde_json::from_str(&json).unwrap();
    assert_eq!(back, kind);
    let field = Field::of(&back).unwrap();
    assert!(field.open([8.6, 8.6]));
    assert!(!field.open([20., 20.]));
}

/// The mesh's height at a plan point, from the triangles whose middles
/// pass `side`.
fn mesh_height(mesh: &Mesh, p: [f32; 2], side: impl Fn([f32; 2]) -> bool) -> Option<f32> {
    for t in mesh.indices.chunks(3) {
        let [a, b, c] = [t[0], t[1], t[2]].map(|v| mesh.positions[v as usize]);
        if !side([(a[0] + b[0] + c[0]) / 3., (a[2] + b[2] + c[2]) / 3.]) {
            continue;
        }
        let det = (b[2] - c[2]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[2] - c[2]);
        let u = ((b[2] - c[2]) * (p[0] - c[0]) + (c[0] - b[0]) * (p[1] - c[2])) / det;
        let v = ((c[2] - a[2]) * (p[0] - c[0]) + (a[0] - c[0]) * (p[1] - c[2])) / det;
        if u >= -1e-4 && v >= -1e-4 && 1. - u - v >= -1e-4 {
            return Some(u * a[1] + v * b[1] + (1. - u - v) * c[1]);
        }
    }
    None
}

#[test]
fn the_mesh_has_no_cracks_where_levels_meet() {
    let mut kind = terrain(17, 17, 4.);
    let mut field = FieldMut::of(&mut kind).unwrap();
    field.refine([16., 16.], [24., 24.], 0.5);
    // A bump inside the fine tile only, as an edit there leaves it.
    field.edit([16., 16.], [24., 24.], |_, s| {
        s.h + ((s.p[0] - 16.) * (24. - s.p[0]) * (s.p[1] - 16.) * (24. - s.p[1])).max(0.) / 64.
    });
    // And a fine wobble on the seam itself, which the coarse side cannot follow.
    field.edit([16., 16.], [16., 48.], |_, s| {
        s.h + if s.level > 0 {
            (s.p[1] * 3.).sin() * 0.3
        } else {
            0.
        }
    });
    let mesh = field.view().mesh();
    let mut z = 0.13;
    while z < 64. {
        let p = [16., z];
        let west = mesh_height(&mesh, p, |m| m[0] < 16.).unwrap();
        let east = mesh_height(&mesh, p, |m| m[0] > 16.).unwrap();
        assert!(
            (west - east).abs() < 1e-3,
            "a crack at z {z}: {west} against {east}"
        );
        z += 0.37;
    }
}

#[test]
fn pieces_follow_every_level() {
    let mut kind = terrain(17, 17, 4.);
    let mut field = FieldMut::of(&mut kind).unwrap();
    field.refine([16., 16.], [24., 24.], 0.5);
    // Bumps on the fine tile in [16, 24]; the rest of it stays plain.
    field.edit([16., 16.], [24., 24.], |_, s| {
        if s.level > 0 {
            s.h + (s.p[0] * 2.1).sin() * 0.2
        } else {
            s.h
        }
    });
    let view = field.view();
    let ring = [[10., 10.], [30., 10.], [30., 30.], [10., 30.]];
    let pieces = view.pieces(&ring, &[]).unwrap();
    let area: f32 = pieces
        .iter()
        .map(|[a, b, c]| ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() / 2.)
        .sum();
    assert!((area - 400.).abs() < 0.01, "{area}");
    // Pieces inside the fine tile are no larger than its cells' triangles.
    let s = view.spacing_of(view.drawn_level([20., 20.]));
    for [a, b, c] in &pieces {
        let m = [(a[0] + b[0] + c[0]) / 3., (a[1] + b[1] + c[1]) / 3.];
        if m[0] > 16.5 && m[0] < 23.5 && m[1] > 16.5 && m[1] < 23.5 {
            let size = [a, b, c]
                .iter()
                .map(|p| (p[0] - m[0]).hypot(p[1] - m[1]))
                .fold(0., f32::max);
            assert!(size <= s, "a piece {size} m across in {s} m cells");
        }
    }
    // The refined tile's untouched cells are cut as the base cells.
    assert!(pieces.iter().any(|[a, b, c]| {
        let m = [(a[0] + b[0] + c[0]) / 3., (a[1] + b[1] + c[1]) / 3.];
        let area = ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() / 2.;
        m[0] > 28. && m[1] > 28. && area > 0.5
    }));
}

#[test]
fn simplify_folds_the_tiles_nobody_changed() {
    let mut kind = terrain(33, 33, 4.);
    let mut field = FieldMut::of(&mut kind).unwrap();
    field.refine([0., 0.], [128., 128.], 0.5);
    let made = field.tiles.len();
    // One bump in one tile.
    field.edit([20., 20.], [24., 24.], |_, s| {
        if s.level > 0 {
            s.h + 0.3 * ((s.p[0] - 20.) * (24. - s.p[0])).max(0.) / 4.
        } else {
            s.h
        }
    });
    let before = field.view().height([22.1, 22.3]).unwrap();
    let folded = field.simplify(0.01);
    assert_eq!(folded, made - 1, "{made} tiles, {folded} folded");
    assert!((field.view().height([22.1, 22.3]).unwrap() - before).abs() < 1e-4);
    assert_eq!(field.view().drawn_level([22., 22.]), 3);
    assert_eq!(field.view().drawn_level([60., 60.]), 0);
}

#[test]
fn a_written_grid_reads_back() {
    let mut kind = terrain(17, 17, 4.);
    let mut field = FieldMut::of(&mut kind).unwrap();
    let (w, d) = (21, 11);
    let heights: Vec<f32> = (0..w * d)
        .map(|k| ((k % w) as f32 * 0.7).sin() + (k / w) as f32 * 0.1)
        .collect();
    field.write_grid([10., 12.], 0.5, w, d, &heights).unwrap();
    let back = field.view().grid([10., 12.], 0.5, w, d);
    for (k, (h, b)) in heights.iter().zip(&back).enumerate() {
        assert!(
            (h - b.unwrap()).abs() < 0.003,
            "sample {k}: wrote {h}, read {b:?}"
        );
    }
    assert!(field.write_grid([0., 0.], 0.5, 2, 2, &[0.; 3]).is_err());
}

#[test]
fn smooth_refinement_passes_through_the_old_samples() {
    let mut kind = terrain(17, 17, 4.);
    if let EntityKind::Terrain { heights, .. } = &mut kind {
        for (k, h) in heights.iter_mut().enumerate() {
            *h = ((k % 17) as f32 * 0.9).sin() * 2.;
        }
    }
    let mut field = FieldMut::of(&mut kind).unwrap();
    field.refine_smooth([16., 16.], [32., 32.], 0.5, |_| 1.);
    let view = field.view();
    // Old samples stay; between them the surface bends off the triangles.
    assert!(
        (view.height([20., 20.]).unwrap() - view.level_height(0, [20., 20.]).unwrap()).abs()
            < 0.003
    );
    let mid = [22., 22.];
    assert!((view.height(mid).unwrap() - view.level_height(0, mid).unwrap()).abs() > 0.01);
}

#[test]
fn resampling_stops_at_the_finest_level_that_fits() {
    let mut kind = terrain(33, 33, 4.);
    let mut field = FieldMut::of(&mut kind).unwrap();
    field.refine([16., 16.], [24., 24.], 0.5);
    let view = field.view();
    // 0.5 m is three levels down: 257 samples a side.
    let (w, d, s, heights, _) = view.resampled();
    assert_eq!((w, d, s), (257, 257, 0.5));
    assert_eq!(heights.len(), 257 * 257);
    // A 100-sample limit allows one level down (65 a side), not three.
    let (w, d, s, _, _) = view.resampled_within(100);
    assert_eq!((w, d, s), (65, 65, 2.));
    let (w, _, s, _, _) = view.resampled_within(10);
    assert_eq!((w, s), (33, 4.));
}

#[test]
fn quick_hashes_of_packed_indices_spread_over_a_maps_slots() {
    use std::hash::Hasher;
    // Keys as the terrain mesh packs them: a level, a column and a row. A
    // hash map picks a slot by a hash's low bits, so keys that differ only
    // in their column must still differ there.
    let slots: std::collections::BTreeSet<u64> = (0..4096u64)
        .map(|i| {
            let mut h = Quick::default();
            h.write_u64((3 << 56) | (i << 28) | 17);
            h.finish() & 0xfff
        })
        .collect();
    assert!(slots.len() > 2000, "{} slots for 4096 keys", slots.len());
}

#[test]
fn a_fields_hash_follows_its_heights_and_tiles() {
    let hash = |kind: &EntityKind| {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        Field::of(kind).unwrap().hash_into(&mut h);
        std::hash::Hasher::finish(&h)
    };
    let mut kind = terrain(33, 33, 4.);
    let plain = hash(&kind);
    assert_eq!(plain, hash(&kind.clone()));
    let mut field = FieldMut::of(&mut kind).unwrap();
    field.refine([10., 10.], [60., 60.], 0.5);
    let refined = hash(&kind);
    assert_ne!(plain, refined);
    FieldMut::of(&mut kind)
        .unwrap()
        .edit([20., 20.], [21., 21.], |_, s| s.h + 0.5);
    assert_ne!(refined, hash(&kind));
}
