//! lesson_combat_reach: the `combat_reaches` still - a burst that stops before
//! it arrives.
//!
//! One armed hull with real magazines in it, one hostile parked further away
//! than the guns can throw, and nothing else in the pocket to explain away
//! what the battery is doing.
//!
//! The player hull has no controller, the way every unmanaged rig in this
//! repo's ranges is driven (`loop_vfx_range`): the
//! script writes the two turret inputs the game already has -
//! `TurretSectionTargetInput` for where the mounts are laid and
//! `TurretSectionInput` for the trigger - and everything downstream of those is
//! the shipped path. An unmanaged ship has no `WeaponsHot`, which the stow
//! machine and the fire path both read as HOT, so the mounts deploy at spawn
//! and stay out. No HUD is in the frame:
//! the subject is the rounds.
//!
//! ## `combat_reaches` is a STILL, and the subject is a GAP
//!
//! Reach is a static fact - 1,000 m/s for a 2.0 s lifetime is 2 km - so what
//! has to be photographed is a DISTANCE, and a distance is read off the two
//! things at its ends. The hostile stands at [`BOAT_POSITION`], 2.7 km down the
//! lane, and the battery is laid on it and held down: the stream runs the
//! [`PDC_REACH`] the authored numbers buy and then simply ends, with 700 m of
//! open space between the last round and the hull it was aimed at.
//!
//! That gap is the whole frame, so the eye is set to make it big. From
//! [`REACH_EYE`], square on the lane at 2.2 km, the sheet is 3.2 km across: the
//! interceptor sits 166 px in from the left edge, the stream runs about 1,180 px,
//! and the gap past the end of it is about 410 px of nothing. An oblique eye
//! was tried first and is much worse - at 1.5 km off the lane's near end the
//! foreshortening crushes the same 700 m to 150 px, and a frame whose subject
//! is a gap cannot afford to spend it on perspective.
//!
//! A STILL rather than a sheet: a tracer is drawn about 6 m long at this speed
//! (`turret_section::render::tracer_length`), which is four pixels at the full
//! capture width and two in a downscaled loop cell. The thing the lesson is
//! about is the first thing the tiler's downscale destroys.
//!
//! The TORPEDO in the gap is the lesson's other half. Reach is a ladder, and a
//! picture of one rung is a picture of nothing; the hostile is a torpedo boat,
//! so the script has it loose a salvo and commits it to the player. The shot is taken while the lead torpedo
//! is still between the end of the stream and the boat that launched it -
//! [`TORPEDO_GAP`] - which puts the two ends of the ladder in one frame:
//! ordnance crossing ground the guns cannot reach. It is also what keeps the
//! salvo out of the 1.5 km point-defence envelope, so no mount is borrowed by
//! the flight computer and re-aimed out of the frame the script laid it in.
//!
//! ## What is measured
//!
//! The frame is graded on the stream itself: the furthest live round has to
//! sit within [`REACH_TOLERANCE`] of [`PDC_REACH`] when the shutter opens, so a
//! frame that captured a half-filled lane is a failed run.
//!
//! Two run modes, both under the autopilot (`NOVA_AUTOPILOT`):
//! - `NOVA_AUTOPILOT=1` alone: the smoke path - drive the whole script, exit
//!   clean, recording nothing.
//! - `NOVA_AUTOPILOT=1 NOVA_CAPTURE=1`: also shoot the still (staged under
//!   `NOVA_CAPTURE_DIR`).
//!
//! Capture (windowed, real GPU):
//! ```text
//! NOVA_CAPTURE_DIR=target/lesson-shots NOVA_AUTOPILOT=1 NOVA_CAPTURE=1 \
//!   cargo run --example lesson_combat_reach --features debug
//! ```

#[path = "shared/hollow.rs"]
mod hollow;
use hollow::{dev_fixtures, kit};
#[cfg(feature = "debug")]
#[path = "shared/lesson.rs"]
mod lesson;

use bevy::prelude::*;
use clap::Parser;
#[cfg(feature = "debug")]
use lesson::LESSON_CELL_SECS;
use nova_protocol::prelude::*;

#[derive(Parser)]
#[command(name = "lesson_combat_reach")]
#[command(version = "1.0.0")]
#[command(about = "Record the handbook's reach and barrel-discipline demonstrations", long_about = None)]
struct Cli;

/// The still for "How far each weapon reaches".
#[cfg(feature = "debug")]
const REACH_SHOT: &str = "combat_reaches.png";

