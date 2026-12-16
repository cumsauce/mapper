//! The size of a whole exported city. Slow; run with
//! `cargo test --release --lib export::budget_tests -- --ignored --nocapture`.

fn hilly_city() -> crate::Project {
    // `MAPPER_BUDGET_MAP` measures another map instead.
    let path = std::env::var("MAPPER_BUDGET_MAP").unwrap_or_else(|_| {
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/examples/hilly-city/hilly-city.map"
        )
        .into()
    });
    let bytes = std::fs::read(path).unwrap();
    crate::collab::CollabDocument::load(&bytes)
        .unwrap()
        .project()
        .unwrap()
}

#[test]
#[ignore]
fn triangles_by_kind() {
    let project = hilly_city();
    let scene = crate::geometry::evaluate(&project).unwrap();
    let mut by = std::collections::BTreeMap::<String, (usize, usize)>::new();
    for mesh in &scene.meshes {
        let kind = match project.entities.get(&mesh.entity_id).map(|e| &e.kind) {
            Some(crate::EntityKind::Custom { kind, .. }) => kind.clone(),
            Some(other) => format!("{:?}", std::mem::discriminant(other)),
            None => "?".into(),
        };
        let at = by.entry(kind).or_default();
        at.0 += mesh.indices.len() / 3;
        at.1 += mesh.positions.len();
    }
    for (kind, (tris, verts)) in by {
        println!("{tris:9} tris {verts:9} corners  {kind}");
    }
}

#[test]
#[ignore]
fn triangles_by_material() {
    let project = hilly_city();
    let (lowered, _) = crate::generate::lower(&project);
    let mut by = std::collections::BTreeMap::<String, (usize, usize, usize)>::new();
    for e in lowered.entities.values() {
        let owner = crate::instance::owner(&e.id);
        let kind = match project.entities.get(owner).map(|e| &e.kind) {
            Some(crate::EntityKind::Custom { kind, .. }) => kind.clone(),
            _ => "-".into(),
        };
        let (what, tris) = match &e.kind {
            crate::EntityKind::Brush { material, .. } => (
                format!(
                    "brush {}",
                    material
                        .as_deref()
                        .unwrap_or("")
                        .chars()
                        .take(30)
                        .collect::<String>()
                ),
                12,
            ),
            crate::EntityKind::MeshPatch {
                material, indices, ..
            } => (
                format!(
                    "patch {}",
                    material
                        .as_deref()
                        .unwrap_or("")
                        .chars()
                        .take(30)
                        .collect::<String>()
                ),
                indices.len() / 3,
            ),
            other => (format!("{:?}", std::mem::discriminant(other)), 0),
        };
        let at = by.entry(format!("{kind:10} {what}")).or_default();
        at.0 += 1;
        at.1 += tris;
    }
    let mut rows: Vec<_> = by.into_iter().collect();
    rows.sort_by_key(|r| std::cmp::Reverse(r.1.1));
    for (k, (n, tris, _)) in rows.iter().take(40) {
        println!("{n:7} ents {tris:8} tris  {k}");
    }
}

