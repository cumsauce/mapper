//! Tangents for the meshes of an exported glb that Bevy's glTF loader would make at every load
//! (a normal-mapped material, normals, no tangents): made once here, in parallel, kept in the
//! cache by their mesh data, and written into the glb before Bevy reads it, so it finds them
//! there. They are the same mikktspace tangents Bevy makes.
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, Mesh, PrimitiveTopology, VertexAttributeValues},
};
use serde_json::{Value, json};

struct Job {
    primitives: Vec<(usize, usize)>,
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Option<Vec<u32>>,
    key: String,
}

fn bytes_of<T: Copy>(v: &[T]) -> &[u8] {
    // SAFETY: plain f32 and u32 arrays, read as bytes.
    unsafe { std::slice::from_raw_parts(v.as_ptr().cast::<u8>(), std::mem::size_of_val(v)) }
}

fn view(json: &Value, bin: &[u8], accessor: &Value, item: usize) -> Option<(Vec<u8>, usize)> {
    if accessor.get("sparse").is_some() || accessor["normalized"].as_bool() == Some(true) {
        return None;
    }
    let count = accessor["count"].as_u64()? as usize;
    let view = &json["bufferViews"][accessor["bufferView"].as_u64()? as usize];
    if view["buffer"].as_u64().unwrap_or(0) != 0 {
        return None;
    }
    let start = view["byteOffset"].as_u64().unwrap_or(0) as usize
        + accessor["byteOffset"].as_u64().unwrap_or(0) as usize;
    let stride = view["byteStride"].as_u64().map_or(item, |s| s as usize);
    let mut out = Vec::with_capacity(count * item);
    for i in 0..count {
        out.extend_from_slice(bin.get(start + i * stride..start + i * stride + item)?);
    }
    Some((out, count))
}

fn floats<const N: usize>(json: &Value, bin: &[u8], index: &Value) -> Option<Vec<[f32; N]>> {
    let accessor = &json["accessors"][index.as_u64()? as usize];
    let kind = ["", "SCALAR", "VEC2", "VEC3", "VEC4"][N];
    if accessor["componentType"].as_u64()? != 5126 || accessor["type"].as_str()? != kind {
        return None;
    }
    let (raw, _) = view(json, bin, accessor, N * 4)?;
    Some(
        raw.chunks_exact(N * 4)
            .map(|c| {
                std::array::from_fn(|k| f32::from_le_bytes(c[k * 4..k * 4 + 4].try_into().unwrap()))
            })
            .collect(),
    )
}

fn indices(json: &Value, bin: &[u8], index: &Value) -> Option<Vec<u32>> {
    let accessor = &json["accessors"][index.as_u64()? as usize];
    if accessor["type"].as_str()? != "SCALAR" {
        return None;
    }
    let size = match accessor["componentType"].as_u64()? {
        5121 => 1,
        5123 => 2,
        5125 => 4,
        _ => return None,
    };
    let (raw, _) = view(json, bin, accessor, size)?;
    Some(
        raw.chunks_exact(size)
            .map(|c| match size {
                1 => u32::from(c[0]),
                2 => u32::from(u16::from_le_bytes([c[0], c[1]])),
                _ => u32::from_le_bytes([c[0], c[1], c[2], c[3]]),
            })
            .collect(),
    )
}

fn make(job: &Job) -> Option<Vec<u8>> {
    let len = job.positions.len() * 16;
    if let Some(kept) = crate::cache::get("tangents", &job.key, Some(len)) {
        return Some(kept);
    }
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, job.positions.clone())
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, job.normals.clone())
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, job.uvs.clone());
    if let Some(indices) = &job.indices {
        mesh.insert_indices(Indices::U32(indices.clone()));
    }
    mesh.generate_tangents().ok()?;
    let Some(VertexAttributeValues::Float32x4(tangents)) = mesh.attribute(Mesh::ATTRIBUTE_TANGENT)
    else {
        return None;
    };
    let bytes = bytes_of(tangents).to_vec();
    crate::cache::put("tangents", &job.key, &bytes);
    Some(bytes)
}

