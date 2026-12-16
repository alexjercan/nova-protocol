//! The lance's contract: the charge is a committed clock, the shot is one
//! shell down the hull's own line, and the recoil goes back through the hull
//! at the muzzle.

use nova_gameplay::test_support::{settle, test_items, unfinished_integrity_physics_app};

use super::*;
use crate::sections::{
    ammo::tick_section_reload,
    frozen::prelude::{freeze_section, thaw_section},
};

/// A physics app running only the lance's cycle. Real avian, because the
/// recoil is applied through `Forces` and a hand-built rig cannot stand in
/// for a mass and an inertia tensor.
fn railgun_app() -> App {
    let mut app = unfinished_integrity_physics_app();
    app.add_systems(FixedUpdate, charge_and_fire_railgun);
    app.add_observer(insert_railgun_section);
    app.finish();
    app
}

/// A ship with one lance, mounted `offset` from the root in the ship's frame.
///
/// The hull block is deliberately at the origin and the gun is placed off it,
/// so a caller can put the bore on the centre of mass or well off it and get
/// the two different recoil answers the mechanic is about.
fn spawn_lance_ship(app: &mut App, config: RailgunSectionConfig, offset: Vec3) -> (Entity, Entity) {
    let ship = app
        .world_mut()
        .spawn((
            Name::new("ship"),
            RigidBody::Dynamic,
            Transform::default(),
            SpaceshipRootMarker,
        ))
        .id();
    app.world_mut().spawn((
        ChildOf(ship),
        Name::new("hull"),
        Transform::default(),
        Collider::cuboid(1.0, 1.0, 1.0),
        ColliderDensity(1.0),
    ));
    let lance = app
        .world_mut()
        .spawn((
            ChildOf(ship),
            Name::new("lance"),
            Transform::from_translation(offset),
            Collider::cuboid(1.0, 1.0, 3.0),
            ColliderDensity(1.0),
            railgun_section(config),
        ))
        .id();
    settle(app);
    (ship, lance)
}

/// Every slug in the world, as its damage budget.
fn slugs(app: &mut App) -> Vec<ProjectileDamage> {
    let world = app.world_mut();
    let mut q = world.query_filtered::<&ProjectileDamage, With<RailgunSlugProjectileMarker>>();
    q.iter(world).copied().collect()
}

/// Every slug in the world, as the rake it carries - `None` for a slug that
/// wears no [`RoundRake`] at all.
fn slug_rakes(app: &mut App) -> Vec<Option<f32>> {
    let world = app.world_mut();
    let mut q = world.query_filtered::<Option<&RoundRake>, With<RailgunSlugProjectileMarker>>();
    q.iter(world)
        .map(|rake| rake.map(RoundRake::radius))
        .collect()
}

fn hold_trigger(app: &mut App, lance: Entity, held: bool) {
    **app
        .world_mut()
        .get_mut::<RailgunSectionInput>(lance)
        .expect("the lance carries its trigger") = held;
}

/// The commit, and the whole reason the charge exists: the trigger does not
/// fire the gun, it starts a clock, and the shot lands when the clock does.
#[test]
fn a_committed_lance_fires_when_its_charge_completes_and_not_before() {
    let mut app = railgun_app();
    // 1/60 s per step (the harness clock), so this is six steps of charge.
    let charge_seconds = 0.1;
    let (_ship, lance) = spawn_lance_ship(
        &mut app,
        RailgunSectionConfig {
            charge_seconds,
            ..default()
        },
        Vec3::NEG_Z * 2.0,
    );

    hold_trigger(&mut app, lance, true);
    app.update();
    assert!(
        matches!(
            app.world().get::<RailgunCharge>(lance),
            Some(RailgunCharge::Charging { .. })
        ),
        "the trigger commits the shot rather than firing it"
    );
    // Release: a charge already running is not the trigger's business.
    hold_trigger(&mut app, lance, false);
    app.update();
    assert!(
        slugs(&mut app).is_empty(),
        "nothing has left the bore before the charge completes"
    );
    assert!(
        matches!(
            app.world().get::<RailgunCharge>(lance),
            Some(RailgunCharge::Charging { .. })
        ),
        "dropping the trigger cannot abort a committed charge"
    );

    for _ in 0..8 {
        app.update();
    }
    assert_eq!(
        slugs(&mut app).len(),
        1,
        "the charge completed, so exactly one shell left"
    );
    assert_eq!(
        app.world().get::<RailgunCharge>(lance),
        Some(&RailgunCharge::Ready),
        "the gun returns to Ready after the shot"
    );
}

