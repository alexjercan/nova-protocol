// Thin additive limb on temperate worlds. The shell follows the planet's
// model transform; its relative radii are shared by all viewing passes.
import bevy_pbr::{
    render::forward_io::VertexOutput,
    render::mesh_functions::get_world_from_local,
    render::mesh_view_bindings::{view, lights},
};

struct Atmosphere {
    // Ground radius, top radius, falloff power, night rim strength.
    shape: vec4<f32>,
    day: vec4<f32>,
    dusk: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> air: Atmosphere;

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
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> @location(0) vec4<f32> {
    let model = get_world_from_local(in.instance_index);
    let scale = length(model[0].xyz);
    let eye = (view.world_position.xyz - model[3].xyz) / scale;
    let ground = air.shape.x;
    let top = air.shape.y;
    let inside = length(eye) < top;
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
    let longest = 2.0 * sqrt(max(top * top - ground * ground, 1e-6));
    let density = pow(clamp(path / longest, 0.0, 1.0), air.shape.z);

    let up = normalize(eye + ray * (enter + 0.5 * path));
    var light = vec3<f32>(0.0);
    for (var index = 0u; index < lights.n_directional_lights; index = index + 1u) {
        let sun = lights.directional_lights[index];
        let facing = dot(up, sun.direction_to_light);
        let day = smoothstep(-0.18, 0.35, facing);
        let dusk = exp(-pow(abs(facing) / 0.16, 2.0)) * air.dusk.w;
        let forward = pow(max(dot(ray, sun.direction_to_light), 0.0), 6.0) * air.day.w;
        light = light + (air.day.rgb * (day + forward * day) + air.dusk.rgb * dusk) * sun.color.rgb;
    }
    let night = air.day.rgb * air.shape.w;
    return vec4<f32>((light * view.exposure * 0.02 + night) * density, 0.0);
}
