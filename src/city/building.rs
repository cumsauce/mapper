//! A building from its footprint, split into floors and window bays, after
//! the shape grammar of Mueller et al., "Procedural modeling of buildings"
//! (2006).
use super::{Facade, Placement, draw::*};
use crate::{Entity, Transform, geometry::transformed};

const TRIM: f32 = 0.25;
const OUT: f32 = 0.12;

/// A hole in a wall cell, along the wall and up from the floor.
struct Opening {
    from: f32,
    to: f32,
    bottom: f32,
    top: f32,
}

pub(super) fn build(
    entity: &Entity,
    footprint: &[V2],
    facade: &Facade,
    out: &mut Vec<Entity>,
    placements: &mut Vec<Placement>,
) {
    let place = |p: V3| transformed(p, &entity.transform);
    // Footprint corners in the world, wound so that area is positive.
    let mut ring: Vec<V2> = footprint
        .iter()
        .map(|&[x, z]| {
            let p = place([x, 0., z]);
            [p[0], p[2]]
        })
        .collect();
    if area(&ring) < 0. {
        ring.reverse();
    }
    let base = entity.transform.translation[1];
    let roof = base + facade.ground_height + (facade.floors - 1) as f32 * facade.floor_height;
    let mut drawing = Drawing::default();
    // The longest wall gets the door.
    let front = (0..ring.len())
        .max_by(|&a, &b| {
            let side = |i: usize| length(sub(ring[(i + 1) % ring.len()], ring[i]));
            side(a).total_cmp(&side(b))
        })
        .unwrap_or(0);
    for edge in 0..ring.len() {
        let (a, b) = (ring[edge], ring[(edge + 1) % ring.len()]);
        let width = length(sub(b, a));
        if width < 0.05 {
            continue;
        }
        let along = unit(sub(b, a));
        // With positive area the inside is to the right of each edge.
        let outward = scale(right(along), -1.);
        let point = |s: f32, depth: f32| add(add(a, scale(along, s)), scale(outward, -depth));
        let toward = [outward[0], 0., outward[1]];
        let bays = (width / facade.bay).floor().max(1.) as u32;
        let bay = width / bays as f32;
        for floor in 0..facade.floors {
            let (low, height) = if floor == 0 {
                (base, facade.ground_height)
            } else {
                let up = (floor - 1) as f32 * facade.floor_height;
                (base + facade.ground_height + up, facade.floor_height)
            };
            let wall = if floor == 0 {
                &facade.ground
            } else {
                &facade.wall
            };
            for n in 0..bays {
                let left = n as f32 * bay;
                let middle = left + bay / 2.;
                let door = floor == 0 && edge == front && n == bays / 2;
                let (w, sill, h) = if door {
                    (1.2_f32.min(bay - 0.3), 0., 2.4)
                } else if floor == 0 && facade.shopfront {
                    (bay - 0.5, 0.4, height - 1.2)
                } else {
                    (facade.window_width, facade.sill, facade.window_height)
                };
                let w = w.min(bay - 0.2);
                let h = h.min(height - sill - 0.2);
                let opening = (w > 0.2 && h > 0.2).then(|| Opening {
                    from: middle - w / 2.,
                    to: middle + w / 2.,
                    bottom: low + sill,
                    top: low + sill + h,
                });
                let mut panel = |from: f32, to: f32, bottom: f32, top: f32| {
                    if to - from > 1e-3 && top - bottom > 1e-3 {
                        drawing.wall(wall, point(from, 0.), point(to, 0.), [bottom, top], outward);
                    }
                };
                let Some(o) = opening else {
                    panel(left, left + bay, low, low + height);
                    continue;
                };
                panel(left, o.from, low, low + height);
                panel(o.to, left + bay, low, low + height);
                panel(o.from, o.to, low, o.bottom);
                panel(o.from, o.to, o.top, low + height);
                let depth = facade.recess;
                if depth > 0. {
                    for (s, face) in [(o.from, 1.), (o.to, -1.)] {
                        drawing.wall(
                            &facade.trim,
                            point(s, 0.),
                            point(s, depth),
                            [o.bottom, o.top],
                            scale(along, face),
                        );
                    }
                    for (y, face) in [(o.bottom, 1.), (o.top, -1.)] {
                        drawing.quad(
                            &facade.trim,
                            [
                                at(point(o.from, 0.), y),
                                at(point(o.to, 0.), y),
                                at(point(o.to, depth), y),
                                at(point(o.from, depth), y),
                            ],
                            [0., face, 0.],
                        );
                    }
                }
                match &facade.window_prefab {
                    Some(prefab) if floor > 0 => {
                        let sill = at(point(middle, depth), o.bottom);
                        placements.push(Placement {
                            id: format!("{}#w{edge}-{floor}-{n}", entity.id),
                            prefab: prefab.clone(),
                            pivot: None,
                            transform: Transform {
                                translation: sill,
                                rotation: [0., outward[0].atan2(outward[1]), 0.],
                                scale: [1.; 3],
                            },
                            hidden: entity.hidden,
                            group: entity.group.clone(),
                        });
                    }
                    _ => drawing.quad(
                        if door { &facade.door } else { &facade.glass },
                        [
                            at(point(o.from, depth), o.bottom),
                            at(point(o.to, depth), o.bottom),
                            at(point(o.to, depth), o.top),
                            at(point(o.from, depth), o.top),
                        ],
                        toward,
                    ),
                }
            }
        }
        // A cornice over the ground floor and one under the parapet.
        for y in [base + facade.ground_height, roof] {
            let (low, high) = (y - TRIM, y);
            let (outer_a, outer_b) = (point(-OUT, -OUT), point(width + OUT, -OUT));
            drawing.wall(&facade.trim, outer_a, outer_b, [low, high], outward);
            for (height, face) in [(high, 1.), (low, -1.)] {
                drawing.quad(
                    &facade.trim,
                    [
                        at(a, height),
                        at(b, height),
                        at(outer_b, height),
                        at(outer_a, height),
                    ],
                    [0., face, 0.],
                );
            }
        }
        if facade.parapet > 0. {
            let heights = [roof, roof + facade.parapet];
            drawing.wall(&facade.wall, a, b, heights, outward);
            drawing.wall(&facade.wall, a, b, heights, scale(outward, -1.));
        }
    }
    drawing.floor(&facade.roof, &ring, roof);
    drawing.weather(
        &entity.id,
        facade.weather,
        0.,
        &[facade.glass.as_str(), facade.door.as_str()],
    );
    out.extend(drawing.entities(entity));
}
