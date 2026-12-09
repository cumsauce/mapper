//! What stands on and under a road: street props along it, barriers along its
//! raised edges and piers beneath it. Each takes a model of the map's own or a
//! plain placeholder, which is reported so one can be supplied.
use super::{Placement, Prop, RoadProfile, draw::*};
use crate::{Entity, EntityKind, Transform};
use std::collections::BTreeSet;

pub const KINDS: [&str; 19] = [
    "exit_sign",
    "crash_cushion",
    "bollard",
    "ped_signal",
    "yield_sign",
    "utility_pole",
    "parked_car",
    "cone",
    "roadwork",
    "lamp",
    "tree",
    "bench",
    "bin",
    "hydrant",
    "speed_sign",
    "bus_stop",
    "barrier",
    "pier_column",
    "pier_cap",
];

/// Meters between a kind along a road, or `None` where it does not belong.
/// For a barrier it is the length of one piece.
pub fn spacing(profile: &RoadProfile, kind: &str) -> Option<f32> {
    let set = profile.props.get(kind);
    if set.is_some_and(|p| p.off) {
        return None;
    }
    if let Some(spacing) = set.and_then(|p| p.spacing) {
        return Some(spacing);
    }
    let walk = profile.sidewalk;
    let usual = match kind {
        "barrier" => return Some(2.),
        // Placed once where they belong rather than at intervals.
        "exit_sign" | "crash_cushion" | "ped_signal" | "yield_sign" => return Some(1.),
        "pier_column" | "pier_cap" => return Some(20.),
        _ if !profile.dressing => None,
        "lamp" if walk >= 1.5 => Some(30.),
        "lamp" if walk == 0. && profile.markings => Some(45.),
        "speed_sign" if walk >= 1.5 => Some(120.),
        "speed_sign" if walk == 0. && profile.markings => Some(200.),
        "hydrant" if walk >= 2. => Some(90.),
        "bin" if walk >= 2. => Some(45.),
        "tree" if walk >= 3.5 => Some(14.),
        "bench" if walk >= 3.5 => Some(60.),
        "bollard" if walk >= 3.5 => Some(1.6),
        "utility_pole" if walk == 0. && !profile.markings && profile.ruts > 0. => Some(35.),
        _ => None,
    };
    // Asking for a kind by name places it even where it is not usual.
    usual.or(set.map(|_| match kind {
        "parked_car" => 6.,
        "cone" => 3.,
        "roadwork" => 2.5,
        "bollard" => 1.6,
        "utility_pole" => 35.,
        _ => 150.,
    }))
}

/// Gathers the models placed and the placeholders drawn.
pub struct Placer<'a> {
    pub drawing: &'a mut Drawing,
    pub out: &'a mut Vec<Entity>,
    pub placements: &'a mut Vec<Placement>,
    pub used: &'a mut BTreeSet<&'static str>,
}

