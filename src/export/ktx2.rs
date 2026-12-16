//! Exported textures as KTX2 files: BC7 blocks with every mip level, zstd
//! supercompressed, which Bevy uploads as they are (a quarter of the memory of
//! a decoded PNG, and no mips to make at load). Each is written once, under
//! [`FOLDER`] in the asset root and named by what it was made from, so maps
//! that use the same material share its files. Maps never delete them.
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use texture_compressor::{Effort, Format, ImageView, Settings};

/// Where shared textures go, from the asset root.
pub(super) const FOLDER: &str = "textures/mapper";

/// The KTX2 files one export's glb names.
pub(super) struct Shared {
    asset_root: PathBuf,
    /// From the glb's folder up to the asset root: `../../` two folders down.
    up: String,
    /// Files not on disk yet, by path from the asset root.
    pub files: Vec<(String, Vec<u8>)>,
}

impl Shared {
    /// For a glb in `folder`, a path from `asset_root`.
    pub fn new(asset_root: PathBuf, folder: &std::path::Path) -> Self {
        Self {
            asset_root,
            up: "../".repeat(folder.components().count()),
            files: Vec::new(),
        }
    }

    /// The URI, from the glb, of `size` RGBA8 pixels as a KTX2 file. `srgb`
    /// for color; normals and roughness are linear.
    pub fn texture(
        &mut self,
        [width, height]: [u32; 2],
        pixels: &[u8],
        srgb: bool,
    ) -> Result<String, String> {
        // Named by its source, so a texture already on disk is not encoded again.
        let mut hash = Sha256::new();
        hash.update(b"mapper ktx2 bc7 1");
        hash.update(width.to_le_bytes());
        hash.update(height.to_le_bytes());
        hash.update([u8::from(srgb)]);
        hash.update(pixels);
        let digest = hash.finalize();
        let name: String = digest[..16].iter().map(|b| format!("{b:02x}")).collect();
        let path = format!("{FOLDER}/{name}.ktx2");
        if !self.asset_root.join(&path).is_file() && !self.files.iter().any(|f| f.0 == path) {
            let bytes = encode(pixels, width as usize, height as usize, srgb)?;
            self.files.push((path.clone(), bytes));
        }
        Ok(format!("{}{path}", self.up))
    }
}

/// The next mip down: a 2x2 box filter, color averaged as light.
fn downsample(px: &[u8], w: usize, h: usize, srgb: bool) -> (Vec<u8>, usize, usize) {
    let linear: [f32; 256] = std::array::from_fn(|v| {
        let v = v as f32 / 255.;
        match srgb {
            false => v,
            true if v <= 0.04045 => v / 12.92,
            true => ((v + 0.055) / 1.055).powf(2.4),
        }
    });
    let encode = |v: f32| {
        let v = match srgb {
            false => v,
            true if v <= 0.003_130_8 => v * 12.92,
            true => 1.055 * v.powf(1. / 2.4) - 0.055,
        };
        (v * 255. + 0.5) as u8
    };
    let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
    let mut out = vec![0u8; nw * nh * 4];
    for (i, o) in out.iter_mut().enumerate() {
        let (texel, c) = (i / 4, i % 4);
        let (x, y) = (texel % nw, texel / nw);
        let taps = [(0, 0), (1, 0), (0, 1), (1, 1)]
            .map(|(dx, dy)| px[(((y * 2 + dy) % h) * w + (x * 2 + dx) % w) * 4 + c]);
        *o = if c == 3 {
            ((taps.iter().map(|&t| u16::from(t)).sum::<u16>() + 2) / 4) as u8
        } else {
            encode(taps.iter().map(|&t| linear[usize::from(t)]).sum::<f32>() / 4.)
        };
    }
    (out, nw, nh)
}

