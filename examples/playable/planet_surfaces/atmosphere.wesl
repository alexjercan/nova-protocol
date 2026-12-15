// Example-only thin atmosphere for `planet_surfaces`. Only the ocean world
// wears it.
//
// A sphere shell a little above the highest terrain. Each fragment measures
// how much of the shell its view ray crosses before it meets the ground
// sphere, so the shell is faint face-on and builds toward the limb. The scene's
// own directional lights colour it: blue on the lit side, a warm band at the
// terminator, a faint constant rim on the night side so the limb never goes
// fully black. The output is additive (premultiplied, alpha 0).

import bevy_pbr::{
    render::forward_io::VertexOutput,
    render::mesh_view_bindings::{view, lights},
};

// Mirrors `AtmosphereUniform` in `materials.rs`.
struct Atmosphere {
    // Planet centre (world), ground radius (world): the sphere the ray stops at.
    centre: vec4<f32>,
    // Shell top radius (world), strength, falloff power, night rim strength.
    shape: vec4<f32>,
    // Day colour (linear rgb), forward-scatter strength.
    day: vec4<f32>,
    // Dusk colour (linear rgb), dusk band strength.
    dusk: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> air: Atmosphere;

// Near and far distances where a ray from `origin` along `ray` crosses a
// sphere of `radius` round the centre. Both negative when it misses.
fn sphere_hits(origin: vec3<f32>, ray: vec3<f32>, radius: f32) -> vec2<f32> {
    let b = dot(origin, ray);
    let c = dot(origin, origin) - radius * radius;
    let h = b * b - c;
    if (h < 0.0) {
        return vec2<f32>(-1.0, -1.0);
    }
    let s = sqrt(h);
    return vec2<f32>(-b - s, -b + s);
}

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> @location(0) vec4<f32> {
    let ground = air.centre.w;
    let top = air.shape.x;
    let eye = view.world_position.xyz - air.centre.xyz;
    let inside = length(eye) < top;
    // One face per pixel: the front faces from outside, the back faces from
    // inside, so the shell never adds twice.
    if (is_front == inside) {
        discard;
    }

    let ray = normalize(in.world_position.xyz - view.world_position.xyz);
    let shell = sphere_hits(eye, ray, top);
    let land = sphere_hits(eye, ray, ground);
    let enter = max(shell.x, 0.0);
    var leave = shell.y;
    if (land.x > 0.0) {
        leave = min(leave, land.x);
    }
    let path = max(leave - enter, 0.0);
    // The longest path that still misses the ground: the tangent ray.
    let longest = 2.0 * sqrt(max(top * top - ground * ground, 1e-6));
    let density = pow(clamp(path / longest, 0.0, 1.0), air.shape.z);

    // Light at the middle of the path.
    let middle = eye + ray * (enter + 0.5 * path);
    let up = normalize(middle);
    var light = vec3<f32>(0.0);
    for (var index = 0u; index < lights.n_directional_lights; index = index + 1u) {
        let sun = lights.directional_lights[index];
        let facing = dot(up, sun.direction_to_light);
        let day = smoothstep(-0.18, 0.35, facing);
        // A warm band straddling the terminator.
        let dusk = exp(-pow(facing / 0.16, 2.0)) * air.dusk.w;
        let forward = pow(max(dot(ray, sun.direction_to_light), 0.0), 6.0) * air.day.w;
        let tint = air.day.rgb * (day + forward * day) + air.dusk.rgb * dusk;
        light = light + tint * sun.color.rgb;
    }
    let night = air.day.rgb * air.shape.w;
    let color = (light * view.exposure * air.shape.y + night) * density;
    return vec4<f32>(color, 0.0);
}
