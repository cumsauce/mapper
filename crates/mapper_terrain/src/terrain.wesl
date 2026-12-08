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
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> splat: Splat;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var base_layers: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var layer_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var normal_layers: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var rough_layers: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var weight_maps: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var weight_sampler: sampler;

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

    var color = vec3(0.0);
    var normal = vec3(0.0);
    var rough = vec2(0.0);
    for (var layer = 0u; layer < splat.count; layer += 1u) {
        var weight = 1.0;
        if layer > 4u {
            weight = second[layer - 5u];
        } else if layer > 0u {
            weight = first[layer - 1u];
        }
        let uv = meters / splat.tiles[layer].x;
        color = mix(color, textureSample(base_layers, layer_sampler, uv, layer).rgb, weight);
        normal = mix(
            normal,
            textureSample(normal_layers, layer_sampler, uv, layer).xyz * 2.0 - 1.0,
            weight,
        );
        rough = mix(rough, textureSample(rough_layers, layer_sampler, uv, layer).gb, weight);
    }

    pbr_input.material.base_color = vec4(color, 1.0);
    pbr_input.material.perceptual_roughness = rough.x;
    pbr_input.material.metallic = rough.y;
    let tbn = calculate_tbn_mikktspace(vertex_output.world_normal, vertex_output.world_tangent);
    pbr_input.N = normalize(tbn * normal);

    var out: FragmentOutput;
    if (pbr_input.material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) == 0u {
        out.color = apply_pbr_lighting(pbr_input);
    } else {
        out.color = pbr_input.material.base_color;
    }
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
