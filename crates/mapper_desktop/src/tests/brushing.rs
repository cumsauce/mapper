//! The brush tool: its basis, numeric size and extrusion.
use super::*;

#[test]
fn brush_basis_follows_sloped_surface() {
    let normal = Vec3::new(0.3, 0.8, -0.5).normalize();
    let Some((n, u, v)) = brush_basis(normal) else {
        panic!("valid normal");
    };
    assert!(n.dot(u).abs() < 1e-5 && n.dot(v).abs() < 1e-5 && u.dot(v).abs() < 1e-5);
    assert!((u.cross(n) - v).length() < 1e-5);
    assert!(brush_basis(Vec3::ZERO).is_none());
}

#[test]
fn numeric_brush_dimensions_keep_footprint_direction_and_require_positive_values() {
    let mut draft = BrushDraft {
        start: Vec3::ONE,
        normal: Vec3::Y,
        u: Vec3::X,
        v: Vec3::Z,
        end: Vec3::new(-1., 1., 2.),
        height: 0.,
        extrusion_anchor: None,
        numeric: "2,3".into(),
        on_solid: false,
        flip: false,
    };
    assert!(draft.lock_footprint(Vec2::ONE).is_ok());
    assert_eq!(draft.end, Vec3::new(-1., 1., 4.));
    assert_eq!(draft.extrusion_anchor, Some(Vec2::ONE));
    assert!(draft.numeric.is_empty());
    assert_eq!(brush_dimension("0.25"), Some(0.25));
    for invalid in ["1,2", "0", "NaN", "inf", "-1", ""] {
        assert!(brush_dimension(invalid).is_none());
    }
}

#[test]
fn extrusion_uses_pointer_movement_along_projected_face_normal() {
    let normal = Vec2::new(40., 30.);
    assert_eq!(extrusion_height(Vec2::ZERO, normal, true), 0.5);
    assert_eq!(extrusion_height(normal * 2., normal, false), 2.);
    assert_eq!(extrusion_height(normal * -2., normal, false), -2.);
    assert_eq!(extrusion_height(Vec2::new(0., 50.), Vec2::ZERO, true), -1.);
}

#[test]
fn brushes_extrude_both_ways_and_stay_unrotated_on_walls() {
    let draft = |height| BrushDraft {
        start: Vec3::new(2., 0., 0.),
        end: Vec3::new(2., 1., 3.),
        normal: Vec3::X,
        u: Vec3::Z,
        v: Vec3::Y,
        height,
        extrusion_anchor: None,
        numeric: String::new(),
        on_solid: false,
        flip: false,
    };
    let mut pushed = draft(-1.);
    pushed.extrusion_anchor = Some(Vec2::ZERO);
    assert!(!pushed.cuts(), "empty ground only adds");
    pushed.on_solid = true;
    assert!(pushed.cuts());
    pushed.flip = true;
    assert!(!pushed.cuts());
    for (height, x) in [(1., 2.5), (-1., 1.5)] {
        let (center, rotation, size) = draft(height).solid();
        assert_eq!(center, Vec3::new(x, 0.5, 1.5));
        assert_eq!(rotation, Quat::IDENTITY);
        assert_eq!(size, Vec3::new(1., 1., 3.));
    }
}
