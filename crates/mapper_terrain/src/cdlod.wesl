// A terrain from its height texture with continuous levels of detail
// (Strugar 2010). Each patch is the same grid of cells; its transform's
// translation is its corner and its X scale one cell's size. A vertex reads
// its height from the texture and, near the end of its level's reach
// from the camera, slides onto the grid twice as coarse, so the patch matches
// the coarser one beside it.
import bevy_pbr::render::{
    mesh_functions,
    view_transformations::position_world_to_clip,
    forward_io::{Vertex, VertexOutput, FragmentOutput},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    pbr_types::STANDARD_MATERIAL_FLAGS_UNLIT_BIT,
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

fn normal(at: vec2<f32>) -> vec3<f32> {
    let s = lod.spacing;
    let dx = height(at + vec2(s, 0.0)) - height(at - vec2(s, 0.0));
    let dz = height(at + vec2(0.0, s)) - height(at - vec2(0.0, s));
    return normalize(vec3(-dx, 2.0 * s, -dz));
}

// Where a grid vertex lands: lifted, and morphed by its distance.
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
    out.world_normal = normal(w.xz);
@if(VERTEX_UVS_A)
    out.uv = (w.xz - lod.origin) / lod.uv_meters;
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = v.instance_index;
    return out;
}

@fragment
fn fragment(
    vertex_output: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    let at = vertex_output.world_position.xz;
    // An open cell, a tunnel's mouth, is not drawn.
    if texel(vec2<i32>(floor((at - lod.origin) / lod.spacing))).y > 0.5 {
        discard;
    }
    var input = vertex_output;
    input.world_normal = normal(at);
    var pbr_input = pbr_input_from_standard_material(input, is_front);
    pbr_input.N = input.world_normal;

    var out: FragmentOutput;
    if (pbr_input.material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) == 0u {
        out.color = apply_pbr_lighting(pbr_input);
    } else {
        out.color = pbr_input.material.base_color;
    }
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
