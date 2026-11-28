// Radial progress ring (the lock-on dwell, the speed chip's job ring): a thin
// annulus that fills clockwise from the top as `progress` goes 0 -> 1, over an
// optional dim track, drawn on a UI node via bevy's UiMaterial pipeline. No
// textures and no derivatives, so it is safe on the WebGL2 wasm target: the
// antialias width comes from the node's size in physical pixels.

import bevy_ui_render::ui_vertex_output::UiVertexOutput;

const TAU: f32 = 6.2831853072;

struct LockDwellRingMaterial {
    // Straight-alpha tint of the ring.
    color: vec4<f32>,
    // Fill fraction along the arc, [0, 1].
    progress: f32,
    // 1 - inner is the band's stroke as a share of the node's half-size.
    inner: f32,
    // Share of the colour's alpha the unfilled band shows; 0 draws the arc
    // alone.
    track: f32,
}

@group(1) @binding(0)
var<uniform> material: LockDwellRingMaterial;

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    // Centre the UV so the node's middle is the origin; d = 0 at centre, 1 at
    // the mid-edges (corners reach ~1.41 and fall outside the outer radius).
    let p = in.uv - vec2<f32>(0.5, 0.5);
    let d = length(p) * 2.0;

    // One physical pixel in `d` units. Every edge ramps over this one pixel,
    // so the edge is smooth at any UI scale and never widens into a blur.
    let radius_px = max(in.size.x, 1.0) * 0.5;
    let px = 1.0 / radius_px;

    // The outer edge sits one pixel inside the quad, so the ramp is not cut
    // off by the node's own bounds. The band keeps its full stroke inward
    // from that edge.
    let outer = 1.0 - px;
    let inner = outer - (1.0 - material.inner);
    let band = clamp((outer - d) / px + 0.5, 0.0, 1.0)
        * clamp((d - inner) / px + 0.5, 0.0, 1.0);

    // Angle measured clockwise from the top (screen-space UV has +y downward):
    // top = 0, right = 0.25, bottom = 0.5, left = 0.75.
    let frac = fract(atan2(p.x, -p.y) / TAU);

    // Both arc ends ramp over one pixel of arc length at this radius.
    let arc_px = TAU * d * radius_px;
    let arc = clamp((material.progress - frac) * arc_px + 0.5, 0.0, 1.0)
        * clamp(frac * arc_px + 0.5, 0.0, 1.0);

    let lit = mix(material.track, 1.0, arc);
    return vec4<f32>(material.color.rgb, band * lit * material.color.a);
}