/// The sweep moves a slug one whole step in the tick it is born. Drawn raw,
/// its first frame stood that step - more than twenty units at lance speed -
/// ahead of the bore, and it then stepped on the fixed clock against a ship
/// that is drawn eased. Eased from the muzzle, the first drawn frame lies
/// between the bore and the end of that step.
#[test]
fn a_fired_slug_is_first_drawn_between_the_muzzle_and_the_end_of_its_first_step() {
    use bevy_transform_interpolation::TranslationEasingState;
    use nova_gameplay::rounds::NovaRoundPlugin;

    let mut app = unfinished_integrity_physics_app();
    app.add_plugins(NovaRoundPlugin);
    app.add_systems(FixedUpdate, charge_and_fire_railgun);
    app.add_observer(insert_railgun_section);
    app.finish();

    let config = RailgunSectionConfig::default();
    let offset = Vec3::NEG_Z * 2.0;
    let muzzle = offset + config.muzzle_offset;
    let speed = config.slug_speed.to_engine();
    let (_ship, lance) = spawn_lance_ship(&mut app, config, offset);

    hold_trigger(&mut app, lance, true);
    let mut drawn = None;
    for _ in 0..8 {
        app.update();
        let world = app.world_mut();
        let mut q = world.query_filtered::<(
            &Transform,
            &TranslationEasingState,
            Has<TransformInterpolation>,
        ), With<RailgunSlugProjectileMarker>>();
        if let Some((transform, easing, interpolated)) = q.iter(world).next() {
            drawn = Some((transform.translation, *easing, interpolated));
            break;
        }
    }
    let (drawn, easing, interpolated) = drawn.expect("the lance fired inside eight frames");

    assert!(interpolated, "a slug must be drawn eased, as a ship is");
    let start = easing.start.expect("the easing start is seeded at spawn");
    assert!(
        start.abs_diff_eq(muzzle, 1.0e-4),
        "the slug must ease out of the muzzle {muzzle}, not from {start}"
    );
    // The ship is at rest with its bore down -Z, so the flight is a distance
    // along -Z from the muzzle: the part of the first step the render clock
    // has reached, and so less than the whole step.
    let fixed = app.world().resource::<Time<Fixed>>();
    let step = speed * fixed.timestep().as_secs_f32();
    let reached = fixed.overstep_fraction();
    assert!(reached < 1.0, "the render clock is inside the tick");
    let flown = muzzle.z - drawn.z;
    assert!(
        (flown - step * reached).abs() < 1.0e-2,
        "the first drawn frame must be eased out of the muzzle: \
         {flown} of a {step} step at {reached}"
    );
}

/// The owner's call, made structural: POWER is the only bound on how deep one
/// shell goes. A layer count here - any layer count - would be the cap the
/// railgun deliberately does not have.
#[test]
fn a_fired_slug_carries_its_authored_power_and_no_layer_cap() {
    let mut app = railgun_app();
    let (_ship, lance) = spawn_lance_ship(
        &mut app,
        RailgunSectionConfig {
            ammo: "base/RailSlug".into(),
            slug_damage: 90.0,
            slug_power: 4_000.0,
            ..default()
        },
        Vec3::NEG_Z * 2.0,
    );

    hold_trigger(&mut app, lance, true);
    app.update();

    let fired = slugs(&mut app);
    assert_eq!(fired.len(), 1, "one shell");
    assert_eq!(fired[0].kind, DamageType::Pierce);
    assert_eq!(fired[0].amount, 90.0);
    assert_eq!(
        fired[0].power, 4_000.0,
        "a lance stops when it runs out of thickness to spend, and this is how \
         much of it the catalog bought"
    );
}

