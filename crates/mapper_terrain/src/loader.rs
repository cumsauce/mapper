//! Loads Mapper's `*.mapper.glb` exports, whose geometry is compressed
//! (`EXT_meshopt_compression`): decoded in memory by [`crate::compact`], then
//! read by Bevy's own glTF loader, so scenes, labels (`#Scene1`) and
//! materials come out as for any glb. Bevy picks a loader by the longest
//! extension, so this one takes `mapper.glb` and leaves other glbs alone.
use bevy::{
    asset::{AssetLoader, LoadContext, io::Reader},
    gltf::{Gltf, GltfError, GltfLoader, GltfLoaderSettings},
};

#[derive(bevy::reflect::TypePath)]
pub(crate) struct MapperGlbLoader(pub GltfLoader);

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
        GltfLoader::load_gltf(
            &self.0,
            plain.as_deref().unwrap_or(&bytes),
            load_context,
            settings,
        )
        .await
    }

    fn extensions(&self) -> &[&str] {
        &["mapper.glb"]
    }
}
