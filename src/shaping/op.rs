//! The shaping ops and their JSON form.

use super::*;

/// Largest terrain side, in samples.
pub(super) const MAX_SIDE: u32 = 513;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Sculpt {
    Raise,
    Lower,
    /// Blend each height toward its neighbours; amount is 0 to 1.
    Smooth,
    /// Blend toward `height`; amount is 0 to 1.
    Flatten,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Axis {
    X,
    Y,
    Z,
}

pub(super) fn yes() -> bool {
    true
}

/// Most copies one operation makes.
pub(super) const MAX_COPIES: u32 = 500;

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case", remote = "Self")]
pub enum ShapeOp {
    /// A new flat terrain centred on `center`.
    TerrainCreate {
        id: String,
        center: [f32; 3],
        /// Width (X) and depth (Z) in meters.
        size: [f32; 2],
        /// Meters between height samples.
        spacing: f32,
        #[serde(default)]
        material: Option<String>,
    },
    /// Brush a terrain around a world XZ point, fading out toward the radius.
    TerrainSculpt {
        id: String,
        mode: Sculpt,
        at: [f32; 2],
        radius: f32,
        amount: f32,
        /// World height that flatten blends toward.
        #[serde(default)]
        height: f32,
    },
    /// Add repeatable rolling noise, up to `amount` meters either way.
    TerrainNoise {
        id: String,
        amount: f32,
        /// Meters between hills.
        feature: f32,
        #[serde(default)]
        seed: u32,
    },
    /// Fold back a terrain's finer tiles wherever they add less than
    /// `tolerance` meters to the ground drawn without them (tiles nobody
    /// edited, or edits smoothed away). Tiles with tunnel openings stay.
    TerrainSimplify {
        id: String,
        /// Meters a tile may add and still fold. Default 0.01.
        #[serde(default = "default_simplify")]
        tolerance: f32,
    },
    /// Set a rectangle of a terrain to a grid of world heights: `width` by
    /// `depth` samples from `origin` (world `[x, z]`), `spacing` meters
    /// apart, row by row with X fastest. The terrain gets samples as fine as
    /// the grid there (down to a sixteenth of its spacing, 0.25 m at
    /// finest) and lies on the grid between them. Read heights back with
    /// the `terrain.samples` Luau native.
    TerrainHeights {
        id: String,
        origin: [f32; 2],
        spacing: f32,
        width: u32,
        depth: u32,
        heights: Vec<f32>,
    },
    /// Replace a brush, with its cuts applied, by an editable mesh patch. The
    /// patch keeps the brush's main material; face overrides are dropped.
    BrushToMesh {
        id: String,
    },
    /// Move vertices, along with any others at the same position.
    MeshMove {
        id: String,
        vertices: Vec<u32>,
        /// Local meters.
        by: [f32; 3],
    },
    /// Pull triangles (numbered in index order) out along their average
    /// normal and wall in the sides.
    MeshExtrude {
        id: String,
        triangles: Vec<u32>,
        distance: f32,
    },
    MeshDelete {
        id: String,
        triangles: Vec<u32>,
    },
    /// Box-project UVs in texture repeats. Vertices are renumbered.
    MeshUvProject {
        id: String,
        #[serde(default)]
        mapping: Mapping,
    },
    MeshUvSet {
        id: String,
        vertices: Vec<u32>,
        uvs: Vec<[f32; 2]>,
    },
    /// Paint a material onto a terrain around a world XZ point. Painting the
    /// terrain's own material wears the layers above away.
    TerrainPaint {
        id: String,
        /// "#RRGGBB" or "mat:name".
        material: String,
        at: [f32; 2],
        radius: f32,
        /// Coverage added at the center, 0 to 1.
        strength: f32,
    },
    /// Copy entities `count` times, each step `offset` further.
    Array {
        ids: Vec<String>,
        count: u32,
        offset: [f32; 3],
    },
    /// Reflect entities across the plane where `axis` equals `at`.
    Mirror {
        ids: Vec<String>,
        axis: Axis,
        at: f32,
        /// Keep the originals and mirror copies of them.
        #[serde(default = "yes")]
        copy: bool,
    },
    /// Copy one entity to random places inside a world XZ rectangle.
    Scatter {
        id: String,
        count: u32,
        min: [f32; 2],
        max: [f32; 2],
        #[serde(default)]
        seed: u32,
        /// A terrain to stand the copies on; they keep their height above
        /// y = 0 as height above the ground.
        #[serde(default)]
        on: Option<String>,
        /// Turn each copy randomly about Y.
        #[serde(default)]
        spin: bool,
    },
    /// Put entities in a named group, or take them out when group is absent.
    Group {
        ids: Vec<String>,
        #[serde(default)]
        group: Option<String>,
    },
    /// Delete entities: those named in `ids`, every member of `group`, and
    /// every entity of `kind` (such as `road_node`), together. Cuts aimed only
    /// at a deleted brush go with it. At least one must be given and match.
    /// Then each plugin's `deleted` hook may tidy up in the same change,
    /// such as rejoining a road that deleted side streets had split.
    Delete {
        #[serde(default)]
        ids: Vec<String>,
        #[serde(default)]
        group: Option<String>,
        #[serde(default)]
        kind: Option<String>,
    },
    RenameGroup {
        from: String,
        to: String,
    },
    /// Run a tool from a plugin this project has enabled (see `list_plugins`).
    /// The map keeps a `plugin_run` entity named `run` (or `<tool>-N`). Give an
    /// existing `run` to update it: settings not in `args` are kept.
    Plugin {
        /// Not needed when updating a run.
        #[serde(default)]
        plugin: Option<String>,
        #[serde(default)]
        tool: Option<String>,
        #[serde(default)]
        args: serde_json::Value,
        #[serde(default)]
        seed: Option<u64>,
        #[serde(default)]
        run: Option<String>,
        /// Replace objects of this run that were changed or deleted by hand.
        #[serde(default)]
        overwrite: bool,
        /// The IDs the person has selected, which the tool reads as
        /// `selection`.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        selection: Vec<String>,
    },
    /// Delete what a plugin run made, and the run.
    PluginRemove {
        run: String,
        #[serde(default)]
        overwrite: bool,
    },
    /// Forget a plugin run, keeping what it made as ordinary objects.
    PluginDetach {
        run: String,
    },
    /// Run a Luau script once; what it makes are ordinary entities. It reads
    /// and changes the map through `map` (`describe_op topic:luau` lists every
    /// function), gets `args`, `selection` and a seeded `math.random`. No
    /// files or network.
    Script {
        /// The script itself, or give `path`.
        #[serde(default)]
        source: Option<String>,
        /// A script file inside the map's project folder.
        #[serde(default)]
        path: Option<String>,
        #[serde(default)]
        args: serde_json::Value,
        #[serde(default)]
        seed: u64,
        /// The IDs the person has selected, which the script reads as
        /// `selection`.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        selection: Vec<String>,
    },
    /// Place a live copy of a group standing at a point.
    PrefabPlace {
        id: String,
        prefab: String,
        at: [f32; 3],
        /// Turn about Y in radians.
        #[serde(default)]
        yaw: f32,
    },
    /// Stand entities on the surface under their origin, resting their lowest
    /// point on it. Cuts follow their brush.
    Drop {
        ids: Vec<String>,
        /// What to stand on. Omit for any terrain, brush or mesh patch.
        #[serde(default)]
        on: Option<Vec<String>>,
        /// Meters above the surface; negative sinks in.
        #[serde(default)]
        offset: f32,
    },
    /// An op a plugin declares (the built-in `city` plugin's `road`,
    /// `city_fill` and the rest), by name with its arguments. Reading falls
    /// back to it for any `op` the core does not know.
    #[serde(skip)]
    #[schemars(skip)]
    Custom {
        op: String,
        args: serde_json::Map<String, serde_json::Value>,
    },
}

impl<'de> Deserialize<'de> for ShapeOp {
    fn deserialize<D: serde::Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let mut value = serde_json::Value::deserialize(de)?;
        match ShapeOp::deserialize(value.clone()) {
            Ok(op) => Ok(op),
            Err(error) => {
                let name = value.get("op").and_then(|t| t.as_str()).map(str::to_owned);
                match (name, value.as_object_mut()) {
                    (Some(op), Some(args)) if error.to_string().starts_with("unknown variant") => {
                        args.remove("op");
                        Ok(ShapeOp::Custom {
                            op,
                            args: std::mem::take(args),
                        })
                    }
                    _ => Err(D::Error::custom(error)),
                }
            }
        }
    }
}

impl Serialize for ShapeOp {
    fn serialize<S: serde::Serializer>(&self, ser: S) -> Result<S::Ok, S::Error> {
        match self {
            ShapeOp::Custom { op, args } => {
                let mut map = serde_json::Map::new();
                map.insert("op".into(), op.clone().into());
                map.extend(args.iter().map(|(k, v)| (k.clone(), v.clone())));
                serde_json::Value::Object(map).serialize(ser)
            }
            other => ShapeOp::serialize(other, ser),
        }
    }
}

fn default_simplify() -> f32 {
    0.01
}
