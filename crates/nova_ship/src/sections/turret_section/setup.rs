//! Building a turret: spawning the joint tree from its config and pushing
//! live config edits back onto the spawned children.

use std::time::Duration;

use bevy::prelude::*;

use super::*;

/// Recursively spawn one entity per [`TurretJoint`] node, returning the spawned
/// entity. Articulated joints (axis Some) carry a [`SmoothLookRotation`]; a
/// joint with a `muzzle` also gets the muzzle bundle and its entity is recorded
/// in `muzzles`. Children are added as child entities in DFS order.
///
/// Collapsing the old base+rotator PAIR into ONE entity is safe because
/// [`SmoothLookRotation`] does not read `Transform` (verified): a single entity
/// carries both the offset `Transform` (with the axis's zero-angle rotation) and
/// the controller, and the sync system writes the hinge rotation back onto the
/// SAME transform. The composed math `parent * T(offset) * R(theta) * ...` is
/// identical to the old two-entity chain.
fn spawn_turret_joint(
    commands: &mut Commands,
    turret: Entity,
    joint: &TurretJoint,
    muzzles: &mut Vec<Entity>,
) -> Entity {
    // A hinge needs a non-zero, finite axis: `sync_turret_joint_rotation` and the
    // aim solver normalize it, so a zero/NaN axis would spread NaN through the
    // transform. The content lint (`lint_section_config`) rejects this at author
    // time; here is the runtime backstop for a turret built in code or a mod that
    // bypasses the lint - a degenerate axis degrades to a FIXED joint (marker
    // axis `None`, no controller) instead of NaN.
    let hinge_axis = joint
        .axis
        .filter(|a| a.is_finite() && a.length_squared() > 1e-12);
    if joint.axis.is_some() && hinge_axis.is_none() {
        warn!(
            "spawn_turret_joint: turret {:?} has a degenerate hinge axis {:?}; \
             treating the joint as fixed",
            turret, joint.axis
        );
    }

    // The authored name is the joint's animation-rig handle: a
    // `SectionAnimation` track resolves it by prefix exactly like a scene
    // node, which is how the stow lift joint gets driven.
    let name = joint
        .name
        .clone()
        .unwrap_or_else(|| "Turret Joint".to_string());
    let mut entity = commands.spawn((
        Name::new(name),
        TurretSectionPartOf(turret),
        TurretJointRenderMesh(joint.render_mesh.clone()),
        TurretJointRenderMeshTransform(joint.render_mesh_transform),
        Transform::from_translation(joint.offset),
        Visibility::Inherited,
    ));

    if let Some(axis) = hinge_axis {
        entity.insert((
            SmoothLookRotation {
                axis,
                initial: 0.0,
                speed: joint.speed,
                min: joint.min,
                max: joint.max,
            },
            TurretJointAimHeading::default(),
        ));
    }

    if let Some(muzzle) = &joint.muzzle {
        // `fire_rate` is an unvalidated authored f32: 0.0 gives +inf, and
        // `Duration::from_secs_f32(inf)` PANICS the moment the ship spawns.
        // Same clamp the retune path already carried.
        let interval = 1.0 / muzzle.fire_rate.max(f32::EPSILON);
        let mut timer = Timer::from_seconds(interval, TimerMode::Once);
        timer.finish(); // Ready to fire immediately
        entity.insert((
            TurretSectionBarrelMuzzleMarker,
            TurretSectionBarrelFireState(timer),
            TurretSectionBarrelMuzzleEffect(muzzle.muzzle_effect.clone()),
        ));
    }

    // Add the marker LAST: the render observer keys on `Add, TurretJointMarker`
    // and reads the muzzle marker to skip fire points, so the muzzle bundle must
    // already be on the entity when the marker lands.
    entity.insert(TurretJointMarker { axis: hinge_axis });

    let id = entity.id();

    if joint.muzzle.is_some() {
        muzzles.push(id);
    }

    for child in &joint.children {
        let child_id = spawn_turret_joint(commands, turret, child, muzzles);
        commands.entity(id).add_child(child_id);
    }

    id
}

