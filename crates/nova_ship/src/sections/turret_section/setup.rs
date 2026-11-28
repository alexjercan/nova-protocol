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
            commands.entity(turret).insert(SectionReload::from_config(
                reload,
                TurretSectionConfig::RELOAD_ITEM.into(),
            ));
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

#[cfg(test)]
mod tests {
    use nova_events::prelude::MetersPerSecond;

    use super::{super::test_support::*, *};

    /// The mutable config joint whose hinge axis is roughly `axis` (DFS order).
    fn config_joint_mut(root: &mut TurretJoint, axis: Vec3) -> Option<&mut TurretJoint> {
        if root
            .axis
            .is_some_and(|a| a.normalize().dot(axis.normalize()) > 0.99)
        {
            return Some(root);
        }
        root.children
            .iter_mut()
            .find_map(|c| config_joint_mut(c, axis))
    }

    /// The articulated joint entity of `turret` whose axis is roughly `axis`.
    fn joint_entity_with_axis(app: &App, turret: Entity, axis: Vec3) -> Entity {
        let world = app.world();
        let mut best = None;
        // Every joint entity carries TurretSectionPartOf(turret) + a marker.
        for entity in world.iter_entities() {
            let id = entity.id();
            let Some(part_of) = world.get::<TurretSectionPartOf>(id) else {
                continue;
            };
            if **part_of != turret {
                continue;
            }
            let Some(marker) = world.get::<TurretJointMarker>(id) else {
                continue;
            };
            if marker
                .axis
                .is_some_and(|a| a.normalize().dot(axis.normalize()) > 0.99)
            {
                best = Some(id);
            }
        }
        best.expect("a joint with the requested axis exists")
    }

    /// Build a real turret via the spawn observer, so the joint entities and
    /// their `Children`/`ChildOf` links exist for the config-sync systems.
    fn spawn_real_turret(app: &mut App, config: TurretSectionConfig) -> Entity {
        let turret = app.world_mut().spawn(turret_section(config)).id();
        app.world_mut().flush();
        turret
    }

    #[test]
    fn editing_the_config_retunes_the_live_turret() {
        // The tuning sliders write `TurretSectionConfigHelper`; the snapshotted knobs on the
        // joint rotators and the fire timer must follow.
        let mut app = App::new();
        app.add_observer(insert_turret_section);
        app.add_systems(Update, apply_turret_config_to_children);

        let turret = spawn_real_turret(&mut app, TurretSectionConfig::default());
        let yaw = joint_entity_with_axis(&app, turret, Vec3::Y);
        let pitch = joint_entity_with_axis(&app, turret, Vec3::X);
        let muzzle = muzzle_entity(&app, turret);

        {
            let mut helper = app
                .world_mut()
                .get_mut::<TurretSectionConfigHelper>(turret)
                .unwrap();
            config_joint_mut(&mut helper.root, Vec3::Y).unwrap().speed = 5.0;
            let pitch_cfg = config_joint_mut(&mut helper.root, Vec3::X).unwrap();
            pitch_cfg.speed = 6.0;
            pitch_cfg.min = Some(-0.25);
            pitch_cfg.max = Some(0.5);
            // The muzzle is the pitch joint's fixed descendant; retune its rate.
            fn set_fire_rate(joint: &mut TurretJoint, rate: f32) {
                if let Some(m) = &mut joint.muzzle {
                    m.fire_rate = rate;
                }
                for c in &mut joint.children {
                    set_fire_rate(c, rate);
                }
            }
            set_fire_rate(&mut helper.root, 25.0);
        }
        app.update();

        assert_eq!(
            app.world().get::<SmoothLookRotation>(yaw).unwrap().speed,
            5.0
        );
        let pitch_rot = app.world().get::<SmoothLookRotation>(pitch).unwrap();
        assert_eq!(pitch_rot.speed, 6.0);
        assert_eq!(pitch_rot.min, Some(-0.25));
        assert_eq!(pitch_rot.max, Some(0.5));
        let duration = app
            .world()
            .get::<TurretSectionBarrelFireState>(muzzle)
            .unwrap()
            .0
            .duration();
        assert!((duration.as_secs_f32() - 1.0 / 25.0).abs() < 1e-6);
    }

