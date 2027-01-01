// A planet's flat ring: hard-edged bands on one translucent disc. The disc
// follows the planet's model transform, so its radii are in mean radii.
import bevy_pbr::{
    render::forward_io::VertexOutput,
    render::mesh_functions::get_world_from_local,
    render::mesh_view_bindings::{view, lights},
};

const BANDS: i32 = 19;
const PI: f32 = 3.14159265;
// How much of full sunlight the ring still shows when the sun lies in its
// plane: loose stones catch light from the side, a flat sheet does not.
const EDGE_ON_LIGHT: f32 = 0.35;
// The planet's shadow: how soft its edge is, in planet radii, and the light
// left inside it.
const SHADOW_SOFTNESS: f32 = 0.035;
const SHADOW_FLOOR: f32 = 0.07;

struct Ring {
    // Inner edge, outer edge, then the camera distances where the disc is
    // gone and where it is full.
    shape: vec4<f32>,
    bands: array<vec4<f32>, 19>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> ring: Ring;

// One band, premultiplied. Outside the ring there is nothing.
fn band(index: i32) -> vec4<f32> {
    if (index < 0 || index >= BANDS) {
        return vec4<f32>(0.0);
    }
    let paint = ring.bands[index];
    return vec4<f32>(paint.rgb * paint.a, paint.a);
}

// What a pixel `pixel` bands wide at `across` shows: the mean of the bands
// under it, so a distant ring keeps its bands without broken lines.
fn bands_under(across: f32, pixel: f32) -> vec4<f32> {
    if (pixel <= 1.0) {
        let edge = round(across);
        let past = clamp((across - edge) / pixel + 0.5, 0.0, 1.0);
        return mix(band(i32(edge) - 1), band(i32(edge)), past);
    }
    let start = across - pixel * 0.5;
    let end = across + pixel * 0.5;
    var sum = vec4<f32>(0.0);
    for (var index = max(i32(floor(start)), 0); index < min(i32(ceil(end)), BANDS); index = index + 1) {
        let share = min(end, f32(index + 1)) - max(start, f32(index));
        sum = sum + band(index) * share;
    }
    return sum / pixel;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let model = get_world_from_local(in.instance_index);
    let scale = length(model[0].xyz);
    let at = (in.world_position.xyz - model[3].xyz) / scale;
    let across = (length(at) - ring.shape.x) / (ring.shape.y - ring.shape.x) * f32(BANDS);

    // A band edge is one pixel wide at any distance.
    let paint = bands_under(across, clamp(fwidth(across), 1e-5, f32(BANDS)));

    let normal = normalize(model[1].xyz);
    let to_eye = view.world_position.xyz - in.world_position.xyz;
    let distance = length(to_eye);
    // Near the camera the disc gives way.
    let near = smoothstep(ring.shape.z, ring.shape.w, distance);
    // Seen from its edge the disc gets thinner than a pixel and would break
    // into dashes, so it is gone by then.
    let pixel_size = distance * 2.0 / (view.clip_from_view[1][1] * view.viewport.w);
    let width = (ring.shape.y - ring.shape.x) * scale;
    let thickness = width * abs(dot(normal, to_eye / distance)) / pixel_size;
    let edge_on = smoothstep(1.0, 3.0, thickness);
    let cover = near * edge_on;
    if (paint.a * cover <= 0.0) {
        discard;
    }

    var light = vec3<f32>(0.0);
    for (var index = 0u; index < lights.n_directional_lights; index = index + 1u) {
        let sun = lights.directional_lights[index];
        let facing = abs(dot(normal, sun.direction_to_light));
        light = light + sun.color.rgb * mix(EDGE_ON_LIGHT, 1.0, facing) / PI;
    }
    light = light + lights.ambient_color.rgb;
    if (lights.n_directional_lights > 0u) {
        let sun = lights.directional_lights[0].direction_to_light;
        let along = dot(at, sun);
        if (along < 0.0) {
            let off_axis = length(at - sun * along);
            let lit = smoothstep(1.0 - SHADOW_SOFTNESS, 1.0 + SHADOW_SOFTNESS, off_axis);
            light = light * mix(SHADOW_FLOOR, 1.0, lit);
        }
    }
    return vec4<f32>(paint.rgb * light * view.exposure, paint.a) * cover;
}
