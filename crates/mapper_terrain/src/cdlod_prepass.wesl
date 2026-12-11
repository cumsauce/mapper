// The depth, shadow and deferred passes of `cdlod.wesl`: the same lifted and
// morphed vertices, so shadows and depth match what is drawn.
import bevy_pbr::{
    render::{mesh_functions, view_transformations::position_world_to_clip},
    prepass::io::{Vertex, VertexOutput},
};

struct Lod {
    eye: vec3<f32>,
    spacing: f32,
    origin: vec2<f32>,
    reach_cells: f32,
    morph: f32,
    uv_meters: f32,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> lod: Lod;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var heights: texture_2d<f32>;

fn texel(i: vec2<i32>) -> vec2<f32> {
    let last = vec2<i32>(textureDimensions(heights)) - 1;
    return textureLoad(heights, clamp(i, vec2(0), last), 0).xy;
}

fn height(at: vec2<f32>) -> f32 {
    let last = vec2<f32>(textureDimensions(heights)) - 1.0;
    let g = clamp((at - lod.origin) / lod.spacing, vec2(0.0), last);
    let i = vec2<i32>(floor(g));
    let f = g - floor(g);
    let a = mix(texel(i).x, texel(i + vec2(1, 0)).x, f.x);
    let b = mix(texel(i + vec2(0, 1)).x, texel(i + vec2(1, 1)).x, f.x);
    return mix(a, b, f.y);
}

fn normal(at: vec2<f32>) -> vec3<f32> {
    let s = lod.spacing;
    let dx = height(at + vec2(s, 0.0)) - height(at - vec2(s, 0.0));
    let dz = height(at + vec2(0.0, s)) - height(at - vec2(0.0, s));
    return normalize(vec3(-dx, 2.0 * s, -dz));
}

fn place(grid: vec2<f32>, instance: u32) -> vec3<f32> {
    let model = mesh_functions::get_world_from_local(instance);
    let corner = model[3].xz;
    let cell = length(model[0].xyz);
    let last = lod.origin + (vec2<f32>(textureDimensions(heights)) - 1.0) * lod.spacing;
    var at = clamp(corner + grid * cell, lod.origin, last);
    let reach = cell * lod.reach_cells;
    let away = distance(lod.eye, vec3(at.x, height(at), at.y));
    let k = clamp((away - reach * lod.morph) / (reach * (0.99 - lod.morph)), 0.0, 1.0);
    let odd = fract(grid * 0.5) * 2.0;
    at = clamp(corner + (grid - odd * k) * cell, lod.origin, last);
    return vec3(at.x, height(at), at.y);
}

@vertex
fn vertex(v: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let w = place(v.position.xz, v.instance_index);
    out.world_position = vec4(w, 1.0);
    out.position = position_world_to_clip(w);
@if(UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
}
@if(VERTEX_UVS_A)
    out.uv = (w.xz - lod.origin) / lod.uv_meters;
@if(NORMAL_PREPASS_OR_DEFERRED_PREPASS)
    out.world_normal = normal(w.xz);
@if(MOTION_VECTOR_PREPASS)
    out.previous_world_position = out.world_position;
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = v.instance_index;
    return out;
}
