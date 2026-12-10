//! Geometry stored small: each vertex stream and index list compressed with
//! meshoptimizer (glTF `EXT_meshopt_compression`). Vertices are first put
//! in the order a GPU draws them best, which also compresses best; floats go
//! through the exponent filter, so they decode back to `f32` as glTF readers
//! and Bevy expect, to within [`STEP`]. Mapper's game
//! plugin (`mapper_terrain`) decodes it before Bevy's glTF loader runs; other
//! tools read the extension, or `gltf-transform copy` writes it out plain.
use meshopt::EncodeExpMode;

/// How finely positions and texture coordinates (in meters of texture) are
/// kept: half a millimeter, however far from their node's origin.
pub(super) const STEP: f32 = 0.0005;
/// Mantissa bits a normal keeps: a direction to within a tenth of a degree.
const NORMAL_BITS: i32 = 11;

/// Mantissa bits that keep `values` to [`STEP`] when they share an exponent
/// per component.
fn bits_for<const N: usize>(values: &[[f32; N]]) -> i32 {
    let largest = values.iter().flatten().fold(0f32, |m, v| m.max(v.abs()));
    if largest <= STEP {
        return 2;
    }
    // A sign bit and enough for largest / STEP steps.
    ((largest / STEP).log2().ceil() as i32 + 1).clamp(2, 24)
}

/// One compressed buffer view.
pub(super) struct Stream {
    pub bytes: Vec<u8>,
    pub count: usize,
    pub stride: usize,
    pub mode: &'static str,
    pub filter: Option<&'static str>,
}

impl Stream {
    /// The bytes it decodes to.
    pub fn raw_len(&self) -> usize {
        self.count * self.stride
    }
}

/// Reorders vertices for the GPU's cache and fetches; every stream moves
/// together.
pub(super) fn reorder(
    positions: &mut Vec<[f32; 3]>,
    normals: &mut Vec<[f32; 3]>,
    uvs: &mut Vec<[f32; 2]>,
    indices: &mut Vec<u32>,
) {
    let count = positions.len();
    if count == 0 || indices.is_empty() {
        return;
    }
    let cached = meshopt::optimize_vertex_cache(indices, count);
    let remap = meshopt::optimize_vertex_fetch_remap(&cached, count);
    *indices = meshopt::remap_index_buffer(Some(&cached), count, &remap);
    *positions = meshopt::remap_vertex_buffer(positions, count, &remap);
    *normals = meshopt::remap_vertex_buffer(normals, count, &remap);
    *uvs = meshopt::remap_vertex_buffer(uvs, count, &remap);
    let used = remap
        .iter()
        .filter(|&&r| r != u32::MAX)
        .map(|&r| r as usize + 1)
        .max()
        .unwrap_or(0);
    positions.truncate(used);
    normals.truncate(used);
    uvs.truncate(used);
}

/// What kind of values a stream holds.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Kind {
    Position,
    Normal,
    Uv,
    /// Triangle lists of `u16`.
    Short,
    /// Triangle lists of `u32`.
    Long,
}

impl Kind {
    pub fn target(self) -> u32 {
        match self {
            Kind::Short | Kind::Long => 34963,
            _ => 34962,
        }
    }
}

/// Every primitive's values of one kind end to end, compressed as one view
/// (long streams compress best, and a view each would weigh in the JSON).
struct Pending {
    kind: Kind,
    /// Filtered words, or indices.
    data: Vec<u8>,
    count: usize,
    stride: usize,
}

/// The streams a glb is filling.
#[derive(Default)]
pub(super) struct Streams {
    list: Vec<Pending>,
}

impl Streams {
    fn stream(&mut self, kind: Kind, stride: usize) -> (usize, &mut Pending) {
        let at = match self.list.iter().position(|p| p.kind == kind) {
            Some(at) => at,
            None => {
                self.list.push(Pending {
                    kind,
                    data: Vec::new(),
                    count: 0,
                    stride,
                });
                self.list.len() - 1
            }
        };
        (at, &mut self.list[at])
    }

    /// Adds `values` through the exponent filter; returns the stream, where
    /// in its decoded bytes they start, and what a reader gets back.
    pub fn floats<const N: usize>(
        &mut self,
        values: &[[f32; N]],
        kind: Kind,
    ) -> (usize, usize, Vec<[f32; N]>) {
        let (bits, mode) = match kind {
            Kind::Normal => (NORMAL_BITS, EncodeExpMode::Separate),
            _ => (bits_for(values), EncodeExpMode::SharedComponent),
        };
        // Each word keeps its own exponent, so a primitive's may differ from
        // the next one's in the same stream.
        let mut filtered = meshopt::encode_filter_exp::<N>(values, bits, mode);
        let (id, stream) = self.stream(kind, 4 * N);
        let offset = stream.count * stream.stride;
        stream
            .data
            .extend(filtered.iter().flatten().flat_map(|w| w.to_le_bytes()));
        stream.count += values.len();
        meshopt::decode_filter_exp::<N>(&mut filtered);
        let decoded = filtered.iter().map(|v| v.map(f32::from_bits)).collect();
        (id, offset, decoded)
    }