/// A KTX2 file of an RGBA8 image whose sides are multiples of 4.
fn encode(rgba: &[u8], w: usize, h: usize, srgb: bool) -> Result<Vec<u8>, String> {
    if w == 0 || h == 0 || w % 4 != 0 || h % 4 != 0 || rgba.len() != w * h * 4 {
        return Err(format!(
            "ktx2: a {w}x{h} texture is not whole 4x4 blocks; export with `textures: \"png\"`"
        ));
    }
    let settings = Settings::new(Format::Bc7, Effort::Balanced);
    // (zstd bytes, plain length) of each level, the full size first.
    let mut levels: Vec<(Vec<u8>, usize)> = Vec::new();
    let (mut px, mut lw, mut lh) = (rgba.to_vec(), w, h);
    loop {
        let view = ImageView::rgba8(&px, lw as u32, lh as u32, lw * 4)
            .map_err(|e| format!("ktx2: {e:?}"))?;
        let blocks = texture_compressor::encode_parallel(view, &settings)
            .map_err(|e| format!("ktx2: encoding {lw}x{lh}: {e:?}"))?;
        let packed = zstd::bulk::compress(blocks.as_slice(), 12).map_err(|e| e.to_string())?;
        levels.push((packed, blocks.len()));
        if lw == 1 && lh == 1 {
            break;
        }
        (px, lw, lh) = downsample(&px, lw, lh, srgb);
    }
    let (vk, transfer): (u32, u8) = if srgb { (146, 2) } else { (145, 1) };
    // Data format descriptor: one basic block with one BC7 sample.
    let mut dfd = Vec::new();
    dfd.extend(44u32.to_le_bytes());
    dfd.extend(0u32.to_le_bytes());
    dfd.extend(2u16.to_le_bytes());
    dfd.extend(40u16.to_le_bytes());
    dfd.extend([134, 1, transfer, 0]);
    dfd.extend([3, 3, 0, 0]);
    dfd.extend([0; 8]);
    dfd.extend(0u16.to_le_bytes());
    dfd.extend([127, 0]);
    dfd.extend([0; 4]);
    dfd.extend(0u32.to_le_bytes());
    dfd.extend(u32::MAX.to_le_bytes());

    let n = levels.len();
    let dfd_at = 80 + n * 24;
    let mut out = vec![
        0xAB, 0x4B, 0x54, 0x58, 0x20, 0x32, 0x30, 0xBB, 0x0D, 0x0A, 0x1A, 0x0A,
    ];
    for v in [vk, 1, w as u32, h as u32, 0, 0, 1, n as u32, 2] {
        out.extend(v.to_le_bytes());
    }
    for v in [dfd_at as u32, dfd.len() as u32, 0, 0] {
        out.extend(v.to_le_bytes());
    }
    out.extend([0; 16]);
    // Level data is stored smallest first; the index lists the full size first.
    let mut offsets = vec![0usize; n];
    let mut at = dfd_at + dfd.len();
    for i in (0..n).rev() {
        offsets[i] = at;
        at += levels[i].0.len();
    }
    for (offset, (packed, plain)) in offsets.iter().zip(&levels) {
        for v in [*offset, packed.len(), *plain] {
            out.extend((v as u64).to_le_bytes());
        }
    }
    out.extend(dfd);
    for (packed, _) in levels.iter().rev() {
        out.extend(packed);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_texture_is_written_once_and_decodes() {
        let root = std::env::temp_dir().join(format!("mapper-ktx2-{}", uuid::Uuid::new_v4()));
        let pixels = [180u8, 90, 40, 255].repeat(64 * 32);
        let mut first = super::Shared::new(root.clone(), std::path::Path::new("maps/a"));
        let uri = first.texture([64, 32], &pixels, true).unwrap();
        assert!(uri.starts_with("../../textures/mapper/") && uri.ends_with(".ktx2"));
        assert_eq!(first.texture([64, 32], &pixels, true).unwrap(), uri);
        let [(path, bytes)] = &first.files[..] else {
            panic!("one file")
        };
        assert_eq!(ktx2::Reader::new(bytes).unwrap().levels().count(), 7);
        let canvas = crate::texture::decode_image(bytes).unwrap();
        assert_eq!((canvas.w, canvas.h), (64, 32));
        assert!(canvas.px[0].abs_diff(180) < 6 && canvas.px[2].abs_diff(40) < 6);
        // Another map finds it on disk and writes nothing.
        std::fs::create_dir_all(root.join(super::FOLDER)).unwrap();
        std::fs::write(root.join(path), bytes).unwrap();
        let mut second = super::Shared::new(root.clone(), std::path::Path::new("maps/b"));
        assert_eq!(second.texture([64, 32], &pixels, true).unwrap(), uri);
        assert!(second.files.is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }
}