/// Recoil is real, and it is applied AT THE MUZZLE: a lance on the ship's
/// axis shoves the hull straight back, and the same lance bolted off the axis
/// also spins it. That difference is the mechanic - where the builder put the
/// gun is part of what it costs.
#[test]
fn recoil_shoves_the_hull_back_and_spins_it_when_the_bore_is_off_axis() {
    let fire = |offset: Vec3| {
        let mut app = railgun_app();
        let (ship, lance) = spawn_lance_ship(
            &mut app,
            RailgunSectionConfig {
                ammo: "base/RailSlug".into(),
                recoil_impulse: 400.0,
                ..default()
            },
            offset,
        );
        hold_trigger(&mut app, lance, true);
        app.update();
        let world = app.world();
        (
            **world.get::<LinearVelocity>(ship).expect("a body"),
            **world.get::<AngularVelocity>(ship).expect("a body"),
        )
    };

    // Bore down the ship's own -Z, through the hull: pure pushback.
    let (on_axis_linear, on_axis_angular) = fire(Vec3::NEG_Z * 2.0);
    assert!(
        on_axis_linear.z > 0.0,
        "the shot leaves along -Z, so the ship is pushed along +Z: {on_axis_linear}"
    );
    assert!(
        on_axis_angular.length() < 1.0e-3,
        "a bore through the centre of mass has no lever arm: {on_axis_angular}"
    );

    // Same gun, bolted high off the axis: still pushed back, and now rolled.
    let (off_axis_linear, off_axis_angular) = fire(Vec3::new(0.0, 3.0, -2.0));
    assert!(
        off_axis_linear.z > 0.0,
        "still pushed back: {off_axis_linear}"
    );
    assert!(
        off_axis_angular.length() > on_axis_angular.length(),
        "an off-axis bore torques the hull it is bolted to: {off_axis_angular}"
    );
}

/// One shell in the tube, and the reload IS the cadence. The magazine gates
/// the COMMIT rather than the shot, so an empty gun never burns a charge it
/// cannot finish.
#[test]
fn an_empty_lance_refuses_the_commit_until_its_shell_returns() {
    let mut app = railgun_app();
    let (_ship, lance) = spawn_lance_ship(
        &mut app,
        RailgunSectionConfig {
            ammo: "base/RailSlug".into(),
            ammunition: AmmoCapacity::Limited(1),
            reload: ReloadConfig::Batch(SectionReloadConfig {
                delay: 5.0,
                amount: 1,
            }),
            ..default()
        },
        Vec3::NEG_Z * 2.0,
    );

    hold_trigger(&mut app, lance, true);
    app.update();
    assert_eq!(slugs(&mut app).len(), 1, "the loaded shell fires");
    assert!(
        app.world()
            .get::<SectionAmmo>(lance)
            .expect("a magazine")
            .is_empty(),
        "the shot spent the one shell"
    );

    // The trigger is still held. Without a shell there is nothing to commit,
    // so the gun must stay Ready rather than charge into an empty breech.
    for _ in 0..10 {
        app.update();
    }
    assert_eq!(slugs(&mut app).len(), 1, "no second shell appeared");
    assert_eq!(
        app.world().get::<RailgunCharge>(lance),
        Some(&RailgunCharge::Ready),
        "an empty gun refuses the commit instead of charging a shot it cannot take"
    );
}

/// The safety is live through the charge, not just at the trigger: a ship
/// that goes safe mid-charge dumps the charge and KEEPS the shell. A lance is
/// one shell per reload cycle, so firing it into a friendly because the
/// safety came on a tick late is the expensive version of the mistake.
#[test]
fn safing_a_ship_mid_charge_dumps_the_charge_and_keeps_the_shell() {
    let mut app = railgun_app();
    let (ship, lance) = spawn_lance_ship(
        &mut app,
        RailgunSectionConfig {
            ammo: "base/RailSlug".into(),
            charge_seconds: 0.2,
            ammunition: AmmoCapacity::Limited(1),
            ..default()
        },
        Vec3::NEG_Z * 2.0,
    );
    app.world_mut().entity_mut(ship).insert(WeaponsHot(true));

    hold_trigger(&mut app, lance, true);
    app.update();
    assert!(matches!(
        app.world().get::<RailgunCharge>(lance),
        Some(RailgunCharge::Charging { .. })
    ));

    app.world_mut()
        .get_mut::<WeaponsHot>(ship)
        .expect("a safety")
        .0 = false;
    hold_trigger(&mut app, lance, false);
    for _ in 0..20 {
        app.update();
    }

    assert!(slugs(&mut app).is_empty(), "the safed gun fired nothing");
    assert_eq!(
        app.world().get::<RailgunCharge>(lance),
        Some(&RailgunCharge::Ready),
        "the charge was dumped"
    );
    assert!(
        !app.world()
            .get::<SectionAmmo>(lance)
            .expect("a magazine")
            .is_empty(),
        "the shell is still in the tube"
    );
}

