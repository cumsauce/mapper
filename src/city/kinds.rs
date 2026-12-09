//! The authored data of reusable blocks, roads and buildings.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// A road's cross section, symmetric about its axis. Traffic keeps right:
/// forward lanes run from `from` to `to` on the right of that direction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct RoadProfile {
    pub lanes_forward: u32,
    pub lanes_back: u32,
    pub lane_width: f32,
    /// Parking lane on each side.
    pub parking: f32,
    /// Bike lane on each side.
    pub bike: f32,
    /// Raised median between the directions.
    pub median: f32,
    /// Sidewalk on each side.
    pub sidewalk: f32,
    pub curb_height: f32,
    /// Curb radius at intersection corners.
    pub corner_radius: f32,
    /// Round the back of the sidewalk at corners too, for parks and open
    /// ground. Streets with buildings keep it square.
    pub round_back_corners: bool,
    /// Lamps, signs and street furniture where this kind of road has them.
    pub dressing: bool,
    /// Brightness of each street lamp's light in lumens; 0 for none.
    pub lamp_light: f32,
    /// Models and spacing for `lamp`, `tree`, `bench`, `bin`, `hydrant`,
    /// `speed_sign`, `barrier`, `pier_column`, `pier_cap`, `exit_sign`,
    /// `crash_cushion`, `bollard`, `ped_signal`, `yield_sign`, `utility_pole`,
    /// and when listed `bus_stop`, `parked_car`, `cone` and `roadwork`.
    pub props: std::collections::BTreeMap<String, Prop>,
    /// Lane lines, stop lines and crosswalks.
    pub markings: bool,
    /// Length of a turn lane before each intersection: for left turns taken
    /// from a median of 2.5 m or more, else for right turns from parking.
    pub turn_lane: f32,
    /// Soft verge beside the road that sinks into the ground. For dirt roads.
    pub shoulder: f32,
    /// Wheel tracks worn into each lane, 0 to 1.
    pub ruts: f32,
    /// Mottling of the surface, 0 to 1.
    pub grain: f32,
    /// How faded and chipped the paint is, 0 to 1.
    pub wear: f32,
    /// Age of the surfaces: stains, tyre marks, cracks, repairs, dust and
    /// faded paint, 0 to 1.
    pub weather: f32,
    /// Whether lanes collect tyre marks and oil.
    pub traffic_marks: bool,
    /// Anything else laid over the surface: more paint, patches of other
    /// materials, kerbs, symbols, studs, cobbles. Later layers cover earlier.
    pub layers: Vec<Layer>,
    /// Shapes run along the road: barriers, rails, sleepers, raised kerbs.
    pub sweeps: Vec<Sweep>,
    /// Most the road tilts into its curves, in degrees. Level at its ends.
    pub bank: f32,
    /// Prefab group to stand at each signalled approach instead of the plain
    /// signal. Build it facing +Z, towards arriving traffic.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signal_prefab: Option<String>,
    /// Likewise for stop signs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sign_prefab: Option<String>,
    pub asphalt: String,
    pub paving: String,
    pub curb: String,
    pub white: String,
    pub yellow: String,
}

impl Default for RoadProfile {
    fn default() -> Self {
        Self {
            round_back_corners: false,
            dressing: true,
            lamp_light: 8000.,
            props: Default::default(),
            lanes_forward: 1,
            lanes_back: 1,
            lane_width: 3.2,
            parking: 0.,
            bike: 0.,
            median: 0.,
            sidewalk: 2.5,
            curb_height: 0.15,
            corner_radius: 5.,
            markings: true,
            turn_lane: 0.,
            shoulder: 0.,
            ruts: 0.,
            grain: 0.,
            wear: 0.,
            weather: 0.4,
            traffic_marks: true,
            layers: Vec::new(),
            sweeps: Vec::new(),
            bank: 0.,
            signal_prefab: None,
            sign_prefab: None,
            asphalt: "#3b3d40".into(),
            paving: "#a9a79f".into(),
            curb: "#8d8b85".into(),
            white: "#e6e6de".into(),
            yellow: "#d9a933".into(),
        }
    }
}

