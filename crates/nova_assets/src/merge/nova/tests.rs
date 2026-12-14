//! Parity probe for the `.nova` section contract: every shipped RON base
//! section, split into a `.nova` section and a RON presentation, formatted,
//! parsed and composed again, is the section it came from.
//!
//! The splitter is the inverse of [`section`]. It destructures every config
//! field, so a new field fails to compile here until the split maps it.

use nova_lang::prelude::{format_nova, parse_nova, Decl, NovaFile, Span};
use serde_json::Value;

use super::*;

const BASE_SECTIONS: &str = include_str!("../../../../../assets/base/sections/base.content.ron");

fn num(v: f32) -> f64 {
    f64::from(v)
}

fn arr(v: Vec3) -> [f64; 3] {
    [num(v.x), num(v.y), num(v.z)]
}

fn magazine(ammo: AmmoCapacity, reload: ReloadConfig) -> Result<ast::Magazine, String> {
    match (ammo, reload) {
        (AmmoCapacity::Unlimited, ReloadConfig::Disabled) => Ok(ast::Magazine::Unlimited),
        (AmmoCapacity::Limited(capacity), reload) => Ok(ast::Magazine::Limited {
            capacity,
            reload: match reload {
                ReloadConfig::Disabled => None,
                ReloadConfig::Batch(SectionReloadConfig { delay, amount }) => {
                    Some(ast::BatchReload {
                        delay_secs: num(delay),
                        amount,
                    })
                }
            },
        }),
        (ammo, reload) => Err(format!(
            "magazine {ammo:?} with {reload:?} has no .nova form"
        )),
    }
}

/// The rig of `joint` and the `.nova` pivots and muzzles that tune it. A
/// pivot role is its axis name; a second pivot on one axis is numbered.
fn split_rig(
    joint: &TurretJoint,
    pivots: &mut Vec<ast::TurretPivotDecl>,
    muzzles: &mut Vec<ast::TurretMuzzleDecl>,
) -> Result<TurretRigJoint, String> {
    let TurretJoint {
        offset,
        axis,
        speed,
        min,
        max,
        render_mesh,
        render_mesh_transform,
        muzzle,
        name,
        children,
    } = joint;
    let pivot = match axis {
        None => {
            if *speed != default_joint_speed() || min.is_some() || max.is_some() {
                return Err(format!(
                    "a fixed joint carries speed {speed} or an arc; .nova tunes pivots only"
                ));
            }
            None
        }
        Some(axis) => {
            let stem = if *axis == Vec3::Y {
                "yaw"
            } else if *axis == Vec3::X {
                "pitch"
            } else {
                "pivot"
            };
            let taken = pivots
                .iter()
                .filter(|pivot| pivot.role.starts_with(stem))
                .count();
            let role = if taken == 0 {
                stem.to_owned()
            } else {
                format!("{stem}_{}", taken + 1)
            };
            let degrees = |radians: f32| num(radians).to_degrees();
            pivots.push(ast::TurretPivotDecl {
                role: role.clone(),
                speed_deg_s: degrees(*speed),
                min_deg: min.map(degrees),
                max_deg: max.map(degrees),
            });
            Some(TurretPivot { role, axis: *axis })
        }
    };
    let muzzle = muzzle.as_ref().map(|muzzle| {
        let MuzzleConfig {
            id,
            fire_rate,
            muzzle_effect,
        } = muzzle;
        muzzles.push(ast::TurretMuzzleDecl {
            id: id.clone(),
            rpm: num(*fire_rate) * 60.0,
        });
        MuzzlePresentation {
            id: id.clone(),
            muzzle_effect: muzzle_effect.clone(),
        }
    });
    Ok(TurretRigJoint {
        offset: *offset,
        pivot,
        render_mesh: render_mesh.clone(),
        render_mesh_transform: *render_mesh_transform,
        muzzle,
        name: name.clone(),
        children: children
            .iter()
            .map(|child| split_rig(child, pivots, muzzles))
            .collect::<Result<_, _>>()?,
    })
}