#[test]
#[ignore]
fn biggest_road_patch() {
    let project = hilly_city();
    let (lowered, _) = crate::generate::lower(&project);
    let mut patches: Vec<_> = lowered
        .entities
        .values()
        .filter_map(|e| match &e.kind {
            crate::EntityKind::MeshPatch {
                vertices,
                indices,
                material,
                ..
            } => Some((
                indices.len() / 3,
                e.id.clone(),
                vertices,
                indices,
                material.clone(),
            )),
            _ => None,
        })
        .collect();
    patches.sort_by_key(|p| std::cmp::Reverse(p.0));
    for (tris, id, v, idx, m) in patches.iter().take(3) {
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        for p in v.iter() {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        // Normals by direction and triangle areas.
        let (mut up, mut down, mut side, mut tiny) = (0, 0, 0, 0);
        for t in idx.as_chunks::<3>().0.iter() {
            let p = [0, 1, 2].map(|i| v[t[i] as usize]);
            let e = |k: usize| p[1][k] - p[0][k];
            let f = |k: usize| p[2][k] - p[0][k];
            let n = [
                e(1) * f(2) - e(2) * f(1),
                e(2) * f(0) - e(0) * f(2),
                e(0) * f(1) - e(1) * f(0),
            ];
            let a = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if a < 0.01 {
                tiny += 1;
            }
            let y = n[1] / a.max(1e-9);
            if y > 0.7 {
                up += 1
            } else if y < -0.7 {
                down += 1
            } else {
                side += 1
            }
        }
        println!(
            "{id} {tris} tris {} corners lo {lo:?} hi {hi:?} up {up} down {down} side {side} tiny(<0.005m2) {tiny} {}",
            v.len(),
            m.as_deref()
                .unwrap_or("")
                .chars()
                .take(200)
                .collect::<String>()
        );
    }
}

#[test]
#[ignore]
fn what_simplifying_saves() {
    use crate::geom::simplify::{simplify, weld, without_small};
    let project = hilly_city();
    let scene = crate::geometry::evaluate(&project).unwrap();
    for (label, error, small) in [
        ("clean", 0.002, 0.),
        ("collide", 0.03, 0.),
        ("collide5", 0.05, 0.),
        ("far", 0.4, 1.5),
        ("far1", 1.0, 3.0),
    ] {
        let t = std::time::Instant::now();
        let (mut before, mut after, mut verts) = (0, 0, 0);
        for mesh in &scene.meshes {
            if !matches!(
                project.entities.get(&mesh.entity_id).map(|e| &e.kind),
                Some(crate::EntityKind::Custom { .. })
            ) {
                continue;
            }
            let (w, _) = weld(&mesh.positions, &mesh.indices, 1e-4);
            before += mesh.indices.len() / 3;
            let (s, _) = simplify(&w, error, &[], &[]);
            let kept = if small > 0. {
                without_small(&s, small).len()
            } else {
                s.triangles()
            };
            after += kept;
            verts += s.positions.len();
        }
        println!(
            "{label}: {before} -> {after} tris, {verts} verts, {:.1} s",
            t.elapsed().as_secs_f32()
        );
    }
}

#[test]
#[ignore]
fn placed_copies() {
    let project = hilly_city();
    let (lowered, _) = crate::generate::lower(&project);
    let mut by = std::collections::BTreeMap::<String, (usize, usize)>::new();
    for e in lowered.entities.values() {
        let Some((_, rest)) = e.id.split_once('#') else {
            continue;
        };
        let drawn = rest.chars().all(|c| c.is_ascii_digit());
        let tris = match &e.kind {
            crate::EntityKind::Brush { .. } => 12,
            crate::EntityKind::MeshPatch { indices, .. } => indices.len() / 3,
            _ => 0,
        };
        let key = if drawn {
            "drawn".to_string()
        } else {
            format!("placed {}", e.group.as_deref().unwrap_or("-"))
        };
        let at = by.entry(key).or_default();
        at.0 += 1;
        at.1 += tris;
    }
    for (k, (n, t)) in &by {
        println!("{n:7} ents {t:8} tris {k}");
    }
    let sample: Vec<_> = lowered
        .entities
        .keys()
        .filter(|id| {
            id.contains('#')
                && !id
                    .split_once('#')
                    .unwrap()
                    .1
                    .chars()
                    .all(|c| c.is_ascii_digit())
        })
        .take(5)
        .collect();
    println!("{sample:?}");
}

#[test]
#[ignore]
fn repeated_pieces() {
    use crate::geom::simplify::weld;
    let project = hilly_city();
    let scene = crate::geometry::evaluate(&project).unwrap();
    let mut keys = std::collections::HashMap::<(String, Vec<i64>), (usize, usize)>::new();
    let mut total = 0;
    for mesh in &scene.meshes {
        if !matches!(
            project.entities.get(&mesh.entity_id).map(|e| &e.kind),
            Some(crate::EntityKind::Custom { .. })
        ) {
            continue;
        }
        let (w, _) = weld(&mesh.positions, &mesh.indices, 1e-4);
        total += w.triangles();
        // Pieces joined through shared corners.
        let n = w.positions.len();
        let mut parent: Vec<usize> = (0..n).collect();
        fn root(p: &mut [usize], mut v: usize) -> usize {
            while p[v] != v {
                p[v] = p[p[v]];
                v = p[v];
            }
            v
        }
        for t in w.indices.as_chunks::<3>().0.iter() {
            let r = root(&mut parent, t[0] as usize);
            for &v in &t[1..] {
                let s = root(&mut parent, v as usize);
                parent[s] = r;
            }
        }
        let mut pieces = std::collections::HashMap::<usize, Vec<usize>>::new();
        for (k, t) in w.indices.as_chunks::<3>().0.iter().enumerate() {
            pieces
                .entry(root(&mut parent, t[0] as usize))
                .or_default()
                .push(k);
        }
        for tris in pieces.values() {
            let mut lo = [f32::MAX; 3];
            for &k in tris {
                for i in 0..3 {
                    let p = w.positions[w.indices[k * 3 + i] as usize];
                    for a in 0..3 {
                        lo[a] = lo[a].min(p[a]);
                    }
                }
            }
            let mut key: Vec<i64> = Vec::new();
            for &k in tris {
                for i in 0..3 {
                    let p = w.positions[w.indices[k * 3 + i] as usize];
                    for a in 0..3 {
                        key.push(((p[a] - lo[a]) * 1000.).round() as i64);
                    }
                }
            }
            let e = keys
                .entry((mesh.material.clone().unwrap_or_default(), key))
                .or_default();
            e.0 += 1;
            e.1 = tris.len();
        }
    }
    let mut saved = 0;
    let mut copies = 0;
    let mut kinds = 0;
    for (count, tris) in keys.values() {
        if *count >= 4 {
            saved += (count - 1) * tris;
            copies += count;
            kinds += 1;
        }
    }
    println!(
        "total {total} tris; repeated (>=4 copies, translation only): {kinds} shapes, {copies} copies, {saved} tris saved"
    );
}

#[test]
#[ignore]
fn faces_pressed_together() {
    let project = hilly_city();
    let scene = crate::geometry::evaluate(&project).unwrap();
    type T = [[f32; 3]; 3];
    let mut tris: Vec<(T, [f32; 3], f32)> = Vec::new();
    for mesh in &scene.meshes {
        if !matches!(
            project.entities.get(&mesh.entity_id).map(|e| &e.kind),
            Some(crate::EntityKind::Custom { .. })
        ) {
            continue;
        }
        for t in mesh.indices.as_chunks::<3>().0.iter() {
            let p = [0, 1, 2].map(|i| mesh.positions[t[i] as usize]);
            let n = mesh.normals[t[0] as usize];
            let d = n[0] * p[0][0] + n[1] * p[0][1] + n[2] * p[0][2];
            tris.push((p, n, d));
        }
    }
    let key = |n: [f32; 3], d: f32| {
        (
            (n[0] * 200.).round() as i32,
            (n[1] * 200.).round() as i32,
            (n[2] * 200.).round() as i32,
            (d * 200.).round() as i64,
        )
    };
    let mut planes = std::collections::HashMap::<_, Vec<usize>>::new();
    for (i, (_, n, d)) in tris.iter().enumerate() {
        planes.entry(key(*n, *d)).or_default().push(i);
    }
    let inside = |q: [f32; 3], t: &T, n: [f32; 3]| {
        (0..3).all(|k| {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let e = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let w = [q[0] - a[0], q[1] - a[1], q[2] - a[2]];
            let c = [
                e[1] * w[2] - e[2] * w[1],
                e[2] * w[0] - e[0] * w[2],
                e[0] * w[1] - e[1] * w[0],
            ];
            c[0] * n[0] + c[1] * n[1] + c[2] * n[2] >= -1e-6
        })
    };
    let mut hidden = 0;
    for (p, n, d) in &tris {
        let m = [-n[0], -n[1], -n[2]];
        let c = [0, 1, 2].map(|a| (p[0][a] + p[1][a] + p[2][a]) / 3.);
        let mut found = false;
        'near: for dn in [-1i64, 0, 1] {
            let (a, b, cc, dd) = key(m, -d);
            if let Some(list) = planes.get(&(a, b, cc, dd + dn)) {
                for &j in list {
                    let (q, qn, _) = &tris[j];
                    if inside(c, q, *qn) {
                        found = true;
                        break 'near;
                    }
                }
            }
        }
        if found {
            hidden += 1;
        }
    }
    println!(
        "{} triangles, {hidden} pressed against an opposite face",
        tris.len()
    );
}