impl RoadProfile {
    /// `alley`, `street`, `avenue`, `boulevard`, `highway`, `dirt` (two-way),
    /// `track` (one lane of dirt), `race`, `cobble` or `rail`.
    pub fn preset(name: &str) -> Option<Self> {
        let base = Self::default();
        Some(match name {
            "alley" => Self {
                lanes_back: 0,
                lane_width: 3.5,
                sidewalk: 0.,
                corner_radius: 3.,
                markings: false,
                ..base
            },
            "street" => Self {
                parking: 2.2,
                ..base
            },
            "avenue" => Self {
                lanes_forward: 2,
                lanes_back: 2,
                bike: 1.6,
                sidewalk: 3.5,
                corner_radius: 8.,
                ..base
            },
            "boulevard" => Self {
                lanes_forward: 2,
                lanes_back: 2,
                parking: 2.2,
                median: 3.,
                turn_lane: 30.,
                sidewalk: 4.5,
                corner_radius: 8.,
                ..base
            },
            "highway" => Self {
                lanes_forward: 3,
                lanes_back: 3,
                lane_width: 3.7,
                median: 2.,
                sidewalk: 0.,
                corner_radius: 15.,
                ..base
            },
            "dirt" | "track" => Self {
                lanes_back: u32::from(name == "dirt"),
                lane_width: if name == "dirt" { 3. } else { 3.4 },
                sidewalk: 0.,
                curb_height: 0.,
                corner_radius: 4.,
                markings: false,
                shoulder: 1.4,
                ruts: 0.8,
                grain: 0.8,
                asphalt: "#8a6a47".into(),
                curb: "#6e5439".into(),
                ..base
            },
            "race" => {
                let kerb = |from, color: &str, every| Layer {
                    from,
                    across: Some([0., 0.9]),
                    every_along: every,
                    color: Some(color.into()),
                    height: 0.03,
                    ..Layer::default()
                };
                Self {
                    lanes_back: 0,
                    lanes_forward: 2,
                    lane_width: 5.,
                    sidewalk: 0.,
                    curb_height: 0.,
                    markings: false,
                    bank: 12.,
                    layers: [Anchor::Left, Anchor::Right]
                        .into_iter()
                        .flat_map(|side| {
                            [
                                kerb(side, "#e8e8e0", None),
                                kerb(side, "#b3261e", Some([4., 2.])),
                            ]
                        })
                        .collect(),
                    ..base
                }
            }
            "cobble" => Self {
                markings: false,
                traffic_marks: false,
                asphalt: "#57524b".into(),
                layers: vec![Layer {
                    shape: Shape::Ellipse,
                    every_along: Some([0.13, 0.12]),
                    every_across: Some([0.17, 0.155]),
                    slant: 0.35,
                    color: Some("#8b857a".into()),
                    opacity: 0.8,
                    height: 0.018,
                    ..Layer::default()
                }],
                ..base
            },
            "rail" => {
                let rail = |across| Sweep {
                    across,
                    width: 0.08,
                    bottom: 0.1,
                    height: 0.26,
                    material: "#8f8a86".into(),
                    ..Sweep::default()
                };
                Self {
                    lanes_back: 0,
                    lane_width: 3.4,
                    sidewalk: 0.,
                    curb_height: 0.,
                    shoulder: 0.9,
                    markings: false,
                    traffic_marks: false,
                    grain: 1.,
                    asphalt: "#77716a".into(),
                    curb: "#68635c".into(),
                    sweeps: vec![
                        Sweep {
                            width: 2.6,
                            height: 0.11,
                            every: Some([0.65, 0.25]),
                            material: "#4a3826".into(),
                            ..Sweep::default()
                        },
                        rail(-0.7175),
                        rail(0.7175),
                    ],
                    ..base
                }
            }
            _ => return None,
        })
    }

    /// Curb to curb.
    pub fn width(&self) -> f32 {
        self.median
            + (self.lanes_forward + self.lanes_back) as f32 * self.lane_width
            + 2. * (self.parking + self.bike)
    }

    pub(crate) fn is_valid(&self) -> bool {
        let props = self.props.iter().all(|(kind, p)| {
            super::props::KINDS.contains(&kind.as_str())
                && p.spacing.is_none_or(|s| (0.5..=1000.).contains(&s))
        });
        if !props || !(0. ..=1e6).contains(&self.lamp_light) {
            return false;
        }
        let sizes = [
            self.parking,
            self.bike,
            self.median,
            self.sidewalk,
            self.curb_height,
            self.corner_radius,
            self.turn_lane / 4.,
            self.shoulder,
        ];
        (1..=12).contains(&(self.lanes_forward.saturating_add(self.lanes_back)))
            && (1. ..=10.).contains(&self.lane_width)
            && sizes.iter().all(|v| (0. ..=50.).contains(v))
            && [self.ruts, self.grain, self.wear, self.weather]
                .iter()
                .all(|v| (0. ..=1.).contains(v))
            && (0. ..=60.).contains(&self.bank)
            && self.layers.len() <= 64
            && self.layers.iter().all(Layer::is_valid)
            && self.sweeps.len() <= 32
            && self.sweeps.iter().all(Sweep::is_valid)
    }
}

#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Left,
    Right,
    #[default]
    Both,
}

/// How an intersection is governed.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Control {
    #[default]
    None,
    Signals,
    Stop,
    Roundabout,
}

