//! The recipe shaded on the CPU: materials, marks and wear.
use super::*;

fn under() -> [Point; SLOTS] {
    [Point {
        color: [0.3, 0.3, 0.3],
        roughness: 0.9,
        metallic: 0.,
        normal: [0., 0., 1.],
        alpha: 1.,
    }; SLOTS]
}

/// What the shader drew for one lane before wear became tracks.
fn old_lane(lane: f32, rut: f32, age: f32, seed: u32, p: [f32; 2]) -> (f32, f32, f32) {
    let [x, _] = p;
    let patch = noise(p, [0.9, 0.9], seed ^ 17);
    let off = x - lane;
    let tyre = (1. - ((off.abs() - 0.8) / 0.4).powi(2)).max(0.);
    let drip = (1. - (off / 0.35).powi(2)).max(0.)
        * clamp01((noise(p, [0.4, 2.5], seed ^ 41) - 0.35) * 2.);
    let r = ((off.abs() - 0.8).abs() / (0.3 + 0.12 * patch)).min(1.);
    let shade = (1. - age * (0.14 * tyre + 0.35 * drip)) * (1. - rut * 0.35 * (1. - r * r));
    let rough = -age * (0.16 * tyre + 0.4 * drip);
    let h = -0.012 * age * tyre - rut * 0.05 * (1. - r * r).powi(2);
    (shade, rough, h)
}

