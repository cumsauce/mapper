// The depth, shadow and deferred passes of `cdlod.wesl`: the same lifted and
// morphed vertices, so shadows and depth match what is drawn.
import bevy_render::bindless::{bindless_samplers_filtering, bindless_textures_2d, bindless_textures_2d_array};
import bevy_pbr::render::mesh_bindings::mesh;
import bevy_pbr::{
    render::{mesh_functions, view_transformations::position_world_to_clip},
    prepass::io::{Vertex, VertexOutput},
};
@if(PREPASS_FRAGMENT)
import bevy_pbr::{
    prepass::io::FragmentOutput,
    render::pbr_prepass_functions::calculate_motion_vector,
};

struct Lod {
    world_from_terrain: mat4x4<f32>,
    terrain_from_world: mat4x4<f32>,
    eye: vec3<f32>,
    spacing: f32,
    origin: vec2<f32>,
    reach_cells: f32,
    morph: f32,
    uv_meters: f32,
}

struct Splat {
    grid: vec2<f32>,
    spacing: f32,
    count: u32,
    tiles: array<vec4<f32>, 9>,
    uv_meters: vec2<f32>,
    variation: vec4<f32>,
}

struct LodData {
    lod: Lod,
    splat: Splat,
}

// Material bindings, bindless or not: every read of the material's data and textures goes
// through these functions. Keep the bindings and the `*Indices` struct in step with the
// material's `#[bindless]`, `#[data]` and `#[texture]` attributes in Rust.

struct LodIndices {
    material: u32,
    heights: u32,
    base: u32,
    sampler_: u32,
    normal: u32,
    rough: u32,
    weights: u32,
}
@if(BINDLESS) {
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<storage> material_indices_ext: array<LodIndices>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var<storage> material_data: array<LodData>;
}
@else {
@group(constants::MATERIAL_BIND_GROUP) @binding(50) var<uniform> material_data_u: LodData;
@group(constants::MATERIAL_BIND_GROUP) @binding(51) var heights: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(52) var base_layers: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(53) var layer_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(54) var normal_layers: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(55) var rough_layers: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(56) var weight_maps: texture_2d_array<f32>;
}
@if(BINDLESS)
var<private> material_slot: u32;

fn material_now() -> u32 {
@if(BINDLESS)
    return material_indices_ext[material_slot].material;
@if(!BINDLESS)
    return 0u;
}
fn lod_eye() -> vec3<f32> {
@if(BINDLESS)
    return material_data[material_now()].lod.eye;
@if(!BINDLESS)
    return material_data_u.lod.eye;
}
fn lod_morph() -> f32 {
@if(BINDLESS)
    return material_data[material_now()].lod.morph;
@if(!BINDLESS)
    return material_data_u.lod.morph;
}
fn lod_origin() -> vec2<f32> {
@if(BINDLESS)
    return material_data[material_now()].lod.origin;
@if(!BINDLESS)
    return material_data_u.lod.origin;
}
fn lod_reach_cells() -> f32 {
@if(BINDLESS)
    return material_data[material_now()].lod.reach_cells;
@if(!BINDLESS)
    return material_data_u.lod.reach_cells;
}
fn lod_spacing() -> f32 {
@if(BINDLESS)
    return material_data[material_now()].lod.spacing;
@if(!BINDLESS)
    return material_data_u.lod.spacing;
}
fn lod_terrain_from_world() -> mat4x4<f32> {
@if(BINDLESS)
    return material_data[material_now()].lod.terrain_from_world;
@if(!BINDLESS)
    return material_data_u.lod.terrain_from_world;
}
fn lod_uv_meters() -> f32 {
@if(BINDLESS)
    return material_data[material_now()].lod.uv_meters;
@if(!BINDLESS)
    return material_data_u.lod.uv_meters;
}
fn lod_world_from_terrain() -> mat4x4<f32> {
@if(BINDLESS)
    return material_data[material_now()].lod.world_from_terrain;
@if(!BINDLESS)
    return material_data_u.lod.world_from_terrain;
}
fn heights_dims() -> vec2<u32> {
@if(BINDLESS)
    return textureDimensions(bindless_textures_2d[material_indices_ext[material_slot].heights]);
@if(!BINDLESS)
    return textureDimensions(heights);
}
fn heights_load(at: vec2<i32>, level: i32) -> vec4<f32> {
@if(BINDLESS)
    return textureLoad(bindless_textures_2d[material_indices_ext[material_slot].heights], at, level);
@if(!BINDLESS)
    return textureLoad(heights, at, level);
}
fn weight_maps_dims() -> vec2<u32> {
@if(BINDLESS)
    return textureDimensions(bindless_textures_2d_array[material_indices_ext[material_slot].weights]);
@if(!BINDLESS)
    return textureDimensions(weight_maps);
}
fn weight_maps_level(uv: vec2<f32>, layer: u32, level: f32) -> vec4<f32> {
@if(BINDLESS)
    return textureSampleLevel(bindless_textures_2d_array[material_indices_ext[material_slot].weights], bindless_samplers_filtering[material_indices_ext[material_slot].sampler_], uv, layer, level);
@if(!BINDLESS)
    return textureSampleLevel(weight_maps, layer_sampler, uv, layer, level);
}
// The layer sampler repeats: hold weight reads half a texel inside the map so its edges do not
// wrap around to the far side.
fn weight_uv(uv: vec2<f32>) -> vec2<f32> {
    let half = 0.5 / vec2<f32>(weight_maps_dims());
    return clamp(uv, half, 1.0 - half);
}


