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

struct VelocitySpikeMaterialData {
    magnitude: f32,
    sharpness: f32,
    time: f32,
    design: u32,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> material: VelocitySpikeMaterialData;

// Design 0: Chevron Band — tactical forward-marching chevron arcs on the leading hemisphere.
fn shade_chevron_band(theta: f32, phi: f32, cos_theta: f32, fresnel: f32, mag: f32, t: f32) -> vec2<f32> {
    let d = max(cos_theta, 0.0);
    let dome = pow(d, mix(8.5, 3.8, mag)) * (0.18 + 0.16 * mag);

    // 4-lobe chevron wave around azimuth, bending aft from the pole.
    let chevron_offset = abs(sin(phi * 2.0)) * 0.14;
    let coord = theta - chevron_offset;
    let reach = mix(0.36, 1.15, mag);
    let in_cap = smoothstep(reach + 0.10, reach - 0.08, theta) * smoothstep(0.03, 0.10, theta);

    // Marching bands flowing toward the forward pole (decreasing theta).
    let freq = mix(13.0, 22.0, mag);
    let speed = mix(1.4, 5.2, mag);
    let wave = fract((coord * freq + t * speed) / TAU);
    let band = smoothstep(0.58, 0.72, wave) * smoothstep(0.98, 0.86, wave);
    let chevrons = band * in_cap * mix(0.45, 1.0, mag);

    // Crisp leading apex pip + subtle Fresnel rim on the cap edge.
    let apex = smoothstep(0.11, 0.035, theta) * mix(0.55, 1.0, mag);
    let rim = fresnel * pow(d, 3.0) * 0.24;

    let alpha = clamp(dome + chevrons * 0.82 + apex * 0.90 + rim, 0.0, 0.96);
    let hot = clamp(apex * 0.9 + chevrons * 0.55, 0.0, 1.0);
    return vec2(alpha, hot);
}

// Design 1: Holo Gauge — discrete segmented polar HUD speedometer cap on the sphere pole.
fn shade_holo_gauge(theta: f32, phi: f32, cos_theta: f32, fresnel: f32, mag: f32, t: f32) -> vec2<f32> {
    let d = max(cos_theta, 0.0);
    let dome = pow(d, 6.0) * 0.18;

    // 8 discrete angular wedges with crisp tactical gaps.
    let seg_count = 8.0;
    let u = fract((phi + PI) / TAU * seg_count);
    let seg_mask = smoothstep(0.08, 0.15, u) * smoothstep(0.92, 0.85, u);

    // 4 concentric radial gauge bands from theta = 0.16..0.84.
    let r_norm = (theta - 0.16) / 0.68;
    let band_idx = floor(r_norm * 4.0);
    let band_f = fract(r_norm * 4.0);
    let band_mask = smoothstep(0.14, 0.24, band_f) * smoothstep(0.88, 0.78, band_f);
    let in_gauge = step(0.0, r_norm) * step(r_norm, 1.0);

    // Fill bands progressively with magnitude (1..4 active bands).
    let active_bands = mag * 4.0;
    let band_fill = clamp(active_bands - band_idx, 0.0, 1.0);
    let lit_seg = seg_mask * band_mask * in_gauge * (0.10 + 0.88 * band_fill);

    // Outer frame ring + 4 cardinal ticks + center bullseye pip.
    let outer_ring = smoothstep(0.025, 0.008, abs(theta - 0.87)) * (0.28 + 0.35 * mag);
    let cardinal = smoothstep(0.055, 0.015, abs(sin(phi * 2.0))) * smoothstep(0.95, 0.78, theta) * smoothstep(0.08, 0.16, theta);
    let pip = smoothstep(0.085, 0.035, theta) * (0.75 + 0.25 * sin(t * 4.0) * mag);
    let rim = fresnel * pow(d, 4.0) * 0.20;

    let alpha = clamp(dome + lit_seg * 0.85 + outer_ring + cardinal * 0.38 + pip * 0.92 + rim, 0.0, 0.96);
    let hot = clamp(pip + lit_seg * band_fill * 0.55 + outer_ring * 0.5, 0.0, 1.0);
    return vec2(alpha, hot);
}

// Design 2: Wake Ripples — Fresnel-lit bow-shock cap with flowing slipstream wake ripples.
fn shade_wake_ripples(theta: f32, _phi: f32, cos_theta: f32, fresnel: f32, mag: f32, t: f32) -> vec2<f32> {
    let d = max(cos_theta, 0.0);
    let cap_power = mix(7.5, 2.4, mag);
    let dome = pow(d, cap_power) * (0.16 + 0.24 * mag);

    // Flowing wake waves radiating aft from the leading pole.
    let wave_freq = mix(11.0, 24.0, mag);
    let wave_speed = mix(2.2, 7.5, mag);
    let ripple_raw = 0.5 + 0.5 * sin(theta * wave_freq - t * wave_speed);
    let ripple = pow(ripple_raw, 3.0) * pow(d, mix(4.5, 1.8, mag)) * mix(0.28, 0.88, mag);

    // Bright bow-shock crescent near the leading pole that tightens & intensifies with speed.
    let shock_r = mix(0.24, 0.16, mag);
    let bow_shock = smoothstep(0.11, 0.015, abs(theta - shock_r)) * mix(0.35, 0.95, mag);
    let core = smoothstep(0.15, 0.02, theta) * mix(0.45, 0.95, mag);

    // Strong Fresnel silhouette edge on the forward hemisphere.
    let edge = fresnel * pow(d, 1.6) * mix(0.30, 0.82, mag);

    let alpha = clamp(dome + ripple + bow_shock * 0.80 + core * 0.78 + edge, 0.0, 0.96);
    let hot = clamp(core * 0.85 + bow_shock * 0.75 + ripple * 0.35, 0.0, 1.0);
    return vec2(alpha, hot);
}

// Design 3: Radar Reticle — concentric tightening target rings + crosshairs on the sphere pole.
fn shade_radar_reticle(theta: f32, phi: f32, cos_theta: f32, fresnel: f32, mag: f32, t: f32) -> vec2<f32> {
    let d = max(cos_theta, 0.0);
    let dome = pow(d, 6.5) * (0.14 + 0.10 * mag);

    // Up to 4 concentric rings that tighten toward the pole as magnitude rises.
    let spacing = mix(0.27, 0.16, mag);
    let pulse = 0.012 * sin(t * 3.0);
    var rings = 0.0;
    for (var i = 1; i <= 4; i = i + 1) {
        let fi = f32(i);
        let radius = fi * spacing + pulse;
        let width = mix(0.032, 0.024, mag);
        let ring = smoothstep(width, width * 0.25, abs(theta - radius));
        let ring_vis = clamp(mag * 4.2 - (fi - 1.0), 0.0, 1.0);
        // Inner rings glow brighter than outer rings.
        let weight = mix(1.0, 0.55, (fi - 1.0) / 3.0);
        rings = max(rings, ring * ring_vis * weight);
    }

    // Fine 4-way crosshair ticks spanning the active reticle radius.
    let max_r = spacing * (1.0 + mag * 3.2);
    let cross_angle = abs(sin(phi * 2.0));
    let crosshair = smoothstep(0.045, 0.012, cross_angle)
        * smoothstep(max_r + 0.10, max_r - 0.02, theta)
        * smoothstep(0.05, 0.10, theta)
        * 0.55;

    // Pinpoint forward bullseye dot.
    let bullseye = smoothstep(0.085, 0.03, theta) * (0.78 + 0.22 * mag);
    let rim = fresnel * pow(d, 3.5) * 0.26;

    let alpha = clamp(dome + rings * 0.94 + crosshair + bullseye * 0.96 + rim, 0.0, 0.96);
    let hot = clamp(bullseye + rings * 0.72, 0.0, 1.0);
    return vec2(alpha, hot);
}

// Design 4: Meridian Streaks — converging longitudinal speed-lines + bright pole bloom.
fn shade_meridian_streaks(theta: f32, phi: f32, cos_theta: f32, fresnel: f32, mag: f32, t: f32) -> vec2<f32> {
    let d = max(cos_theta, 0.0);
    let dome = pow(d, 4.8) * (0.16 + 0.16 * mag);

    // 10 crisp longitudinal meridian lines converging into the forward pole.
    let spoke_count = 10.0;
    let spoke_angle = abs(sin(phi * spoke_count * 0.5));
    // Keep angular line width visually consistent away from the pole.
    let angular_width = 0.085 / max(sin(theta), 0.20);
    let line = smoothstep(angular_width, angular_width * 0.22, spoke_angle);

    // Streak length stretches aft with magnitude.
    let tail_reach = mix(0.45, 1.38, mag);
    let tail_fade = smoothstep(tail_reach, 0.08, theta);

    // Forward-rushing light pulses along each meridian (phase-staggered per spoke).
    let spoke_id = floor((phi + PI) / TAU * spoke_count);
    let pulse = 0.55 + 0.45 * pow(0.5 + 0.5 * sin(theta * 8.0 + t * mix(2.0, 8.5, mag) + spoke_id * 1.9), 2.0);
    let streaks = line * tail_fade * pulse * mix(0.52, 1.0, mag);

    // Converging pole bloom.
    let pole_r = mix(0.14, 0.24, mag);
    let pole = smoothstep(pole_r, 0.025, theta) * mix(0.65, 1.0, mag);
    let rim = fresnel * pow(d, 2.6) * 0.28;

    let alpha = clamp(dome + streaks * 0.92 + pole * 0.96 + rim, 0.0, 0.96);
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
    let t = material.time;

    var res = vec2(0.0, 0.0);
    if material.design == 0u {
        res = shade_chevron_band(theta, phi, cos_theta, fresnel, mag, t);
    } else if material.design == 1u {
        res = shade_holo_gauge(theta, phi, cos_theta, fresnel, mag, t);
    } else if material.design == 2u {
        res = shade_wake_ripples(theta, phi, cos_theta, fresnel, mag, t);
    } else if material.design == 3u {
        res = shade_radar_reticle(theta, phi, cos_theta, fresnel, mag, t);
    } else {
        res = shade_meridian_streaks(theta, phi, cos_theta, fresnel, mag, t);
    }

    let base_rgb = pbr_input.material.base_color.rgb;
    // Blend toward crisp bright core on active shader markings for space/asteroid contrast.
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