    /// Adds a triangle list, as `u16` when `short`; returns the stream and
    /// where in its decoded bytes the list starts.
    pub fn triangles(&mut self, indices: &[u32], short: bool) -> (usize, usize) {
        let (kind, stride) = if short {
            (Kind::Short, 2)
        } else {
            (Kind::Long, 4)
        };
        let (id, stream) = self.stream(kind, stride);
        let offset = stream.count * stride;
        stream.data.extend(indices.iter().flat_map(|&i| {
            if short {
                (i as u16).to_le_bytes().to_vec()
            } else {
                i.to_le_bytes().to_vec()
            }
        }));
        stream.count += indices.len();
        (id, offset)
    }

    /// Each stream compressed, and its kind, in the order they were begun.
    pub fn finish(self) -> Vec<(Kind, Stream)> {
        self.list
            .into_iter()
            .map(|p| {
                let bytes = match p.kind {
                    Kind::Short | Kind::Long => {
                        let indices: Vec<u32> = p
                            .data
                            .chunks(p.stride)
                            .map(|b| match *b {
                                [a, b] => u16::from_le_bytes([a, b]) as u32,
                                [a, b, c, d] => u32::from_le_bytes([a, b, c, d]),
                                _ => 0,
                            })
                            .collect();
                        let most = indices.iter().max().map_or(0, |&m| m as usize + 1);
                        meshopt::encode_index_buffer(&indices, most).unwrap_or_default()
                    }
                    // Version 0 is the vertex codec EXT_meshopt_compression
                    // reads.
                    _ => vertices(&p.data, p.count, p.stride),
                };
                let stream = Stream {
                    bytes,
                    count: p.count,
                    stride: p.stride,
                    mode: if matches!(p.kind, Kind::Short | Kind::Long) {
                        "TRIANGLES"
                    } else {
                        "ATTRIBUTES"
                    },
                    filter: (!matches!(p.kind, Kind::Short | Kind::Long)).then_some("EXPONENTIAL"),
                };
                (p.kind, stream)
            })
            .collect()
    }
}

/// The `MCL2` collision file: `MCL2`, `u32` vertex count, `u32` index
/// count, `u32` byte length of the vertices then the vertices (XYZ `f32`
/// through the exponent filter, compressed), then the `u32` triangle indices
/// compressed, to the end. All little-endian.
pub(super) fn collision(vertices: &[[f32; 3]], indices: &[u32]) -> Vec<u8> {
    let filtered = meshopt::encode_filter_exp::<3>(
        vertices,
        bits_for(vertices),
        EncodeExpMode::SharedComponent,
    );
    let words: Vec<u8> = filtered
        .iter()
        .flatten()
        .flat_map(|w| w.to_le_bytes())
        .collect();
    let packed = self::vertices(&words, vertices.len(), 12);
    let mut out = Vec::new();
    out.extend_from_slice(b"MCL2");
    out.extend_from_slice(&(vertices.len() as u32).to_le_bytes());
    out.extend_from_slice(&(indices.len() as u32).to_le_bytes());
    out.extend_from_slice(&(packed.len() as u32).to_le_bytes());
    out.extend_from_slice(&packed);
    out.extend(meshopt::encode_index_buffer(indices, vertices.len()).unwrap_or_default());
    out
}

/// `count` vertices of `stride` bytes compressed.
fn vertices(data: &[u8], count: usize, stride: usize) -> Vec<u8> {
    // SAFETY: `data` holds `count * stride` bytes; the output is sized by
    // meshoptimizer's own bound and cut to what it wrote.
    unsafe {
        let bound = meshopt::ffi::meshopt_encodeVertexBufferBound(count, stride);
        let mut out = vec![0u8; bound];
        let size = meshopt::ffi::meshopt_encodeVertexBufferLevel(
            out.as_mut_ptr(),
            out.len(),
            data.as_ptr().cast(),
            count,
            stride,
            2,
            0,
        );
        out.truncate(size);
        out
    }
}

#[cfg(test)]
mod tests {
    use crate::geometry::EvaluatedMesh;