/// The charge tell and the charge clock are the same clock. The bolt's
/// progress is written from the gameplay charge, so art can never promise a
/// shot that has not arrived (see `SectionAnimationCue::Charge`).
#[test]
fn the_charge_cue_tracks_the_gameplay_charge_and_resets_on_the_shot() {
    let mut app = railgun_app();
    let charge_seconds = 0.2;
    let (_ship, lance) = spawn_lance_ship(
        &mut app,
        RailgunSectionConfig {
            charge_seconds,
            ..default()
        },
        Vec3::NEG_Z * 2.0,
    );
    app.world_mut()
        .entity_mut(lance)
        .insert(SectionAnimations::new(vec![SectionAnimation {
            cue: SectionAnimationCue::Charge,
            node_prefix: "charge_bolt".to_string(),
            motion: SectionAnimationMotion::Translate {
                offset: Vec3::NEG_Z * 2.4,
            },
            open_seconds: 0.0,
            close_seconds: 0.0,
        }]));

    let progress = |app: &App| {
        app.world()
            .get::<SectionAnimations>(lance)
            .expect("the tracks")
            .cue_progress(SectionAnimationCue::Charge)
            .expect("a charge track")
    };

    hold_trigger(&mut app, lance, true);
    app.update();
    assert_eq!(
        progress(&app),
        0.0,
        "the commit tick leaves the bolt at the breech - no charge has run yet"
    );

    app.update();
    let early = progress(&app);
    assert!(
        early > 0.0 && early < 1.0,
        "the bolt is partway up the bore: {early}"
    );

    app.update();
    assert!(
        progress(&app) > early,
        "the bolt keeps walking while the charge runs"
    );

    hold_trigger(&mut app, lance, false);
    for _ in 0..20 {
        app.update();
    }
    assert_eq!(slugs(&mut app).len(), 1, "the shot went");
    assert_eq!(
        progress(&app),
        0.0,
        "the bolt snaps back to the breech the instant the shell leaves"
    );
}

/// A lance frozen mid-charge thaws with its committed charge and its bolt
/// where they stood, so the tell never shows a charge the clock lost, and the
/// shot still lands when the clock completes.
#[test]
fn a_railgun_thawed_mid_charge_resumes_its_bolt() {
    let mut app = railgun_app();
    let config = RailgunSectionConfig {
        ammo: "base/RailSlug".into(),
        charge_seconds: 0.5,
        ..default()
    };
    let offset = Vec3::NEG_Z * 2.0;
    let track = SectionAnimation {
        cue: SectionAnimationCue::Charge,
        node_prefix: "charge_bolt".to_string(),
        motion: SectionAnimationMotion::Translate {
            offset: Vec3::NEG_Z * 2.4,
        },
        open_seconds: 0.0,
        close_seconds: 0.0,
    };
    let (ship, lance) = spawn_lance_ship(&mut app, config.clone(), offset);
    // The base section bundle carries both in production.
    app.world_mut().entity_mut(lance).insert((
        SectionAnimations::new(vec![track.clone()]),
        Health::new(100.0),
    ));

    hold_trigger(&mut app, lance, true);
    for _ in 0..3 {
        app.update();
    }
    hold_trigger(&mut app, lance, false);
    let charge = *app.world().get::<RailgunCharge>(lance).expect("a charge");
    let RailgunCharge::Charging { elapsed } = charge else {
        panic!("the lance froze mid-charge, not {charge:?}");
    };
    assert!(elapsed > 0.0, "the charge has run");
    let animations = app.world().get::<SectionAnimations>(lance).expect("tracks");
    let progress = animations
        .cue_progress(SectionAnimationCue::Charge)
        .expect("a charge track");
    let target = animations.cue_target(SectionAnimationCue::Charge);
    assert!(
        progress > 0.0 && progress < 1.0,
        "the bolt froze partway up the bore: {progress}"
    );

    let frozen = freeze_section(app.world(), lance).unwrap();
    app.world_mut().entity_mut(lance).despawn();
    let thawed = {
        let mut commands = app.world_mut().commands();
        let mut section = commands.spawn((
            ChildOf(ship),
            Name::new("lance"),
            Transform::from_translation(offset),
            Collider::cuboid(1.0, 1.0, 3.0),
            ColliderDensity(1.0),
            railgun_section(config),
            SectionAnimations::new(vec![track]),
            Health::new(100.0),
        ));
        thaw_section(&mut section, frozen);
        section.id()
    };
    app.world_mut().flush();

    assert_eq!(app.world().get::<RailgunCharge>(thawed), Some(&charge));
    let animations = app
        .world()
        .get::<SectionAnimations>(thawed)
        .expect("tracks");
    assert_eq!(
        animations.cue_progress(SectionAnimationCue::Charge),
        Some(progress)
    );
    assert_eq!(animations.cue_target(SectionAnimationCue::Charge), target);

    for _ in 0..40 {
        app.update();
    }
    assert_eq!(slugs(&mut app).len(), 1, "the committed charge still fires");
}