/// Scenario id of the armed hull the frames are shot off.
const PLAYER_ID: &str = "reach_player";
/// Scenario id of the hostile torpedo boat at the far end of the lane.
const BOAT_ID: &str = "reach_boat";
/// PDC rounds the player's inventory holds, the stock `menu_duel` gives the
/// same interceptor. The quiet beat after the sheet reloads from it, so the lane
/// fill starts on full magazines.
const PDC_RESERVE: u32 = 2000;

/// How far a PDC round gets: 1,000 m/s for a 2.0 s lifetime
/// (`base_content/sections/turret.rs`). Not authored anywhere as a range -
/// this is the product, and the frame exists to show it as a place.
#[cfg(feature = "debug")]
const PDC_REACH: Meters = Meters(2_000.0);

/// Where the hostile stands: square down the lane, 700 m past the end of the
/// player's reach.
///
/// Far enough that the gap is a third of the stream's own length and reads as
/// deliberate rather than as a round or two falling short, close enough that
/// one framing holds the interceptor, the whole stream and the hull it cannot
/// touch.
const BOAT_POSITION: Meters3 = Meters3::new(0.0, 0.0, -2_700.0);

/// Where the reach still's eye stands, and what it looks at.
///
/// Square on the lane at 2.2 km, so nothing about the 2.7 km the frame has to
/// hold is spent on perspective, and 340 m up looking at 190 m so the lane sits
/// in the lower third with the rock field above it rather than cutting the
/// picture in half.
#[cfg(feature = "debug")]
const REACH_EYE: Meters3 = Meters3::new(2_200.0, 340.0, -1_350.0);
/// What the reach still aims at: the lane's midpoint, lifted.
#[cfg(feature = "debug")]
const REACH_AIM: Meters3 = Meters3::new(0.0, 190.0, -1_350.0);

/// How far the furthest live round may sit from [`PDC_REACH`] when the shutter
/// opens.
///
/// A round dies up to one frame of travel short of its reach, which is 100 m
/// on the held clock (`hold_the_lane_clock`); a run on a software rasterizer
/// measured 114 m. The range is taken from the mounts ([`StreamOrigin`]) and
/// not from the hull's origin, so where a hull carries its guns adds nothing
/// to it.
#[cfg(feature = "debug")]
const REACH_TOLERANCE: Meters = Meters(120.0);

/// Where the lead torpedo has to be when the reach still is taken: past the end
/// of the guns' reach and still short of the boat that launched it.
///
/// Both ends are load-bearing. Inside the near end the ordnance is in ground
/// the battery covers, which is the opposite of the frame's claim; past the far
/// end it is still in the tube. The near end also keeps the salvo outside the
/// 1.5 km envelope the flight computer borrows idle mounts to answer, so no
/// mount is re-aimed out of the lane the script laid it in.
#[cfg(feature = "debug")]
const TORPEDO_GAP: (Meters, Meters) = (Meters(2_100.0), Meters(2_620.0));

/// How long the battery is held down before the reach still's lane is judged
/// full, in seconds.
///
/// One round lifetime plus margin: the stream cannot be [`PDC_REACH`] long
/// until a round fired at the trigger has lived its whole 2.0 s.
#[cfg(feature = "debug")]
const FILL_SECS: f32 = 2.4;

/// How far the game clock may advance in one frame of a HARNESSED run of this
/// set: one cell of the handbook's own sheet.
///
/// The frame is graded on how long the STREAM of rounds is, and a
/// round's life is ticked with the FRAME delta
/// (`nova_gameplay::lifetime::TempEntity`) while its flight is integrated by
/// the solver. So a round dies up to one frame of travel short of the reach it
/// was authored with: 100 m at the recorder's ten cells a second, which is what
/// [`REACH_TOLERANCE`] is sized to absorb, and 250 m on a software rasterizer
/// left at Bevy's quarter-second clamp, which it is not - the lane there tops
/// out at 1,750 m and never reads full, so the beat stalls on the host rather
/// than on a change.
///
/// Holding the clock rather than widening the tolerance is what keeps the
/// still's claim: an unarmed run measures the stream on the same clock the
/// recorded one does. Nothing in this set reads a frame, so a frame that
/// carries less world time runs fewer fixed steps of the same flight, not a
/// different one.
#[cfg(feature = "debug")]
fn hold_the_lane_clock(mut time: ResMut<Time<Virtual>>) {
    let cell = std::time::Duration::from_secs_f32(LESSON_CELL_SECS);
    if time.max_delta() != cell {
        time.set_max_delta(cell);
    }
}

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new().with_game_plugins(custom_plugin).build();

    #[cfg(feature = "debug")]
    {
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        // Held every frame, not set once: a scenario load hands `Time<Virtual>`
        // back at its default.
        if harness_env_active() {
            app.add_systems(First, hold_the_lane_clock.before(bevy::time::TimeSystems));
        }
        app.add_systems(Startup, (force_capture_resolution, hide_dev_overlays));
        app.add_plugins(combat_reach_script());
    }

    app.run()
}

