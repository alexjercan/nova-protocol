// Opaque planet facets. Vertex RGB is linear face paint. Alpha carries land
// roughness (< 0), water depth (0..1), sea ice (2), or lava depth (3..4).
import bevy_pbr::{
    render::pbr_fragment::pbr_input_from_standard_material,
    render::mesh_functions::get_world_from_local,
    render::mesh_view_bindings::globals,
};

@if(PREPASS_PIPELINE)
import bevy_pbr::{
    prepass::io::{VertexOutput, FragmentOutput},
    deferred::functions::deferred_output,
};
@else
import bevy_pbr::{
    render::forward_io::{VertexOutput, FragmentOutput},
    render::pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

// Frequency in cycles per unit direction, water normal strength, lava glow.
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> liquid: vec4<f32>;

fn hash(cell: vec3<i32>) -> f32 {
    var h = 2166136261u;
    h = (h ^ u32(cell.x + 65536)) * 16777619u;
    h = h ^ (h >> 13u);
    h = (h ^ u32(cell.y + 65536)) * 16777619u;
    h = h ^ (h >> 13u);
    h = (h ^ u32(cell.z + 65536)) * 16777619u;
    h = h ^ (h >> 13u);
    h = h * 2654435761u;
    h = h ^ (h >> 16u);
    return f32(h >> 8u) / 16777216.0;
}

fn value_noise(point: vec3<f32>) -> f32 {
    let base = floor(point);
    let cell = vec3<i32>(base);
    let f = point - base;
    let w = f * f * (3.0 - 2.0 * f);
    let x00 = mix(hash(cell), hash(cell + vec3<i32>(1, 0, 0)), w.x);
    let x10 = mix(hash(cell + vec3<i32>(0, 1, 0)), hash(cell + vec3<i32>(1, 1, 0)), w.x);
    let x01 = mix(hash(cell + vec3<i32>(0, 0, 1)), hash(cell + vec3<i32>(1, 0, 1)), w.x);
    let x11 = mix(hash(cell + vec3<i32>(0, 1, 1)), hash(cell + vec3<i32>(1, 1, 1)), w.x);
    return mix(mix(x00, x10, w.y), mix(x01, x11, w.y), w.z);
}

fn surface_field(point: vec3<f32>, time: f32) -> f32 {
    let swell = value_noise(point + vec3<f32>(time * 0.11, 0.0, time * 0.07));
    let chop = value_noise(point * 2.3 + vec3<f32>(-time * 0.19, time * 0.13, 0.0));
    return 0.65 * swell + 0.35 * chop;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);
    let paint = in.color.a;
    let tint = pbr.material.base_color.rgb;
    pbr.material.base_color = vec4<f32>(tint, 1.0);

    let model = get_world_from_local(in.instance_index);
    let axes = mat3x3<f32>(normalize(model[0].xyz), normalize(model[1].xyz), normalize(model[2].xyz));
    let direction = normalize(transpose(axes) * (in.world_position.xyz - model[3].xyz));
    let p = direction * liquid.x;
    // Fade detail before it aliases; derivatives must be outside face branches.
    let fade = clamp(1.5 - length(fwidth(p)), 0.0, 1.0);
    let time = globals.time;

    if (paint < 0.0) {
        pbr.material.perceptual_roughness = -paint;
    } else if (paint > 2.5) {
        let depth = clamp(paint - 3.0, 0.0, 1.0);
        let floe = surface_field(p, time);
        let threshold = mix(0.42, 0.62, depth);
        let crust = smoothstep(threshold - 0.04, threshold + 0.04, floe) * mix(1.0, 0.75, fade);
        pbr.material.base_color = vec4<f32>(mix(tint, vec3<f32>(0.05, 0.02, 0.015), crust), 1.0);
        pbr.material.perceptual_roughness = 0.85;
        pbr.material.emissive = vec4<f32>(tint * (1.0 - 0.85 * crust) * liquid.z, 1.0);
    } else if (paint > 1.5) {
        pbr.material.perceptual_roughness = 0.6;
    } else {
        let depth = clamp(paint, 0.0, 1.0);
        let reference = select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 0.0, 1.0), abs(direction.z) < 0.9);
        let tangent = normalize(cross(reference, direction));
        let bitangent = cross(direction, tangent);
        let step = 0.3 / liquid.x;
        let here = surface_field(p, time);
        let along = surface_field(normalize(direction + tangent * step) * liquid.x, time);
        let across = surface_field(normalize(direction + bitangent * step) * liquid.x, time);
        let slope = vec2<f32>(along - here, across - here) * liquid.y * fade;
        pbr.N = normalize(pbr.N - axes * (tangent * slope.x + bitangent * slope.y));
        pbr.material.perceptual_roughness = mix(0.42, 0.26, depth);
        pbr.material.reflectance = vec3<f32>(0.5);
    }

    var out: FragmentOutput;
@if(PREPASS_PIPELINE) {
    out = deferred_output(in, pbr);
} @else {
    out.color = apply_pbr_lighting(pbr);
    out.color = main_pass_post_lighting_processing(pbr, out.color);
}
    return out;
}