/// A bare lance and one charge glow, with no physics and no render observers:
/// the driver is a pure read of the charge onto a light, and that is all this
/// exercises.
fn glow_app(config: RailgunSectionConfig) -> (App, Entity, Entity) {
    let mut app = App::new();
    app.add_systems(Update, drive_railgun_charge_glow);
    let lance = app
        .world_mut()
        .spawn((
            Name::new("lance"),
            RailgunSectionMarker,
            RailgunCharge::Ready,
            RailgunSectionConfigHelper(config),
        ))
        .id();
    let glow = app
        .world_mut()
        .spawn((
            ChildOf(lance),
            RailgunChargeGlowMarker,
            Transform::default(),
            Visibility::Hidden,
            PointLight {
                intensity: 0.0,
                ..default()
            },
        ))
        .id();
    (app, lance, glow)
}

#[test]
fn the_charge_glow_walks_the_bore_and_arrives_at_the_muzzle() {
    let config = RailgunSectionConfig {
        ammo: "base/RailSlug".into(),
        muzzle_offset: Vec3::NEG_Z * 1.5,
        charge_seconds: 2.0,
        ..default()
    };
    let (mut app, lance, glow) = glow_app(config);

    *app.world_mut().get_mut::<RailgunCharge>(lance).unwrap() =
        RailgunCharge::Charging { elapsed: 1.0 };
    app.update();
    assert_eq!(
        app.world().get::<Transform>(glow).unwrap().translation,
        Vec3::NEG_Z * 0.75,
        "half the charge has crossed half the bore"
    );

    *app.world_mut().get_mut::<RailgunCharge>(lance).unwrap() =
        RailgunCharge::Charging { elapsed: 2.0 };
    app.update();
    assert_eq!(
        app.world().get::<Transform>(glow).unwrap().translation,
        Vec3::NEG_Z * 1.5,
        "a full charge sits on the brake, where the muzzle flash is about to be"
    );
}

#[test]
fn the_bore_stays_nearly_dark_until_the_shot_is_close() {
    let config = RailgunSectionConfig {
        ammo: "base/RailSlug".into(),
        charge_seconds: 2.0,
        ..default()
    };
    let (mut app, lance, glow) = glow_app(config);

    *app.world_mut().get_mut::<RailgunCharge>(lance).unwrap() =
        RailgunCharge::Charging { elapsed: 1.0 };
    app.update();
    let half = app.world().get::<PointLight>(glow).unwrap().intensity;

    *app.world_mut().get_mut::<RailgunCharge>(lance).unwrap() =
        RailgunCharge::Charging { elapsed: 2.0 };
    app.update();
    let full = app.world().get::<PointLight>(glow).unwrap().intensity;

    assert_eq!(full, CHARGE_LIGHT_LUMENS, "a full charge burns at the peak");
    // The curve is the tell: a linear ramp would put half the light on the
    // screen halfway through, and the pilot would learn nothing from it.
    assert!(
        half < full * 0.2,
        "half the charge is a fraction of the light: {half} against {full}"
    );
}

#[test]
fn an_uncommitted_lance_keeps_its_bore_dark() {
    let (mut app, _, glow) = glow_app(RailgunSectionConfig {
        ammo: "base/RailSlug".into(),
        charge_seconds: 2.0,
        ..default()
    });
    app.update();

    assert_eq!(
        app.world().get::<PointLight>(glow).unwrap().intensity,
        0.0,
        "a gun that has not committed shows nothing"
    );
    assert_eq!(
        *app.world().get::<Visibility>(glow).unwrap(),
        Visibility::Hidden,
        "and the light is off, not merely dim"
    );
}

/// AUTHORED-OR-NARROW. A lance that authors no rake fires the round it always
/// fired: no [`RoundRake`] component at all, so the sweep takes its untouched
/// bore-width path rather than a widened one that happens to be zero. Every
/// mod authored before the field existed keeps the gun it wrote.
#[test]
fn a_lance_with_no_authored_rake_fires_the_round_it_always_fired() {
    let mut app = railgun_app();
    let (_ship, lance) =
        spawn_lance_ship(&mut app, RailgunSectionConfig::default(), Vec3::NEG_Z * 2.0);

    hold_trigger(&mut app, lance, true);
    app.update();

    assert_eq!(
        slug_rakes(&mut app),
        vec![None],
        "a lance with no authored rake widened its slug anyway"
    );
}