impl Placer<'_> {
    /// Stands the profile's model for `kind` at `base`, its +Z toward `facing`
    /// and `tall` scaling its height. False when there is none.
    pub fn model(
        &mut self,
        owner: &Entity,
        profile: &RoadProfile,
        kind: &str,
        id: String,
        base: V3,
        facing: V2,
        tall: f32,
    ) -> bool {
        let Some(Prop { prefab, asset, .. }) = profile.props.get(kind) else {
            return false;
        };
        let transform = Transform {
            translation: base,
            rotation: [0., facing[0].atan2(facing[1]), 0.],
            scale: [1., tall, 1.],
        };
        if let Some(prefab) = prefab {
            self.placements.push(Placement {
                id,
                prefab: prefab.clone(),
                pivot: None,
                transform,
                hidden: false,
                group: owner.group.clone(),
            });
        } else if let Some(asset) = asset {
            let mut prop = Entity::new(
                id.clone(),
                id,
                EntityKind::LinkedProp {
                    asset: asset.into(),
                    source: None,
                },
            );
            prop.transform = transform;
            self.out.push(prop);
        } else {
            return false;
        }
        true
    }

    /// A box on `base`: `size` is across, up and toward `facing`.
    pub fn block(&mut self, color: &str, base: V3, facing: V2, size: [f32; 3]) {
        let across = right(facing);
        let corner = |a: f32, b: f32| {
            add(
                [base[0], base[2]],
                add(
                    scale(across, a * size[0] / 2.),
                    scale(facing, b * size[2] / 2.),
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
            let out = sub(scale(add(a, b), 0.5), [base[0], base[2]]);
            self.drawing
                .wall(color, a, b, [base[1], base[1] + size[1]], out);
        }
        self.drawing.floor(color, &ring, base[1] + size[1]);
    }

    /// A street prop: the map's model, or its placeholder.
    pub fn stand(
        &mut self,
        owner: &Entity,
        profile: &RoadProfile,
        kind: &'static str,
        id: String,
        base: V3,
        facing: V2,
    ) {
        if self.model(owner, profile, kind, id, base, facing, 1.) {
            return;
        }
        self.used.insert(kind);
        let up = |h: f32| [base[0], base[1] + h, base[2]];
        let ahead = |d: f32, h: f32| {
            [
                base[0] + facing[0] * d,
                base[1] + h,
                base[2] + facing[1] * d,
            ]
        };
        const POLE: &str = "#3a3e42";
        match kind {
            "lamp" => {
                self.block(POLE, base, facing, [0.16, 6., 0.16]);
                self.block(POLE, ahead(0.6, 5.9), facing, [0.1, 0.1, 1.2]);
                self.block("#e8e2b8", ahead(1.2, 5.75), facing, [0.3, 0.15, 0.5]);
            }
            "tree" => {
                self.block("#5b4632", base, facing, [0.25, 2.4, 0.25]);
                self.block("#4d6b38", up(2.2), facing, [2.2, 2., 2.2]);
            }
            "bench" => {
                self.block(POLE, base, facing, [1.5, 0.42, 0.1]);
                self.block("#7a5a38", up(0.42), facing, [1.8, 0.08, 0.5]);
                self.block("#7a5a38", ahead(-0.22, 0.55), facing, [1.8, 0.4, 0.07]);
            }
            "bin" => self.block("#2f4a3a", base, facing, [0.5, 0.95, 0.5]),
            "hydrant" => {
                self.block("#b3261e", base, facing, [0.28, 0.6, 0.28]);
                self.block("#b3261e", up(0.6), facing, [0.18, 0.18, 0.18]);
            }
            "speed_sign" => {
                self.block(POLE, base, facing, [0.08, 2.1, 0.08]);
                self.block("#e8e8e2", up(2.1), facing, [0.6, 0.75, 0.05]);
            }
            "exit_sign" => {
                for side in [-1.2, 1.2] {
                    let across = right(facing);
                    let post = [
                        base[0] + across[0] * side,
                        base[1],
                        base[2] + across[1] * side,
                    ];
                    self.block(POLE, post, facing, [0.12, 3.2, 0.12]);
                }
                self.block("#1f6b45", up(3.), facing, [3.4, 1.6, 0.08]);
                self.block("#e8e8e2", ahead(0.05, 3.9), facing, [2.6, 0.22, 0.02]);
                self.block("#e8e8e2", ahead(0.05, 3.4), facing, [1.8, 0.22, 0.02]);
            }
            "crash_cushion" => {
                for k in 0..4 {
                    let d = k as f32 * 0.55;
                    self.block("#d8a51c", ahead(d, 0.), facing, [0.9, 0.85, 0.45]);
                }
            }
            "bollard" => self.block(POLE, base, facing, [0.16, 0.9, 0.16]),
            "ped_signal" => {
                self.block(POLE, base, facing, [0.1, 2.5, 0.1]);
                self.block(POLE, up(2.5), facing, [0.34, 0.4, 0.22]);
                self.block("#d0342c", ahead(0.12, 2.62), facing, [0.2, 0.2, 0.02]);
            }
            "yield_sign" => {
                self.block(POLE, base, facing, [0.08, 2., 0.08]);
                self.block("#b3261e", up(2.), facing, [0.75, 0.65, 0.04]);
                self.block("#e8e8e2", ahead(0.03, 2.2), facing, [0.35, 0.3, 0.02]);
            }
            "utility_pole" => {
                self.block("#5b4632", base, facing, [0.28, 8., 0.28]);
                self.block("#5b4632", up(7.4), facing, [0.12, 0.12, 1.6]);
            }
            "parked_car" => {
                // Facing is the way it points.
                let shade = ["#8f2f2a", "#2c4f7c", "#c9c9c4", "#2b2e31"]
                    [((base[0] * 7.3 + base[2] * 3.1).abs() as usize) % 4];
                self.block(shade, up(0.3), facing, [1.8, 0.6, 4.3]);
                self.block("#33434f", ahead(-0.2, 0.9), facing, [1.7, 0.55, 2.2]);
                for end in [-1.4, 1.4] {
                    self.block("#151515", ahead(end, 0.), facing, [1.85, 0.62, 0.65]);
                }
            }
            "cone" => {
                self.block("#222222", base, facing, [0.4, 0.04, 0.4]);
                self.block("#e0661c", up(0.04), facing, [0.2, 0.35, 0.2]);
                self.block("#e8e8e2", up(0.39), facing, [0.15, 0.12, 0.15]);
                self.block("#e0661c", up(0.51), facing, [0.1, 0.2, 0.1]);
            }
            "roadwork" => {
                self.block("#e0661c", up(0.55), facing, [2., 0.3, 0.12]);
                for side in [-0.8, 0.8] {
                    let across = right(facing);
                    let leg = [
                        base[0] + across[0] * side,
                        base[1],
                        base[2] + across[1] * side,
                    ];
                    self.block(POLE, leg, facing, [0.08, 0.55, 0.5]);
                }
            }
            _ => {
                for side in [-1.4, 1.4] {
                    let across = right(facing);
                    let post = [
                        base[0] + across[0] * side,
                        base[1],
                        base[2] + across[1] * side,
                    ];
                    self.block(POLE, post, facing, [0.08, 2.4, 0.08]);
                }
                self.block("#33434f", up(2.4), facing, [3.2, 0.12, 1.4]);
                self.block("#6d8796", ahead(-0.6, 0.3), facing, [3., 1.9, 0.05]);
            }
        }
    }

    /// The light a lamp at `base` throws, out over the road.
    pub fn light(&mut self, owner: &Entity, lumens: f32, id: String, base: V3, facing: V2) {
        if lumens <= 0. {
            return;
        }
        let mut light = Entity::new(
            id.clone(),
            id,
            EntityKind::Light {
                light_type: crate::LightType::Point,
                color: [1., 0.82, 0.55],
                intensity: lumens,
                range: 18.,
            },
        );
        light.group = owner.group.clone();
        light.transform.translation = [
            base[0] + facing[0] * 1.2,
            base[1] + 5.6,
            base[2] + facing[1] * 1.2,
        ];
        self.out.push(light);
    }

    /// Two sagging wires between the tops of neighbouring poles.
    pub fn wires(&mut self, a: V3, b: V3) {
        let across = scale(right(unit([b[0] - a[0], b[2] - a[2]])), 0.7);
        for side in [-1., 1.] {
            let at_t = |t: f32, half: f32| -> V3 {
                let sag = 4. * t * (1. - t) * 0.6;
                [
                    a[0] + (b[0] - a[0]) * t + across[0] * side,
                    a[1] + (b[1] - a[1]) * t + 7.5 - sag + half,
                    a[2] + (b[2] - a[2]) * t + across[1] * side,
                ]
            };
            for k in 0..8 {
                let (t, u) = (k as f32 / 8., (k + 1) as f32 / 8.);
                for facing in [1., -1.] {
                    self.drawing.quad(
                        "#1b1b1b",
                        [
                            at_t(t, -0.015),
                            at_t(u, -0.015),
                            at_t(u, 0.015),
                            at_t(t, 0.015),
                        ],
                        [across[0] * facing, 0., across[1] * facing],
                    );
                }
            }
        }
    }

    /// One barrier piece from `a` to `b`, facing `facing`.
    pub fn barrier(
        &mut self,
        owner: &Entity,
        profile: &RoadProfile,
        id: String,
        [a, b]: [V3; 2],
        facing: V2,
    ) {
        let middle: V3 = std::array::from_fn(|i| (a[i] + b[i]) / 2.);
        if self.model(owner, profile, "barrier", id, middle, facing, 1.) {
            return;
        }
        self.used.insert("barrier");
        let side = scale(unit(facing), 0.12);
        let at_end = |p: V3, w: f32, h: f32| [p[0] + side[0] * w, p[1] + h, p[2] + side[1] * w];
        const CONCRETE: &str = "#a9a69d";
        for w in [-1., 1.] {
            self.drawing.quad(
                CONCRETE,
                [
                    at_end(a, w, 0.),
                    at_end(b, w, 0.),
                    at_end(b, w, 0.85),
                    at_end(a, w, 0.85),
                ],
                [side[0] * w, 0., side[1] * w],
            );
        }
        self.drawing.quad(
            CONCRETE,
            [
                at_end(a, -1., 0.85),
                at_end(b, -1., 0.85),
                at_end(b, 1., 0.85),
                at_end(a, 1., 0.85),
            ],
            [0., 1., 0.],
        );
    }

    /// A column from the ground and a cap under the deck at `under`.
    #[allow(clippy::too_many_arguments)]
    pub fn pier(
        &mut self,
        owner: &Entity,
        profile: &RoadProfile,
        id: String,
        under: V3,
        floor: f32,
        along: V2,
        across: f32,
    ) {
        let cap = under[1] - 0.8;
        let foot = [under[0], floor - 0.2, under[2]];
        let tall = cap - foot[1];
        if tall <= 0.1 {
            return;
        }
        if spacing(profile, "pier_column").is_some()
            && !self.model(
                owner,
                profile,
                "pier_column",
                format!("{id}c"),
                foot,
                along,
                tall,
            )
        {
            self.used.insert("pier_column");
            self.block("#a9a69d", foot, along, [across * 0.45, tall, 1.1]);
        }
        let seat = [under[0], cap, under[2]];
        if spacing(profile, "pier_cap").is_some()
            && !self.model(
                owner,
                profile,
                "pier_cap",
                format!("{id}h"),
                seat,
                along,
                1.,
            )
        {
            self.used.insert("pier_cap");
            self.block("#a9a69d", seat, along, [across, 0.8, 1.4]);
        }
    }
}
