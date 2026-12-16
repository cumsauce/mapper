// Splat-map terrain: tiled layer textures blended by per-sample weight maps,
// lit by Bevy's standard PBR. `uv_meters` turns the mesh's UVs into meters.
import bevy_render::bindless::{bindless_samplers_filtering, bindless_textures_2d, bindless_textures_2d_array};
import bevy_pbr::render::mesh_bindings::mesh;
import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::calculate_tbn_mikktspace,
};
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

struct Splat {
    grid: vec2<f32>,
    spacing: f32,
    count: u32,
    tiles: array<vec4<f32>, 9>,
    uv_meters: vec2<f32>,
    variation: vec4<f32>,
}

// Material bindings, bindless or not: every read of the material's data and textures goes
// through these functions. Keep the bindings and the `*Indices` struct in step with the
// material's `#[bindless]`, `#[data]` and `#[texture]` attributes in Rust.

struct SplatIndices {
    material: u32,
    base: u32,
    sampler_: u32,
    normal: u32,
    rough: u32,
    weights: u32,
}
@if(BINDLESS) {
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<storage> material_indices_ext: array<SplatIndices>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var<storage> material_data: array<Splat>;
}
@else {
@group(constants::MATERIAL_BIND_GROUP) @binding(50) var<uniform> material_data_u: Splat;
@group(constants::MATERIAL_BIND_GROUP) @binding(51) var base_layers: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(52) var layer_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(53) var normal_layers: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(54) var rough_layers: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(55) var weight_maps: texture_2d_array<f32>;
}
@if(BINDLESS)
var<private> material_slot: u32;

