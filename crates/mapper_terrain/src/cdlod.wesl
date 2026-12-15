// A terrain from its height texture with continuous levels of detail
// (Strugar 2010). Each patch is the same grid of cells; its transform in the
// terrain's frame has its corner as translation and one cell's size as X
// scale. A vertex reads its height from the texture and, near the end of its
// level's reach from the camera, slides onto the grid twice as coarse, so the
// patch matches the coarser one beside it. Work is done in the terrain's
// frame and moved to the world at the end. With a splat map (`count` above
// 0) its layers are blended as `terrain.wesl` does; otherwise the standard
// material lights it.
import bevy_pbr::render::{
    mesh_functions,
    view_transformations::position_world_to_clip,
    forward_io::{Vertex, VertexOutput, FragmentOutput},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{
        apply_pbr_lighting,
        calculate_tbn_mikktspace,
        main_pass_post_lighting_processing,
    },
    pbr_types::STANDARD_MATERIAL_FLAGS_UNLIT_BIT,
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

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> lod: Lod;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var heights: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var<uniform> splat: Splat;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var base_layers: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var layer_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var normal_layers: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var rough_layers: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(107) var weight_maps: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(108) var weight_sampler: sampler;

fn texel(i: vec2<i32>) -> vec2<f32> {
    let last = vec2<i32>(textureDimensions(heights)) - 1;
    return textureLoad(heights, clamp(i, vec2(0), last), 0).xy;
}

// Between the samples as the editor reads them, clamped to the edge.
fn height(at: vec2<f32>) -> f32 {
    let last = vec2<f32>(textureDimensions(heights)) - 1.0;
    let g = clamp((at - lod.origin) / lod.spacing, vec2(0.0), last);
    let i = vec2<i32>(floor(g));
    let f = g - floor(g);
    let a = mix(texel(i).x, texel(i + vec2(1, 0)).x, f.x);
    let b = mix(texel(i + vec2(0, 1)).x, texel(i + vec2(1, 1)).x, f.x);
    return mix(a, b, f.y);
}

// The rise over two spacings along X and Z, in the terrain's frame.
fn slope(at: vec2<f32>) -> vec2<f32> {
    let s = lod.spacing;
    return vec2(
        height(at + vec2(s, 0.0)) - height(at - vec2(s, 0.0)),
        height(at + vec2(0.0, s)) - height(at - vec2(0.0, s)),
    );
}

// The world normal: the frame's inverse transpose turns it.
fn normal(at: vec2<f32>) -> vec3<f32> {
    let d = slope(at);
    let local = vec3(-d.x, 2.0 * lod.spacing, -d.y);
    return normalize((transpose(lod.terrain_from_world) * vec4(local, 0.0)).xyz);
}

fn tangent(at: vec2<f32>) -> vec4<f32> {
    let local = vec3(2.0 * lod.spacing, slope(at).x, 0.0);
    return vec4(normalize((lod.world_from_terrain * vec4(local, 0.0)).xyz), 1.0);
}

// Where a grid vertex lands in the terrain's frame: lifted, and morphed by
// its distance.
fn place(grid: vec2<f32>, instance: u32) -> vec3<f32> {
    let part = lod.terrain_from_world * mesh_functions::get_world_from_local(instance);
    let corner = part[3].xz;
    let cell = length(part[0].xyz);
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
    let local = place(v.position.xz, v.instance_index);
    let w = (lod.world_from_terrain * vec4(local, 1.0)).xyz;
    out.world_position = vec4(w, 1.0);
    out.position = position_world_to_clip(w);
    out.world_normal = normal(local.xz);
@if(VERTEX_UVS_A)
    out.uv = (local.xz - lod.origin) / lod.uv_meters;
@if(VERTEX_TANGENTS)
    out.world_tangent = tangent(local.xz);
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = v.instance_index;
    return out;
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
    let at = (lod.terrain_from_world * vertex_output.world_position).xz;
    // An open cell, a tunnel's mouth, is not drawn.
    if texel(vec2<i32>(floor((at - lod.origin) / lod.spacing))).y > 0.5 {
        discard;
    }
    var input = vertex_output;
    input.world_normal = normal(at);
@if(VERTEX_TANGENTS)
    input.world_tangent = tangent(at);
    var pbr_input = pbr_input_from_standard_material(input, is_front);

    if splat.count > 0u {
        let meters = (at - lod.origin) * splat.uv_meters;
        // One weight texel sits on each height sample of the base grid.
        let w = (meters / splat.spacing + 0.5) / splat.grid;
        let first = textureSample(weight_maps, weight_sampler, w, 0);
        let second = textureSample(weight_maps, weight_sampler, w, 1);
        let n = normalize(input.world_normal);
        let b = axes(n);
        let p = vertex_output.world_position.xyz;
        let dpx = dpdx(p);
        let dpy = dpdy(p);
        var color = vec3(0.0);
        var bump = vec3(0.0);
        var rough = vec2(0.0);
        let mx = dpdx(meters);
        let my = dpdy(meters);
        let flat_ground = b.y > 0.98;
        let tbn = calculate_tbn_mikktspace(input.world_normal, tangent(at));
        for (var layer = 0u; layer < splat.count; layer += 1u) {
            var weight = 1.0;
            if layer > 4u {
                weight = second[layer - 5u];
            } else if layer > 0u {
                weight = first[layer - 1u];
            }
            if flat_ground {
                let tile = splat.tiles[layer].x;
                let uv = meters / tile;
                let dx = mx / tile;
                let dy = my / tile;
                color = mix(color, textureSampleGrad(base_layers, layer_sampler, uv, layer, dx, dy).rgb, weight);
                bump = mix(bump, tbn * tangent_normal(layer, uv, dx, dy), weight);
                rough = mix(rough, textureSampleGrad(rough_layers, layer_sampler, uv, layer, dx, dy).gb, weight);
            } else if weight > 0.0 {
                let read = triplanar(layer, p, n, b, dpx, dpy);
                color = mix(color, read.color, weight);
                bump = mix(bump, read.normal, weight);
                rough = mix(rough, read.rough, weight);
            }
        }
        color = vary(color, p);
        pbr_input.material.base_color = vec4(color, 1.0);
        pbr_input.material.perceptual_roughness = rough.x;
        pbr_input.material.metallic = rough.y;
        pbr_input.N = normalize(bump);
    }

    var out: FragmentOutput;
    if (pbr_input.material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) == 0u {
        out.color = apply_pbr_lighting(pbr_input);
    } else {
        out.color = pbr_input.material.base_color;
    }
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