fn custom_plugin(app: &mut App) {
    app.add_systems(OnEnter(GameAssetsStates::Loaded), load_scene);
}

fn load_scene(mut commands: Commands, game_assets: Res<GameAssets>, ships: Res<GameShipDesigns>) {
    commands.trigger(LoadScenario::strict(the_gun_range(&game_assets, &ships)));
}

/// The set: an armed hull at the origin with the magazines it was authored
/// with and [`PDC_RESERVE`] rounds to reload them, and one hostile torpedo boat
/// parked past the end of its guns.
fn the_gun_range(game_assets: &GameAssets, ships: &GameShipDesigns) -> ScenarioConfig {
    // The AUTHORED magazines rather than `hollow::unlimited_turrets`: the
    // barrel-discipline guard counts the rounds the mounts spend per cell, and
    // a gun with no `SectionAmmo` spends nothing it can be asked about.
    let player = hollow::ship(
        PLAYER_ID,
        "Player Ship",
        Meters3::ZERO,
        // Square with the world. The lane is world -Z, and both frames are
        // measured off a hull that is not turned in it.
        Quat::IDENTITY,
        SpaceshipController::None,
        Some(Allegiance::Player),
        kit::catalog_ship(ships, "base/interceptor"),
        ShipLook::default(),
        ShipInventoryStock::new([("base/PdcRound".into(), PDC_RESERVE)]),
    );
    let boat = hollow::ship(
        BOAT_ID,
        "Torpedo Boat",
        BOAT_POSITION,
        Transform::from_translation(BOAT_POSITION.to_engine())
            .looking_at(Vec3::ZERO, Vec3::Y)
            .rotation,
        SpaceshipController::None,
        Some(Allegiance::Enemy),
        dev_fixtures::cleanup_leader(),
        ShipLook::styled("base/salvage"),
        ShipInventoryStock::new([]),
    );

    ScenarioConfig {
        description: "An armed hull at the origin and one hostile torpedo boat parked past the \
                      end of its guns."
            .to_string(),
        events: vec![ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: None,
            filters: vec![],
            actions: [
                vec![backdrop().action(game_assets), player, boat],
                ThreePointRig::around("photo", Meters3::ZERO, 1.0).actions(),
            ]
            .concat(),
        }],
        ..ScenarioConfig::new(
            "the_gun_range".to_string(),
            "The Gun Range".to_string(),
            game_assets.cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }
}

/// The rock shell around the set.
///
/// Drawn around a centre lifted well ABOVE the lane and spread thin: the reach
/// frame's whole subject is 700 m of empty space on that lane, and one rock
/// standing in it would eat the rounds and the claim together. What the field
/// is for is the upper two thirds of the still, which is otherwise 2 km of
/// black with a thread across it.
fn backdrop() -> kit::NearField {
    kit::NearField {
        id_prefix: "reach_rock_",
        count: 34,
        seed: 82_117,
        center: Meters3::new(0.0, 700.0, -1_350.0),
        distance: (Meters(900.0), Meters(2_400.0)),
        radius: (Meters(14.0), Meters(34.0)),
        y_spread: Meters(500.0),
    }
}

/// Every turret section bolted to the ship carrying scenario id `id`.
///
/// By OWNER rather than by marker: the hostile is built from a catalog hull
/// too, and a trigger written across every `TurretSectionInput` in the world
/// would have the target shooting back in a frame about what the player's guns
/// cannot reach.
#[cfg(feature = "debug")]
fn turrets_of(world: &mut World, id: &str) -> Vec<Entity> {
    let Some(root) = kit::ship_root(world, id) else {
        return vec![];
    };
    world
        .query_filtered::<(Entity, &ChildOf), With<TurretSectionMarker>>()
        .iter(world)
        .filter(|(_, ChildOf(parent))| *parent == root)
        .map(|(turret, _)| turret)
        .collect()
}

