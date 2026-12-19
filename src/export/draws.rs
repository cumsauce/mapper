//! What a viewer draws: the map as export lays it out, for the editor's
//! viewport and the snapshot views. Generated geometry is cleaned of corners
//! that change nothing, what a kind with a `far` level builds comes at two
//! levels of detail, and the copies of a repeated piece share one mesh.
//! Unlike the export, every authored entity keeps draws of its own, so a
//! viewer can still select by entity.
use super::{instancing, levels, levels::Level};
use crate::{Project, geometry::EvaluatedMesh};

/// The distances at which something is drawn, in meters from where it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Range {
    Always,
    /// Nearer than this.
    Near(f32),
    /// From this far on.
    Far(f32),
}

impl From<Level> for Range {
    fn from(level: Level) -> Self {
        match level {
            Level::Always => Range::Always,
            Level::Near(m) => Range::Near(m),
            Level::Far(m) => Range::Far(m),
        }
    }
}

/// Some meshes drawn in one place.
#[derive(Clone, Debug, PartialEq)]
pub struct Draw {
    /// The authored entity it is part of.
    pub id: String,
    pub translation: [f32; 3],
    /// A quaternion `[x, y, z, w]`.
    pub rotation: [f32; 4],
    pub range: Range,
    /// Which of [`Draws::meshes`] it draws, a mesh a material. The copies of
    /// a repeated piece name the same ones.
    pub meshes: std::ops::Range<usize>,
}

impl Draw {
    /// Whether it is drawn seen from `eye`.
    pub fn seen_from(&self, eye: [f32; 3]) -> bool {
        let away = (0..3)
            .map(|a| (self.translation[a] - eye[a]).powi(2))
            .sum::<f32>()
            .sqrt();
        match self.range {
            Range::Always => true,
            Range::Near(m) => away < m,
            Range::Far(m) => away >= m,
        }
    }

    /// A point of one of its meshes, in the world.
    pub fn placed(&self, p: [f32; 3]) -> [f32; 3] {
        let turned = turn(self.rotation, p);
        std::array::from_fn(|a| turned[a] + self.translation[a])
    }

    /// A direction of one of its meshes, in the world.
    pub fn turned(&self, n: [f32; 3]) -> [f32; 3] {
        turn(self.rotation, n)
    }
}

/// `v` turned by the quaternion `q`.
fn turn([x, y, z, w]: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    if [x, y, z] == [0.; 3] {
        return v;
    }
    let cross = |a: [f32; 3], b: [f32; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let q = [x, y, z];
    let t = cross(q, v).map(|c| c * 2.);
    let u = cross(q, t);
    std::array::from_fn(|a| v[a] + w * t[a] + u[a])
}

/// Everything a viewer draws. Mesh positions are relative to their draw.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Draws {
    pub meshes: Vec<EvaluatedMesh>,
    pub draws: Vec<Draw>,
}

impl Draws {
    /// Triangles drawn when every ranged draw shows its `far` level, or its
    /// near one.
    pub fn triangles(&self, far: bool) -> usize {
        self.draws
            .iter()
            .filter(|draw| match draw.range {
                Range::Always => true,
                Range::Near(_) => !far,
                Range::Far(_) => far,
            })
            .flat_map(|draw| &self.meshes[draw.meshes.clone()])
            .map(|mesh| mesh.indices.len() / 3)
            .sum()
    }
}

/// What a viewer draws of `project`.
pub fn draws(project: &Project) -> Result<Draws, String> {
    let (lowered, _) = crate::generate::lower(project);
    draws_of(project, lowered.as_ref())
}

/// [`draws`] for a caller that already has what `project` lowers to
/// ([`crate::generate::lower`]), which is a copy of the whole map.
pub fn draws_of(project: &Project, lowered: &Project) -> Result<Draws, String> {
    project.validate().map_err(|e| e.to_string())?;
    let drawn = instancing::drawn(project, lowered, false)?;
    let mut out = Draws::default();
    for node in levels::levels(project, drawn.meshes(), false) {
        // Authored meshes stay as they were made, each its entity's own.
        if node.part == "authored" && node.level == Level::Always {
            for mesh in node.meshes {
                let at = out.meshes.len();
                out.draws.push(Draw {
                    id: mesh.entity_id.clone(),
                    translation: [0.; 3],
                    rotation: [0., 0., 0., 1.],
                    range: Range::Always,
                    meshes: at..at + 1,
                });
                out.meshes.push(mesh);
            }
            continue;
        }
        let at = out.meshes.len();
        out.draws.push(Draw {
            id: node.part,
            translation: node.translation,
            rotation: [0., 0., 0., 1.],
            range: node.level.into(),
            meshes: at..at + node.meshes.len(),
        });
        out.meshes.extend(node.meshes);
    }
    for (piece, shape) in drawn.copies.iter().zip(instancing::shapes(&drawn.copies)) {
        for (level, meshes) in shape {
            if meshes.is_empty() {
                continue;
            }
            let at = out.meshes.len();
            let range = at..at + meshes.len();
            out.meshes.extend(meshes);
            for frame in &piece.frames {
                out.draws.push(Draw {
                    id: crate::instance::owner(&frame.name).to_owned(),
                    translation: frame.translation,
                    rotation: frame.rotation,
                    range: level.into(),
                    meshes: range.clone(),
                });
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quarter_turn_about_y_takes_x_to_minus_z() {
        let h = std::f32::consts::FRAC_1_SQRT_2;
        let draw = Draw {
            id: "a".into(),
            translation: [10., 0., 0.],
            rotation: [0., h, 0., h],
            range: Range::Far(50.),
            meshes: 0..0,
        };
        let p = draw.placed([1., 2., 0.]);
        assert!((p[0] - 10.).abs() < 1e-5 && (p[1] - 2.).abs() < 1e-5 && (p[2] + 1.).abs() < 1e-5);
        assert!(draw.seen_from([100., 0., 0.]));
        assert!(!draw.seen_from([20., 0., 0.]));
    }
}
