//! Reading a glb whose geometry is compressed with meshoptimizer
//! (`EXT_meshopt_compression`, as Mapper exports it): [`decode`] gives back
//! the same glb with plain buffers, which any glTF reader takes. The game
//! plugin runs it before Bevy's glTF loader; it needs no Bevy itself.
use serde_json::{Value, json};

const EXTENSION: &str = "EXT_meshopt_compression";

/// `glb` with its compressed buffer views decoded, or `None` when it has
/// none.
pub fn decode(glb: &[u8]) -> Result<Option<Vec<u8>>, String> {
    let (mut json, bin) = split(glb)?;
    let used = json["extensionsUsed"]
        .as_array()
        .is_some_and(|e| e.iter().any(|e| e == EXTENSION));
    if !used {
        return Ok(None);
    }
    let buffers = json["buffers"].as_array().cloned().unwrap_or_default();
    // Buffer 0 is the binary chunk; another may only be a fallback, which
    // holds nothing.
    for (i, buffer) in buffers.iter().enumerate().skip(1) {
        if !buffer["extensions"][EXTENSION]["fallback"]
            .as_bool()
            .unwrap_or(false)
        {
            return Err(format!("buffer {i}: only the binary chunk is read"));
        }
    }
    let mut out = bin.to_vec();
    let views = json["bufferViews"]
        .as_array_mut()
        .ok_or("no buffer views")?;
    for (i, view) in views.iter_mut().enumerate() {
        let Some(ext) = view["extensions"].get(EXTENSION).cloned() else {
            if view["buffer"].as_u64().unwrap_or(0) != 0 {
                return Err(format!("buffer view {i} is in a fallback buffer"));
            }
            continue;
        };
        let at = |k: &str| ext[k].as_u64().map(|v| v as usize);
        let (Some(offset), Some(length), Some(stride), Some(count)) = (
            at("byteOffset").or(Some(0)),
            at("byteLength"),
            at("byteStride"),
            at("count"),
        ) else {
            return Err(format!("buffer view {i}: incomplete {EXTENSION}"));
        };
        if at("buffer").unwrap_or(0) != 0 {
            return Err(format!(
                "buffer view {i}: compressed data outside the binary chunk"
            ));
        }
        let source = bin
            .get(offset..offset + length)
            .ok_or_else(|| format!("buffer view {i}: past the binary chunk"))?;
        let mode = ext["mode"].as_str().unwrap_or("ATTRIBUTES");
        let filter = ext["filter"].as_str().unwrap_or("NONE");
        let data = stream(source, count, stride, mode, filter)
            .map_err(|e| format!("buffer view {i}: {e}"))?;
        while out.len() % 4 != 0 {
            out.push(0);
        }
        let mut plain = json!({"buffer": 0, "byteOffset": out.len(), "byteLength": data.len()});
        for key in ["byteStride", "target", "name"] {
            if let Some(v) = view.get(key) {
                plain[key] = v.clone();
            }
        }
        out.extend_from_slice(&data);
        *view = plain;
    }
    while out.len() % 4 != 0 {
        out.push(0);
    }
    json["buffers"] = json!([{"byteLength": out.len()}]);
    for list in ["extensionsUsed", "extensionsRequired"] {
        if let Some(names) = json[list].as_array_mut() {
            names.retain(|n| n != EXTENSION);
            if names.is_empty() {
                json.as_object_mut().map(|o| o.remove(list));
            }
        }
    }
    Ok(Some(join(&json, &out)?))
}

/// One compressed view's bytes as they decode.
fn stream(
    source: &[u8],
    count: usize,
    stride: usize,
    mode: &str,
    filter: &str,
) -> Result<Vec<u8>, String> {
    let mut data = vec![0u8; count * stride];
    let failed = |code: i32| {
        if code == 0 {
            Ok(())
        } else {
            Err(format!("{mode} data does not decode ({code})"))
        }
    };
    // SAFETY: `data` holds `count * stride` bytes, as each call is told, and
    // the decoders read no more of `source` than its length.
    unsafe {
        let (to, from) = (data.as_mut_ptr().cast(), source.as_ptr());
        match mode {
            "ATTRIBUTES" => failed(meshopt::ffi::meshopt_decodeVertexBuffer(
                to,
                count,
                stride,
                from,
                source.len(),
            ))?,
            "TRIANGLES" => failed(meshopt::ffi::meshopt_decodeIndexBuffer(
                to,
                count,
                stride,
                from,
                source.len(),
            ))?,
            "INDICES" => failed(meshopt::ffi::meshopt_decodeIndexSequence(
                to,
                count,
                stride,
                from,
                source.len(),
            ))?,
            other => return Err(format!("unknown mode {other}")),
        }
        let to = data.as_mut_ptr().cast();
        match filter {
            "NONE" => {}
            "EXPONENTIAL" => meshopt::ffi::meshopt_decodeFilterExp(to, count, stride),
            "OCTAHEDRAL" => meshopt::ffi::meshopt_decodeFilterOct(to, count, stride),
            "QUATERNION" => meshopt::ffi::meshopt_decodeFilterQuat(to, count, stride),
            other => return Err(format!("unknown filter {other}")),
        }
    }
    Ok(data)
}