/// `glb` with the tangents Bevy would make written in, or `None` when no mesh needs them.
pub(crate) fn fill(glb: &[u8]) -> Result<Option<Vec<u8>>, String> {
    let (mut json, bin) = crate::compact::split(glb)?;
    let materials = json["materials"].as_array().cloned().unwrap_or_default();
    let mut jobs: Vec<Job> = Vec::new();
    for (m, mesh) in json["meshes"].as_array().into_iter().flatten().enumerate() {
        for (p, primitive) in mesh["primitives"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let attributes = &primitive["attributes"];
            let Some(material) = primitive["material"]
                .as_u64()
                .and_then(|i| materials.get(i as usize))
            else {
                continue;
            };
            let normal_map = &material["normalTexture"];
            if normal_map.is_null()
                || attributes.get("TANGENT").is_some()
                || primitive.get("targets").is_some()
                || primitive["mode"].as_u64().unwrap_or(4) != 4
            {
                continue;
            }
            // Bevy makes them from the first UV set.
            let uv = &attributes["TEXCOORD_0"];
            let (Some(positions), Some(normals), Some(uvs)) = (
                floats::<3>(&json, bin, &attributes["POSITION"]),
                floats::<3>(&json, bin, &attributes["NORMAL"]),
                floats::<2>(&json, bin, uv),
            ) else {
                continue;
            };
            let indices = match primitive.get("indices") {
                Some(i) => match indices(&json, bin, i) {
                    Some(i) => Some(i),
                    None => continue,
                },
                None => None,
            };
            if normals.len() != positions.len() || uvs.len() != positions.len() {
                continue;
            }
            // Primitives drawing the same accessors share one set.
            let same = jobs.iter_mut().find(|j| {
                let q = &json["meshes"][j.primitives[0].0]["primitives"][j.primitives[0].1];
                q["attributes"]["POSITION"] == attributes["POSITION"]
                    && q["attributes"]["NORMAL"] == attributes["NORMAL"]
                    && q["attributes"]["TEXCOORD_0"] == *uv
                    && q.get("indices") == primitive.get("indices")
            });
            if let Some(job) = same {
                job.primitives.push((m, p));
                continue;
            }
            let key = crate::cache::key(&[
                b"mikktspace 1",
                bytes_of(&positions),
                bytes_of(&normals),
                bytes_of(&uvs),
                indices.as_deref().map_or(&[][..], bytes_of),
            ]);
            jobs.push(Job {
                primitives: vec![(m, p)],
                positions,
                normals,
                uvs,
                indices,
                key,
            });
        }
    }
    if jobs.is_empty() {
        return Ok(None);
    }
    let made: Vec<Option<Vec<u8>>> = std::thread::scope(|scope| {
        let handles: Vec<_> = jobs
            .iter()
            .map(|job| scope.spawn(move || make(job)))
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or(None))
            .collect()
    });
    let mut out = bin.to_vec();
    for (job, tangents) in jobs.iter().zip(made) {
        let Some(tangents) = tangents else { continue };
        while out.len() % 4 != 0 {
            out.push(0);
        }
        let views = json["bufferViews"]
            .as_array_mut()
            .ok_or("no buffer views")?;
        views.push(json!({"buffer": 0, "byteOffset": out.len(), "byteLength": tangents.len()}));
        let view = views.len() - 1;
        out.extend_from_slice(&tangents);
        let accessors = json["accessors"].as_array_mut().ok_or("no accessors")?;
        accessors.push(json!({"bufferView": view, "componentType": 5126, "count": job.positions.len(), "type": "VEC4"}));
        let accessor = accessors.len() - 1;
        for (m, p) in &job.primitives {
            json["meshes"][*m]["primitives"][*p]["attributes"]["TANGENT"] = json!(accessor);
        }
    }
    json["buffers"][0]["byteLength"] = json!(out.len());
    Ok(Some(crate::compact::join(&json, &out)?))
}
