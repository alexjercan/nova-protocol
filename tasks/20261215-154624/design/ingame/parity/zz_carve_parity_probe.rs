//! TEMPORARY matched probe: HEAD vs working tree authoritative rock carve.
//! Not for commit; removed after the run.
use std::{fmt::Write as _, time::Duration};

use avian3d::prelude::*;
use bevy::prelude::*;
use nova_events::prelude::*;
use nova_gameplay::prelude::*;
use nova_scenario::prelude::*;
use nova_ship::prelude::BodyRadius;

fn make_app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), TransformPlugin));
    app.init_asset::<Mesh>();
    app.add_plugins((
        AsteroidPlugin { render: false },
        AsteroidCarvePlugin { render: false },
    ));
    app
}

fn config() -> AsteroidConfig {
    AsteroidConfig {
        kind: KIND_ROCK.into(),
        destroy_sound: None,
        radius: Meters(200.0),
        texture: AssetRef::Path("base/textures/asteroid.png".into()),
        initial_velocity: MetersPerSecond3::ZERO,
        seed: None,
        lock_signature: None,
    }
}

fn node_of(world: &World, root: Entity) -> Entity {
    world
        .get::<Children>(root)
        .unwrap()
        .iter()
        .find(|c| world.get::<DamageMarks>(*c).is_some())
        .unwrap()
}

fn settle(app: &mut App, node: Entity) {
    let mut quiet = 0;
    for _ in 0..20_000 {
        app.update();
        std::thread::sleep(Duration::from_millis(1));
        let w = app.world();
        let busy = w.get::<AsteroidField>(node).is_none()
            || w.entity(node).archetype().components().iter().any(|&c| {
                w.components()
                    .get_name(c)
                    .is_some_and(|n| n.contains("AsteroidRemesh") || n.contains("PendingRemesh") || n.contains("Seeding"))
            });
        quiet = if busy { 0 } else { quiet + 1 };
        if quiet > 30 {
            return;
        }
    }
    panic!("never settled");
}

fn collider_line(world: &World, node: Entity, scale: f32) -> String {
    let c = world.get::<Collider>(node).unwrap();
    let mp = c.mass_properties(1.0);
    let kind = if c.shape().as_trimesh().is_some() {
        format!("trimesh {} verts {} tris", c.shape().as_trimesh().unwrap().vertices().len(), c.shape().as_trimesh().unwrap().indices().len())
    } else if let Some(h) = c.shape().as_convex_polyhedron() {
        format!("hull {} points", h.points().len())
    } else {
        "other".into()
    };
    format!("{kind}; unit mass {:.4}; world mass {:.1}", mp.mass, mp.mass * scale.powi(3))
}