pub(super) fn insert_turret_section(
    add: On<Add<TurretSectionMarker>>,
    mut commands: Commands,
    q_config: Query<&TurretSectionConfigHelper, With<TurretSectionMarker>>,
) {
    let turret = add.entity;
    trace!("insert_turret_section: entity {:?}", turret);

    let Ok(config) = q_config.get(turret) else {
        error!(
            "insert_turret_section: entity {:?} not found in q_config",
            turret
        );
        return;
    };
    let config = (**config).clone();

    let mut muzzles = Vec::new();
    let root = spawn_turret_joint(&mut commands, turret, &config.root, &mut muzzles);

    // The section-wide fire/aim path drives ALL muzzles; the FIRST is the
    // PRIMARY, kept in `TurretSectionMuzzleEntity` for the single-point
    // consumers (the aim-point lead solve, AI gate).
    // A well-formed tree has at least one muzzle joint.
    let Some((&muzzle, _)) = muzzles.split_first() else {
        error!(
            "insert_turret_section: turret {:?} tree has no muzzle joint",
            turret
        );
        return;
    };

    // Snapshot the authorable fire sound (unresolved) onto the turret, like the
    // render-mesh refs; the audio module resolves + plays it (see
    // [`TurretSectionFireSound`]). `None` leaves the observer on the bank cue.
    commands
        .entity(turret)
        .insert((
            TurretSectionMuzzleEntity(muzzle),
            TurretSectionMuzzles(muzzles.clone()),
            TurretSectionFireSound(config.fire_sound.clone()),
            TurretSectionDryFireSound(config.dry_fire_sound.clone()),
            TurretSectionStowSounds {
                open: config.stow_open_sound.clone(),
                close: config.stow_close_sound.clone(),
            },
        ))
        .add_child(root);

    // What this mount can BEAR ON, solved once from the tree it was just built
    // from. A tree the solver does not recognise gets no component and is
    // treated as able to bear anywhere (see [`TurretSectionArc`]).
    if let Some(arc) = TurretSectionArc::from_tree(&config.root) {
        commands.entity(turret).insert(arc);
    }

    // Opt-in finite ammo: a magazine on the turret SECTION entity (the one
    // `shoot_spawn_projectile` queries), so the fire loop spends and gates on it
    // with the query it already runs. `Unlimited` leaves the turret unlimited.
    if let Some(capacity) = config.ammunition.rounds() {
        commands.entity(turret).insert(SectionAmmo::new(capacity));
        // Auto-reload rides on the magazine: only a finite turret can reload,
        // so an `Unlimited` one with an authored batch gets none (and the
        // content lint refuses that pairing).
        if let Some(reload) = config.reload.batch() {
            commands
                .entity(turret)
                .insert(SectionReload::from_config(reload, config.ammo.clone()));
        }
    }
}

/// Every hinge of a turret's joint tree when its body froze: identity plus
/// commanded and current angle, in tree order, with no `Entity` in it. Empty
/// for a section that builds no turret joints.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct FrozenTurretHinges(Vec<FrozenHinge>);

/// One hinge when its turret froze. `name` and `axis` identify it, so a thaw
/// onto a differently built tree fails instead of posing the wrong joint.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
struct FrozenHinge {
    name: String,
    axis: Vec3,
    target: f32,
    output: f32,
}

impl FrozenTurretHinges {
    /// Capture every hinge of `section`'s joint tree.
    ///
    /// # Panics
    ///
    /// When a hinge carries no `Name`, [`SmoothLookRotationTarget`] or
    /// [`SmoothLookRotationOutput`]: [`insert_turret_section`] names every
    /// joint and the look controller's insert observer gives every hinge both
    /// angles, so that would mean the tree changed shape under this snapshot.
    pub fn freeze(world: &World, section: Entity) -> Self {
        Self(
            turret_hinges(world, section)
                .into_iter()
                .map(|hinge| {
                    let (name, axis) = hinge_identity(world, hinge);
                    let (Some(target), Some(output)) = (
                        world.get::<SmoothLookRotationTarget>(hinge),
                        world.get::<SmoothLookRotationOutput>(hinge),
                    ) else {
                        panic!("FrozenTurretHinges::freeze: hinge {hinge:?} carries no angles");
                    };
                    FrozenHinge {
                        name: name.to_string(),
                        axis,
                        target: **target,
                        output: **output,
                    }
                })
                .collect(),
        )
    }

