// Decorative non-physics scatter (ice fields, planet ring close-up pieces).
//
// Each chunk mesh packs many low-poly faceted shards into one static vertex
// buffer in scatter-local coordinates:
//   - position: shard vertex in scatter-local space
//   - normal:   flat Chunky Facet face normal
//   - uv:       (piece_center.x, piece_center.y) in scatter-local space
//   - uv_b:     (piece_center.z, per_piece_fade_stagger in 0..1)
//   - color:    per-piece + per-face linear RGBA tint
//
// The vertex shader shrinks each shard around its own local center across
// [fade_start, fade_end] to zero-area degenerate triangles (zero alpha overdraw,
// stays in the opaque pass). The fragment shader runs full Bevy PBR lighting
// plus an optional analytical planet-sphere shadow against the scene's primary
// directional sun.

import bevy_pbr::{
    render::pbr_fragment::pbr_input_from_standard_material,
    render::mesh_functions,
    render::mesh_view_bindings::{view, lights},
    render::view_transformations::position_world_to_clip,
};

@if(PREPASS_PIPELINE)
import bevy_pbr::{
    prepass::io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex},
    deferred::functions::deferred_output,
};
@else
import bevy_pbr::{
    render::forward_io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex},
    render::pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

struct DecorativeScatterUniform {
    // x: fade_start (engine units), y: fade_end (engine units),
    // z: stagger fraction of fade span (0..0.4), w: reserved.
    fade: vec4<f32>,
    // xyz: optional planet shadow sphere center in scatter-local space (engine units),
    // w: planet shadow sphere radius in engine units (<= 0 disables shadow).
    shadow_sphere_local: vec4<f32>,
    // x: penumbra width as fraction of sphere radius, y: ambient floor in umbra,
    // zw: reserved.
    shadow_params: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100)
var<uniform> scatter: DecorativeScatterUniform;

@vertex
fn vertex(vertex_no_morph: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let vertex = decompress_vertex(vertex_no_morph, vertex_no_morph.instance_index);
    let world_from_local = mesh_functions::get_world_from_local(vertex_no_morph.instance_index);

    var local_pos = vertex.position;
@if(VERTEX_UVS_A && VERTEX_UVS_B) {
    let piece_center = vec3<f32>(vertex.uv.x, vertex.uv.y, vertex.uv_b.x);
    let stagger = vertex.uv_b.y;
    let center_world = mesh_functions::mesh_position_local_to_world(
        world_from_local,
        vec4<f32>(piece_center, 1.0),
    ).xyz;
    let dist = length(view.world_position.xyz - center_world);
    let span = max(scatter.fade.y - scatter.fade.x, 1e-4);
    // Stagger each piece strictly inside [fade_start, fade_end] so every piece
    // is full size at fade_start and completely collapsed by fade_end (matching
    // a far ring disc handover with zero pop at cell eviction).
    let stagger_margin = span * clamp(scatter.fade.z, 0.0, 0.5);
    let f_start = scatter.fade.x + stagger * stagger_margin;
    let f_end = max(f_start + (span - stagger_margin), f_start + 1e-3);
    let far_scale = 1.0 - smoothstep(f_start, f_end, dist);
    // Shrink shards passing within 5..15 m of the camera eye so flying through
    // a field never clips a shard across the lens.
    let near_scale = smoothstep(0.5, 1.5, dist);
    let scale = near_scale * far_scale;
    local_pos = piece_center + (vertex.position - piece_center) * scale;
}

    out.world_position = mesh_functions::mesh_position_local_to_world(
        world_from_local,
        vec4<f32>(local_pos, 1.0),
    );
    out.position = position_world_to_clip(out.world_position.xyz);

@if(VERTEX_NORMALS && (!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS)) {
    out.world_normal = mesh_functions::mesh_normal_local_to_world(
        vertex.normal,
        vertex_no_morph.instance_index,
    );
}
@if(VERTEX_UVS_A) {
    out.uv = vertex.uv;
}
@if(VERTEX_UVS_B) {
    out.uv_b = vertex.uv_b;
}
@if(VERTEX_COLORS) {
    out.color = vertex.color;
}
@if(VERTEX_OUTPUT_INSTANCE_INDEX) {
    out.instance_index = vertex_no_morph.instance_index;
}
    return out;
}

/// Analytical sphere shadow test matching Juno's flat planet ring disc.
/// Returns 1.0 when sunlit, `shadow_floor` inside deep umbra, with a smooth
/// penumbra band of width `radius * penumbra_fraction`.
fn planet_shadow_factor(
    world_pos: vec3<f32>,
    sphere_center: vec3<f32>,
    sphere_radius: f32,
    dir_to_light: vec3<f32>,
    penumbra_fraction: f32,
    shadow_floor: f32,
) -> f32 {
    let oc = world_pos - sphere_center;
    let proj = dot(oc, dir_to_light);
    if (proj >= 0.0) {
        return 1.0;
    }
    let perp_sq = max(dot(oc, oc) - proj * proj, 0.0);
    let perp = sqrt(perp_sq);
    let penumbra = max(sphere_radius * penumbra_fraction, 1e-4);
    let lit = smoothstep(sphere_radius - penumbra, sphere_radius + penumbra, perp);
    return mix(shadow_floor, 1.0, lit);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);
    pbr.material.base_color = vec4<f32>(pbr.material.base_color.rgb, 1.0);

    var out: FragmentOutput;
@if(PREPASS_PIPELINE) {
    out = deferred_output(in, pbr);
} @else {
    var lit_color = apply_pbr_lighting(pbr);
    if (scatter.shadow_sphere_local.w > 0.0 && lights.n_directional_lights > 0u) {
        let world_from_local = mesh_functions::get_world_from_local(in.instance_index);
        let sphere_center = mesh_functions::mesh_position_local_to_world(
            world_from_local,
            vec4<f32>(scatter.shadow_sphere_local.xyz, 1.0),
        ).xyz;
        let axis_scale = length(world_from_local[0].xyz);
        let sphere_radius = scatter.shadow_sphere_local.w * axis_scale;
        let sun_dir = normalize(lights.directional_lights[0].direction_to_light);
        let factor = planet_shadow_factor(
            in.world_position.xyz,
            sphere_center,
            sphere_radius,
            sun_dir,
            scatter.shadow_params.x,
            scatter.shadow_params.y,
        );
        lit_color = vec4<f32>(lit_color.rgb * factor, lit_color.a);
    }
    out.color = main_pass_post_lighting_processing(pbr, lit_color);
}
    return out;
}