/// The authored width reaches the shell. It is the gun's number, not the
/// sweep's: a mod that wants a wider corridor says so on the section.
#[test]
fn an_authored_rake_radius_reaches_the_slug() {
    let mut app = railgun_app();
    let (_ship, lance) = spawn_lance_ship(
        &mut app,
        RailgunSectionConfig {
            ammo: "base/RailSlug".into(),
            rake_radius: Some(Meters(12.5)),
            ..default()
        },
        Vec3::NEG_Z * 2.0,
    );

    hold_trigger(&mut app, lance, true);
    app.update();

    assert_eq!(slug_rakes(&mut app), vec![Some(1.25)]);
}

/// A rake authored at zero is a rake authored at nothing. Nobody should be
/// able to reach the widened path with a degenerate sphere on it.
#[test]
fn a_rake_radius_of_zero_fires_a_narrow_slug() {
    let mut app = railgun_app();
    let (_ship, lance) = spawn_lance_ship(
        &mut app,
        RailgunSectionConfig {
            ammo: "base/RailSlug".into(),
            rake_radius: Some(Meters::ZERO),
            ..default()
        },
        Vec3::NEG_Z * 2.0,
    );

    hold_trigger(&mut app, lance, true);
    app.update();

    assert_eq!(slug_rakes(&mut app), vec![None]);
}

/// The authoring contract, in the format content is written in: a lance that
/// omits the optional `rake_radius` reads as the narrow gun it is, and the
/// field is skipped on the way out too, so regenerating the catalog does not
/// rewrite every mod's railgun with a null. The distances are bare meters in
/// the file - a slug at 15 km/s, not a typed wrapper.
#[cfg(feature = "serde")]
#[test]
fn a_lance_that_omits_the_rake_parses_and_stays_narrow() {
    let authored = r#"(
        ammo: "base/RailSlug",
        muzzle_offset: (0.0, 0.0, -1.5),
        charge_seconds: 1.5,
        slug_speed: 15000.0,
        slug_damage: 300.0,
        slug_power: 1800.0,
        slug_lifetime: 1.2,
        recoil_impulse: 45.0,
    )"#;

    let config: RailgunSectionConfig =
        ron::from_str(authored).expect("a lance authored before the field still parses");
    assert_eq!(config.rake_radius, None);
    assert_eq!(config.slug_power, 1800.0);

    let written = ron::ser::to_string(&config).expect("a narrow lance serializes");
    assert!(
        !written.contains("rake_radius"),
        "an unauthored rake was written back into the content: {written}"
    );
}

/// And the other way: a rake that IS authored survives the round trip.
#[cfg(feature = "serde")]
#[test]
fn an_authored_rake_survives_a_content_round_trip() {
    let config = RailgunSectionConfig {
        ammo: "base/RailSlug".into(),
        rake_radius: Some(Meters(10.0)),
        ..default()
    };
    let written = ron::ser::to_string(&config).expect("a raking lance serializes");
    let read: RailgunSectionConfig = ron::from_str(&written).expect("and parses back");
    assert_eq!(read.rake_radius, Some(Meters(10.0)));
}

/// A scripted order holds the trigger through the gun's own gates, and the
/// shot consumes it: exactly one shell leaves and the trigger comes back up.
///
/// The retire matters more than the fire. A held railgun trigger is a gun
/// cycling at its own cadence, so an order left installed would keep shooting
/// until the magazine ran out - which is the difference between "the warship
/// fires a deliberate shot past the cutter" and "the warship empties itself".
#[test]
fn a_scripted_railgun_order_fires_one_shell_and_retires() {
    let mut app = railgun_app();
    app.add_systems(Update, hold_scripted_railgun_trigger);
    app.add_observer(on_railgun_fired_retire_scripted_order);
    // 1/60 s per step, so this is six steps of charge - long enough that the
    // hold has to survive several frames to produce the shot.
    let charge_seconds = 0.1;
    let (_ship, lance) = spawn_lance_ship(
        &mut app,
        RailgunSectionConfig {
            charge_seconds,
            // One shell, so a gun that kept cycling would visibly run dry
            // instead of silently firing forever.
            ammunition: AmmoCapacity::Limited(1),
            ..default()
        },
        Vec3::NEG_Z * 2.0,
    );

    app.world_mut()
        .entity_mut(lance)
        .insert(ScriptedRailgunOrder);
    for _ in 0..10 {
        app.update();
    }

    assert_eq!(
        slugs(&mut app).len(),
        1,
        "the order held the trigger through the charge and exactly one shell left"
    );
    assert!(
        app.world().get::<ScriptedRailgunOrder>(lance).is_none(),
        "the shot consumed the order"
    );
    assert!(
        !**app
            .world()
            .get::<RailgunSectionInput>(lance)
            .expect("the lance carries its trigger"),
        "and released the trigger with it, so the gun does not cycle again"
    );
}