    /// Land every hinge of `section`'s freshly built joint tree at the angles
    /// this snapshot recorded, and pose each hinge's `Transform` at its
    /// current angle. The joint sync poses a hinge only after the aim chain
    /// of a tick, so without the pose the first aim after a Load built its
    /// muzzle ray from the fresh tree's rest pose.
    ///
    /// # Panics
    ///
    /// When the tree holds a different hinge count, a hinge at the same tree
    /// position has another name or axis, or a hinge carries no angles: the
    /// tree was built from another design, or not built yet.
    pub fn thaw(&self, world: &mut World, section: Entity) {
        let hinges = turret_hinges(world, section);
        assert_eq!(
            hinges.len(),
            self.0.len(),
            "FrozenTurretHinges::thaw: section {section:?} hinge count differs from the frozen tree"
        );
        for (hinge, frozen) in hinges.into_iter().zip(&self.0) {
            let (name, axis) = hinge_identity(world, hinge);
            assert!(
                name == frozen.name && axis == frozen.axis,
                "FrozenTurretHinges::thaw: hinge {hinge:?} is {name:?} on {axis}, frozen {:?} on {}",
                frozen.name,
                frozen.axis
            );
            let Some(mut target) = world.get_mut::<SmoothLookRotationTarget>(hinge) else {
                panic!("FrozenTurretHinges::thaw: hinge {hinge:?} carries no target");
            };
            **target = frozen.target;
            let Some(mut output) = world.get_mut::<SmoothLookRotationOutput>(hinge) else {
                panic!("FrozenTurretHinges::thaw: hinge {hinge:?} carries no output");
            };
            **output = frozen.output;
            let Some(axis) = world
                .get::<TurretJointMarker>(hinge)
                .and_then(|joint| joint.axis)
            else {
                panic!("FrozenTurretHinges::thaw: hinge {hinge:?} carries no joint axis");
            };
            let Some(mut transform) = world.get_mut::<Transform>(hinge) else {
                panic!("FrozenTurretHinges::thaw: hinge {hinge:?} carries no transform");
            };
            transform.rotation = super::aim::joint_rotation(axis, frozen.output);
        }
    }
}

/// `section`'s hinges in depth-first tree order: the joints of this turret
/// that carry a [`SmoothLookRotation`]. The walk descends only through the
/// turret's own joints, the order [`insert_turret_section`] spawns them in.
fn turret_hinges(world: &World, section: Entity) -> Vec<Entity> {
    fn walk(world: &World, section: Entity, parent: Entity, hinges: &mut Vec<Entity>) {
        let Some(children) = world.get::<Children>(parent) else {
            return;
        };
        for child in children.iter() {
            if world
                .get::<TurretSectionPartOf>(child)
                .is_none_or(|part_of| **part_of != section)
            {
                continue;
            }
            if world.get::<SmoothLookRotation>(child).is_some() {
                hinges.push(child);
            }
            walk(world, section, child, hinges);
        }
    }
    let mut hinges = Vec::new();
    walk(world, section, section, &mut hinges);
    hinges
}

/// A hinge's joint name and axis.
///
/// # Panics
///
/// When `hinge` carries no `Name` or [`SmoothLookRotation`].
fn hinge_identity(world: &World, hinge: Entity) -> (&str, Vec3) {
    let (Some(name), Some(look)) = (
        world.get::<Name>(hinge),
        world.get::<SmoothLookRotation>(hinge),
    ) else {
        panic!("hinge_identity: hinge {hinge:?} carries no Name or SmoothLookRotation");
    };
    (name.as_str(), look.axis)
}

/// Every muzzle's fire cooldown of a turret when its body froze, in
/// [`TurretSectionMuzzles`] order. Empty for a section that builds no turret.
/// The interval is not kept: the thawed design builds it again from its fire
/// rate.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct FrozenTurretMuzzles(Vec<FrozenMuzzleClock>);

/// One muzzle's [`TurretSectionBarrelFireState`] when its body froze.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
struct FrozenMuzzleClock {
    /// The time the timer had run.
    elapsed: Duration,
    /// Whether the timer reached its interval on the tick before the save
    /// ([`Timer::just_finished`]).
    just_finished: bool,
}

impl FrozenTurretMuzzles {
    /// Capture every muzzle cooldown of `section`.
    ///
    /// # Panics
    ///
    /// When a muzzle carries no [`TurretSectionBarrelFireState`]:
    /// [`insert_turret_section`] gives every muzzle one.
    pub fn freeze(world: &World, section: Entity) -> Self {
        let Some(muzzles) = world.get::<TurretSectionMuzzles>(section) else {
            return Self(Vec::new());
        };
        Self(
            muzzles
                .iter()
                .map(|&muzzle| {
                    let Some(fire) = world.get::<TurretSectionBarrelFireState>(muzzle) else {
                        panic!("FrozenTurretMuzzles::freeze: muzzle {muzzle:?} carries no timer");
                    };
                    FrozenMuzzleClock {
                        elapsed: fire.elapsed(),
                        just_finished: fire.just_finished(),
                    }
                })
                .collect(),
        )
    }