fn texel(i: vec2<i32>) -> vec2<f32> {
    let last = vec2<i32>(heights_dims()) - 1;
    return heights_load(clamp(i, vec2(0), last), 0).xy;
}

fn height(at: vec2<f32>) -> f32 {
    let last = vec2<f32>(heights_dims()) - 1.0;
    let g = clamp((at - lod_origin()) / lod_spacing(), vec2(0.0), last);
    let i = vec2<i32>(floor(g));
    let f = g - floor(g);
    let a = mix(texel(i).x, texel(i + vec2(1, 0)).x, f.x);
    let b = mix(texel(i + vec2(0, 1)).x, texel(i + vec2(1, 1)).x, f.x);
    return mix(a, b, f.y);
}

fn slope(at: vec2<f32>) -> vec2<f32> {
    let s = lod_spacing();
    return vec2(
        height(at + vec2(s, 0.0)) - height(at - vec2(s, 0.0)),
        height(at + vec2(0.0, s)) - height(at - vec2(0.0, s)),
    );
}

fn normal(at: vec2<f32>) -> vec3<f32> {
    let d = slope(at);
    let local = vec3(-d.x, 2.0 * lod_spacing(), -d.y);
    return normalize((transpose(lod_terrain_from_world()) * vec4(local, 0.0)).xyz);
}

fn tangent(at: vec2<f32>) -> vec4<f32> {
    let local = vec3(2.0 * lod_spacing(), slope(at).x, 0.0);
    return vec4(normalize((lod_world_from_terrain() * vec4(local, 0.0)).xyz), 1.0);
}

fn place(grid: vec2<f32>, instance: u32) -> vec3<f32> {
    let part = lod_terrain_from_world() * mesh_functions::get_world_from_local(instance);
    let corner = part[3].xz;
    let cell = length(part[0].xyz);
    let last = lod_origin() + (vec2<f32>(heights_dims()) - 1.0) * lod_spacing();
    var at = clamp(corner + grid * cell, lod_origin(), last);
    let reach = cell * lod_reach_cells();
    let away = distance(lod_eye(), vec3(at.x, height(at), at.y));
    let k = clamp((away - reach * lod_morph()) / (reach * (0.99 - lod_morph())), 0.0, 1.0);
    let odd = fract(grid * 0.5) * 2.0;
    at = clamp(corner + (grid - odd * k) * cell, lod_origin(), last);
    return vec3(at.x, height(at), at.y);
}

@vertex
fn vertex(v: Vertex) -> VertexOutput {
@if(BINDLESS)
    material_slot = mesh[v.instance_index].material_and_lightmap_bind_group_slot & 0xffffu;
    var out: VertexOutput;
    let local = place(v.position.xz, v.instance_index);
    let w = (lod_world_from_terrain() * vec4(local, 1.0)).xyz;
    out.world_position = vec4(w, 1.0);
    out.position = position_world_to_clip(w);
@if(UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
}
@if(VERTEX_UVS_A)
    out.uv = (local.xz - lod_origin()) / lod_uv_meters();
@if(NORMAL_PREPASS_OR_DEFERRED_PREPASS)
    out.world_normal = normal(local.xz);
@if(NORMAL_PREPASS_OR_DEFERRED_PREPASS && VERTEX_TANGENTS)
    out.world_tangent = tangent(local.xz);
@if(MOTION_VECTOR_PREPASS)
    out.previous_world_position = out.world_position;
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = v.instance_index;
    return out;
}

// An open cell (a tunnel's mouth, a pit) writes no depth and casts no shadow, as `cdlod.wesl`
// draws no color there: otherwise the ground hides everything under the opening. Runs in the
// depth and shadow passes only for terrains with open cells (their material is alpha masked).
fn skip_open(in: VertexOutput) {
@if(BINDLESS)
    material_slot = mesh[in.instance_index].material_and_lightmap_bind_group_slot & 0xffffu;
    let at = (lod_terrain_from_world() * in.world_position).xz;
    if texel(vec2<i32>(floor((at - lod_origin()) / lod_spacing()))).y > 0.5 {
        discard;
    }
}

@if(PREPASS_FRAGMENT)
@fragment
fn fragment(in: VertexOutput) -> FragmentOutput {
    skip_open(in);
    var out: FragmentOutput;
@if(UNCLIPPED_DEPTH_ORTHO_EMULATION)
    out.frag_depth = in.unclipped_depth;
@if(NORMAL_PREPASS)
    out.normal = vec4(normalize(in.world_normal) * 0.5 + vec3(0.5), 1.0);
@if(MOTION_VECTOR_PREPASS)
    out.motion_vector = calculate_motion_vector(in.world_position, in.previous_world_position);
    return out;
}
@else
@fragment
fn fragment(in: VertexOutput) {
    skip_open(in);
}