fn fnv(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

#[test]
fn zz_carve_parity_probe() {
    let tag = std::env::var("PARITY_TAG").unwrap_or_else(|_| "unknown".into());
    let out_dir = "/tmp/claude-1000/vp/probe";
    let mut r = String::new();
    let mut app = make_app();
    let seed = 7u32;
    let root = {
        let world = app.world_mut();
        let e = world.spawn(Transform::default()).id();
        {
            let mut commands = world.commands();
            asteroid_scenario_object(&mut commands.entity(e), config(), seed);
        }
        world.flush();
        e
    };
    app.update();
    let node = node_of(app.world(), root);
    for _ in 0..3 {
        app.update();
    }
    let scale = app.world().get::<GlobalTransform>(node).unwrap().scale().x;
    let w = app.world();
    writeln!(r, "[{tag}] node global {:?}", w.get::<GlobalTransform>(node).unwrap().to_scale_rotation_translation()).unwrap();
    writeln!(r, "[{tag}] field before shots: {}", w.get::<AsteroidField>(node).is_some()).unwrap();
    writeln!(r, "[{tag}] pristine BodyRadius {:.4} engine ({:.1} m)", w.get::<BodyRadius>(root).unwrap().0, w.get::<BodyRadius>(root).unwrap().0 * 10.0).unwrap();
    writeln!(r, "[{tag}] pristine collider {}", collider_line(w, node, scale)).unwrap();

    // Fixed world inputs, identical in both trees.
    let d: f32 = std::env::var("PARITY_D").ok().and_then(|v| v.parse().ok()).unwrap_or(76.0); // engine units
    let mut shots: Vec<(Vec3, f32, DamageType)> = vec![
        (Vec3::X * d, 4.0, DamageType::Kinetic),
        (Vec3::Y * d, 750.0, DamageType::Kinetic),
        (Vec3::NEG_X * d, 40.0, DamageType::Kinetic),
    ];
    // A held burst that wanders 0.1 unit a round along +Z face.
    for i in 0..30 {
        shots.push((Vec3::new(i as f32 * 0.1, 0.0, d), 4.0, DamageType::Kinetic));
    }
    {
        let world = app.world_mut();
        let mut commands = world.commands();
        for (at, amount, kind) in &shots {
            apply_damage(&mut commands, node, None, *amount, *kind, Some(*at));
        }
        // A torpedo blast standing off the -Z face: 750 pressure, reach 3.
        apply_blast_damage(
            &mut commands,
            Vec3::NEG_Z * (d + 1.5),
            3.0,
            None,
            &[(node, 750.0)],
            DamageType::Explosive,
        );
        world.flush();
    }
    let marks = app.world().get::<DamageMarks>(node).unwrap().clone();
    let mut mk = String::new();
    for m in &marks.0 {
        writeln!(mk, "{:?} {:?} {:?} {:?}", m.at.x.to_bits(), m.at.y.to_bits(), m.at.z.to_bits(), m.radius.to_bits()).unwrap();
    }
    writeln!(r, "[{tag}] marks {} fnv {:016x}", marks.0.len(), fnv(&mk)).unwrap();
    for m in &marks.0 {
        writeln!(r, "[{tag}]   mark at ({:.4},{:.4},{:.4}) r {:.4} unit = {:.2} m", m.at.x, m.at.y, m.at.z, m.radius, m.radius * scale * 10.0).unwrap();
    }

    settle(&mut app, node);
    let w = app.world();
    let f = w.get::<AsteroidField>(node).unwrap();
    let left = f.solid().solid_volume();
    writeln!(r, "[{tag}] field res {} cell {:.5} unit; solid left {:.5} unit^3 = {:.1} engine^3", f.solid().resolution(), f.solid().cell_size(), left, left * scale.powi(3)).unwrap();
    writeln!(r, "[{tag}] carved collider {}", collider_line(w, node, scale)).unwrap();
    writeln!(r, "[{tag}] carved BodyRadius {:.4} engine", w.get::<BodyRadius>(root).unwrap().0).unwrap();

    let frozen = freeze_asteroid(w, root).expect("settled");
    let ron = ron::to_string(&frozen).unwrap();
    std::fs::write(format!("{out_dir}/{tag}-frozen.ron"), &ron).unwrap();
    // Top-level and nested record keys, in order.
    let keys: Vec<&str> = ron
        .split(|c: char| c == '(' || c == ',')
        .filter_map(|p| p.split_once(':').map(|(k, _)| k.trim()))
        .filter(|k| k.chars().all(|c| c.is_ascii_lowercase() || c == '_') && !k.is_empty())
        .collect();
    let mut uniq: Vec<&str> = Vec::new();
    for k in keys {
        if !uniq.contains(&k) {
            uniq.push(k);
        }
    }
    writeln!(r, "[{tag}] frozen RON {} bytes; keys {}", ron.len(), uniq.join(",")).unwrap();

    // Load the other tree's record, when given.
    if let Ok(path) = std::env::var("PARITY_LOAD") {
        let text = std::fs::read_to_string(&path).unwrap();
        match ron::from_str::<FrozenAsteroid>(&text) {
            Err(e) => writeln!(r, "[{tag}] LOAD {path}: refused: {e}").unwrap(),
            Ok(other) => {
                let mut app2 = make_app();
                let geometry = prepare_frozen_asteroid(&other);
                let e = {
                    let world = app2.world_mut();
                    let e = world.spawn(Transform::default()).id();
                    {
                        let mut commands = world.commands();
                        thaw_asteroid(&mut commands.entity(e), other, geometry);
                    }
                    world.flush();
                    e
                };
                app2.update();
                let n2 = node_of(app2.world(), e);
                let w2 = app2.world();
                let m2 = w2.get::<DamageMarks>(n2).unwrap();
                let mut mk2 = String::new();
                for m in &m2.0 {
                    writeln!(mk2, "{:?} {:?} {:?} {:?}", m.at.x.to_bits(), m.at.y.to_bits(), m.at.z.to_bits(), m.radius.to_bits()).unwrap();
                }
                let f2 = w2.get::<AsteroidField>(n2).map(|f| f.solid().solid_volume());
                writeln!(r, "[{tag}] LOAD {path}: ok; marks {} fnv {:016x}; solid {:?}; collider {}; BodyRadius {:.4}", m2.0.len(), fnv(&mk2), f2, collider_line(w2, n2, scale), w2.get::<BodyRadius>(e).unwrap().0).unwrap();
            }
        }
    }
    print!("{r}");
    std::fs::write(format!("{out_dir}/{tag}-report.txt"), &r).unwrap();
}