fn material_now() -> u32 {
@if(BINDLESS)
    return material_indices_ext[material_slot].material;
@if(!BINDLESS)
    return 0u;
}
fn splat_count() -> u32 {
@if(BINDLESS)
    return material_data[material_now()].count;
@if(!BINDLESS)
    return material_data_u.count;
}
fn splat_grid() -> vec2<f32> {
@if(BINDLESS)
    return material_data[material_now()].grid;
@if(!BINDLESS)
    return material_data_u.grid;
}
fn splat_spacing() -> f32 {
@if(BINDLESS)
    return material_data[material_now()].spacing;
@if(!BINDLESS)
    return material_data_u.spacing;
}
fn splat_tiles_at(i: i32) -> vec4<f32> {
@if(BINDLESS)
    return material_data[material_now()].tiles[i];
@if(!BINDLESS)
    return material_data_u.tiles[i];
}
fn splat_uv_meters() -> vec2<f32> {
@if(BINDLESS)
    return material_data[material_now()].uv_meters;
@if(!BINDLESS)
    return material_data_u.uv_meters;
}
fn splat_variation() -> vec4<f32> {
@if(BINDLESS)
    return material_data[material_now()].variation;
@if(!BINDLESS)
    return material_data_u.variation;
}
fn base_layers_grad(uv: vec2<f32>, layer: u32, dx: vec2<f32>, dy: vec2<f32>) -> vec4<f32> {
@if(BINDLESS)
    return textureSampleGrad(bindless_textures_2d_array[material_indices_ext[material_slot].base], bindless_samplers_filtering[material_indices_ext[material_slot].sampler_], uv, layer, dx, dy);
@if(!BINDLESS)
    return textureSampleGrad(base_layers, layer_sampler, uv, layer, dx, dy);
}
fn normal_layers_grad(uv: vec2<f32>, layer: u32, dx: vec2<f32>, dy: vec2<f32>) -> vec4<f32> {
@if(BINDLESS)
    return textureSampleGrad(bindless_textures_2d_array[material_indices_ext[material_slot].normal], bindless_samplers_filtering[material_indices_ext[material_slot].sampler_], uv, layer, dx, dy);
@if(!BINDLESS)
    return textureSampleGrad(normal_layers, layer_sampler, uv, layer, dx, dy);
}
fn rough_layers_grad(uv: vec2<f32>, layer: u32, dx: vec2<f32>, dy: vec2<f32>) -> vec4<f32> {
@if(BINDLESS)
    return textureSampleGrad(bindless_textures_2d_array[material_indices_ext[material_slot].rough], bindless_samplers_filtering[material_indices_ext[material_slot].sampler_], uv, layer, dx, dy);
@if(!BINDLESS)
    return textureSampleGrad(rough_layers, layer_sampler, uv, layer, dx, dy);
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


// Broad color drift (`TerrainVariation`): world-space value noise at the
// variation's scale and a third and a ninth of it brightens or darkens each
// patch and warms it toward dry ground or cools it toward green.
fn vhash(i: vec2<f32>) -> f32 {
    var h = (bitcast<u32>(i32(i.x)) * 73856093u) ^ (bitcast<u32>(i32(i.y)) * 19349663u);
    h = (h ^ (h >> 13u)) * 1274126177u;
    h = h ^ (h >> 16u);
    return f32(h) / 4294967295.0;
}

fn vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    let a = vhash(i);
    let b = vhash(i + vec2(1.0, 0.0));
    let c = vhash(i + vec2(0.0, 1.0));
    let d = vhash(i + vec2(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

// -1 to 1, three octaves.
fn drift(p: vec2<f32>) -> f32 {
    let n = 0.55 * vnoise(p) + 0.3 * vnoise(p * 3.1 + 17.0) + 0.15 * vnoise(p * 9.3 + 41.0);
    return (n - 0.5) * 2.0;
}

fn vary(color: vec3<f32>, p: vec3<f32>) -> vec3<f32> {
    let amount = splat_variation().x;
    if amount <= 0.0 {
        return color;
    }
    let q = p.xz / splat_variation().y;
    let light = drift(q);
    let warm = drift(q * 0.7 + vec2(113.0, -71.0));
    let dry = vec3(1.12, 1.0, 0.8);
    let green = vec3(0.92, 1.05, 0.94);
    let tint = mix(vec3(1.0), select(green, dry, warm > 0.0), min(abs(warm) * amount * 2.0, 1.0));
    return color * exp2(light * amount * 1.4) * tint;
}

// Steep ground: a planar map stretches down a cliff, so there each layer is
// read along the three world axes and blended by the normal (triplanar), with
// normals joined by the whiteout blend. Flat ground keeps the one planar read.
struct Read {
    color: vec3<f32>,
    normal: vec3<f32>,
    rough: vec2<f32>,
}

fn axes(n: vec3<f32>) -> vec3<f32> {
    var b = pow(abs(n), vec3(6.0));
    return b / (b.x + b.y + b.z);
}

fn tangent_normal(layer: u32, uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>) -> vec3<f32> {
    return normal_layers_grad(uv, layer, dx, dy).xyz * 2.0 - 1.0;
}

fn triplanar(layer: u32, p: vec3<f32>, n: vec3<f32>, b: vec3<f32>, dpx: vec3<f32>, dpy: vec3<f32>) -> Read {
    let tile = splat_tiles_at(i32(layer)).x;
    let q = p / tile;
    let qx = dpx / tile;
    let qy = dpy / tile;
    var out: Read;
    out.color = vec3(0.0);
    out.rough = vec2(0.0);
    var joined = vec3(0.0);
    if b.x > 0.0 {
        let uv = q.zy;
        let t = tangent_normal(layer, uv, qx.zy, qy.zy);
        let w = vec3(t.xy + n.zy, abs(t.z) * n.x).zyx;
        out.color += base_layers_grad(uv, layer, qx.zy, qy.zy).rgb * b.x;
        out.rough += rough_layers_grad(uv, layer, qx.zy, qy.zy).gb * b.x;
        joined += w * b.x;
    }
    if b.y > 0.0 {
        let uv = q.xz;
        let t = tangent_normal(layer, uv, qx.xz, qy.xz);
        let w = vec3(t.xy + n.xz, abs(t.z) * n.y).xzy;
        out.color += base_layers_grad(uv, layer, qx.xz, qy.xz).rgb * b.y;
        out.rough += rough_layers_grad(uv, layer, qx.xz, qy.xz).gb * b.y;
        joined += w * b.y;
    }
    if b.z > 0.0 {
        let uv = q.xy;
        let t = tangent_normal(layer, uv, qx.xy, qy.xy);
        let w = vec3(t.xy + n.xy, abs(t.z) * n.z);
        out.color += base_layers_grad(uv, layer, qx.xy, qy.xy).rgb * b.z;
        out.rough += rough_layers_grad(uv, layer, qx.xy, qy.xy).gb * b.z;
        joined += w * b.z;
    }
    out.normal = normalize(joined);
    return out;
}

@fragment
fn fragment(
    vertex_output: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
@if(BINDLESS)
    material_slot = mesh[vertex_output.instance_index].material_and_lightmap_bind_group_slot & 0xffffu;
    var pbr_input = pbr_input_from_standard_material(vertex_output, is_front);

    let meters = vertex_output.uv * splat_uv_meters();
    // One weight texel sits on each height sample.
    let at = (meters / splat_spacing() + 0.5) / splat_grid();
    let first = weight_maps_level(weight_uv(at), 0u, 0.0);
    let second = weight_maps_level(weight_uv(at), 1u, 0.0);

    let n = normalize(vertex_output.world_normal);
    let b = axes(n);
    let p = vertex_output.world_position.xyz;
    var color = vec3(0.0);
    var normal = vec3(0.0);
    var rough = vec2(0.0);
    let dpx = dpdx(p);
    let dpy = dpdy(p);
    // Meters per world meter along the mesh's UVs, for the planar reads.
    let mx = dpdx(meters);
    let my = dpdy(meters);
    if b.y > 0.98 {
        for (var layer = 0u; layer < splat_count(); layer += 1u) {
            var weight = 1.0;
            if layer > 4u {
                weight = second[layer - 5u];
            } else if layer > 0u {
                weight = first[layer - 1u];
            }
            let tile = splat_tiles_at(i32(layer)).x;
            let uv = meters / tile;
            let dx = mx / tile;
            let dy = my / tile;
            color = mix(color, base_layers_grad(uv, layer, dx, dy).rgb, weight);
            normal = mix(normal, tangent_normal(layer, uv, dx, dy), weight);
            rough = mix(rough, rough_layers_grad(uv, layer, dx, dy).gb, weight);
        }
        let tbn = calculate_tbn_mikktspace(vertex_output.world_normal, tangent(vertex_output));
        normal = tbn * normal;
    } else {
        for (var layer = 0u; layer < splat_count(); layer += 1u) {
            var weight = 1.0;
            if layer > 4u {
                weight = second[layer - 5u];
            } else if layer > 0u {
                weight = first[layer - 1u];
            }
            if weight > 0.0 {
                let read = triplanar(layer, p, n, b, dpx, dpy);
                color = mix(color, read.color, weight);
                normal = mix(normal, read.normal, weight);
                rough = mix(rough, read.rough, weight);
            }
        }
    }

    color = vary(color, p);
    pbr_input.material.base_color = vec4(color, 1.0);
    pbr_input.material.perceptual_roughness = rough.x;
    pbr_input.material.metallic = rough.y;
    pbr_input.N = normalize(normal);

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
        return out;
    }
}

// An exported terrain's mesh carries no tangents: its UVs run along world X and Z.
fn tangent(input: VertexOutput) -> vec4<f32> {
@if(VERTEX_TANGENTS)
    return input.world_tangent;
@if(!VERTEX_TANGENTS) {
    let n = normalize(input.world_normal);
    return vec4(normalize(vec3(1.0, 0.0, 0.0) - n * n.x), 1.0);
}
}

// The layer sampler repeats: hold weight reads half a texel inside the map so its edges do not
// wrap around to the far side.
fn weight_uv(uv: vec2<f32>) -> vec2<f32> {
    let half = 0.5 / vec2<f32>(weight_maps_dims());
    return clamp(uv, half, 1.0 - half);
}