/// A Mapper `.collision` file's vertices and triangle indices, from `MCL1`
/// (plain) or `MCL2` (compressed; see `docs/mcp.md`).
pub fn collision(bytes: &[u8]) -> Result<(Vec<[f32; 3]>, Vec<u32>), String> {
    let word = |at: usize| -> Result<usize, String> {
        bytes
            .get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
            .ok_or_else(|| "a collision file cut short".to_string())
    };
    let (vertices, indices) = (word(4)?, word(8)?);
    match bytes.get(..4) {
        Some(b"MCL1") => {
            let floats = bytes
                .get(12..12 + vertices * 12)
                .ok_or("a collision file cut short")?;
            let at = 12 + vertices * 12;
            let ints = bytes
                .get(at..at + indices * 4)
                .ok_or("a collision file cut short")?;
            let f = |c: &[u8]| f32::from_le_bytes([c[0], c[1], c[2], c[3]]);
            Ok((
                floats
                    .chunks(12)
                    .map(|c| [f(&c[0..4]), f(&c[4..8]), f(&c[8..12])])
                    .collect(),
                ints.chunks(4)
                    .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                    .collect(),
            ))
        }
        Some(b"MCL2") => {
            let length = word(12)?;
            let packed = bytes
                .get(16..16 + length)
                .ok_or("a collision file cut short")?;
            let data = stream(packed, vertices, 12, "ATTRIBUTES", "EXPONENTIAL")?;
            let ints = stream(&bytes[16 + length..], indices, 4, "TRIANGLES", "NONE")?;
            let f = |c: &[u8]| f32::from_le_bytes([c[0], c[1], c[2], c[3]]);
            Ok((
                data.chunks(12)
                    .map(|c| [f(&c[0..4]), f(&c[4..8]), f(&c[8..12])])
                    .collect(),
                ints.chunks(4)
                    .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                    .collect(),
            ))
        }
        _ => Err("not a Mapper collision file".into()),
    }
}

/// A glb's JSON and binary chunk.
pub(crate) fn split(glb: &[u8]) -> Result<(Value, &[u8]), String> {
    let word = |at: usize| -> Result<usize, String> {
        glb.get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
            .ok_or_else(|| "a glb cut short".to_string())
    };
    if glb.get(..4) != Some(b"glTF") {
        return Err("not a glb".into());
    }
    let length = word(12)?;
    if glb.get(16..20) != Some(b"JSON") {
        return Err("a glb without its JSON first".into());
    }
    let text = glb.get(20..20 + length).ok_or("a glb cut short")?;
    let json = serde_json::from_slice(text).map_err(|e| e.to_string())?;
    let at = 20 + length;
    let bin = if glb.len() >= at + 8 && &glb[at + 4..at + 8] == b"BIN\0" {
        let size = word(at)?;
        glb.get(at + 8..at + 8 + size).ok_or("a glb cut short")?
    } else {
        &[]
    };
    Ok((json, bin))
}

/// A glb of `json` and the binary chunk `bin`.
pub(crate) fn join(json: &Value, bin: &[u8]) -> Result<Vec<u8>, String> {
    let mut text = serde_json::to_vec(json).map_err(|e| e.to_string())?;
    while text.len() % 4 != 0 {
        text.push(b' ');
    }
    let total = 12 + 8 + text.len() + 8 + bin.len();
    let total = u32::try_from(total).map_err(|_| "a glb over 4 GB")?;
    let mut out = Vec::with_capacity(total as usize);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&total.to_le_bytes());
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&text);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(bin);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A glb of one view of `floats`, compressed through the exponent filter.
    fn compressed(floats: &[[f32; 3]]) -> Vec<u8> {
        let filtered =
            meshopt::encode_filter_exp::<3>(floats, 20, meshopt::EncodeExpMode::Separate);
        let bytes = meshopt::encode_vertex_buffer_level(&filtered, 2, Some(0)).unwrap();
        let json = json!({
            "asset": {"version": "2.0"},
            "extensionsUsed": [EXTENSION], "extensionsRequired": [EXTENSION],
            "buffers": [{"byteLength": bytes.len()}, {"byteLength": floats.len() * 12, "extensions": {EXTENSION: {"fallback": true}}}],
            "bufferViews": [{"buffer": 1, "byteOffset": 0, "byteLength": floats.len() * 12, "byteStride": 12,
                "extensions": {EXTENSION: {"buffer": 0, "byteOffset": 0, "byteLength": bytes.len(), "byteStride": 12,
                    "count": floats.len(), "mode": "ATTRIBUTES", "filter": "EXPONENTIAL"}}}],
        });
        let mut bin = bytes;
        while bin.len() % 4 != 0 {
            bin.push(0);
        }
        join(&json, &bin).unwrap()
    }

    #[test]
    fn a_compressed_view_decodes_to_plain_floats() {
        let floats: Vec<[f32; 3]> = (0..100)
            .map(|i| [i as f32 * 0.37, -(i as f32), 1000. + i as f32 * 0.01])
            .collect();
        let plain = decode(&compressed(&floats))
            .unwrap()
            .expect("it was compressed");
        let (json, bin) = split(&plain).unwrap();
        assert!(json.get("extensionsUsed").is_none());
        assert_eq!(json["buffers"].as_array().unwrap().len(), 1);
        let view = &json["bufferViews"][0];
        assert_eq!(view["buffer"], 0);
        let at = view["byteOffset"].as_u64().unwrap() as usize;
        for (i, want) in floats.iter().enumerate() {
            for k in 0..3 {
                let b = &bin[at + i * 12 + k * 4..][..4];
                let got = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                assert!(
                    (got - want[k]).abs() <= want[k].abs() * 1e-5 + 1e-6,
                    "{got} for {}",
                    want[k]
                );
            }
        }
    }

    #[test]
    fn a_plain_glb_is_left_alone() {
        let json = json!({"asset": {"version": "2.0"}});
        assert_eq!(decode(&join(&json, &[]).unwrap()).unwrap(), None);
    }
}
