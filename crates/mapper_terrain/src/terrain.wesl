// Splat-map terrain: tiled layer textures blended by per-sample weight maps,
// lit by Bevy's standard PBR. `uv_meters` turns the mesh's UVs into meters.
import bevy_pbr::render::{
    forward_io::{FragmentOutput, VertexOutput},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{
        apply_pbr_lighting,
        calculate_tbn_mikktspace,
        main_pass_post_lighting_processing,
    },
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

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> splat: Splat;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var base_layers: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var layer_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var normal_layers: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var rough_layers: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var weight_maps: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var weight_sampler: sampler;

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
    let amount = splat.variation.x;
    if amount <= 0.0 {
        return color;
    }
    let q = p.xz / splat.variation.y;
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
    return textureSampleGrad(normal_layers, layer_sampler, uv, layer, dx, dy).xyz * 2.0 - 1.0;
}

fn triplanar(layer: u32, p: vec3<f32>, n: vec3<f32>, b: vec3<f32>, dpx: vec3<f32>, dpy: vec3<f32>) -> Read {
    let tile = splat.tiles[layer].x;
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
        out.color += textureSampleGrad(base_layers, layer_sampler, uv, layer, qx.zy, qy.zy).rgb * b.x;
        out.rough += textureSampleGrad(rough_layers, layer_sampler, uv, layer, qx.zy, qy.zy).gb * b.x;
        joined += w * b.x;
    }
    if b.y > 0.0 {
        let uv = q.xz;
        let t = tangent_normal(layer, uv, qx.xz, qy.xz);
        let w = vec3(t.xy + n.xz, abs(t.z) * n.y).xzy;
        out.color += textureSampleGrad(base_layers, layer_sampler, uv, layer, qx.xz, qy.xz).rgb * b.y;
        out.rough += textureSampleGrad(rough_layers, layer_sampler, uv, layer, qx.xz, qy.xz).gb * b.y;
        joined += w * b.y;
    }
    if b.z > 0.0 {
        let uv = q.xy;
        let t = tangent_normal(layer, uv, qx.xy, qy.xy);
        let w = vec3(t.xy + n.xy, abs(t.z) * n.z);
        out.color += textureSampleGrad(base_layers, layer_sampler, uv, layer, qx.xy, qy.xy).rgb * b.z;
        out.rough += textureSampleGrad(rough_layers, layer_sampler, uv, layer, qx.xy, qy.xy).gb * b.z;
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
    var pbr_input = pbr_input_from_standard_material(vertex_output, is_front);

    let meters = vertex_output.uv * splat.uv_meters;
    // One weight texel sits on each height sample.
    let at = (meters / splat.spacing + 0.5) / splat.grid;
    let first = textureSample(weight_maps, weight_sampler, at, 0);
    let second = textureSample(weight_maps, weight_sampler, at, 1);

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
        for (var layer = 0u; layer < splat.count; layer += 1u) {
            var weight = 1.0;
            if layer > 4u {
                weight = second[layer - 5u];
            } else if layer > 0u {
                weight = first[layer - 1u];
            }
            let tile = splat.tiles[layer].x;
            let uv = meters / tile;
            let dx = mx / tile;
            let dy = my / tile;
            color = mix(color, textureSampleGrad(base_layers, layer_sampler, uv, layer, dx, dy).rgb, weight);
            normal = mix(normal, tangent_normal(layer, uv, dx, dy), weight);
            rough = mix(rough, textureSampleGrad(rough_layers, layer_sampler, uv, layer, dx, dy).gb, weight);
        }
        let tbn = calculate_tbn_mikktspace(vertex_output.world_normal, vertex_output.world_tangent);
        normal = tbn * normal;
    } else {
        for (var layer = 0u; layer < splat.count; layer += 1u) {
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

    var out: FragmentOutput;
    if (pbr_input.material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) == 0u {
        out.color = apply_pbr_lighting(pbr_input);
    } else {
        out.color = pbr_input.material.base_color;
    }
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