    /// The gun's engine-side figures follow a retune, and cost nothing between
    /// retunes.
    ///
    /// The aim solve and the fire gate read [`TurretEngineFigures`] every tick;
    /// the conversion out of the authored meters happens here, on the frames
    /// the config actually changed. A turret spawned from a non-default config
    /// gets them on its first refresh - which is why the component's own
    /// default is the stock gun's figures and not zero.
    #[test]
    fn a_retuned_turret_carries_the_new_reach_in_world_units() {
        let mut app = App::new();
        app.add_observer(insert_turret_section);
        app.add_systems(Update, apply_turret_config_to_children);

        let turret = spawn_real_turret(&mut app, TurretSectionConfig::default());
        app.update();
        let stock = *app.world().get::<TurretEngineFigures>(turret).unwrap();
        assert_eq!(
            stock,
            TurretEngineFigures::of(&TurretSectionConfig::default())
        );

        // 500 m/s over 4 s is 2 km of reach: 50 u/s and 200 u.
        {
            let mut helper = app
                .world_mut()
                .get_mut::<TurretSectionConfigHelper>(turret)
                .unwrap();
            helper.muzzle_speed = MetersPerSecond(500.0);
            helper.projectile_lifetime = 4.0;
        }
        app.update();

        let figures = *app.world().get::<TurretEngineFigures>(turret).unwrap();
        assert!((figures.muzzle_speed - 50.0).abs() < 1e-3, "{figures:?}");
        assert!((figures.reach - 200.0).abs() < 1e-3, "{figures:?}");

        // Nothing changed this frame, so nothing was re-derived: the component
        // is untouched, which is what keeps the readers' change detection quiet.
        app.update();
        assert!(
            !app.world()
                .entity(turret)
                .get_ref::<TurretEngineFigures>()
                .unwrap()
                .is_changed(),
            "a steady turret must not dirty its figures every frame"
        );
    }

    #[test]
    fn retuning_one_turret_leaves_another_alone() {
        // The tree-position match must scope edits to the edited turret's own joints.
        let mut app = App::new();
        app.add_observer(insert_turret_section);
        app.add_systems(Update, apply_turret_config_to_children);

        let edited = spawn_real_turret(&mut app, TurretSectionConfig::default());
        let other = spawn_real_turret(&mut app, TurretSectionConfig::default());
        let edited_yaw = joint_entity_with_axis(&app, edited, Vec3::Y);
        let other_yaw = joint_entity_with_axis(&app, other, Vec3::Y);

        {
            let mut helper = app
                .world_mut()
                .get_mut::<TurretSectionConfigHelper>(edited)
                .unwrap();
            config_joint_mut(&mut helper.root, Vec3::Y).unwrap().speed = 9.0;
        }
        app.update();

        assert_eq!(
            app.world()
                .get::<SmoothLookRotation>(edited_yaw)
                .unwrap()
                .speed,
            9.0
        );
        assert_eq!(
            app.world()
                .get::<SmoothLookRotation>(other_yaw)
                .unwrap()
                .speed,
            std::f32::consts::PI,
            "an untouched turret's rotators must not change"
        );
    }