/// Joins a road's far end into the side of another road as a slip lane.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Merge {
    /// World point on or beside the road joined.
    pub at: [f32; 3],
    /// Traffic leaves the main road here, rather than joining it.
    #[serde(default)]
    pub exit: bool,
    /// Length of the lane alongside the main road.
    pub lane: f32,
    /// Length over which that lane narrows away.
    pub taper: f32,
    /// For a ramp between two roads: a point beside the road it leaves, which
    /// the ramp's `from` then names. Its `via` points shape the whole way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leaves: Option<[f32; 3]>,
}

fn stunt_surface() -> String {
    "#c8553d".into()
}
fn stunt_trim() -> String {
    "#3b3d40".into()
}

/// A piece for driving stunts. It starts at the entity's origin heading +Z;
/// turn and move the entity to meet a road.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub enum Stunt {
    /// A jump ramp curving up to a lip `height` high.
    Kicker {
        width: f32,
        length: f32,
        height: f32,
        #[serde(default = "stunt_surface")]
        material: String,
        #[serde(default = "stunt_trim")]
        trim: String,
    },
    /// A vertical loop, moving `shift` sideways (default width + 1).
    Loop {
        width: f32,
        radius: f32,
        #[serde(default)]
        shift: Option<f32>,
        #[serde(default = "stunt_surface")]
        material: String,
        #[serde(default = "stunt_trim")]
        trim: String,
    },
    /// A barrel roll about an axis `radius` above the entry.
    Corkscrew {
        width: f32,
        length: f32,
        radius: f32,
        turns: f32,
        #[serde(default = "stunt_surface")]
        material: String,
        #[serde(default = "stunt_trim")]
        trim: String,
    },
    /// Quarter circle walls of `radius` either side of a `flat` floor.
    HalfPipe {
        length: f32,
        radius: f32,
        flat: f32,
        #[serde(default = "stunt_surface")]
        material: String,
        #[serde(default = "stunt_trim")]
        trim: String,
    },
}

impl Stunt {
    pub(crate) fn is_valid(&self) -> bool {
        let ok = |v: f32| (0.5..=500.).contains(&v);
        match *self {
            Self::Kicker {
                width,
                length,
                height,
                ..
            } => ok(width) && ok(length) && ok(height),
            Self::Loop {
                width,
                radius,
                shift,
                ..
            } => ok(width) && ok(radius) && shift.is_none_or(|s| s.abs() <= 100.),
            Self::Corkscrew {
                width,
                length,
                radius,
                turns,
                ..
            } => ok(width) && ok(length) && ok(radius) && (0.25..=8.).contains(&turns.abs()),
            Self::HalfPipe {
                length,
                radius,
                flat,
                ..
            } => ok(length) && ok(radius) && (0. ..=200.).contains(&flat),
        }
    }
}

/// Where a layer's `across` meters are measured from.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Anchor {
    /// The road's middle, positive to the right.
    #[default]
    Center,
    /// The left edge, positive inwards.
    Left,
    /// The right edge, positive inwards.
    Right,
}

#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    #[default]
    Rect,
    Ellipse,
    Triangle,
}

/// Something laid over a road's surface.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Layer {
    pub shape: Shape,
    pub from: Anchor,
    /// Meters across. Default the whole width.
    pub across: Option<[f32; 2]>,
    /// Meters along, negative counting back from the far end. Default whole.
    pub along: Option<[f32; 2]>,
    /// A triangle's `[across, along]` corners.
    pub points: Option<[[f32; 2]; 3]>,
    /// `[period, length]` to repeat along.
    pub every_along: Option<[f32; 2]>,
    /// `[period, width]` to repeat across.
    pub every_across: Option<[f32; 2]>,
    /// Meters the across repeat shifts per meter along, for hatching.
    pub slant: f32,
    /// `#RRGGBB` painted on.
    pub color: Option<String>,
    pub opacity: f32,
    /// `#RRGGBB` or `mat:NAME` laid here. A road holds four materials.
    pub material: Option<String>,
    /// Meters raised, or sunk if negative, in shading only.
    pub height: f32,
    pub roughness: Option<f32>,
    pub metallic: f32,
    /// Whether weathering wears it like paint.
    pub wears: bool,
}

impl Default for Layer {
    fn default() -> Self {
        Self {
            shape: Shape::Rect,
            from: Anchor::Center,
            across: None,
            along: None,
            points: None,
            every_along: None,
            every_across: None,
            slant: 0.,
            color: None,
            opacity: 1.,
            material: None,
            height: 0.,
            roughness: None,
            metallic: 0.,
            wears: true,
        }
    }
}

