import bevy_pbr::{
    render::pbr_fragment::pbr_input_from_standard_material,
    render::pbr_functions::alpha_discard,
    render::mesh_functions::get_world_from_local,
};

@if(PREPASS_PIPELINE)
import bevy_pbr::{
    prepass::io::{VertexOutput, FragmentOutput},
    deferred::functions::deferred_output,
};
@else
import bevy_pbr::{
    render::forward_io::{VertexOutput, FragmentOutput},
    render::pbr_functions::main_pass_post_lighting_processing,
};

const PI: f32 = 3.14159265;
const TAU: f32 = 6.28318530;

// How many streaks run aft from the pole.
const STREAK_COUNT: f32 = 10.0;

struct VelocityStreaksMaterialData {
    // Speed or pull, 0..1.
    magnitude: f32,
    // Where the light pulses stand on the streaks, radians. The CPU adds it up,
    // so a change of speed does not make the pulses jump.
    pulse_phase: f32,
    // WebGL2 support: structs must be 16 byte aligned.
    @if(SIXTEEN_BYTE_ALIGNMENT)
    _webgl2_padding_16b1: u32,
    @if(SIXTEEN_BYTE_ALIGNMENT)
    _webgl2_padding_16b2: u32,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> material: VelocityStreaksMaterialData;

// Streaks that run together at the pole the vector points at, and a bright
// pole. `theta` is the angle from the pole, `phi` the angle around it. Returns
// the opacity and how far the colour goes to white.
fn shade_streaks(theta: f32, phi: f32, cos_theta: f32, fresnel: f32, mag: f32) -> vec2<f32> {
    let d = max(cos_theta, 0.0);
    let dome = pow(d, 4.8) * (0.16 + 0.16 * mag);

    let spoke_angle = abs(sin(phi * STREAK_COUNT * 0.5));
    // Keep the line width even away from the pole.
    let angular_width = 0.085 / max(sin(theta), 0.20);
    let line = 1.0 - smoothstep(angular_width * 0.22, angular_width, spoke_angle);

    // The streaks get longer with the magnitude.
    let tail_reach = mix(0.45, 1.38, mag);
    let tail_fade = 1.0 - smoothstep(0.08, tail_reach, theta);

    // Light pulses run to the pole, out of step from streak to streak. The id
    // changes halfway between two streaks, so one streak has one pulse.
    let spoke_id = round((phi + PI) / TAU * STREAK_COUNT) % STREAK_COUNT;
    let pulse = 0.55 + 0.45 * pow(0.5 + 0.5 * sin(theta * 8.0 + material.pulse_phase + spoke_id * 1.9), 2.0);
    let streaks = line * tail_fade * pulse * mix(0.52, 1.0, mag);

    let pole_r = mix(0.14, 0.24, mag);
    let pole = (1.0 - smoothstep(0.025, pole_r, theta)) * mix(0.65, 1.0, mag);
    let rim = fresnel * pow(d, 2.6) * 0.28;

    // A ship at rest has no direction of travel, so nothing may point. The
    // velocity sphere is fully up at 1 m/s.
    let shown = smoothstep(0.0, 0.001, mag);
    let alpha = clamp(dome + streaks * 0.92 + pole * 0.96 + rim, 0.0, 0.96) * shown;
    let hot = clamp(pole * 0.95 + streaks * 0.65, 0.0, 1.0);
    return vec2(alpha, hot);
}

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);

    let world_from_local = get_world_from_local(in.instance_index);
    let world_forward = normalize((world_from_local * vec4(0.0, 0.0, -1.0, 0.0)).xyz);
    let world_right = normalize((world_from_local * vec4(1.0, 0.0, 0.0, 0.0)).xyz);
    let world_up = normalize((world_from_local * vec4(0.0, 1.0, 0.0, 0.0)).xyz);

    let sphere_center = (world_from_local * vec4(0.0, 0.0, 0.0, 1.0)).xyz;
    let normal = normalize(in.world_position.xyz - sphere_center);
    let cos_theta = clamp(dot(normal, world_forward), -1.0, 1.0);
    let theta = acos(cos_theta);
    let phi = atan2(dot(normal, world_up), dot(normal, world_right));

    let view_dir = normalize(pbr_input.V);
    let fresnel = pow(1.0 - abs(dot(normal, view_dir)), 2.2);

    let mag = clamp(material.magnitude, 0.0, 1.0);
    let res = shade_streaks(theta, phi, cos_theta, fresnel, mag);

    let base_rgb = pbr_input.material.base_color.rgb;
    // The marks go to white, so that they read against space and against rock.
    let accent_rgb = mix(base_rgb, vec3(1.0, 1.0, 1.0), res.y * 0.62) * (1.0 + res.y * 0.55);
    pbr_input.material.base_color = vec4(accent_rgb, res.x * pbr_input.material.base_color.a);

    pbr_input.material.base_color = alpha_discard(
        pbr_input.material.flags,
        pbr_input.material.alpha_cutoff,
        pbr_input.material.base_color,
    );

    var out: FragmentOutput;
@if(PREPASS_PIPELINE) {
    out = deferred_output(in, pbr_input);
} @else {
    out.color = pbr_input.material.base_color;
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
}
    return out;
}
