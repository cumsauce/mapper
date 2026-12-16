//! Loads Mapper's `*.mapper.glb` exports, whose geometry is compressed
//! (`EXT_meshopt_compression`): decoded in memory by [`crate::compact`], then
//! read by Bevy's own glTF loader, so scenes, labels (`#Scene1`) and
//! materials come out as for any glb. Bevy picks a loader by the longest
//! extension, so this one takes `mapper.glb` and leaves other glbs alone.
//!
//! A terrain's and a surface's layer textures are named only by the
//! material's extras, so nothing Bevy loads holds them, and Bevy drops a
//! file's texture as soon as nothing does. Asking for one by its label then
//! reads the whole file again, once for each texture asked for at the same
//! time: a city's glb, a hundred megabytes with dozens of textures, was read
//! dozens of times over. [`KeptTextures`] holds every texture of a loaded
//! file for as long as the file's `Gltf` is alive.
use bevy::{
    asset::{AssetEvent, AssetLoader, AssetPath, AssetServer, LoadContext, io::Reader},
    ecs::{message::MessageReader, resource::Resource, system::Res},
    gltf::{Gltf, GltfAssetLabel, GltfError, GltfLoader, GltfLoaderSettings},
    image::Image,
    platform::collections::HashMap,
    prelude::Handle,
};
use std::sync::{Arc, Mutex};

/// The textures of each loaded `*.mapper.glb`, by the file's path.
#[derive(Resource, Clone, Default)]
pub(crate) struct KeptTextures(Arc<Mutex<HashMap<AssetPath<'static>, Vec<Handle<Image>>>>>);

/// Lets go of a file's textures once its `Gltf` is gone.
pub(crate) fn forget_textures(
    mut events: MessageReader<AssetEvent<Gltf>>,
    kept: Res<KeptTextures>,
    assets: Res<AssetServer>,
) {
    if events
        .read()
        .any(|e| matches!(e, AssetEvent::Unused { .. } | AssetEvent::Removed { .. }))
    {
        let mut kept = kept.0.lock().unwrap_or_else(|e| e.into_inner());
        kept.retain(|path, _| assets.get_handle::<Gltf>(path).is_some());
    }
}

/// How many textures a glb declares.
fn texture_count(glb: &[u8]) -> usize {
    #[derive(serde::Deserialize)]
    struct Root {
        #[serde(default)]
        textures: Vec<serde::de::IgnoredAny>,
    }
    let length = glb
        .get(12..16)
        .map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    glb.get(20..20 + length)
        .and_then(|json| serde_json::from_slice::<Root>(json).ok())
        .map_or(0, |root| root.textures.len())
}

#[derive(bevy::reflect::TypePath)]
pub(crate) struct MapperGlbLoader(pub GltfLoader, pub KeptTextures);

impl AssetLoader for MapperGlbLoader {
    type Asset = Gltf;
    type Settings = GltfLoaderSettings;
    type Error = GltfError;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        settings: &GltfLoaderSettings,
        load_context: &mut LoadContext<'_>,
    ) -> Result<Gltf, GltfError> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        let plain = crate::compact::decode(&bytes)
            .map_err(|e| GltfError::Io(std::io::Error::new(std::io::ErrorKind::InvalidData, e)))?;
        let plain = plain.as_deref().unwrap_or(&bytes);
        let filled = super::tangents::fill(plain)
            .map_err(|e| GltfError::Io(std::io::Error::new(std::io::ErrorKind::InvalidData, e)))?;
        let gltf = GltfLoader::load_gltf(
            &self.0,
            filled.as_deref().unwrap_or(plain),
            load_context,
            settings,
        )
        .await?;
        let textures = (0..texture_count(&bytes))
            .map(|index| load_context.get_label_handle(GltfAssetLabel::Texture(index).to_string()))
            .collect();
        let mut kept = self.1.0.lock().unwrap_or_else(|e| e.into_inner());
        kept.insert(load_context.path().clone_owned(), textures);
        Ok(gltf)
    }

    fn extensions(&self) -> &[&str] {
        &["mapper.glb"]
    }
}