/// The order does not skip a gate: an EMPTY gun holds its order instead of
/// firing, and spends it on the shot the reload allows. A scripted shot that
/// bypassed the magazine would be a second mechanic.
#[test]
fn a_scripted_railgun_order_waits_for_an_empty_gun_to_reload() {
    let mut app = railgun_app();
    app.add_systems(Update, hold_scripted_railgun_trigger);
    app.add_observer(on_railgun_fired_retire_scripted_order);
    // The reload is the subject here, so this app needs the system that runs
    // it - after the fire cycle, the order the real schedule uses.
    app.add_systems(
        FixedUpdate,
        tick_section_reload.after(charge_and_fire_railgun),
    );
    let (ship, lance) = spawn_lance_ship(
        &mut app,
        RailgunSectionConfig {
            ammo: "base/RailSlug".into(),
            ammunition: AmmoCapacity::Limited(1),
            reload: ReloadConfig::Batch(SectionReloadConfig {
                delay: 0.2,
                amount: 1,
            }),
            ..default()
        },
        Vec3::NEG_Z * 2.0,
    );
    app.world_mut().entity_mut(ship).insert(ShipInventory::new(
        &test_items(),
        20_000,
        [("base/RailSlug".into(), 1)],
    ));

    // Empty the magazine before the order lands.
    app.world_mut()
        .get_mut::<SectionAmmo>(lance)
        .expect("a lance with a capacity carries a magazine")
        .rounds = 0;
    app.world_mut()
        .entity_mut(lance)
        .insert(ScriptedRailgunOrder);

    app.update();
    assert!(
        slugs(&mut app).is_empty(),
        "an empty gun refuses the commit, order or no order"
    );
    assert!(
        app.world().get::<ScriptedRailgunOrder>(lance).is_some(),
        "and keeps the order rather than losing the shot"
    );

    // 0.2 s of reload at 1/60 s per step, plus the instant charge.
    for _ in 0..16 {
        app.update();
    }
    assert_eq!(
        slugs(&mut app).len(),
        1,
        "the reload delivered the shell and the waiting order spent it"
    );
    assert!(
        app.world().get::<ScriptedRailgunOrder>(lance).is_none(),
        "one shot, one order"
    );
}

/// The player holds, as a start role grants it, one node that moves rail
/// `stat` by `percent`.
fn hold_rail_research(app: &mut App, stat: ResearchStatType, percent: i32) {
    let root = ResearchNodeDesign {
        id: "base/root".into(),
        name: "Root".to_string(),
        about: "The root.".to_string(),
        needs: Vec::new(),
        costs: Vec::new(),
        effects: Vec::new(),
        repeats: false,
        repeat_scale: None,
    };
    let rail = ResearchNodeDesign {
        id: "base/rail".into(),
        name: "Rail".to_string(),
        needs: vec![root.id.clone()],
        costs: vec![ResearchCostLine {
            item: "base/ExpertResearchPack".into(),
            count: 1,
            duration_secs: 1.0,
        }],
        effects: vec![ResearchEffectType::Bonus { stat, percent }],
        ..root.clone()
    };
    let grant = rail.id.clone();
    let tree = GameResearchTree::new([root, rail]);
    let research = PlayerResearch::new(&tree, &[grant]);
    app.insert_resource(tree).insert_resource(research);
}