#[test]
#[ignore]
fn one_tower_near_and_far() {
    let project = hilly_city();
    let scene = crate::geometry::evaluate_levels(&project, true).unwrap();
    let id = "town-b13-9";
    let mine: Vec<_> = scene
        .meshes
        .iter()
        .filter(|m| m.entity_id == id)
        .cloned()
        .collect();
    for m in &mine {
        println!(
            "source {:?} {:?} {} tris",
            m.detail,
            m.material.as_deref().map(|s| &s[..s.len().min(40)]),
            m.indices.len() / 3
        );
    }
    let nodes = super::levels::levels(&project, &mine, true);
    for n in &nodes {
        for m in &n.meshes {
            println!(
                "{} {:?} {} tris",
                n.name,
                m.material.as_deref().map(|s| &s[..s.len().min(40)]),
                m.indices.len() / 3
            );
        }
    }
}

#[test]
#[ignore]
fn one_tower_glass() {
    let project = hilly_city();
    let scene = crate::geometry::evaluate_levels(&project, true).unwrap();
    let id = "town-b13-9";
    let near: Vec<_> = scene
        .meshes
        .iter()
        .filter(|m| m.entity_id == id && m.detail == crate::Detail::Near)
        .collect();
    let glass = near
        .iter()
        .find(|m| m.material.as_deref() == Some("#35495c"))
        .unwrap();
    println!(
        "glass alone: {}",
        super::levels::reduce(&[glass], 0.002, 0.)[0].indices.len() / 3
    );
    let wall = near.iter().find(|m| m.indices.len() / 3 == 5392).unwrap();
    let both = super::levels::reduce(&[wall, glass], 0.002, 0.);
    println!(
        "wall+glass: {} {}",
        both[0].indices.len() / 3,
        both[1].indices.len() / 3
    );
    let all = super::levels::reduce(&near, 0.002, 0.);
    for (m, o) in near.iter().zip(&all) {
        println!(
            "{:?} {} -> {}",
            m.material.as_deref().map(|s| &s[..s.len().min(30)]),
            m.indices.len() / 3,
            o.indices.len() / 3
        );
    }
    for (i, other) in near.iter().enumerate() {
        if std::ptr::eq(*other, *glass) {
            continue;
        }
        let r = super::levels::reduce(&[glass, other], 0.002, 0.);
        println!(
            "glass+{i} ({:?}): glass {} other {} -> {}",
            other.material.as_deref().map(|s| &s[..s.len().min(20)]),
            r[0].indices.len() / 3,
            other.indices.len() / 3,
            r[1].indices.len() / 3
        );
    }
    let p = &glass.positions;
    println!("glass first tri {:?} {:?} {:?}", p[0], p[1], p[2]);
}

