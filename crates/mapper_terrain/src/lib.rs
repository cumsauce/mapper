//! Splat-mapped terrain and roads as Mapper draws them, for the editor and
//! for games.
//!
//! A game adds [`MapperTerrainPlugin`] and loads Mapper's exported scene as
//! usual: meshes carrying `extras.mapper_splat` swap their baked fallback
//! material for the blended one once their layer textures have loaded, and
//! nodes carrying `extras.mapper_lod` draw at their level's distances
//! ([`Lod`]). A terrain's exported heights draw with continuous levels of
//! detail through [`TerrainLod`].
//!
//! ```no_run
//! use bevy::prelude::*;
//! App::new()
//!     .add_plugins((DefaultPlugins, mapper_terrain::MapperTerrainPlugin));
//! ```
pub mod cache;
pub mod compact;
pub mod heights;
pub mod surface;

#[cfg(feature = "render")]
mod render;
#[cfg(feature = "render")]
pub use render::*;