    /// Run every muzzle timer of `section`'s freshly built tree to the time
    /// this snapshot recorded. A time at or past the interval leaves the
    /// muzzle ready, and just ready only when the tick before the save
    /// reached it.
    ///
    /// # Panics
    ///
    /// When the tree holds a different muzzle count, or a muzzle carries no
    /// timer: the tree was built from another design, or not built yet.
    pub fn thaw(&self, world: &mut World, section: Entity) {
        let muzzles = world
            .get::<TurretSectionMuzzles>(section)
            .map(|muzzles| muzzles.0.clone())
            .unwrap_or_default();
        assert_eq!(
            muzzles.len(),
            self.0.len(),
            "FrozenTurretMuzzles::thaw: section {section:?} muzzle count differs from the frozen \
             tree"
        );
        for (muzzle, clock) in muzzles.into_iter().zip(&self.0) {
            let Some(mut fire) = world.get_mut::<TurretSectionBarrelFireState>(muzzle) else {
                panic!("FrozenTurretMuzzles::thaw: muzzle {muzzle:?} carries no timer");
            };
            fire.reset();
            if clock.elapsed >= fire.duration() {
                fire.finish();
                if !clock.just_finished {
                    // A finished timer's next tick clears the latch only.
                    fire.tick(Duration::ZERO);
                }
            } else {
                fire.set_elapsed(clock.elapsed);
            }
        }
    }
}

/// Push live edits of a turret's [`TurretSectionConfigHelper`] onto everything
/// that snapshots it when the turret is built, so retuning takes effect
/// immediately (the turret range example's sliders, or the editor): the child
/// entities' rotator speeds, pitch limits and fire rate, and the turret's own
/// [`TurretEngineFigures`]. Gated on `Changed` so it costs nothing when nothing
/// is being tuned - which is what keeps the SI-to-engine conversion out of the
/// aim and fire loops that read the figures every tick.
pub(super) fn apply_turret_config_to_children(
    mut q_turret: Query<
        (
            &TurretSectionConfigHelper,
            &mut TurretEngineFigures,
            &Children,
        ),
        (
            With<TurretSectionMarker>,
            Changed<TurretSectionConfigHelper>,
        ),
    >,
    q_children: Query<&Children>,
    mut q_joint: Query<(
        Option<&mut SmoothLookRotation>,
        Option<&mut TurretSectionBarrelFireState>,
    )>,
) {
    // Match each config node to its joint entity by tree POSITION (DFS order):
    // `insert_turret_section` spawns children in `joint.children` order, so the
    // config tree and the entity tree walk in lockstep.
    fn apply_node(
        joint: &TurretJoint,
        entity: Entity,
        q_children: &Query<&Children>,
        q_joint: &mut Query<(
            Option<&mut SmoothLookRotation>,
            Option<&mut TurretSectionBarrelFireState>,
        )>,
    ) {
        if let Ok((rotation, fire_state)) = q_joint.get_mut(entity) {
            if let (Some(axis), Some(mut rotation)) = (joint.axis, rotation) {
                rotation.axis = axis;
                rotation.speed = joint.speed;
                rotation.min = joint.min;
                rotation.max = joint.max;
            }
            if let (Some(muzzle), Some(mut fire_state)) = (&joint.muzzle, fire_state) {
                let interval = 1.0 / muzzle.fire_rate.max(f32::EPSILON);
                fire_state.0.set_duration(Duration::from_secs_f32(interval));
            }
        }

        // Recurse over the matching child entities (skipping non-joint children
        // like render meshes/effects, which are appended AFTER the joint kids).
        let joint_children: Vec<Entity> = q_children
            .get(entity)
            .map(|c| c.iter().collect())
            .unwrap_or_default();
        for (child_joint, &child_entity) in joint.children.iter().zip(joint_children.iter()) {
            apply_node(child_joint, child_entity, q_children, q_joint);
        }
    }

    for (config, mut figures, children) in &mut q_turret {
        let derived = TurretEngineFigures::of(config);
        if *figures != derived {
            *figures = derived;
        }
        // The turret section entity has exactly one joint child: the tree root
        // (render children are added to the joint entities, not the section).
        if let Some(&root) = children.iter().collect::<Vec<_>>().first() {
            apply_node(&config.root, root, &q_children, &mut q_joint);
        }
    }
}