    #[test]
    fn default_turret_builds_the_base_yaw_pitch_barrel_muzzle_chain() {
        // GOLDEN CHAIN: the migrated default turret must produce the SAME
        // kinematic chain the flat config used to: 5 joint entities
        // base(fixed) -> yaw(Y) -> pitch(X) -> barrel(fixed) -> muzzle(fixed),
        // with SmoothLookRotation only on yaw+pitch (right axes/speeds/limits)
        // and the muzzle marker + fire timer on the leaf. Offsets preserved.
        let mut app = App::new();
        app.add_observer(insert_turret_section);
        let turret = spawn_real_turret(&mut app, TurretSectionConfig::default());

        let joints = joint_entities(&app);
        assert_eq!(joints.len(), 5, "the default tree has five joints");

        let axes: Vec<Option<Vec3>> = joints
            .iter()
            .map(|&e| app.world().get::<TurretJointMarker>(e).unwrap().axis)
            .collect();
        // Exactly two articulated joints, on Y then X.
        let articulated: Vec<Vec3> = axes.iter().filter_map(|a| *a).collect();
        assert_eq!(articulated.len(), 2, "yaw + pitch are the only hinges");

        let yaw = joint_entity_with_axis(&app, turret, Vec3::Y);
        let pitch = joint_entity_with_axis(&app, turret, Vec3::X);

        let yaw_rot = app.world().get::<SmoothLookRotation>(yaw).unwrap();
        assert_eq!(yaw_rot.axis, Vec3::Y);
        assert_eq!(yaw_rot.speed, std::f32::consts::PI);
        assert_eq!(yaw_rot.min, None);
        assert_eq!(yaw_rot.max, None);

        let pitch_rot = app.world().get::<SmoothLookRotation>(pitch).unwrap();
        assert_eq!(pitch_rot.axis, Vec3::X);
        assert_eq!(pitch_rot.speed, std::f32::consts::PI);
        assert_eq!(pitch_rot.min, Some(-std::f32::consts::PI / 18.0));
        assert_eq!(pitch_rot.max, Some(std::f32::consts::FRAC_PI_2));

        // The muzzle joint is a fixed leaf carrying the muzzle marker + timer.
        let muzzle = muzzle_entity(&app, turret);
        assert!(app
            .world()
            .get::<TurretSectionBarrelMuzzleMarker>(muzzle)
            .is_some());
        assert!(app
            .world()
            .get::<TurretSectionBarrelFireState>(muzzle)
            .is_some());
        assert_eq!(
            app.world().get::<TurretJointMarker>(muzzle).unwrap().axis,
            None,
            "the muzzle joint is fixed"
        );

        // Offsets are preserved on the joint transforms.
        assert_eq!(
            app.world().get::<Transform>(muzzle).unwrap().translation,
            Vec3::new(0.0, 0.0, -0.5)
        );
        assert_eq!(
            app.world().get::<Transform>(yaw).unwrap().translation,
            Vec3::new(0.0, 0.1, 0.0)
        );
    }

    /// F10: `fire_rate` is a plain required f32 on the serde-deserialized
    /// turret config. `0.0` gives `1.0 / 0.0 == +inf`, and
    /// `Duration::from_secs_f32(inf)` PANICS - so authored content took the
    /// game down the moment the ship spawned. The retune path one function
    /// away already carried the clamp; the spawn path did not.
    #[test]
    fn a_degenerate_fire_rate_does_not_panic_the_spawn() {
        fn set_fire_rate(joint: &mut TurretJoint, rate: f32) {
            if let Some(muzzle) = &mut joint.muzzle {
                muzzle.fire_rate = rate;
            }
            for child in &mut joint.children {
                set_fire_rate(child, rate);
            }
        }

        for rate in [0.0, -1.0] {
            let mut app = App::new();
            app.add_observer(insert_turret_section);

            let mut config = TurretSectionConfig::default();
            set_fire_rate(&mut config.root, rate);
            let turret = spawn_real_turret(&mut app, config);

            let muzzle = muzzle_entity(&app, turret);
            let state = app
                .world()
                .get::<TurretSectionBarrelFireState>(muzzle)
                .expect("the muzzle still spawns with a fire timer");
            assert!(
                state.0.duration().as_secs_f32().is_finite(),
                "fire_rate {rate} yields a finite interval"
            );
        }
    }
}
