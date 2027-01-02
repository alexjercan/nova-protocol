// One lump of a dust or gas cloud. Its facets are see-through: the more of the
// lump the view passes, the less shows behind it. A lump fades from its front
// facets to its back facets as the camera comes near, so no facet ever cuts
// across the picture.
import bevy_pbr::{
    render::forward_io::VertexOutput,
    render::mesh_functions::get_world_from_local,
    render::mesh_view_bindings::{view, lights},
};

struct Cloud {
    // Lit colour, opacity of one radius of the largest lump.
    color: vec4<f32>,
    // Colour in the shade, the cloud's own light.
    shade: vec4<f32>,
    // The radius of the largest lump, and the light on the far side: the least
    // and how much more where a facet faces the sun from behind.
    inside: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> cloud: Cloud;

// Where the fade starts and ends, in lump radii from the camera.
const NEAR: vec2<f32> = vec2<f32>(0.05, 0.7);
// A lump is thick in its core and thin at its corners, so that its outline is
// soft and its facets are not. The core's radius and the half of a way through
// it from which a lump has its full density, in lump radii.
const CORE: f32 = 0.92;
const FULL: f32 = 0.7;
// A cloud is thin round the camera, so that a pilot inside still sees the rocks
// and ships near them: the density there, and the distances in engine units
// where it starts to rise and where it is full. It is full before the range at
// which a cloud starts to hide a ship from the radar (CLOUD_BURN_THROUGH).
const ROUND_CAMERA: f32 = 0.35;
const CLEAR: vec2<f32> = vec2<f32>(3.0, 15.0);
// A small lump is thin: how fast the density falls with a lump's size.
const THINS: f32 = 1.5;
// How round the light of a lump is that the camera stands in, so that the edge
// between two of its facets is no line across the whole picture. The distance
// in lump radii from which a lump has its flat facets.
const ROUND_INSIDE: f32 = 0.82;
const FLAT: f32 = 2.5;
// The least opacity that is drawn.
const LEAST: f32 = 0.002;

fn sphere_hits(origin: vec3<f32>, ray: vec3<f32>) -> vec2<f32> {
    let b = dot(origin, ray);
    let h = b * b - dot(origin, origin) + 1.0;
    if (h < 0.0) {
        return vec2<f32>(0.0, 0.0);
    }
    let s = sqrt(h);
    return vec2<f32>(-b - s, -b + s);
}

// The way from the camera to `reach`, each part counted by its density.
fn thick_way(reach: f32) -> f32 {
    let rise = clamp(reach - CLEAR.x, 0.0, CLEAR.y - CLEAR.x);
    let risen = 0.5 * rise * rise / (CLEAR.y - CLEAR.x) + max(reach - CLEAR.y, 0.0);
    return ROUND_CAMERA * reach + (1.0 - ROUND_CAMERA) * risen;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> @location(0) vec4<f32> {
    let model = get_world_from_local(in.instance_index);
    let scale = length(model[0].xyz);
    let eye = (view.world_position.xyz - model[3].xyz) / scale;
    let to = (in.world_position.xyz - view.world_position.xyz) / scale;
    let here = length(to);
    let ray = to / here;

    // The unit sphere goes round every corner of the lump.
    let ball = sphere_hits(eye, ray);
    let front = smoothstep(NEAR.x, NEAR.y, max(ball.x, 0.0));
    var way = vec2<f32>(max(ball.x, 0.0), here);
    var share = 1.0 - front;
    if (is_front) {
        way = vec2<f32>(here, ball.y);
        share = front;
    }
    // Most facets of a cloud show nothing: the far side of a lump before the
    // camera, the near side of one round it, and the corners past the core.
    // They cover the whole picture many times inside a cloud, so they stop here.
    let aside = eye - ray * dot(eye, ray);
    let core = CORE * CORE - dot(aside, aside);
    if (share < LEAST || core <= 0.0) {
        discard;
    }
    let path = (thick_way(way.y * scale) - thick_way(way.x * scale)) / scale;
    let half_way = sqrt(core);
    let thick = smoothstep(0.0, FULL, half_way);
    let away = smoothstep(0.0, FLAT, ball.x);
    let size = pow(scale / cloud.inside.x, THINS);
    let density = cloud.color.a * size;
    let alpha = (1.0 - exp(-max(path, 0.0) * thick * density)) * share;
    if (alpha < LEAST) {
        discard;
    }

    let round = normalize(in.world_position.xyz - model[3].xyz);
    let out = normalize(mix(in.world_normal, round, ROUND_INSIDE * (1.0 - away)));
    var light = vec3<f32>(0.0);
    for (var index = 0u; index < lights.n_directional_lights; index = index + 1u) {
        let sun = lights.directional_lights[index];
        let facing = dot(out, sun.direction_to_light);
        // Some light comes through to the far side.
        let inner = cloud.inside.y + cloud.inside.z * max(-facing, 0.0);
        let lit = select(inner, 0.10 + 0.90 * max(facing, 0.0), is_front);
        light = light + mix(cloud.shade.rgb, cloud.color.rgb, lit) * lit * sun.color.rgb;
    }
    let color = light * view.exposure / 3.14159 + cloud.color.rgb * cloud.shade.a;
    return vec4<f32>(color * alpha, alpha);
}
