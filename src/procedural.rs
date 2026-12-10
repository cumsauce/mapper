//! Procedural surfaces. A material named `surface:{json}` is a surface drawn by
//! shader rather than stored as pixels: a few tiling materials, and a
//! [`Recipe`] of layers and weathering over them. UVs on such a surface count
//! meters. Generators make them with `paint.material` and `d:weather`. Maps
//! saved when the prefix was `road:` (roads were the first user) still read.
use crate::material::{self, PREFIX};
use mapper_terrain::surface::{MARKS, Mark, PATHS, Point, Recipe, SLOTS};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, Mutex, OnceLock},
};

pub const NAME: &str = "surface:";

/// The prefix maps saved before the rename carry; read as `NAME`.
pub const LEGACY: &str = "road:";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sheet {
    /// `#RRGGBB` or `mat:NAME`, the first being the surface itself.
    pub materials: Vec<String>,
    pub recipe: Recipe,
}

/// `#RRGGBB` as sRGB components.
pub fn rgb(hex: &str) -> Option<[f32; 3]> {
    let v = u32::from_str_radix(hex.strip_prefix('#')?.get(..6)?, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8].map(|c| f32::from(c) / 255.))
}

/// A seed from a name, so no two surfaces wear alike.
pub fn seed(name: &str) -> u32 {
    name.bytes().fold(0x811c_9dc5, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    })
}

impl Sheet {
    pub fn new(base: &str) -> Self {
        Sheet {
            materials: vec![base.to_owned()],
            recipe: Recipe::default(),
        }
    }

    /// The slot holding a material, adding it if there is room.
    pub fn slot(&mut self, material: &str) -> Option<i32> {
        if !Self::accepts(material) {
            return None;
        }
        let found = self.materials.iter().position(|m| m == material);
        found
            .or_else(|| {
                (self.materials.len() < SLOTS).then(|| {
                    self.materials.push(material.to_owned());
                    self.materials.len() - 1
                })
            })
            .map(|i| i as i32)
    }

    pub fn material(&self) -> String {
        format!("{NAME}{}", serde_json::to_string(self).unwrap_or_default())
    }

    /// Whether a material can lie under layers; image files cannot.
    pub fn accepts(material: &str) -> bool {
        material.starts_with('#') || material.starts_with(PREFIX)
    }
}

/// A surface with the pixels of its materials.
pub struct Procedural {
    pub recipe: Recipe,
    /// Texels a side of every material's maps.
    pub size: u32,
    pub slots: Vec<material::Layer>,
}

impl Procedural {
    /// The surface at `uv` meters, as seen from close up.
    pub fn sample(&self, uv: [f32; 2]) -> Point {
        let under: [Point; SLOTS] = std::array::from_fn(|i| {
            let layer = &self.slots[i.min(self.slots.len() - 1)];
            layer.sample(self.size, [uv[0] / layer.tile, uv[1] / layer.tile])
        });
        self.recipe.shade(uv, &under, 0.012)
    }
}

type Cache = HashMap<(u64, String), (u32, Arc<Vec<material::Layer>>)>;

/// A procedural material's JSON, if `material` is one (either prefix).
pub fn strip(material: &str) -> Option<&str> {
    material
        .strip_prefix(NAME)
        .or_else(|| material.strip_prefix(LEGACY))
}

/// Reads a `surface:` material, given without its prefix.
pub fn load(root: &Path, json: &str) -> Result<Procedural, String> {
    let mut sheet: Sheet =
        serde_json::from_str(json).map_err(|e| format!("procedural surface: {e}"))?;
    sheet.recipe.marks.truncate(MARKS);
    sheet.recipe.paths.truncate(PATHS);
    let saved = sheet.materials.iter().any(|m| m.starts_with(PREFIX));
    // A library material can change under the same name.
    let stamp = if saved { material::stamp(root) } else { 0 };
    let key = (
        stamp,
        format!("{} {}", root.display(), sheet.materials.join("|")),
    );
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    let known = cache.lock().ok().and_then(|c| c.get(&key).cloned());
    let (size, slots) = match known {
        Some(found) => found,
        None => {
            // Plain colors need only a few texels.
            let mut size = 4;
            for name in &sheet.materials {
                if let Some(saved) = name.strip_prefix(PREFIX) {
                    size = size.max(material::load(root, saved)?.size);
                }
            }
            let slots = sheet
                .materials
                .iter()
                .map(|name| material::layer(Some(name), size, root))
                .collect::<Result<Vec<_>, _>>()?;
            let found = (size, Arc::new(slots));
            if let Ok(mut cache) = cache.lock() {
                if cache.len() >= 64 {
                    cache.clear();
                }
                cache.insert(key, found.clone());
            }
            found
        }
    };
    if slots.is_empty() {
        return Err("a procedural surface needs a material".into());
    }
    Ok(Procedural {
        recipe: sheet.recipe,
        size,
        slots: slots.as_ref().clone(),
    })
}

/// A rectangle of paint, which stands a little proud and wears.
pub fn paint(color: &str, x: [f32; 2], s: [f32; 2]) -> Mark {
    let [r, g, b] = rgb(color).unwrap_or([0.9; 3]);
    Mark {
        rect: [x[0], x[1], s[0], s[1]],
        color: [r, g, b, 1.],
        height: 0.004,
        roughness: 0.6,
        wears: true,
        ..Mark::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_map_saved_with_the_old_prefix_still_reads() {
        let sheet = Sheet::new("#808080");
        let json = serde_json::to_string(&sheet).unwrap();
        assert!(sheet.material().starts_with("surface:"));
        assert_eq!(strip(&format!("surface:{json}")), Some(json.as_str()));
        assert_eq!(strip(&format!("road:{json}")), Some(json.as_str()));
        assert_eq!(strip("#808080"), None);
    }
}