/// Rail focus takes 25% off the recoil of a lance on the ship the player
/// pilots. The same lance on a hull the player does not pilot, or with no
/// research, kicks at the authored impulse, and the slug is the same in
/// every case.
#[test]
fn rail_focus_softens_the_recoil_of_the_piloted_ship_only() {
    let fire = |research: bool, piloted: bool| {
        let mut app = railgun_app();
        if research {
            hold_rail_research(&mut app, ResearchStatType::RailRecoil, -25);
        }
        let (ship, lance) = spawn_lance_ship(
            &mut app,
            RailgunSectionConfig {
                ammo: "base/RailSlug".into(),
                recoil_impulse: 400.0,
                ..default()
            },
            Vec3::NEG_Z * 2.0,
        );
        if piloted {
            app.world_mut()
                .entity_mut(ship)
                .insert(PlayerSpaceshipMarker);
        }
        hold_trigger(&mut app, lance, true);
        app.update();
        let kick = app.world().get::<LinearVelocity>(ship).expect("a body").z;
        let slugs: Vec<(f32, f32)> = slugs(&mut app)
            .iter()
            .map(|slug| (slug.amount, slug.power))
            .collect();
        (kick, slugs)
    };

    let (plain, plain_slugs) = fire(false, true);
    let (focused, focused_slugs) = fire(true, true);
    let (other, other_slugs) = fire(true, false);
    assert!(plain > 0.0, "the shot pushes the ship back: {plain}");
    assert!(
        (focused / plain - 0.75).abs() < 1e-3,
        "the piloted ship takes 75% of the kick: {focused} of {plain}"
    );
    assert!(
        (other / plain - 1.0).abs() < 1e-6,
        "a hull the player does not pilot takes the whole kick: {other} of {plain}"
    );
    assert_eq!(focused_slugs, plain_slugs, "the slug is unchanged");
    assert_eq!(other_slugs, plain_slugs);
}

/// Rail battery takes 15% off the reload of a lance on the ship the player
/// pilots: a 12 s delay runs in 10.2 s, on quarter-second ticks the 41st.
/// A hull the player does not pilot reloads at 12 s, the 48th tick. The
/// saved delay stays 12 s, so a save, a thaw or a Switch cannot apply the
/// cut twice. Leaving the helm mid-reload keeps the share done and runs the
/// rest at the authored rate, and the shell comes from the hold once.
#[test]
fn rail_battery_shortens_the_piloted_reload_and_keeps_the_authored_delay() {
    use bevy::time::{TimeUpdateStrategy, Virtual};

    let slug = ItemDesignId::from("base/RailSlug");
    let reload_ticks = |piloted: bool, leave_at: Option<u32>| {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        let mut virtual_time = Time::<Virtual>::default();
        virtual_time.set_max_delta(std::time::Duration::from_secs(3600));
        app.insert_resource(virtual_time);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_secs_f32(0.25),
        ));
        app.add_systems(Update, tick_section_reload);
        hold_rail_research(&mut app, ResearchStatType::RailReload, -15);
        // A first update of zero seconds, so every later one is a whole tick.
        app.update();
        let items = test_items();
        let ship = app
            .world_mut()
            .spawn(ShipInventory::new(&items, 10_000_000, [(slug.clone(), 5)]))
            .id();
        if piloted {
            app.world_mut()
                .entity_mut(ship)
                .insert(PlayerSpaceshipMarker);
        }
        let mut ammo = SectionAmmo::new(1);
        ammo.rounds = 0;
        let reload = SectionReload::from_config(
            SectionReloadConfig {
                delay: 12.0,
                amount: 1,
            },
            slug.clone(),
        );
        let lance = app
            .world_mut()
            .spawn((RailgunSectionMarker, ammo, reload, ChildOf(ship)))
            .id();
        let mut ticks = 0;
        while app.world().get::<SectionAmmo>(lance).unwrap().rounds == 0 {
            assert!(ticks < 100, "the lance reloads");
            if leave_at == Some(ticks) {
                app.world_mut()
                    .entity_mut(ship)
                    .remove::<PlayerSpaceshipMarker>();
            }
            app.update();
            ticks += 1;
        }
        let world = app.world();
        assert_eq!(world.get::<SectionReload>(lance).unwrap().delay, 12.0);
        assert_eq!(
            world.get::<ShipInventory>(ship).unwrap().count(&slug),
            4,
            "one shell comes from the hold"
        );
        ticks
    };

    assert_eq!(reload_ticks(false, None), 48);
    assert_eq!(reload_ticks(true, None), 41);
    // 20 piloted ticks run 5 / 0.85 = 5.88 s of the delay; the 6.12 s left
    // take 25 more at the authored rate.
    assert_eq!(reload_ticks(true, Some(20)), 45);
}
