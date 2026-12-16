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

/// `glb` with the image files it names (an export's shared KTX2 textures) read into it. Bevy loads
/// an image with a URI as an asset of its own, without the `TextureN` label that materials' extras
/// and [`KeptTextures`] find textures by; read in, it is a texture like any other. `None` when the
/// glb names no files.
async fn with_shared_textures(
    glb: &[u8],
    load_context: &mut LoadContext<'_>,
) -> Result<Option<Vec<u8>>, String> {
    let (mut json, bin) = crate::compact::split(glb)?;
    let named: Vec<(usize, String)> = json["images"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(i, image)| Some((i, image["uri"].as_str()?.to_owned())))
        .filter(|(_, uri)| !uri.starts_with("data:"))
        .collect();
    if named.is_empty() {
        return Ok(None);
    }
    let mut out = bin.to_vec();
    for (i, uri) in named {
        let path = load_context
            .path()
            .resolve_embed_str(&uri)
            .map_err(|e| format!("{uri}: {e}"))?;
        let bytes = load_context
            .read_asset_bytes(path)
            .await
            .map_err(|e| format!("{uri}: {e}"))?;
        out.resize(out.len().next_multiple_of(4), 0);
        let views = json["bufferViews"]
            .as_array_mut()
            .ok_or("no buffer views")?;
        views.push(serde_json::json!({
            "buffer": 0, "byteOffset": out.len(), "byteLength": bytes.len()
        }));
        let view = views.len() - 1;
        out.extend_from_slice(&bytes);
        let image = json["images"][i]
            .as_object_mut()
            .ok_or("image is not an object")?;
        image.remove("uri");
        image.insert("bufferView".into(), view.into());
    }
    json["buffers"][0]["byteLength"] = out.len().into();
    Ok(Some(crate::compact::join(&json, &out)?))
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
        let invalid = |e| GltfError::Io(std::io::Error::new(std::io::ErrorKind::InvalidData, e));
        let whole = with_shared_textures(plain, load_context)
            .await
            .map_err(invalid)?;
        let plain = whole.as_deref().unwrap_or(plain);
        let filled = super::tangents::fill(plain).map_err(invalid)?;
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