    /// Each triangle of a glb's first primitive as its corners' position,
    /// normal and UV, rounded, in a fixed order.
    fn triangles(glb: &[u8]) -> Vec<Vec<[i64; 8]>> {
        let n = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
        let json: serde_json::Value = serde_json::from_slice(&glb[20..20 + n]).unwrap();
        let bin = &glb[20 + n + 8..];
        let read = |a: &serde_json::Value| -> Vec<f64> {
            let acc = &json["accessors"][a.as_u64().unwrap() as usize];
            let view = &json["bufferViews"][acc["bufferView"].as_u64().unwrap() as usize];
            let at = view["byteOffset"].as_u64().unwrap_or(0) as usize;
            let k = match acc["type"].as_str().unwrap() {
                "SCALAR" => 1,
                "VEC2" => 2,
                _ => 3,
            };
            let count = acc["count"].as_u64().unwrap() as usize * k;
            match acc["componentType"].as_u64().unwrap() {
                5126 => (0..count)
                    .map(|i| f32::from_le_bytes(bin[at + i * 4..][..4].try_into().unwrap()) as f64)
                    .collect(),
                5123 => (0..count)
                    .map(|i| u16::from_le_bytes(bin[at + i * 2..][..2].try_into().unwrap()) as f64)
                    .collect(),
                _ => (0..count)
                    .map(|i| u32::from_le_bytes(bin[at + i * 4..][..4].try_into().unwrap()) as f64)
                    .collect(),
            }
        };
        let p = &json["meshes"][0]["primitives"][0];
        let (pos, nor, uv) = (
            read(&p["attributes"]["POSITION"]),
            read(&p["attributes"]["NORMAL"]),
            read(&p["attributes"]["TEXCOORD_0"]),
        );
        let corner = |v: usize| {
            let r = |x: f64, s: f64| (x * s).round() as i64;
            [
                r(pos[v * 3], 1e3),
                r(pos[v * 3 + 1], 1e3),
                r(pos[v * 3 + 2], 1e3),
                r(nor[v * 3], 1e2),
                r(nor[v * 3 + 1], 1e2),
                r(nor[v * 3 + 2], 1e2),
                r(uv[v * 2], 1e3),
                r(uv[v * 2 + 1], 1e3),
            ]
        };
        let mut out: Vec<Vec<[i64; 8]>> = read(&p["indices"])
            .chunks(3)
            .map(|t| {
                // Same triangle, whichever corner it starts at.
                let c: Vec<[i64; 8]> = t.iter().map(|&v| corner(v as usize)).collect();
                let first = (0..3).min_by_key(|&i| c[i]).unwrap();
                (0..3).map(|i| c[(first + i) % 3]).collect()
            })
            .collect();
        out.sort();
        out
    }

    #[test]
    fn compressed_geometry_decodes_to_the_same_triangles() {
        // A bumpy 20 x 20 grid away from the origin, textured in meters.
        let mut mesh = EvaluatedMesh {
            entity_id: "a".into(),
            positions: Vec::new(),
            normals: Vec::new(),
            uvs: Vec::new(),
            indices: Vec::new(),
            material: None,
            natural_tile: false,
            detail: crate::Detail::All,
        };
        for z in 0..=20 {
            for x in 0..=20 {
                let p = [
                    60. + x as f32 * 0.7,
                    ((x * 7 + z * 13) % 5) as f32 * 0.1,
                    -40. + z as f32 * 0.7,
                ];
                mesh.positions.push(p);
                mesh.normals.push([0., 1., 0.]);
                mesh.uvs.push([p[0], p[2]]);
            }
        }
        for z in 0..20 {
            for x in 0..20 {
                let v = z * 21 + x;
                mesh.indices
                    .extend([v, v + 21, v + 1, v + 1, v + 21, v + 22]);
            }
        }
        let root = std::env::temp_dir();
        let project = crate::Project::new("t");
        let encode = |compact| {
            super::super::glb::encode_glb(
                &project,
                std::slice::from_ref(&mesh),
                &[],
                &root,
                compact,
            )
            .unwrap()
            .0
        };
        let (plain, packed) = (encode(false), encode(true));
        assert!(
            packed.len() * 2 < plain.len(),
            "{} of {} bytes",
            packed.len(),
            plain.len()
        );
        let decoded = mapper_terrain::compact::decode(&packed)
            .unwrap()
            .expect("compressed");
        assert_eq!(triangles(&decoded), triangles(&plain));
    }
}

#[cfg(test)]
mod collision_tests {
    #[test]
    fn compressed_collision_reads_back_to_within_half_a_millimeter() {
        let vertices: Vec<[f32; 3]> = (0..300)
            .map(|i| {
                [
                    i as f32 * 0.31 - 40.,
                    (i % 7) as f32 * 0.2,
                    90. - i as f32 * 0.13,
                ]
            })
            .collect();
        let indices: Vec<u32> = (0..298).flat_map(|i| [i, i + 1, i + 2]).collect();
        let bytes = super::collision(&vertices, &indices);
        assert!(bytes.len() < 300 * 12 + indices.len() * 4);
        let (back, got) = mapper_terrain::compact::collision(&bytes).unwrap();
        // Each triangle as it was, though it may start at another corner.
        let turn = |t: &[u32]| {
            let first = (0..3).min_by_key(|&i| t[i]).unwrap();
            [t[first], t[(first + 1) % 3], t[(first + 2) % 3]]
        };
        let (a, b): (Vec<_>, Vec<_>) = (
            got.chunks(3).map(turn).collect(),
            indices.chunks(3).map(turn).collect(),
        );
        assert_eq!(a, b);
        for (a, b) in vertices.iter().zip(&back) {
            for k in 0..3 {
                assert!((a[k] - b[k]).abs() <= super::STEP, "{a:?} became {b:?}");
            }
        }
    }
}
