//! Decoding a glTF image for the headless raster: PNG, or KTX2 as engines
//! ship it (block-compressed BC1/BC3/BC4/BC5/BC7 or plain RGBA8, with zstd
//! supercompression or none). The window loads the same files through
//! Bevy's `ktx2` and `zstd_rust` features.
//!
//! The raster only needs base colour at view size, so a KTX2 file decodes
//! its first mip level no larger than [`MAX_SIDE`].

use ktx2::{Format, SupercompressionScheme};
use scene_raster::Canvas;
use std::io::Read;

const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";
const KTX2_MAGIC: &[u8] = b"\xABKTX 20\xBB\r\n\x1a\n";

/// The largest mip side the raster decodes.
pub const MAX_SIDE: u32 = 1024;

/// Decodes a PNG or KTX2 image (told apart by their first bytes) to RGBA8.
pub fn decode_image(bytes: &[u8]) -> Result<Canvas, String> {
    if bytes.starts_with(KTX2_MAGIC) {
        decode_ktx2(bytes)
    } else if bytes.starts_with(PNG_MAGIC) {
        scene_raster::decode_png(bytes)
    } else {
        Err("image: not PNG or KTX2".into())
    }
}

/// How one format's blocks decode: (bytes per 4x4 block, decoder writing
/// RGBA8 at a pitch), or `None` for uncompressed RGBA8.
type Block = (usize, fn(&[u8], &mut [u8], usize));

fn block_of(format: Format) -> Result<Option<Block>, String> {
    Ok(Some(match format {
        Format::R8G8B8A8_SRGB | Format::R8G8B8A8_UNORM => return Ok(None),
        Format::BC1_RGB_UNORM_BLOCK
        | Format::BC1_RGB_SRGB_BLOCK
        | Format::BC1_RGBA_UNORM_BLOCK
        | Format::BC1_RGBA_SRGB_BLOCK => (8, bcdec_rs::bc1),
        Format::BC3_UNORM_BLOCK | Format::BC3_SRGB_BLOCK => (16, bcdec_rs::bc3),
        Format::BC7_UNORM_BLOCK | Format::BC7_SRGB_BLOCK => (16, bcdec_rs::bc7),
        Format::BC4_UNORM_BLOCK => (8, bc4_gray),
        Format::BC5_UNORM_BLOCK => (16, bc5_normal),
        other => return Err(format!("ktx2: unsupported format {other:?}")),
    }))
}

/// BC4 (one channel) as gray, opaque.
fn bc4_gray(block: &[u8], out: &mut [u8], pitch: usize) {
    let mut r = [0u8; 16];
    bcdec_rs::bc4(block, &mut r, 4, false);
    for y in 0..4 {
        for x in 0..4 {
            let v = r[y * 4 + x];
            out[y * pitch + x * 4..][..4].copy_from_slice(&[v, v, v, 255]);
        }
    }
}

/// BC5 (two channels, a normal map's x and y) with z rebuilt, opaque.
fn bc5_normal(block: &[u8], out: &mut [u8], pitch: usize) {
    let mut rg = [0u8; 32];
    bcdec_rs::bc5(block, &mut rg, 8, false);
    for y in 0..4 {
        for x in 0..4 {
            let [r, g] = [rg[y * 8 + x * 2], rg[y * 8 + x * 2 + 1]];
            let (nx, ny) = (r as f32 / 127.5 - 1., g as f32 / 127.5 - 1.);
            let nz = (1. - nx * nx - ny * ny).max(0.).sqrt();
            let b = ((nz + 1.) * 127.5).round() as u8;
            out[y * pitch + x * 4..][..4].copy_from_slice(&[r, g, b, 255]);
        }
    }
}

