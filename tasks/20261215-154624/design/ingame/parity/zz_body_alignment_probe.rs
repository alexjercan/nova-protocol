//! Temporary probe: drawn body vs the authoritative marched field and hull.
use avian3d::prelude::*;
use bevy::{mesh::VertexAttributeValues, prelude::*};
use nova_scenario::prelude::*;
use std::fmt::Write as _;

fn tris(mesh: &Mesh) -> Vec<[Vec3; 3]> {
    let Some(VertexAttributeValues::Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { panic!() };
    let p: Vec<Vec3> = p.iter().map(|a| Vec3::from_array(*a)).collect();
    match mesh.indices() {
        Some(i) => { let i: Vec<usize> = i.iter().collect(); i.chunks(3).map(|c| [p[c[0]], p[c[1]], p[c[2]]]).collect() }
        None => p.chunks(3).map(|c| [c[0], c[1], c[2]]).collect(),
    }
}
fn outer_hit(t: &[[Vec3; 3]], dir: Vec3) -> Option<f32> {
    let origin = dir * 100.0; let course = -dir; let mut best: Option<f32> = None;
    for [a, b, c] in t {
        let e1 = *b - *a; let e2 = *c - *a; let p = course.cross(e2); let det = e1.dot(p);
        if det.abs() < 1e-12 { continue; }
        let inv = 1.0 / det; let s = origin - *a; let u = s.dot(p) * inv; if !(0.0..=1.0).contains(&u) { continue; }
        let q = s.cross(e1); let v = course.dot(q) * inv; if v < 0.0 || u + v > 1.0 { continue; }
        let d = e2.dot(q) * inv; if d > 0.0 && best.is_none_or(|b| d < b) { best = Some(d); }
    }
    best.map(|d| 100.0 - d)
}
#[test]
fn probe() {
    let mut out = String::new();
    let kind = AsteroidKindId::from(KIND_ROCK);
    for scale in [0.8f32, 2.0, 5.0, 20.0] {
        for seed in [7u32, 4242, 20261215, 2654435769] {
            let field = pristine_field(seed, scale);
            let marched = field.surface().build();
            let mt = tris(&marched);
            let hull = Collider::convex_hull_from_mesh(&marched).unwrap();
            let mut body = AsteroidBody::new(seed, &kind, scale, true, field.clone());
            let bt = tris(&body.mesh());
            let mut verts: Vec<Vec3> = bt.iter().flatten().copied().collect();
            verts.sort_by(|a, b| a.to_array().partial_cmp(&b.to_array()).unwrap());
            verts.dedup();
            let stride = (verts.len() / 2000).max(1);
            let m = scale * 10.0;
            let (mut outm, mut inm, mut sum, mut n, mut outside, mut outmax) = (0f32, 0f32, 0f32, 0, 0, 0f32);
            for v in verts.iter().step_by(stride) {
                let Some(r) = outer_hit(&mt, v.normalize()) else { continue };
                let gap = (v.length() - r) * m;
                outm = outm.max(gap); inm = inm.max(-gap); sum += gap.abs(); n += 1;
            }
            for v in &verts {
                if !hull.contains_point(Vec3::ZERO, Quat::IDENTITY, *v) {
                    outside += 1;
                    outmax = outmax.max(hull.distance_to_point(Vec3::ZERO, Quat::IDENTITY, *v, true) * m);
                }
            }
            writeln!(out, "scale {scale:>4} ({:>5} m) seed {seed:>10}: {} body verts ({n} sampled), {} field tris, cell {:.2} m; body vs field surface: out max {outm:.2} m, in max {inm:.2} m, mean |gap| {:.2} m; outside hull {outside} (max {outmax:.2} m)",
                scale * 10.0, verts.len(), mt.len(), field.cell_size() * m, sum / n as f32).unwrap();
        }
    }
    print!("{out}");
    std::fs::write("/tmp/claude-1000/vp/kit5/body-alignment-field.txt", out).unwrap();
}