/// Lay the player's battery on one world point.
#[cfg(feature = "debug")]
fn lay_the_guns(world: &mut World, aim: Meters3) {
    let aim = aim.to_engine();
    for turret in turrets_of(world, PLAYER_ID) {
        if let Some(mut target) = world
            .entity_mut(turret)
            .get_mut::<TurretSectionTargetInput>()
        {
            **target = Some(aim);
        }
    }
}

/// Hold or release the player's triggers.
#[cfg(feature = "debug")]
fn set_triggers(world: &mut World, firing: bool) {
    for turret in turrets_of(world, PLAYER_ID) {
        if let Some(mut trigger) = world.entity_mut(turret).get_mut::<TurretSectionInput>() {
            **trigger = firing;
        }
    }
}

/// Where the stream is measured from: the middle of the player's mounts, in
/// engine units.
///
/// A round lives [`PDC_REACH`] from its own muzzle. The interceptor carries
/// its mounts 10 m aft of its origin, so a range taken from the origin reads
/// that much short and failed [`REACH_TOLERANCE`] on a full lane.
#[cfg(feature = "debug")]
#[derive(Resource)]
struct StreamOrigin(Vec3);

/// Record [`StreamOrigin`] off the live hull.
#[cfg(feature = "debug")]
fn mark_the_stream_origin(world: &mut World) {
    let mounts = turrets_of(world, PLAYER_ID);
    assert!(
        !mounts.is_empty(),
        "the reach lesson's player carries no turret to measure a stream from"
    );
    let sum: Vec3 = mounts
        .iter()
        .filter_map(|&mount| world.get::<GlobalTransform>(mount))
        .map(GlobalTransform::translation)
        .sum();
    world.insert_resource(StreamOrigin(sum / mounts.len() as f32));
}

/// How far the furthest live round has flown from [`StreamOrigin`].
#[cfg(feature = "debug")]
fn furthest_round(world: &World) -> Meters {
    let origin = world.resource::<StreamOrigin>().0;
    let furthest = world
        .try_query_filtered::<&GlobalTransform, With<TurretBulletProjectileMarker>>()
        .map_or(0.0, |mut rounds| {
            rounds
                .iter(world)
                .map(|at| at.translation().distance(origin))
                .fold(0.0_f32, f32::max)
        });
    Meters::from_engine(furthest)
}

/// Advance once the lane is full: a round fired at the trigger has lived out
/// its lifetime and the stream is as long as it will ever be.
#[cfg(feature = "debug")]
fn the_lane_is_full() -> std::sync::Arc<nova_protocol::nova_debug::harness::Predicate> {
    std::sync::Arc::new(|world: &World| {
        furthest_round(world).get() >= PDC_REACH.get() - REACH_TOLERANCE.get()
    })
}

/// How far the lead torpedo is from the hull it is driving at.
#[cfg(feature = "debug")]
fn lead_torpedo_range(world: &World) -> Option<Meters> {
    let mut torpedoes =
        world.try_query_filtered::<&GlobalTransform, With<TorpedoProjectileMarker>>()?;
    torpedoes
        .iter(world)
        .map(|at| Meters::from_engine(at.translation().length()))
        .min_by(|a, b| a.get().total_cmp(&b.get()))
}

/// Advance once the lead torpedo has crossed into the gap the guns cannot
/// reach. See [`TORPEDO_GAP`].
#[cfg(feature = "debug")]
fn the_salvo_is_in_the_gap() -> std::sync::Arc<nova_protocol::nova_debug::harness::Predicate> {
    std::sync::Arc::new(|world: &World| {
        lead_torpedo_range(world).is_some_and(|range| {
            range.get() <= TORPEDO_GAP.1.get() && range.get() >= TORPEDO_GAP.0.get()
        })
    })
}

/// What to print when the reach beat stalls: the two numbers it is waiting on.
#[cfg(feature = "debug")]
fn report_the_lane(world: &World) -> String {
    let torpedo = lead_torpedo_range(world).map(|range| range.get());
    format!(
        "furthest round {:.0} m, lead torpedo {:?} m",
        furthest_round(world).get(),
        torpedo.map(|range| range.round())
    )
}