fn decode_ktx2(bytes: &[u8]) -> Result<Canvas, String> {
    let reader = ktx2::Reader::new(bytes).map_err(|e| format!("ktx2: {e:?}"))?;
    let header = reader.header();
    let format = header
        .format
        .ok_or("ktx2: no format (Basis Universal files are not supported)")?;
    if header.pixel_depth > 1 || header.layer_count > 1 || header.face_count > 1 {
        return Err("ktx2: only plain 2D textures are supported".into());
    }
    let block = block_of(format)?;
    let side = |level: u32, full: u32| (full >> level).max(1);
    let levels: Vec<_> = reader.levels().collect();
    let index = (0..levels.len() as u32)
        .find(|&l| {
            side(l, header.pixel_width) <= MAX_SIDE && side(l, header.pixel_height) <= MAX_SIDE
        })
        .unwrap_or(levels.len().saturating_sub(1) as u32);
    let level = levels.get(index as usize).ok_or("ktx2: no levels")?;
    let (w, h) = (
        side(index, header.pixel_width) as usize,
        side(index, header.pixel_height) as usize,
    );
    let data = match header.supercompression_scheme {
        None => level.data.to_vec(),
        Some(SupercompressionScheme::Zstandard) => {
            let mut out = Vec::with_capacity(level.uncompressed_byte_length as usize);
            ruzstd::decoding::StreamingDecoder::new(level.data)
                .map_err(|e| format!("ktx2 zstd: {e}"))?
                .read_to_end(&mut out)
                .map_err(|e| format!("ktx2 zstd: {e}"))?;
            out
        }
        Some(other) => return Err(format!("ktx2: unsupported supercompression {other:?}")),
    };
    let rgba = match block {
        None => {
            if data.len() < w * h * 4 {
                return Err("ktx2: level shorter than its size".into());
            }
            data[..w * h * 4].to_vec()
        }
        Some((block_bytes, decode)) => {
            let (bw, bh) = (w.div_ceil(4), h.div_ceil(4));
            if data.len() < bw * bh * block_bytes {
                return Err("ktx2: level shorter than its size".into());
            }
            // Decode whole blocks into a padded image, then crop.
            let pitch = bw * 4 * 4;
            let mut padded = vec![0u8; pitch * bh * 4];
            for by in 0..bh {
                for bx in 0..bw {
                    let src = &data[(by * bw + bx) * block_bytes..][..block_bytes];
                    let at = by * 4 * pitch + bx * 16;
                    decode(src, &mut padded[at..], pitch);
                }
            }
            let mut out = Vec::with_capacity(w * h * 4);
            for y in 0..h {
                out.extend_from_slice(&padded[y * pitch..][..w * 4]);
            }
            out
        }
    };
    Ok(Canvas::from_rgba(w, h, rgba))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A one-level KTX2 file holding `data` (already supercompressed when
    /// `scheme` is 2), `raw` bytes once decompressed.
    fn ktx2(vk: u32, w: u32, h: u32, scheme: u32, data: &[u8], raw: usize) -> Vec<u8> {
        let mut out = KTX2_MAGIC.to_vec();
        for v in [vk, 1, w, h, 0, 0, 1, 1, scheme] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        // An empty DFD (its length field alone) after the level index, no
        // key/value or supercompression global data.
        let dfd_at = out.len() as u32 + 16 + 16 + 24;
        for v in [dfd_at, 4, 0, 0] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&[0; 16]);
        let at = dfd_at as usize + 4;
        for v in [at as u64, data.len() as u64, raw as u64] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&4u32.to_le_bytes());
        out.extend_from_slice(data);
        out
    }

    #[test]
    fn decodes_zstd_rgba8() {
        let pixels: Vec<u8> = (0..2 * 2 * 4).map(|i| i as u8 * 10).collect();
        let z = ruzstd::encoding::compress_to_vec(
            pixels.as_slice(),
            ruzstd::encoding::CompressionLevel::Fastest,
        );
        let canvas = decode_image(&ktx2(43, 2, 2, 2, &z, pixels.len())).unwrap();
        assert_eq!((canvas.w, canvas.h), (2, 2));
        assert_eq!(canvas.px, pixels);
    }

    #[test]
    fn decodes_bc4_cropped_to_size() {
        // Endpoints 200 and 200 with every index 0: a flat 200 block.
        let block = [200u8, 200, 0, 0, 0, 0, 0, 0];
        let canvas = decode_image(&ktx2(139, 3, 2, 0, &block, 8)).unwrap();
        assert_eq!((canvas.w, canvas.h), (3, 2));
        assert!(canvas.px.chunks(4).all(|p| p == [200, 200, 200, 255]));
    }

    #[test]
    fn refuses_other_bytes() {
        assert!(decode_image(b"GIF89a").is_err());
    }

    /// Real Modeler exports (BC7 colour, BC5 normals, zstd), when present.
    #[test]
    fn decodes_modeler_exports() {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../modeler/models/textures");
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten().take(12) {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "ktx2") {
                let canvas = decode_image(&std::fs::read(&path).unwrap())
                    .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
                assert!(canvas.w > 0 && canvas.px.len() == canvas.w * canvas.h * 4);
            }
        }
    }
}