#[test]
fn a_lane_as_tracks_wears_as_lanes_did() {
    let old: Recipe =
        serde_json::from_str(r#"{"lanes":[1.5],"rut":0.6,"age":0.7,"grain":0.6,"seed":3}"#)
            .unwrap();
    assert_eq!(old.tracks.len(), 3);
    assert_eq!(old.tracks, Track::lane(1.5, 0.6).to_vec());
    let bare = Recipe {
        age: 0.7,
        grain: 0.6,
        seed: 3,
        ..Recipe::default()
    };
    for i in 0..400 {
        let p = [-1. + i as f32 * 0.0137, i as f32 * 0.31];
        let (shade, rough, h) = old_lane(1.5, 0.6, 0.7, 3, p);
        let a = old.shade(p, &under(), 0.);
        let b = bare.shade(p, &under(), 0.);
        let want = b.color[0] * shade.max(0.).powf(2.2) / 1.;
        assert!(
            (a.color[0] - want).abs() < 2e-4,
            "{p:?}: {} vs {want}",
            a.color[0]
        );
        assert!(
            (a.roughness - (b.roughness + rough)).abs() < 1e-4,
            "{p:?} {} {} {rough}",
            a.roughness,
            b.roughness
        );
        let dh = old.height(p, 0.) - bare.height(p, 0.);
        assert!((dh - h).abs() < 1e-5, "{p:?}: {dh} vs {h}");
    }
}

#[test]
fn tracks_are_stored_and_lanes_are_not() {
    let r = Recipe {
        tracks: Track::lane(0., 0.).to_vec(),
        ..Recipe::default()
    };
    let json = serde_json::to_string(&r).unwrap();
    assert!(json.contains("\"tracks\"") && !json.contains("lanes"));
    assert_eq!(serde_json::from_str::<Recipe>(&json).unwrap(), r);
    assert!(!json.contains("paths"));
}

fn worn() -> Recipe {
    Recipe {
        age: 0.8,
        wear: 0.6,
        grain: 0.3,
        seed: 5,
        marks: vec![Mark {
            rect: [-3., 3., -10., 10.],
            color: [1., 1., 1., 1.],
            wears: true,
            ..Mark::default()
        }],
        ..Recipe::default()
    }
}

#[test]
/// A path's grime, polish and sink are not scaled by age, so this one
/// gives them already scaled by `worn()`'s age of 0.8.
fn a_path_along_wears_as_a_track_does() {
    let track = Track {
        at: 0.7,
        half: 0.5,
        grime: 0.3,
        polish: 0.2,
        sink: 0.01,
        rut: 0.5,
        scuff: 1.,
        mottle: 0.6,
    };
    let by_track = Recipe {
        tracks: vec![track],
        ..worn()
    };
    let by_path = Recipe {
        paths: vec![WearPath {
            a: [0.7, -20.],
            b: [0.7, 20.],
            half: 0.5,
            grime: 0.3 * 0.8,
            polish: 0.2 * 0.8,
            sink: 0.01 * 0.8,
            rut: 0.5,
            scuff: 1.,
            mottle: 0.6,
        }],
        ..worn()
    };
    for i in 0..300 {
        let p = [-0.5 + i as f32 * 0.009, -8. + i as f32 * 0.053];
        let (a, b) = (
            by_track.shade(p, &under(), 0.),
            by_path.shade(p, &under(), 0.),
        );
        for k in 0..3 {
            assert!((a.color[k] - b.color[k]).abs() < 1e-5, "{p:?}");
            assert!((a.normal[k] - b.normal[k]).abs() < 1e-4, "{p:?}");
        }
        assert!((a.roughness - b.roughness).abs() < 1e-5, "{p:?}");
        assert!((by_track.height(p, 0.) - by_path.height(p, 0.)).abs() < 1e-6);
    }
}

#[test]
fn a_point_path_wears_a_disc() {
    let r = Recipe {
        paths: vec![WearPath {
            a: [1., 2.],
            b: [1., 2.],
            half: 0.6,
            grime: 0.5,
            polish: 0.3,
            sink: 0.02,
            ..WearPath::default()
        }],
        ..worn()
    };
    let bare = worn();
    for i in 0..200 {
        let turn = i as f32 * 0.7;
        let d = (i % 9) as f32 * 0.1;
        let p = [1. + d * turn.cos(), 2. + d * turn.sin()];
        let (a, b) = (r.shade(p, &under(), 0.), bare.shade(p, &under(), 0.));
        if d < 0.55 {
            assert!(
                a.color[0] < b.color[0] && a.roughness < b.roughness,
                "{p:?}"
            );
            assert!(r.height(p, 0.) < bare.height(p, 0.));
        } else if d > 0.65 {
            assert_eq!(a.color, b.color, "{p:?}");
        }
    }
    // Rings at the same distance wear alike.
    let at = |t: f32| r.height([1. + 0.3 * t.cos(), 2. + 0.3 * t.sin()], 0.);
    let base = |t: f32| bare.height([1. + 0.3 * t.cos(), 2. + 0.3 * t.sin()], 0.);
    assert!(((at(0.) - base(0.)) - (at(2.) - base(2.))).abs() < 1e-6);
}

#[test]
fn overlapping_paths_wear_as_one() {
    let path = WearPath {
        a: [0.5, -4.],
        b: [0.5, 4.],
        half: 0.6,
        grime: 0.4,
        polish: 0.3,
        sink: 0.02,
        rut: 0.4,
        scuff: 1.,
        mottle: 0.5,
    };
    let one = Recipe {
        paths: vec![path],
        ..worn()
    };
    let two = Recipe {
        paths: vec![
            WearPath {
                b: [0.5, 1.],
                ..path
            },
            WearPath {
                a: [0.5, -1.],
                ..path
            },
        ],
        ..worn()
    };
    for i in 0..300 {
        let p = [-0.2 + i as f32 * 0.0047, -1. + i as f32 * 0.0067];
        let (a, b) = (one.shade(p, &under(), 0.), two.shade(p, &under(), 0.));
        for k in 0..3 {
            assert!((a.color[k] - b.color[k]).abs() < 1e-5, "{p:?}");
            assert!((a.normal[k] - b.normal[k]).abs() < 1e-4, "{p:?}");
        }
        assert!((a.roughness - b.roughness).abs() < 1e-5, "{p:?}");
        assert!((one.height(p, 0.) - two.height(p, 0.)).abs() < 1e-6);
    }
}

#[test]
fn a_path_wears_a_new_surface() {
    let path = WearPath {
        a: [0., 0.],
        b: [0., 5.],
        half: 0.5,
        grime: 0.3,
        polish: 0.2,
        sink: 0.01,
        ..WearPath::default()
    };
    let new = Recipe {
        paths: vec![path],
        ..Recipe::default()
    };
    let p = [0.1, 2.];
    let (a, b) = (
        new.shade(p, &under(), 0.),
        Recipe::default().shade(p, &under(), 0.),
    );
    let w = 1. - (0.1_f32 / 0.5).powi(2);
    let want = b.color[0] * (1. - 0.3 * w).powf(2.2);
    assert!((a.color[0] - want).abs() < 1e-5, "{} vs {want}", a.color[0]);
    assert!((a.roughness - (b.roughness - 0.2 * w)).abs() < 1e-5);
    assert!((new.height(p, 0.) - (Recipe::default().height(p, 0.) - 0.01 * w)).abs() < 1e-6);
}

#[test]
fn paths_round_trip() {
    let r = Recipe {
        paths: vec![WearPath {
            a: [0., 1.],
            b: [2., 3.],
            half: 0.4,
            scuff: 0.5,
            ..WearPath::default()
        }],
        ..Recipe::default()
    };
    let json = serde_json::to_string(&r).unwrap();
    assert!(json.contains("\"paths\""));
    assert_eq!(serde_json::from_str::<Recipe>(&json).unwrap(), r);
    let short: Recipe = serde_json::from_str(r#"{"paths":[{"a":[1,1],"half":2}]}"#).unwrap();
    assert_eq!(short.paths[0].b, [0., 0.]);
}

#[test]
fn a_clear_surface_lets_what_is_behind_show_through() {
    let water = Recipe {
        clear: 0.25,
        ..Recipe::default()
    };
    assert!(water.blends());
    assert!((water.presence([0., 0.]) - 0.75).abs() < 1e-6);
    let stored: Recipe = serde_json::from_str(r#"{"clear": 3}"#).unwrap();
    assert_eq!(stored.clear, 1., "clamped");
    assert!(!Recipe::default().blends());
    assert_eq!(Recipe::default().presence([0., 0.]), 1.);
}