/// `config` as a `.nova` section and its RON presentation.
fn split(config: &SectionConfig) -> Result<(ast::SectionDecl, SectionPresentation), String> {
    let BaseSectionConfig {
        id,
        name,
        description,
        health,
        density,
        collider,
        link_points,
        destroy_sound,
        strip_yield,
        strip_keep,
        hide_in_editor,
        damage_effects,
        animations,
    } = &config.base;
    let collider = match collider.unwrap_or(SectionCollider::Cuboid { size: Vec3::ONE }) {
        SectionCollider::Cuboid { size } => ast::ColliderShape::Cuboid(arr(size)),
        SectionCollider::Sphere { radius } => ast::ColliderShape::Sphere(num(radius)),
        SectionCollider::Capsule { radius, length } => ast::ColliderShape::Capsule {
            radius: num(radius),
            length: num(length),
        },
        SectionCollider::Cylinder { radius, height } => ast::ColliderShape::Cylinder {
            radius: num(radius),
            height: num(height),
        },
    };
    let link_points = if *link_points == unit_cube_link_points() {
        ast::LinkPointsSpec::AllSixFaces
    } else {
        ast::LinkPointsSpec::Sockets(
            link_points
                .iter()
                .map(|point| ast::LinkSocket {
                    pos: arr(point.position),
                    normal: arr(point.normal),
                })
                .collect(),
        )
    };
    let (kind, art) = match &config.kind {
        SectionKind::Hull(HullSectionConfig {
            render_mesh,
            render_mesh_transform,
        }) => (
            ast::SectionKind::Hull,
            SectionPresentationType::Hull(MeshPresentation {
                render_mesh: render_mesh.clone(),
                render_mesh_transform: *render_mesh_transform,
            }),
        ),
        SectionKind::Thruster(ThrusterSectionConfig {
            magnitude,
            render_mesh,
            render_mesh_transform,
            loop_sound,
            exhaust,
        }) => (
            ast::SectionKind::Thruster {
                magnitude: num(*magnitude),
            },
            SectionPresentationType::Thruster(ThrusterPresentation {
                mesh: MeshPresentation {
                    render_mesh: render_mesh.clone(),
                    render_mesh_transform: *render_mesh_transform,
                },
                loop_sound: loop_sound.clone(),
                exhaust: exhaust.clone(),
            }),
        ),
        SectionKind::Controller(ControllerSectionConfig {
            steering_lag,
            max_torque,
            render_mesh,
            render_mesh_transform,
        }) => (
            ast::SectionKind::Controller {
                torque: num(*max_torque),
                steering_lag_secs: num(*steering_lag),
            },
            SectionPresentationType::Controller(MeshPresentation {
                render_mesh: render_mesh.clone(),
                render_mesh_transform: *render_mesh_transform,
            }),
        ),
        SectionKind::Turret(TurretSectionConfig {
            ammo,
            root,
            muzzle_speed,
            projectile_lifetime,
            bullet_damage,
            bullet_kind,
            projectile_render_mesh,
            fire_sound,
            dry_fire_sound,
            stow_open_sound,
            stow_close_sound,
            ammunition,
            reload,
        }) => {
            let (mut pivots, mut muzzles) = (Vec::new(), Vec::new());
            let rig = split_rig(root, &mut pivots, &mut muzzles)?;
            (
                ast::SectionKind::Turret {
                    ammo: ast::SlashId::new(ammo.as_str()),
                    muzzle_speed_mps: num(muzzle_speed.0),
                    range_m: num(*projectile_lifetime) * num(muzzle_speed.0),
                    damage: num(*bullet_damage),
                    damage_type: match bullet_kind {
                        DamageType::Kinetic => ast::BulletDamageType::Kinetic,
                        DamageType::Pierce => ast::BulletDamageType::Pierce,
                        other => return Err(format!("bullet kind {other:?} has no .nova form")),
                    },
                    magazine: magazine(*ammunition, *reload)?,
                    pivots,
                    muzzles,
                },
                SectionPresentationType::Turret(TurretPresentation {
                    rig,
                    projectile_render_mesh: projectile_render_mesh.clone(),
                    fire_sound: fire_sound.clone(),
                    dry_fire_sound: dry_fire_sound.clone(),
                    stow_open_sound: stow_open_sound.clone(),
                    stow_close_sound: stow_close_sound.clone(),
                }),
            )
        }
        SectionKind::Torpedo(TorpedoSectionConfig {
            ammo,
            render_mesh,
            render_mesh_transform,
            projectile_render_mesh,
            spawn_offset,
            spawn_rotation,
            spawn_recess,
            fire_rate,
            spawner_speed,
            projectile_lifetime,
            arm_time,
            arm_distance,
            ignition_delay,
            nav_constant,
            linear_damping,
            blast_radius,
            blast_damage,
            blast_effect,
            launch_effect,
            launch_sound,
            door_sound,
            detonation_sound,
            dud_sound,
            intercept_sound,
            ignition_sound,
            reload_sound,
            projectile_health,
            torpedo_type:
                TorpedoTypeConfig {
                    name: torpedo_name,
                    tint,
                    max_speed,
                    weave_angle,
                    weave_rate,
                },
            ammunition,
            reload,
        }) => (
            ast::SectionKind::Torpedo {
                ammo: ast::SlashId::new(ammo.as_str()),
                rpm: num(*fire_rate) * 60.0,
                launch_speed_mps: num(spawner_speed.0),
                range_m: num(*projectile_lifetime) * num(max_speed.0),
                max_speed_mps: num(max_speed.0),
                arm_secs: num(*arm_time),
                arm_distance_m: num(arm_distance.0),
                ignition_delay_secs: num(*ignition_delay),
                nav_constant: num(*nav_constant),
                linear_damping: num(*linear_damping),
                blast_radius_m: num(blast_radius.0),
                blast_damage: num(*blast_damage),
                health: num(*projectile_health),
                weave_angle_deg: num(*weave_angle).to_degrees(),
                weave_rate_deg_s: num(*weave_rate).to_degrees(),
                magazine: magazine(*ammunition, *reload)?,
            },
            SectionPresentationType::Torpedo(TorpedoPresentation {
                mesh: MeshPresentation {
                    render_mesh: render_mesh.clone(),
                    render_mesh_transform: *render_mesh_transform,
                },
                projectile_render_mesh: projectile_render_mesh.clone(),
                spawn_offset: *spawn_offset,
                spawn_rotation: *spawn_rotation,
                spawn_recess: *spawn_recess,
                torpedo_name: torpedo_name.clone(),
                torpedo_tint: *tint,
                blast_effect: blast_effect.clone(),
                launch_effect: launch_effect.clone(),
                launch_sound: launch_sound.clone(),
                door_sound: door_sound.clone(),
                detonation_sound: detonation_sound.clone(),
                dud_sound: dud_sound.clone(),
                intercept_sound: intercept_sound.clone(),
                ignition_sound: ignition_sound.clone(),
                reload_sound: reload_sound.clone(),
            }),
        ),
        SectionKind::Railgun(RailgunSectionConfig {
            ammo,
            render_mesh,
            render_mesh_transform,
            muzzle_offset,
            charge_seconds,
            slug_speed,
            slug_damage,
            slug_power,
            rake_radius,
            slug_lifetime,
            recoil_impulse,
            fire_sound,
            charge_sound,
            reload_sound,
            impact_sound,
            ammunition,
            reload,
        }) => (
            ast::SectionKind::Railgun {
                ammo: ast::SlashId::new(ammo.as_str()),
                charge_secs: num(*charge_seconds),
                speed_mps: num(slug_speed.0),
                range_m: num(*slug_lifetime) * num(slug_speed.0),
                damage: num(*slug_damage),
                power: num(*slug_power),
                rake_radius_m: rake_radius.map(|radius| num(radius.0)),
                recoil: num(*recoil_impulse),
                magazine: magazine(*ammunition, *reload)?,
            },
            SectionPresentationType::Railgun(RailgunPresentation {
                mesh: MeshPresentation {
                    render_mesh: render_mesh.clone(),
                    render_mesh_transform: *render_mesh_transform,
                },
                muzzle_offset: *muzzle_offset,
                fire_sound: fire_sound.clone(),
                charge_sound: charge_sound.clone(),
                reload_sound: reload_sound.clone(),
                impact_sound: impact_sound.clone(),
            }),
        ),
        SectionKind::Docking(DockingSectionConfig {
            render_mesh,
            render_mesh_transform,
            clamp_sound,
            release_sound,
            capture_distance,
            capture_angle,
            maximum_relative_speed,
            maximum_relative_angular_speed,
        }) => (
            ast::SectionKind::Docking {
                capture_radius_m: num(capture_distance.0),
                capture_angle_deg: num(*capture_angle),
                max_speed_mps: num(maximum_relative_speed.0),
                max_angular_speed_deg_s: num(*maximum_relative_angular_speed),
            },
            SectionPresentationType::Docking(DockingPresentation {
                mesh: MeshPresentation {
                    render_mesh: render_mesh.clone(),
                    render_mesh_transform: *render_mesh_transform,
                },
                clamp_sound: clamp_sound.clone(),
                release_sound: release_sound.clone(),
            }),
        ),
        SectionKind::CargoIntake(CargoIntakeSectionConfig {
            render_mesh,
            render_mesh_transform,
            canister_mesh,
            door_sound,
            eject_sound,
            take_sound,
            capture_gap,
            aperture_width,
            aperture_height,
            eject_speed,
            pull_range,
            pull_speed,
        }) => (
            ast::SectionKind::CargoIntake {
                reach_m: num(pull_range.0),
                pull_speed_mps: num(pull_speed.0),
                capture_gap_m: num(capture_gap.0),
                aperture_width_m: num(aperture_width.0),
                aperture_height_m: num(aperture_height.0),
                eject_speed_mps: num(eject_speed.0),
            },
            SectionPresentationType::CargoIntake(CargoIntakePresentation {
                render_mesh: render_mesh.clone(),
                render_mesh_transform: *render_mesh_transform,
                canister_mesh: canister_mesh.clone(),
                door_sound: door_sound.clone(),
                eject_sound: eject_sound.clone(),
                take_sound: take_sound.clone(),
            }),
        ),
        SectionKind::Mining(MiningSectionConfig {
            render_mesh,
            render_mesh_transform,
            pulse_sound,
            refusal_sound,
            door_open_sound,
            door_close_sound,
            reach,
            pulse_interval_seconds,
            carve_radius_cells,
        }) => (
            ast::SectionKind::Mining {
                range_m: num(reach.0),
                pulse_interval_secs: num(*pulse_interval_seconds),
                carve_radius_cells: num(*carve_radius_cells),
            },
            SectionPresentationType::Mining(MiningPresentation {
                render_mesh: render_mesh.clone(),
                render_mesh_transform: *render_mesh_transform,
                pulse_sound: pulse_sound.clone(),
                refusal_sound: refusal_sound.clone(),
                door_open_sound: door_open_sound.clone(),
                door_close_sound: door_close_sound.clone(),
            }),
        ),
    };
    Ok((
        ast::SectionDecl {
            id: ast::SlashId::new(id.as_str()),
            name: name.clone(),
            description: description.clone(),
            health: num(*health),
            density: num(*density),
            collider,
            link_points,
            strip_yield: strip_yield.map(num),
            strip_keep: strip_keep.as_ref().map(|id| ast::SlashId::new(id.as_str())),
            kind,
            span: Span::default(),
        },
        SectionPresentation {
            id: id.clone(),
            destroy_sound: destroy_sound.clone(),
            hide_in_editor: *hide_in_editor,
            damage_effects: damage_effects.clone(),
            animations: animations.clone(),
            kind: art,
        },
    ))
}