/// What a viewer draws of the map, near and far, and how long it takes the
/// first time and again.
#[test]
#[ignore]
fn viewer_draws() {
    let project = hilly_city();
    let t = std::time::Instant::now();
    let (lowered, _) = crate::generate::lower(&project);
    println!("lower: {:.1} s", t.elapsed().as_secs_f32());
    let t = std::time::Instant::now();
    let _ = crate::generate::lower(&project);
    println!("lower again: {:.1} s", t.elapsed().as_secs_f32());
    let t = std::time::Instant::now();
    let _ = crate::geometry::evaluate(&project).unwrap();
    println!("evaluate: {:.1} s", t.elapsed().as_secs_f32());
    let t = std::time::Instant::now();
    let found = super::instancing::drawn(&project, lowered.as_ref()).unwrap();
    println!(
        "evaluate each and find copies: {:.1} s",
        t.elapsed().as_secs_f32()
    );
    let t = std::time::Instant::now();
    let _ = super::levels::levels(&project, found.meshes(), false);
    println!("levels: {:.1} s", t.elapsed().as_secs_f32());
    let t = std::time::Instant::now();
    let _ = super::levels::levels(&project, found.meshes(), false);
    println!("levels again: {:.1} s", t.elapsed().as_secs_f32());
    let t = std::time::Instant::now();
    let _ = super::instancing::shapes(&found.copies);
    println!("copies' shapes: {:.1} s", t.elapsed().as_secs_f32());
    for turn in ["first", "again"] {
        let t = std::time::Instant::now();
        let drawn = super::draws(&project).unwrap();
        let shared = drawn.draws.len()
            - drawn
                .draws
                .iter()
                .map(|d| d.meshes.start)
                .collect::<std::collections::BTreeSet<_>>()
                .len();
        println!(
            "{turn}: {:.1} s, {} draws ({} of shared meshes), {} meshes, {} tris near, {} far",
            t.elapsed().as_secs_f32(),
            drawn.draws.len(),
            shared,
            drawn.meshes.len(),
            drawn.triangles(false),
            drawn.triangles(true),
        );
    }
}

/// A picture of the whole map from above and one from a camera, written to
/// `MAPPER_BUDGET_OUT` (a folder).
#[test]
#[ignore]
fn whole_map_pictures() {
    use crate::diagnostics::{surfaces, views};
    let project = hilly_city();
    let out = std::env::var("MAPPER_BUDGET_OUT").unwrap_or_else(|_| ".".into());
    for (name, camera, lod) in [
        (
            "top",
            views::Camera::Framed(scene_raster::DiagnosticView::Top),
            surfaces::Lod::Framed(1600),
        ),
        (
            "camera",
            views::Camera::Perspective(scene_raster::PerspectiveCamera {
                position: [-700., 420., 900.],
                target: [0., 0., -150.],
                fov_deg: 50.,
            }),
            surfaces::Lod::From([-700., 420., 900.]),
        ),
    ] {
        let t = std::time::Instant::now();
        let geometry = surfaces::Geometry::evaluate_at(
            &project,
            None,
            surfaces::GeometryScope::Visual,
            None,
            lod,
        )
        .unwrap();
        let triangles = geometry.triangles().count();
        println!("{name}: geometry {:.1} s", t.elapsed().as_secs_f32());
        let (png, _) = views::view(
            &geometry,
            camera,
            views::Lighting::of(&project),
            1600,
            1340,
            None,
            None,
            None,
        )
        .unwrap();
        std::fs::write(format!("{out}/{name}.png"), png).unwrap();
        println!(
            "{name}: {triangles} tris, {:.1} s",
            t.elapsed().as_secs_f32()
        );
    }
}