/// The stream in frame is the reach the authored numbers buy.
#[cfg(feature = "debug")]
fn the_stream_stops_where_it_should(world: &mut World) {
    let furthest = furthest_round(world);
    let error = (furthest.get() - PDC_REACH.get()).abs();
    info!(
        "reach: furthest live round {:.0} m against an authored {:.0} m",
        furthest.get(),
        PDC_REACH.get()
    );
    assert!(
        error <= REACH_TOLERANCE.get(),
        "the furthest live round is {:.0} m out and the lesson names {:.0} m: the still would \
         show a lane that is half filled, or a gun that is not the one the text describes. Check \
         the battery was held down for the whole fill beat.",
        furthest.get(),
        PDC_REACH.get()
    );
}

/// Pull the hostile's torpedo bays. It is the only hull in the set with one.
#[cfg(feature = "debug")]
fn loose_the_salvo(world: &mut World) {
    let bays: Vec<Entity> = world
        .query_filtered::<Entity, With<TorpedoSectionMarker>>()
        .iter(world)
        .collect();
    assert!(
        !bays.is_empty(),
        "no torpedo bays in the set: the reach still would show one rung of a ladder. Check the \
         hostile is still built from the cleanup leader fixture."
    );
    for bay in bays {
        if let Some(mut input) = world.entity_mut(bay).get_mut::<TorpedoSectionInput>() {
            **input = true;
        }
    }
}

/// Commit the salvo to the player and drop the bays' triggers.
///
/// The one write a controllerless hull cannot do for itself: a torpedo's target
/// is chosen exactly once, right after launch, by whoever fired it. Releasing
/// the bays here keeps it to ONE salvo instead of a stream on the bay's own
/// fire-rate clock.
#[cfg(feature = "debug")]
fn commit_the_salvo(world: &mut World) {
    let Some(player) = kit::ship_root(world, PLAYER_ID) else {
        warn!("reach: no player hull to commit the salvo to");
        return;
    };
    let bays: Vec<Entity> = world
        .query_filtered::<Entity, With<TorpedoSectionMarker>>()
        .iter(world)
        .collect();
    for bay in bays {
        if let Some(mut input) = world.entity_mut(bay).get_mut::<TorpedoSectionInput>() {
            **input = false;
        }
    }
    let torpedoes: Vec<Entity> = world
        .query_filtered::<Entity, (With<TorpedoProjectileMarker>, Without<TorpedoTargetChosen>)>()
        .iter(world)
        .collect();
    assert!(
        !torpedoes.is_empty(),
        "the hostile launched nothing: the reach still has no long rung to show. Check the bay \
         carried ammunition and that the trigger beat was long enough to clear the tube."
    );
    for torpedo in &torpedoes {
        world
            .entity_mut(*torpedo)
            .insert((TorpedoTargetChosen, TorpedoTargetEntity(player)));
    }
    info!("reach: {} torpedo(es) committed", torpedoes.len());
}

/// Shoot the lane that the rounds cannot cross.
#[cfg(feature = "debug")]
fn combat_reach_script() -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    nova_protocol::nova_debug::harness::AutopilotPlugin::<GameStates>::new()
        // Both: the scenario camera is up while the loader still spawns, and the
        // guns can only be laid on a battery that exists.
        .step("load the gun range")
        .enter(GameStates::Loading)
        .until(and(scenario_camera_present(), scenario_is_built()))
        .deadline(30.0)
        .add()
        .step("lay the guns on the hostile and frame the lane")
        .on_enter(|world: &mut World| {
            hide_hud(world);
            lay_the_guns(world, BOAT_POSITION);
            pose_camera(world, REACH_EYE, REACH_AIM);
        })
        .until(elapsed(1.0))
        .add()
        .step("the hostile looses a salvo")
        .on_enter(loose_the_salvo)
        .until(elapsed(1.5))
        .add()
        .step("commit the salvo to the player")
        .on_enter(commit_the_salvo)
        .until(frames(1))
        .add()
        .step("hold the battery down and fill the lane")
        .on_enter(|world: &mut World| {
            mark_the_stream_origin(world);
            set_triggers(world, true);
        })
        .until(and(the_lane_is_full(), elapsed(FILL_SECS)))
        .deadline(120.0)
        .diagnose(report_the_lane)
        .add()
        .step("wait for the salvo to cross into the gap")
        .until(the_salvo_is_in_the_gap())
        .deadline(120.0)
        .diagnose(report_the_lane)
        .add()
        .step("capture the reach still")
        .on_enter(|world: &mut World| {
            hide_hud(world);
            the_stream_stops_where_it_should(world);
            shoot(world, REACH_SHOT);
        })
        .until(shot_written(REACH_SHOT))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
        .step("stand down")
        .on_enter(|world: &mut World| set_triggers(world, false))
        .add()
}
