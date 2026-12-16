// Example-only liquid shell for `planet_surfaces`: water or lava, one flat
// sphere at the level, extending the standard material.
//
// The vertex colour carries the stepped depth colour the CPU chose, and its
// alpha the depth step (0 at the shore, 1 deep). This shader adds what a flat
// colour cannot: water ripples that catch the key light as glints, and lava
// crust floes that drift over a glowing core. Both read the clock from the
// global uniform, so no CPU work runs per frame; a motion scale of zero
// freezes the surface for reproducible captures.

import bevy_pbr::{
    render::pbr_fragment::pbr_input_from_standard_material,
    render::pbr_functions::alpha_discard,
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

// Mirrors `LiquidUniform` in `materials.rs`.
struct Liquid {
    // Planet centre (world), mean radius (world).
    centre: vec4<f32>,
    // Kind (0 water, 1 lava), motion scale, time offset, glow.
    params: vec4<f32>,
    // Ripple or floe frequency (cycles per unit direction), strength, two spares.
    detail: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> liquid: Liquid;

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

// Two drifting octaves: a slow swell and a faster chop across it.
fn surface_field(point: vec3<f32>, time: f32) -> f32 {
    let swell = value_noise(point + vec3<f32>(time * 0.11, 0.0, time * 0.07));
    let chop = value_noise(point * 2.3 + vec3<f32>(-time * 0.19, time * 0.13, 0.0));
    return 0.65 * swell + 0.35 * chop;
}

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);

    let offset = in.world_position.xyz - liquid.centre.xyz;
    let direction = normalize(offset);
    let time = globals.time * liquid.params.y + liquid.params.z;
    let frequency = liquid.detail.x;
    let p = direction * frequency;
    // Depth step from the vertex colour's alpha: 0 at the edge, 1 deep.
    let depth = clamp(in.color.a, 0.0, 1.0);
    let tint = pbr_input.material.base_color.rgb;

    // How many noise cells one pixel spans: past one, the detail fades out
    // rather than aliasing into shimmer at range.
    let footprint = length(fwidth(p));
    let fade = clamp((1.5 - footprint) / 1.0, 0.0, 1.0);

    if (in.color.a > 1.5) {
        // Sea ice under the game's cap band: matte, still, no glint.
        pbr_input.material.perceptual_roughness = 0.6;
        pbr_input.material.metallic = 0.0;
        pbr_input.material.base_color = vec4<f32>(tint, 1.0);
    } else if (liquid.params.x < 0.5) {
        // Water: ripple normals off the field's slope. The colour stays the
        // CPU's depth step; the motion lives in the highlights alone.
        let reference = select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 0.0, 1.0), abs(direction.z) < 0.9);
        let tangent = normalize(cross(reference, direction));
        let bitangent = cross(direction, tangent);
        let step = 0.3 / frequency;
        let here = surface_field(p, time);
        let along = surface_field(normalize(direction + tangent * step) * frequency, time);
        let across = surface_field(normalize(direction + bitangent * step) * frequency, time);
        let slope = vec2<f32>(along - here, across - here) * liquid.detail.y * fade;
        pbr_input.N = normalize(pbr_input.N - tangent * slope.x - bitangent * slope.y);
        // Shallows a little rougher, so the glint belongs to open water.
        // Broad enough that the sun's glint is one soft patch, not glitter.
        pbr_input.material.perceptual_roughness = mix(0.42, 0.26, depth);
        pbr_input.material.metallic = 0.0;
        pbr_input.material.reflectance = vec3<f32>(0.5);
        pbr_input.material.base_color = vec4<f32>(tint, 1.0);
    } else {
        // Lava: dark crust floes drift over the core and break the glow up.
        // More crust at the edge, where the flow cools against the rock.
        let floe = surface_field(p, time);
        let threshold = mix(0.42, 0.62, depth);
        let crust = smoothstep(threshold - 0.04, threshold + 0.04, floe) * mix(1.0, 0.75, fade);
        let core = tint * (1.0 - 0.85 * crust);
        pbr_input.material.base_color = vec4<f32>(mix(tint, vec3<f32>(0.05, 0.02, 0.015), crust), 1.0);
        pbr_input.material.perceptual_roughness = 0.85;
        pbr_input.material.metallic = 0.0;
        // Emissive alpha 1: the glow is scaled by the camera exposure like
        // the production lava band, so it needs a multiplier in the tens.
        pbr_input.material.emissive = vec4<f32>(core * liquid.params.w, 1.0);
    }

    pbr_input.material.base_color = alpha_discard(pbr_input.material.flags, pbr_input.material.alpha_cutoff, pbr_input.material.base_color);
    var out: FragmentOutput;
@if(PREPASS_PIPELINE) {
    out = deferred_output(in, pbr_input);
} @else {
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
}
    return out;
}
