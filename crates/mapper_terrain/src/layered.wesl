// Road and worn surfaces: the shader form of `surface.rs`, which draws the
// same thing without a GPU. Change them together. The mesh's UVs are meters,
// across and along.
import bevy_render::bindless::{bindless_samplers_filtering, bindless_textures_2d, bindless_textures_2d_array};
import bevy_pbr::render::mesh_bindings::mesh;
import bevy_pbr::render::pbr_fragment::pbr_input_from_standard_material;
// The deferred pass (the live window's) writes the G-buffer from the same inputs; the forward
// pass lights here.
@if(PREPASS_PIPELINE)
import bevy_pbr::{
    prepass::io::{FragmentOutput, VertexOutput},
    deferred::functions::deferred_output,
};
@else
import bevy_pbr::render::{
    forward_io::{FragmentOutput, VertexOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    pbr_types::STANDARD_MATERIAL_FLAGS_UNLIT_BIT,
};

struct Mark {
    rect: vec4<f32>,
    repeats: vec4<f32>,
    color: vec4<f32>,
    // kind, height, roughness, slot
    look: vec4<f32>,
    // metallic, slant, wears
    more: vec4<f32>,
}

struct Track {
    // at, half, grime, polish
    band: vec4<f32>,
    // sink, rut, scuff, mottle
    look: vec4<f32>,
}

struct Path {
    // a, b
    ends: vec4<f32>,
    // half, grime, polish, sink
    band: vec4<f32>,
    // rut, scuff, mottle, unused
    look: vec4<f32>,
}

struct Surface {
    // width, age, grain, path count
    shape: vec4<f32>,
    // wear, upright, track count, mark count
    state: vec4<f32>,
    // Meters per repeat of each material.
    tiles: vec4<f32>,
    tracks: array<Track, 36>,
    paths: array<Path, 32>,
    seed: u32,
    // Where a verge breaks up: from, to.
    feather: vec2<f32>,
    // How much shows through, 0 to 1.
    clear: f32,
    marks: array<Mark, 128>,
}

// Material bindings, bindless or not: every read of the material's data and textures goes
// through these functions. Keep the bindings and the `*Indices` struct in step with the
// material's `#[bindless]`, `#[data]` and `#[texture]` attributes in Rust.

struct RoadIndices {
    material: u32,
    base: u32,
    sampler_: u32,
    normal: u32,
    rough: u32,
    noise: u32,
}
@if(BINDLESS) {
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<storage> material_indices_ext: array<RoadIndices>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var<storage> material_data: array<Surface>;
}
@else {
@group(constants::MATERIAL_BIND_GROUP) @binding(50) var<uniform> material_data_u: Surface;
@group(constants::MATERIAL_BIND_GROUP) @binding(51) var base_slots: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(52) var slot_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(53) var normal_slots: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(54) var rough_slots: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(55) var noise_map: texture_2d<f32>;
}
@if(BINDLESS)
var<private> material_slot: u32;

fn material_now() -> u32 {
@if(BINDLESS)
    return material_indices_ext[material_slot].material;
@if(!BINDLESS)
    return 0u;
}
fn road_clear() -> f32 {
@if(BINDLESS)
    return material_data[material_now()].clear;
@if(!BINDLESS)
    return material_data_u.clear;
}
fn road_feather() -> vec2<f32> {
@if(BINDLESS)
    return material_data[material_now()].feather;
@if(!BINDLESS)
    return material_data_u.feather;
}
fn road_marks_at(i: i32) -> Mark {
@if(BINDLESS)
    return material_data[material_now()].marks[i];
@if(!BINDLESS)
    return material_data_u.marks[i];
}
fn road_paths_at(i: i32) -> Path {
@if(BINDLESS)
    return material_data[material_now()].paths[i];
@if(!BINDLESS)
    return material_data_u.paths[i];
}
fn road_seed() -> u32 {
@if(BINDLESS)
    return material_data[material_now()].seed;
@if(!BINDLESS)
    return material_data_u.seed;
}
fn road_shape() -> vec4<f32> {
@if(BINDLESS)
    return material_data[material_now()].shape;
@if(!BINDLESS)
    return material_data_u.shape;
}
fn road_state() -> vec4<f32> {
@if(BINDLESS)
    return material_data[material_now()].state;
@if(!BINDLESS)
    return material_data_u.state;
}
fn road_tiles() -> vec4<f32> {
@if(BINDLESS)
    return material_data[material_now()].tiles;
@if(!BINDLESS)
    return material_data_u.tiles;
}
fn road_tiles_at(i: i32) -> f32 {
@if(BINDLESS)
    return material_data[material_now()].tiles[i];
@if(!BINDLESS)
    return material_data_u.tiles[i];
}
fn road_tracks_at(i: i32) -> Track {
@if(BINDLESS)
    return material_data[material_now()].tracks[i];
@if(!BINDLESS)
    return material_data_u.tracks[i];
}
fn base_slots_grad(uv: vec2<f32>, layer: u32, dx: vec2<f32>, dy: vec2<f32>) -> vec4<f32> {
@if(BINDLESS)
    return textureSampleGrad(bindless_textures_2d_array[material_indices_ext[material_slot].base], bindless_samplers_filtering[material_indices_ext[material_slot].sampler_], uv, layer, dx, dy);
@if(!BINDLESS)
    return textureSampleGrad(base_slots, slot_sampler, uv, layer, dx, dy);
}
fn base_slots_sample(uv: vec2<f32>, layer: u32) -> vec4<f32> {
@if(BINDLESS)
    return textureSample(bindless_textures_2d_array[material_indices_ext[material_slot].base], bindless_samplers_filtering[material_indices_ext[material_slot].sampler_], uv, layer);
@if(!BINDLESS)
    return textureSample(base_slots, slot_sampler, uv, layer);
}
fn noise_map_level(uv: vec2<f32>, level: f32) -> vec4<f32> {
@if(BINDLESS)
    return textureSampleLevel(bindless_textures_2d[material_indices_ext[material_slot].noise], bindless_samplers_filtering[material_indices_ext[material_slot].sampler_], uv, level);
@if(!BINDLESS)
    return textureSampleLevel(noise_map, slot_sampler, uv, level);
}
fn normal_slots_grad(uv: vec2<f32>, layer: u32, dx: vec2<f32>, dy: vec2<f32>) -> vec4<f32> {
@if(BINDLESS)
    return textureSampleGrad(bindless_textures_2d_array[material_indices_ext[material_slot].normal], bindless_samplers_filtering[material_indices_ext[material_slot].sampler_], uv, layer, dx, dy);
@if(!BINDLESS)
    return textureSampleGrad(normal_slots, slot_sampler, uv, layer, dx, dy);
}
fn normal_slots_sample(uv: vec2<f32>, layer: u32) -> vec4<f32> {
@if(BINDLESS)
    return textureSample(bindless_textures_2d_array[material_indices_ext[material_slot].normal], bindless_samplers_filtering[material_indices_ext[material_slot].sampler_], uv, layer);
@if(!BINDLESS)
    return textureSample(normal_slots, slot_sampler, uv, layer);
}
fn rough_slots_grad(uv: vec2<f32>, layer: u32, dx: vec2<f32>, dy: vec2<f32>) -> vec4<f32> {
@if(BINDLESS)
    return textureSampleGrad(bindless_textures_2d_array[material_indices_ext[material_slot].rough], bindless_samplers_filtering[material_indices_ext[material_slot].sampler_], uv, layer, dx, dy);
@if(!BINDLESS)
    return textureSampleGrad(rough_slots, slot_sampler, uv, layer, dx, dy);
}
fn rough_slots_sample(uv: vec2<f32>, layer: u32) -> vec4<f32> {
@if(BINDLESS)
    return textureSample(bindless_textures_2d_array[material_indices_ext[material_slot].rough], bindless_samplers_filtering[material_indices_ext[material_slot].sampler_], uv, layer);
@if(!BINDLESS)
    return textureSample(rough_slots, slot_sampler, uv, layer);
}


fn hash(x: i32, y: i32, seed: u32) -> f32 {
    var h = (bitcast<u32>(x) * 0x8da6b343u) ^ (bitcast<u32>(y) * 0xd8163841u) ^ (seed * 0xcb1ab31fu);
    h = (h ^ (h >> 15u)) * 0x2c1b3c6du;
    h = (h ^ (h >> 12u)) * 0x297a2d39u;
    return f32((h ^ (h >> 15u)) >> 8u) / 16777216.0;
}

// Smooth noise from the lattice texture: one filtered read.
fn noise(p: vec2<f32>, size: vec2<f32>, seed: u32) -> f32 {
    let q = p / size;
    let start = seed * 0x9e3779b1u;
    let offset = vec2<i32>(i32(start >> 24u), i32((start >> 16u) & 255u));
    let i = (vec2<i32>(floor(q)) + offset) & vec2<i32>(255);
    let f = q - floor(q);
    let t = f * f * (3.0 - 2.0 * f);
    let at = (vec2<f32>(i) + t + 0.5) / 256.0;
    return noise_map_level(at, 0.0).r;
}

fn linear(v: vec3<f32>) -> vec3<f32> {
    return select(pow((v + 0.055) / 1.055, vec3(2.4)), v / 12.92, v <= vec3(0.04045));
}

// x: how far inside the run, y: position within the repeat.
fn run(t: f32, period: f32, on: f32) -> vec2<f32> {
    if period <= 0.0 {
        return vec2(1e9, t);
    }
    let local = t - floor(t / period) * period;
    var inside = -min(local - on, period - local);
    if local < on {
        inside = min(local, on - local);
    }
    return vec2(inside, local);
}

fn edge(a: vec2<f32>, b: vec2<f32>, p: vec2<f32>, turn: f32) -> f32 {
    let d = b - a;
    return turn * (d.x * (p.y - a.y) - d.y * (p.x - a.x)) / max(length(d), 1e-6);
}

fn cover(i: u32, p: vec2<f32>, aa: f32) -> f32 {
    let r = road_marks_at(i32(i)).rect;
    let again = road_marks_at(i32(i)).repeats;
    let kind = road_marks_at(i32(i)).look.x;
    var inside: f32;
    if kind > 1.5 {
        let a = r.xy;
        let b = r.zw;
        let c = again.xy;
        let turn = sign((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x));
        inside = min(min(edge(a, b, p, turn), edge(b, c, p, turn)), edge(c, a, p, turn));
    } else {
        let bounds = min(min(p.x - r.x, r.y - p.x), min(p.y - r.z, r.w - p.y));
        if bounds < -aa {
            return 0.0;
        }
        let along = run(p.y - select(r.z, 0.0, again.x > 0.0), again.x, again.y);
        var shifted = p.x - r.x;
        if again.z > 0.0 {
            shifted = p.x + road_marks_at(i32(i)).more.y * p.y - r.x;
        }
        let across = run(shifted, again.z, again.w);
        // A repeat finer than a pixel shows as its average.
        var share = 1.0;
        var fine = 0.0;
        if again.x > 0.0 {
            share *= again.y / again.x;
            fine = max(fine, aa / again.x);
        }
        if again.z > 0.0 {
            share *= again.w / again.z;
            fine = max(fine, aa / again.z);
        }
        if kind > 0.5 {
            if again.x > 0.0 || again.z > 0.0 {
                share *= 0.785;
            }
            let w = select(r.y - r.x, again.w, again.z > 0.0);
            let h = select(r.w - r.z, again.y, again.x > 0.0);
            let n = length(vec2(across.y / max(w, 1e-6), along.y / max(h, 1e-6)) * 2.0 - 1.0);
            inside = min(bounds, (1.0 - n) * min(w, h) / 2.0);
        } else {
            inside = min(bounds, min(along.x, across.x));
        }
        let sharp = clamp(inside / max(aa, 1e-4) + 0.5, 0.0, 1.0);
        let whole = clamp(bounds / max(aa, 1e-4) + 0.5, 0.0, 1.0);
        return mix(sharp, share * whole, clamp(fine * 3.0 - 0.7, 0.0, 1.0));
    }
    return clamp(inside / max(aa, 1e-4) + 0.5, 0.0, 1.0);
}

fn crack(p: vec2<f32>) -> f32 {
    let age = road_shape().y;
    if road_state().y > 0.5 || road_shape().z >= 0.5 || age <= 0.0 {
        return 0.0;
    }
    let field = noise(p, vec2(1.1), road_seed() ^ 53u) + 0.18 * noise(p, vec2(0.2), road_seed() ^ 9u);
    let there = noise(p, vec2(3.0), road_seed() ^ 89u) > 0.95 - 0.4 * age;
    return select(0.0, 1.0, there && abs(field - 0.59) < 0.0045);
}

// 1 on a track's middle, falling to 0 at its edge and below beyond.
fn track_profile(i: u32, x: f32) -> f32 {
    let band = road_tracks_at(i32(i)).band;
    return 1.0 - pow((x - band.x) / band.y, 2.0);
}

// Meters from p to a wear path's segment.
fn path_distance(i: u32, p: vec2<f32>) -> f32 {
    let ends = road_paths_at(i32(i)).ends;
    let d = ends.zw - ends.xy;
    let q = p - ends.xy;
    let long = dot(d, d);
    var t = 0.0;
    if long > 0.0 {
        t = clamp(dot(q, d) / long, 0.0, 1.0);
    }
    return length(q - d * t);
}

// Whether p is near enough a wear path's box to feel it.
fn path_near(i: u32, p: vec2<f32>) -> bool {
    let ends = road_paths_at(i32(i)).ends;
    let reach = road_paths_at(i32(i)).band.x * 1.06;
    return all(p > min(ends.xy, ends.zw) - reach) && all(p < max(ends.xy, ends.zw) + reach);
}

// 1 on a wear path's middle, falling to 0 at its edge and below beyond.
fn path_profile(i: u32, d: f32) -> f32 {
    return 1.0 - pow(d / road_paths_at(i32(i)).band.x, 2.0);
}

// Where worn paint really lies: age leaves no edge straight.
fn ragged(p: vec2<f32>) -> vec2<f32> {
    let amount = max(road_state().x, road_shape().y);
    let x = (noise(p, vec2(0.035), road_seed() ^ 61u) - 0.5) * 0.06
        + (noise(p, vec2(0.25), road_seed() ^ 61u ^ 1u) - 0.5) * 0.07;
    let y = (noise(p, vec2(0.035), road_seed() ^ 69u) - 0.5) * 0.06
        + (noise(p, vec2(0.25), road_seed() ^ 69u ^ 1u) - 0.5) * 0.07;
    return p + amount * vec2(x, y);
}

// Whether paint here could belong to a layer, allowing for ragged edges.
fn reaches(i: u32, p: vec2<f32>, margin: f32) -> bool {
    let r = road_marks_at(i32(i)).rect;
    var low = r.xz;
    var high = r.yw;
    if road_marks_at(i32(i)).look.x > 1.5 {
        let c = road_marks_at(i32(i)).repeats.xy;
        low = min(min(r.xy, r.zw), c);
        high = max(max(r.xy, r.zw), c);
    }
    return all(p > low - margin) && all(p < high + margin);
}

@fragment
fn fragment(
    vertex_output: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
@if(BINDLESS)
    material_slot = mesh[vertex_output.instance_index].material_and_lightmap_bind_group_slot & 0xffffu;
    var pbr_input = pbr_input_from_standard_material(vertex_output, is_front);
    let p = vertex_output.uv;
    // Meters a pixel covers, and how much fine detail still resolves.
    let aa = max(length(fwidth(p)) * 0.7, 0.002);
    let dp1 = dpdx(vertex_output.world_position.xyz);
    let dp2 = dpdy(vertex_output.world_position.xyz);
    let duv1 = dpdx(p);
    let duv2 = dpdy(p);

    // Only the surface's own material is read everywhere; a layer's material is
    // read where that layer lies.
    let uv = p / road_tiles().x;
    var color = base_slots_sample(uv, 0).rgb;
    var normal = normal_slots_sample(uv, 0).xyz * 2.0 - 1.0;
    let first = rough_slots_sample(uv, 0).gb;
    var rough = first.x;
    var metal = first.y;

    let width = road_shape().x;
    let age = road_shape().y;
    let grain = road_shape().z;
    // Grain smaller than a pixel only costs time.
    var speck = 0.5;
    if aa < 0.1 {
        speck = noise(p, vec2(0.1), road_seed());
    }
    let patched = noise(p, vec2(0.9), road_seed() ^ 17u);
    var shade = 1.0 + grain * ((speck - 0.5) * 0.45 + (patched - 0.5) * 0.35);
    var dust = 0.0;
    if age > 0.0 {
        let blotch = noise(p, vec2(2.6), road_seed() ^ 31u) * 0.7 + noise(p, vec2(0.5), road_seed() ^ 5u) * 0.3;
        let dirt = clamp((blotch - 0.45) * 2.5, 0.0, 1.0) * age;
        shade *= (1.0 - 0.22 * dirt) * (1.0 + age * (speck - 0.5) * 0.18);
        if road_state().y > 0.5 {
            let streak = noise(p, vec2(0.22, 3.0), road_seed() ^ 71u) * noise(p, vec2(1.3, 6.0), road_seed() ^ 3u);
            shade *= 1.0 - 0.3 * clamp((streak - 0.28) * 3.0, 0.0, 1.0) * age;
        }
    }
    var height = (speck - 0.5) * (0.004 * age + 0.006 * grain) + (patched - 0.5) * 0.02 * grain;
    for (var i = 0u; i < u32(road_state().z); i += 1u) {
        let band = road_tracks_at(i32(i)).band;
        let look = road_tracks_at(i32(i)).look;
        let off = p.x - band.x;
        // A rut reaches at most 1.05 of the track's half width.
        if abs(off) > band.y * 1.06 {
            continue;
        }
        let whole = max(1.0 - pow(off / band.y, 2.0), 0.0);
        height -= look.x * age * whole;
        var w = whole;
        if w > 0.0 && look.w > 0.0 {
            let blot = clamp((noise(p, vec2(0.4, 2.5), road_seed() ^ 41u) - 0.35) * 2.0, 0.0, 1.0);
            w *= 1.0 - look.w * (1.0 - blot);
        }
        shade *= 1.0 - age * band.z * w;
        rough -= age * band.w * w;
        if look.y > 0.0 {
            let r = min(abs(off) / (band.y * (0.75 + 0.3 * patched)), 1.0);
            shade *= 1.0 - look.y * 0.35 * (1.0 - r * r);
            height -= look.y * 0.05 * pow(1.0 - r * r, 2.0);
        }
    }
    // Paths wear as a union: where they overlap, the most of each.
    var path_grime = 0.0;
    var path_polish = 0.0;
    var path_sink = 0.0;
    var path_rut = 0.0;
    var path_dip = 0.0;
    for (var i = 0u; i < u32(road_shape().w); i += 1u) {
        if !path_near(i, p) {
            continue;
        }
        let band = road_paths_at(i32(i)).band;
        let look = road_paths_at(i32(i)).look;
        let d = path_distance(i, p);
        // A rut reaches at most 1.05 of the path's half width.
        if d > band.x * 1.06 {
            continue;
        }
        let whole = max(path_profile(i, d), 0.0);
        path_sink = max(path_sink, band.w * whole);
        var w = whole;
        if w > 0.0 && look.z > 0.0 {
            let blot = clamp((noise(p, vec2(0.4, 2.5), road_seed() ^ 41u) - 0.35) * 2.0, 0.0, 1.0);
            w *= 1.0 - look.z * (1.0 - blot);
        }
        path_grime = max(path_grime, band.y * w);
        path_polish = max(path_polish, band.z * w);
        let r = min(d / (band.x * (0.75 + 0.3 * patched)), 1.0);
        path_rut = max(path_rut, look.x * (1.0 - r * r));
        path_dip = max(path_dip, look.x * pow(1.0 - r * r, 2.0));
    }
    // Unlike tracks, paths do not grow with age: their owner scales them.
    shade *= (1.0 - path_grime) * (1.0 - path_rut * 0.35);
    rough -= path_polish;
    height -= path_sink + path_dip * 0.05;
    // Worked out once, and only where something needs it.
    var rough_p = p;
    if aa < 0.08 && max(road_state().x, age) > 0.0 {
        rough_p = ragged(p);
    }
    if width > 0.0 && age > 0.0 {
        let r = rough_p;
        let cell = hash(i32(floor(r.x / 1.6)), i32(floor(r.y / 3.0)), road_seed() ^ 101u);
        let reach = age * (0.1 + 0.5 * noise(p, vec2(0.15, 0.7), road_seed() ^ 67u));
        if abs(p.x) > width / 2.0 - reach {
            shade *= 1.0 - 0.3 * age * (0.5 + speck);
        }
        if grain < 0.5 && cell > 1.0 - 0.07 * age {
            shade *= 0.78;
            rough -= 0.12;
        }
        let near = clamp((abs(p.x) - (width / 2.0 - 0.7)) / 0.7, 0.0, 1.0);
        dust = near * age * (0.4 + 0.6 * patched);
    }
    color *= pow(max(shade, 0.0), 2.2);

    let fade = max(road_state().x, age);
    var worn = 1.0;
    var weighed = false;
    for (var i = 0u; i < u32(road_state().w); i += 1u) {
        if !reaches(i, p, aa + 0.08) {
            continue;
        }
        var at = p;
        if road_marks_at(i32(i)).more.z > 0.5 {
            at = rough_p;
        }
        var c = cover(i, at, aa);
        if c <= 0.0 {
            continue;
        }
        let look = road_marks_at(i32(i)).look;
        let more = road_marks_at(i32(i)).more;
        let paint = road_marks_at(i32(i)).color;
        if more.z > 0.5 {
            if !weighed {
                weighed = true;
                let flake = noise(p, vec2(0.06), road_seed() ^ 13u) * 0.45
                    + noise(p, vec2(0.45), road_seed() ^ 23u) * 0.55;
                var tyres = 0.0;
                for (var k = 0u; k < u32(road_state().z); k += 1u) {
                    tyres = max(tyres, track_profile(k, p.x) * road_tracks_at(i32(k)).look.z);
                }
                for (var k = 0u; k < u32(road_shape().w); k += 1u) {
                    if path_near(k, p) {
                        tyres = max(tyres, path_profile(k, path_distance(k, p)) * road_paths_at(i32(k)).look.y);
                    }
                }
                let gone = clamp((flake - (0.82 - fade * 0.42 - tyres * fade * 0.1)) * 7.0, 0.0, 1.0);
                worn = (1.0 - gone * clamp(fade * 2.5, 0.0, 1.0)) * (1.0 - 0.3 * fade * speck);
            }
            c *= worn;
        }
        if look.w >= 0.0 {
            let slot = i32(look.w);
            let tile = road_tiles_at(i32(slot));
            let at_uv = p / tile;
            let dx = duv1 / tile;
            let dy = duv2 / tile;
            let there = rough_slots_grad(at_uv, u32(slot), dx, dy).gb;
            color = mix(color, base_slots_grad(at_uv, u32(slot), dx, dy).rgb, c);
            normal = mix(normal, normal_slots_grad(at_uv, u32(slot), dx, dy).xyz * 2.0 - 1.0, c);
            rough = mix(rough, there.x, c);
            metal = mix(metal, there.y, c);
        }
        height += look.y * c;
        let a = c * paint.a;
        color = mix(color, linear(paint.rgb), a);
        if look.z >= 0.0 {
            rough = mix(rough, look.z, c);
        }
        metal = mix(metal, more.x, a);
    }
    // Hairline cracks vanish a few meters out.
    if aa < 0.04 && crack(p) > 0.0 {
        color *= 0.45;
        rough = 1.0;
        height -= 0.008;
    }
    if dust > 0.0 {
        color = mix(color, linear(vec3(128.0, 112.0, 90.0) / 255.0), dust * 0.5);
        rough += 0.2 * dust;
    }
    rough = clamp(rough, 0.25, 1.0);

    pbr_input.material.base_color = vec4(color, 1.0);
    pbr_input.material.perceptual_roughness = rough;
    pbr_input.material.metallic = metal;
    // The surface's own frame from the UVs, so meshes need no tangents.
    let across = dp1 * duv2.y - dp2 * duv1.y;
    let down = dp2 * duv1.x - dp1 * duv2.x;
    let flip = sign(duv1.x * duv2.y - duv2.x * duv1.y);
    let up = pbr_input.N;
    let tangent = normalize(across * flip - up * dot(up, across * flip));
    let bitangent = normalize(-down * flip + up * dot(up, down * flip));
    pbr_input.N = normalize(tangent * normal.x + bitangent * normal.y + up * normal.z);
    // Tilt by the relief's slope across the screen. Fine relief only aliases
    // once a pixel is wider than it.
    let near = clamp(1.5 - aa * 12.0, 0.0, 1.0);
    let r1 = cross(dp2, up);
    let r2 = cross(up, dp1);
    let det = dot(dp1, r1);
    let gradient = (dpdx(height) * r1 + dpdy(height) * r2) * sign(det);
    pbr_input.N = normalize(abs(det) * pbr_input.N - gradient * near);

@if(PREPASS_PIPELINE)
    {
        return deferred_output(vertex_output, pbr_input);
    }
@if(!PREPASS_PIPELINE)
    {
        var out: FragmentOutput;
        if (pbr_input.material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) == 0u {
            out.color = apply_pbr_lighting(pbr_input);
        } else {
            out.color = pbr_input.material.base_color;
        }
        out.color = main_pass_post_lighting_processing(pbr_input, out.color);
        if road_feather().y > road_feather().x {
            let near = clamp((road_feather().y - abs(p.x)) / (road_feather().y - road_feather().x), 0.0, 1.0);
            let grains = noise(p, vec2(0.09), road_seed() ^ 111u) * 0.5 + noise(p, vec2(0.4), road_seed() ^ 131u) * 0.5;
            out.color.a = clamp((near - (grains * 0.8 + 0.1)) * 5.0 + 0.5, 0.0, 1.0);
        }
        out.color.a *= 1.0 - road_clear();
        return out;
    }
}