impl Layer {
    pub(crate) fn is_valid(&self) -> bool {
        let finite = [self.across, self.along]
            .iter()
            .flatten()
            .flatten()
            .chain(self.points.iter().flatten().flatten())
            .chain([&self.slant, &self.height, &self.metallic, &self.opacity])
            .all(|v| v.is_finite());
        finite
            && [self.every_along, self.every_across]
                .iter()
                .flatten()
                .all(|[period, on]| (0.05..=1000.).contains(period) && *on > 0. && on <= period)
            && (self.shape != Shape::Triangle || self.points.is_some())
    }
}

/// A box section run along a road, solid in a game.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Sweep {
    /// Its middle, in meters right of the road's.
    pub across: f32,
    pub width: f32,
    /// Top and bottom above the road surface.
    pub height: f32,
    pub bottom: f32,
    pub material: String,
    /// `[period, length]` to break it into pieces.
    pub every: Option<[f32; 2]>,
}

impl Default for Sweep {
    fn default() -> Self {
        Self {
            across: 0.,
            width: 0.3,
            height: 0.8,
            bottom: 0.,
            material: "#9a9a94".into(),
            every: None,
        }
    }
}

impl Sweep {
    pub(crate) fn is_valid(&self) -> bool {
        self.across.abs() <= 100.
            && (0.01..=50.).contains(&self.width)
            && (-5. ..=50.).contains(&self.bottom)
            && self.height > self.bottom
            && self.height <= 50.
            && self.every.is_none_or(|[period, on]| {
                (0.2..=1000.).contains(&period) && on > 0. && on <= period
            })
    }
}

/// Something repeated along a road: a prefab or a model, facing the road.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Furniture {
    /// The group to repeat. Give this or `asset`.
    #[serde(default)]
    pub prefab: Option<String>,
    /// A project-relative glTF to repeat.
    #[serde(default)]
    pub asset: Option<PathBuf>,
    /// The prefab's origin; the bottom center of its group when absent.
    #[serde(default)]
    pub pivot: Option<[f32; 3]>,
    /// Meters between copies.
    pub spacing: f32,
    /// Meters outward from the curb.
    #[serde(default)]
    pub offset: f32,
    #[serde(default)]
    pub side: Side,
    /// Extra turn in radians; at 0 local +Z faces the road.
    #[serde(default)]
    pub yaw: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Facade {
    pub floors: u32,
    pub floor_height: f32,
    pub ground_height: f32,
    /// Wanted width of one window bay.
    pub bay: f32,
    pub window_width: f32,
    pub window_height: f32,
    /// Window sill above its floor.
    pub sill: f32,
    /// How far windows sit behind the wall.
    pub recess: f32,
    /// Wide shop windows on the ground floor.
    pub shopfront: bool,
    /// Wall above the roof.
    pub parapet: f32,
    pub wall: String,
    pub ground: String,
    pub trim: String,
    pub glass: String,
    pub door: String,
    pub roof: String,
    /// A group placed in each upper window opening instead of flat glass,
    /// its +Z facing out and its pivot at the middle of the sill.
    pub window_prefab: Option<String>,
    /// Grime and rain streaks, 0 to 1.
    pub weather: f32,
}

impl Default for Facade {
    fn default() -> Self {
        Self {
            weather: 0.35,
            floors: 4,
            floor_height: 3.2,
            ground_height: 4.,
            bay: 3.,
            window_width: 1.4,
            window_height: 1.7,
            sill: 0.9,
            recess: 0.2,
            shopfront: true,
            parapet: 0.8,
            wall: "#b8a28c".into(),
            ground: "#7d746b".into(),
            trim: "#d8d2c6".into(),
            glass: "#35495c".into(),
            door: "#4a3328".into(),
            roof: "#55524d".into(),
            window_prefab: None,
        }
    }
}

impl Facade {
    pub(crate) fn is_valid(&self) -> bool {
        let sizes = [self.window_width, self.window_height, self.sill];
        (1..=100).contains(&self.floors)
            && (2. ..=20.).contains(&self.floor_height)
            && (2. ..=20.).contains(&self.ground_height)
            && (0.8..=50.).contains(&self.bay)
            && sizes.iter().all(|v| (0. ..=20.).contains(v))
            && (0. ..=2.).contains(&self.recess)
            && (0. ..=10.).contains(&self.parapet)
            && (0. ..=1.).contains(&self.weather)
    }
}

/// What to put in one of a road's prop slots.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Prop {
    /// A group in the map to copy. Its origin sits on the ground with +Z
    /// toward the road; a barrier runs along X, a pier column is 1 m tall.
    pub prefab: Option<String>,
    /// Or a linked glTF, made the same way.
    pub asset: Option<String>,
    pub spacing: Option<f32>,
    /// Only between these meters along the road.
    pub along: Option<[f32; 2]>,
    /// Leave this kind out.
    pub off: bool,
}