/// Every place `a` and `b` differ beyond float rounding, as JSON paths.
fn differences(path: &str, a: &Value, b: &Value, out: &mut Vec<String>) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            if (x - y).abs() > 1e-5 * x.abs().max(y.abs()).max(1.0) {
                out.push(format!("{path}: {x} != {y}"));
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for (index, (x, y)) in x.iter().zip(y).enumerate() {
                differences(&format!("{path}[{index}]"), x, y, out);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            for key in x.keys().chain(y.keys()).collect::<BTreeSet<_>>() {
                match (x.get(key), y.get(key)) {
                    (Some(x), Some(y)) => differences(&format!("{path}.{key}"), x, y, out),
                    (x, y) => out.push(format!("{path}.{key}: {x:?} != {y:?}")),
                }
            }
        }
        _ if a == b => {}
        _ => out.push(format!("{path}: {a} != {b}")),
    }
}

#[test]
fn every_shipped_base_section_splits_into_nova_and_presentation_and_composes_back() {
    let content: Vec<Content> = ron::from_str(BASE_SECTIONS).expect("the base sections parse");
    let sections: Vec<&SectionConfig> = content
        .iter()
        .filter_map(|item| match item {
            Content::Section(config) => Some(config.as_ref()),
            _ => None,
        })
        .collect();
    let mut faults = Vec::new();
    for config in &sections {
        let id = config.base.id.as_str();
        let (decl, presentation) = match split(config) {
            Ok(split) => split,
            Err(fault) => {
                faults.push(format!("{id}: split: {fault}"));
                continue;
            }
        };
        let source = format_nova(&NovaFile {
            mod_header: None,
            decls: vec![Decl::Section(decl)],
        });
        let parsed = match parse_nova(&source) {
            Ok(file) => file,
            Err(error) => {
                faults.push(format!("{id}: parse: {error}\n{source}"));
                continue;
            }
        };
        let [Decl::Section(decl)] = parsed.decls.as_slice() else {
            faults.push(format!("{id}: the formatted file is not one section"));
            continue;
        };
        let composed = match section(decl, &presentation) {
            Ok(composed) => composed,
            Err(error) => {
                faults.push(format!("{id}: compose: {error}"));
                continue;
            }
        };
        // A section with no collider is a unit cube; `.nova` always names one.
        // A `.nova` socket list numbers its sockets; only the unit cube keeps
        // its face names. Socket ids are labels (lint messages, editor
        // callouts), so the probe compares positions and normals.
        let mut expected = (*config).clone();
        expected
            .base
            .collider
            .get_or_insert(SectionCollider::Cuboid { size: Vec3::ONE });
        if let ast::LinkPointsSpec::Sockets(_) = decl.link_points {
            for (index, point) in expected.base.link_points.iter_mut().enumerate() {
                point.id = format!("socket_{index}");
            }
        }
        let mut found = Vec::new();
        differences(
            id,
            &serde_json::to_value(&expected).expect("serialize"),
            &serde_json::to_value(&composed).expect("serialize"),
            &mut found,
        );
        faults.extend(found);
        if let Err(error) = lint_section_config(&composed, "base")
            .into_iter()
            .filter(|issue| issue.severity == LintSeverity::Error)
            .map(|issue| issue.message)
            .reduce(|a, b| format!("{a}; {b}"))
            .map_or(Ok(()), Err)
        {
            faults.push(format!("{id}: lint: {error}"));
        }
    }
    println!(
        "parity probe: {} base sections, {} faults",
        sections.len(),
        faults.len()
    );
    assert!(!sections.is_empty(), "the base ships sections");
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}
