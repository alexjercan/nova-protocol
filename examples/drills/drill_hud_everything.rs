//! drill_hud_everything: every element of the flight HUD, on and off again.
//!
//! One warship with every weapon, a port and an intake is put through what the
//! HUD has a picture for: objectives, readouts, comms, titles, a lock, a fight,
//! a flight by GOTO, an orbit, a dock and floating cargo. Then the HUD key
//! clears the screen again and again. Ten times a second the drill reads which
//! named elements are drawn. Each must come up and go away in every act that
//! asks for it, and the ones with a number on them must change it.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use drill::{encounter_range::the_player, kit, mark, Beat, Boot, Drill};
use nova_authoring::scenario_helpers::prelude::*;
use nova_protocol::{nova_interface::pane::InterfacePaneType, prelude::*};

const WELL: Meters3 = Meters3::new(0.0, 0.0, -5_000.0);
const YARD: Meters3 = Meters3::new(0.0, -4_000.0, 0.0);
/// Open space for the cargo, far from every other body.
const LOT: Meters3 = Meters3::new(6_000.0, 3_000.0, 0.0);
const VALUE: &str = "drill_value";

/// The seconds of one round of each act.
const WORDS: f32 = 12.0;
const FIGHT: f32 = 18.0;
const FLIGHT: f32 = 30.0;
const PORT: f32 = 15.0;
/// How long the screen stays clear, and how long it stays full.
const CLEAR: f32 = 2.0;
/// Seconds a change of the HUD level has to reach every element.
const SETTLE: f32 = 0.5;

/// The elements each act asks for.
const OF_WORDS: [&str; 8] = [
    "ObjectiveStackChip",
    "ObjectiveMarkerChipUI",
    "ObjectiveMarkerArrow",
    "HudReadoutRow(drill)",
    "CommsPanelHUD",
    "CinematicTitleCard",
    "CinematicSkipPrompt",
    "HudNoticeLine",
];
const OF_FIGHT: [&str; 12] = [
    "RadarSight",
    "RadarCandidate",
    "LockDwellRing",
    "TorpedoTargetReticle",
    "TargetInsetHUD",
    "InsetLockHullFill",
    "ComponentLockMarker",
    "AmmoReadout(Turret)",
    "Bore Sight",
    "EdgeIndicatorArrow",
    "AllegianceMarkerUI",
    "LockUnlatchGhost",
];
const OF_FLIGHT: [&str; 8] = [
    "TravelCrosshair",
    "GotoCueUI",
    "AutopilotDestinationUI",
    "TrajectoryRibbonSegment",
    "SpeedChipMark",
    "OrbitCueUI",
    "OrbitRingHolo",
    "RadiusSpokeHolo",
];
const OF_PORT: [&str; 4] = [
    "Docking Sight",
    "Pickup Sight",
    "CargoCanisterChipUI",
    "CargoCanisterListUI",
];
/// The elements that are up for as long as a ship flies.
const ALWAYS: [&str; 4] = [
    "FlightStatusHUD",
    "SpeedChipUI",
    "VelocityHUD",
    "BeaconChipUI",
];
/// The labels whose text is a number that moves.
const LABELS: [&str; 2] = ["SpeedChipValue", "BeaconChipLabel"];

#[derive(Default)]
struct Seen {
    up: bool,
    shows: u32,
    hides: u32,
}

/// What was read off the screen since the act began.
#[derive(Resource, Default)]
struct Census {
    parts: BTreeMap<&'static str, Seen>,
    texts: BTreeMap<&'static str, BTreeSet<String>>,
    readouts: BTreeSet<String>,
    /// Seconds since the HUD level or the open screen last changed.
    still: f32,
    level: Option<(bool, bool)>,
    /// Looks at a clear screen, at a full one, and what was wrong on them.
    clear: u32,
    full: u32,
    wrong: BTreeSet<String>,
    /// The hulk of the running fight.
    hulk: u32,
}

fn main() -> AppExit {
    Drill::new("drill_hud_everything", Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Census>();
        })
        .act("the mission's words", 60.0, |world, beat| {
            say_everything(world, beat);
            census(world, beat, &OF_WORDS);
        })
        .enter(fresh_census)
        .check("the mission's elements come and go", |world| {
            come_and_go(world, &OF_WORDS)
        })
        .check("a readout shows each value", |world| {
            let shown = world.resource::<Census>().readouts.len();
            kit::claim(shown >= 20, format!("{shown} different values read"))
        })
        .act("the fight", 90.0, |world, beat| {
            fight(world, beat);
            census(world, beat, &OF_FIGHT);
        })
        .enter(fresh_census)
        .check("the elements of a fight come and go", |world| {
            come_and_go(world, &OF_FIGHT)
        })
        .act("the flight", 90.0, |world, beat| {
            fly(world, beat);
            census(world, beat, &OF_FLIGHT);
        })
        .enter(|world| {
            kit::hold_fire(world);
            kit::rest_the_radar(world);
            // GOTO flies through the place where the hulks blew up.
            kit::clear_the_lanes(world);
            fresh_census(world);
        })
        .check("the elements of a flight come and go", |world| {
            come_and_go(world, &OF_FLIGHT)
        })
        .check("the numbers move", |world| {
            let texts = &world.resource::<Census>().texts;
            let counts: Vec<(&str, usize)> = LABELS
                .iter()
                .map(|label| (*label, texts.get(label).map_or(0, BTreeSet::len)))
                .collect();
            kit::claim(
                counts.iter().all(|(_, count)| *count >= 10),
                format!("different texts {counts:?}"),
            )
        })
        .check("the cargo intake is still on the ship", |world| {
            let player = the_player(world).ok_or("no player ship")?;
            let intake = kit::mouth(world, player);
            kit::claim(intake.is_some(), format!("intake face {intake:?}"))
        })
        .act("the port and the cargo", 60.0, |world, beat| {
            dock_and_load(world, beat);
            census(world, beat, &OF_PORT);
        })
        .enter(|world| {
            kit::warp(world, 1.0);
            fresh_census(world);
        })
        .check("the elements of a port come and go", |world| {
            come_and_go(world, &OF_PORT)
        })
        .act("the screen cleared", 40.0, |world, beat| {
            clear_the_screen(world, beat);
            census(world, beat, &ALWAYS);
            look_at_the_level(world, beat);
        })
        .enter(|world| {
            kit::undock(world);
            fresh_census(world);
        })
        .check("the HUD key clears and restores", |world| {
            let read = come_and_go(world, &ALWAYS)?;
            let census = world.resource::<Census>();
            kit::claim(
                census.wrong.is_empty() && census.clear >= 10 && census.full >= 10,
                format!(
                    "{read}; {} looks at a clear screen, {} at a full one, wrong {:?}",
                    census.clear, census.full, census.wrong
                ),
            )
        })
        .check("one player flies", kit::one_player_flies)
        .run()
}

fn scene(world: &World) -> ScenarioConfig {
    let mut scenario = kit::void_scene(
        world,
        "drill_hud",
        vec![
            kit::armed_player(world, "me", "base/line_warship", Meters3::ZERO),
            kit::beacon("buoy", Meters3::new(200.0, 60.0, -900.0)),
            kit::beacon("stern", Meters3::new(0.0, 0.0, 2_500.0)),
            kit::planet(
                "well",
                WELL,
                PlanetType::BarrenRock,
                Meters(200.0),
                7,
                1_200.0,
            ),
            kit::station("yard", Allegiance::Neutral, YARD),
        ],
    );
    scenario.events.push(ScenarioEventConfig {
        label: None,
        position: None,
        name: EventConfig::OnStart,
        once: None,
        filters: vec![],
        actions: vec![set_number(VALUE, 0.0)],
    });
    scenario
}

fn fresh_census(world: &mut World) {
    let hulk = world.resource::<Census>().hulk;
    world.insert_resource(Census { hulk, ..default() });
}

/// Every name on the screen that is drawn now, with its text.
fn drawn(world: &mut World) -> BTreeMap<String, String> {
    world
        .query::<(
            &Name,
            &InheritedVisibility,
            Option<&ComputedNode>,
            Option<&Text>,
        )>()
        .iter(world)
        .filter(|(_, seen, node, _)| {
            seen.get() && node.is_none_or(|node| node.size().min_element() > 0.0)
        })
        .map(|(name, _, _, text)| {
            let text = text.map(|text| text.0.clone()).unwrap_or_default();
            (name.as_str().to_string(), text)
        })
        .collect()
}

/// Note what of `wanted` came up or went away since the last look.
fn census(world: &mut World, beat: Beat, wanted: &[&'static str]) {
    if !beat.every(0.1) {
        return;
    }
    let drawn = drawn(world);
    let readout = readout_text(world);
    let mut census = world.resource_mut::<Census>();
    for name in wanted {
        let up = drawn.contains_key(*name);
        let part = census.parts.entry(*name).or_default();
        part.shows += u32::from(up && !part.up);
        part.hides += u32::from(!up && part.up);
        part.up = up;
    }
    for label in LABELS {
        if let Some(text) = drawn.get(label) {
            census.texts.entry(label).or_default().insert(text.clone());
        }
    }
    census.readouts.extend(readout);
}

/// The value the readout strip draws for the drill's own variable.
fn readout_text(world: &mut World) -> Option<String> {
    let row = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .find(|(_, name)| name.as_str() == "HudReadoutRow(drill)")
        .map(|(row, _)| row)?;
    let mut below = vec![row];
    let mut words = Vec::new();
    while let Some(entity) = below.pop() {
        if let Some(text) = world.get::<Text>(entity) {
            words.push(text.0.clone());
        }
        if let Some(children) = world.get::<Children>(entity) {
            below.extend(children.iter());
        }
    }
    (!words.is_empty()).then(|| words.join(" "))
}

/// Each of `wanted` came up twice or more and went away twice or more.
fn come_and_go(world: &mut World, wanted: &[&'static str]) -> Result<String, String> {
    let census = world.resource::<Census>();
    let count = |name: &str| {
        census
            .parts
            .get(name)
            .map_or((0, 0), |part| (part.shows, part.hides))
    };
    let short: Vec<String> = wanted
        .iter()
        .filter(|name| count(name).0 < 2 || count(name).1 < 2)
        .map(|name| format!("{name} {:?}", count(name)))
        .collect();
    let all: Vec<String> = wanted
        .iter()
        .map(|name| format!("{name} {}", count(name).0))
        .collect();
    kit::claim(
        short.is_empty(),
        format!("shown: {}; short (shows, hides): {short:?}", all.join(", ")),
    )
}

fn act(world: &mut World, action: EventActionConfig) {
    kit::act_out(world, &action);
}

fn stand_at(world: &mut World, at: Meters3, toward: Vec3) {
    if let Some(player) = the_player(world) {
        let turn = Transform::default().looking_to(toward, Vec3::Y).rotation;
        kit::place(world, player, at, turn, MetersPerSecond3::ZERO);
    }
}

/// Post, mark, say, title and count, then take it all back.
fn say_everything(world: &mut World, beat: Beat) {
    let round = beat.count(WORDS);
    let goal = format!("goal_{round}");
    let after = format!("after_{round}");
    if beat.every(WORDS) {
        stand_at(world, Meters3::ZERO, Vec3::NEG_Z);
        for action in [
            post_objective(goal.as_str(), format!("See round {round} through")),
            attach_objective_marker("buoy", "BUOY"),
            readout(true),
            EventActionConfig::NarrativeCue(NarrativeCueActionConfig {
                hint: None,
                speaker: "Drill".to_string(),
                text: format!("Round {round} begins."),
                dwell: Some(COMMS_DWELL_MIN_SECS),
                icon: None,
            }),
            show_hint_emphasis("STOP"),
        ] {
            act(world, action);
        }
    }
    if beat.every(0.4) {
        act(world, set_number(VALUE, f64::from(beat.t)));
    }
    if kit::moment(beat, WORDS, 4.0) {
        // This one is behind the ship, so its chip points from the edge.
        act(world, detach_objective_marker("buoy"));
        act(world, attach_objective_marker("stern", "ASTERN"));
    }
    if kit::moment(beat, WORDS, 6.5) {
        act(world, detach_objective_marker("stern"));
        // A list that becomes empty is taken for the end of the scenario and
        // posts no line, so the next goal comes with the done one.
        act(
            world,
            post_objective(after.as_str(), "Wait for the round to end"),
        );
        act(world, complete_objective(goal.as_str()));
        act(world, clear_hint_emphasis("STOP"));
        act(world, readout(false));
    }
    if kit::moment(beat, WORDS, 7.0) {
        let shot = vec![
            step(
                0.0,
                vec![title(
                    ScreenCornerConfig::TopLeft,
                    "THE DRILL YARD",
                    "TODAY",
                    "Every sign on the screen.",
                    2.5,
                )],
            ),
            step(3.5, vec![]),
        ];
        act(world, cinematic(format!("shot_{round}"), true, shot));
    }
    if kit::moment(beat, WORDS, 11.0) {
        act(world, complete_objective(after.as_str()));
    }
}

fn readout(visible: bool) -> EventActionConfig {
    EventActionConfig::HudReadout(HudReadoutActionConfig {
        slot: "drill".to_string(),
        variable: VALUE.to_string(),
        format: HudReadoutFormatConfig::Number,
        label: Some("DRILL".to_string()),
        visible,
    })
}

/// Lock a hulk, look over its parts, look away, let go of it and shoot it.
fn fight(world: &mut World, beat: Beat) {
    let into = beat.t % FIGHT;
    if beat.every(FIGHT) {
        let number = {
            let mut census = world.resource_mut::<Census>();
            census.hulk += 1;
            census.hulk
        };
        stand_at(world, Meters3::ZERO, Vec3::NEG_Z);
        kit::sh(world, "cheats enable");
        kit::sh(world, "ammo @player refill");
        let hulk = kit::ship(
            &format!("hulk_{number}"),
            "base/light_freighter",
            Some(Allegiance::Enemy),
            SpaceshipController::None,
            Meters3::new(0.0, 0.0, -1_100.0),
        );
        kit::spawn(world, &hulk);
        mark(world, format!("hulk {number}"));
        return;
    }
    let id = format!("hulk_{}", world.resource::<Census>().hulk);
    let hulk = kit::hull_named(world, &id);
    match into {
        t if t < 1.0 => {}
        t if t < 6.5 => {
            // The lock takes in the first seconds, then the dwell on its parts.
            kit::reach_for(world, hulk, true, (1.0..4.0).contains(&t));
        }
        t if t < 8.0 => {
            nova_protocol::nova_debug::harness::aim_screen_centre_at(
                world,
                Vec3::new(0.0, 0.0, 500.0),
            );
        }
        t if t < 11.5 => {
            // A short press of the radar lets go of the lock. The camera needs
            // seconds to turn back, and the effect shows only on the screen.
            // It comes before the shots: a shot hulk may not last that long.
            kit::reach_for(world, hulk, true, false);
            kit::drive(world, "radar_clear", (10.6..10.65).contains(&t));
        }
        t if t < 14.0 => {
            kit::reach_for(world, hulk, true, false);
            kit::shoot(world, true);
        }
        t if t < 16.0 => {
            kit::hold_fire(world);
            kit::rest_the_radar(world);
        }
        _ => {
            if kit::moment(beat, FIGHT, 16.0) {
                kit::sh(world, &format!("ship {id} destroy"));
            }
        }
    }
}

/// GOTO the planet, then orbit it, then stop and let go.
fn fly(world: &mut World, beat: Beat) {
    let into = beat.t % FLIGHT;
    let Some(player) = the_player(world) else {
        return;
    };
    if beat.every(FLIGHT) {
        kit::warp(world, 1.0);
        stand_at(world, Meters3::new(0.0, 300.0, -500.0), Vec3::NEG_Z);
    }
    // The GOTO and ORBIT keys stand on the planet, so the ship looks at it
    // while they are on offer. After a jump the camera needs seconds to turn.
    if into < 3.0 || (17.0..22.0).contains(&into) {
        nova_protocol::nova_debug::harness::aim_screen_centre_at(world, WELL.to_engine());
    }
    if kit::moment(beat, FLIGHT, 1.0) {
        if let Some(well) = kit::body_named(world, "well") {
            if let Err(why) = run_player_travel_lock(world, well) {
                mark(world, format!("no lock on the well: {why}"));
            }
        }
    }
    if kit::moment(beat, FLIGHT, 3.0) {
        kit::warp(world, 2.0);
        kit::sh(world, "goto");
    }
    if kit::moment(beat, FLIGHT, 16.0) {
        kit::sh(world, "stop");
        kit::warp(world, 1.0);
    }
    if kit::moment(beat, FLIGHT, 17.0) {
        world.entity_mut(player).remove::<Autopilot>();
        let side = kit::dice_direction(beat.count(FLIGHT) + 3).with_y(0.0);
        let side = side.normalize_or(Vec3::X);
        // Inside the well's 690 m of gravity, where ORBIT is on offer, and high
        // enough that the fall before the burn does not end on the planet,
        // which would break the cargo intake the next act needs.
        stand_at(world, WELL + Meters3(side * 600.0), -side);
    }
    kit::drive(world, "autopilot_orbit", (22.0..22.3).contains(&into));
    if kit::moment(beat, FLIGHT, 27.0) {
        kit::sh(world, "stop");
    }
    if kit::moment(beat, FLIGHT, 28.0) {
        world.entity_mut(player).insert(TravelLock(None));
        stand_at(world, Meters3::new(0.0, 300.0, -500.0), Vec3::NEG_Z);
    }
}

/// Come up to the yard, dock and let go, then take canisters aboard.
fn dock_and_load(world: &mut World, beat: Beat) {
    let round = beat.count(PORT);
    if beat.every(PORT) {
        stand_at(world, YARD + Meters3::new(0.0, 0.0, 600.0), Vec3::NEG_Z);
    }
    if kit::moment(beat, PORT, 0.5) {
        if let Some(yard) = kit::hull_named(world, "yard") {
            if let Err(why) = run_player_travel_lock(world, yard) {
                mark(world, format!("no lock on the yard: {why}"));
            }
        }
    }
    if kit::moment(beat, PORT, 4.0) {
        kit::sh(world, "cheats enable");
        kit::sh(world, "dock @player yard");
    }
    if kit::moment(beat, PORT, 6.0) {
        kit::undock(world);
    }
    if kit::moment(beat, PORT, 7.0) {
        if let Some(player) = the_player(world) {
            world.entity_mut(player).insert(TravelLock(None));
            kit::empty_the_hold(world, player);
        }
    }
    if (7.0..15.0).contains(&(beat.t % PORT)) {
        // The hull turns after the look, which would take the mouth off the
        // cargo.
        if let Some(player) = the_player(world) {
            kit::set_the_mouth(world, player, LOT, Vec3::Y);
        }
        let above = LOT + Meters3::new(0.0, 60.0, 0.0);
        nova_protocol::nova_debug::harness::aim_screen_centre_at(world, above.to_engine());
    }
    if kit::moment(beat, PORT, 7.5) {
        float(world, 1 + round % 3, Meters3::new(0.0, 100.0, 0.0));
    }
    if kit::moment(beat, PORT, 11.0) {
        for i in 0..4 {
            float(world, 1 + i, Meters3::new(i as f32 * 4.0 - 6.0, 105.0, 0.0));
        }
    }
    if kit::moment(beat, PORT, 14.5) {
        for canister in kit::all::<With<CargoCanister>>(world) {
            world.despawn(canister);
        }
    }
}

/// One canister of `count` hull plates adrift at `off` from the lot.
fn float(world: &mut World, count: u32, off: Meters3) {
    let items = world.resource::<GameItems>().clone();
    let canister = CargoCanister::new(&items, &"base/HullPlate".into(), count);
    let id = world.resource_mut::<CargoCanisterIdAllocator>().mint();
    world.spawn((
        cargo_canister(
            canister,
            Transform::from_translation((LOT + off).to_engine()),
            Vec3::ZERO,
            AssetRef::from(MINED_CANISTER_MESH),
        ),
        id,
        ScenarioScopedMarker,
    ));
}

/// Two presses of the HUD key, then a look into the interface and back.
fn clear_the_screen(world: &mut World, beat: Beat) {
    let round = CLEAR * 5.0;
    let into = beat.t % round;
    if beat.every(round) {
        stand_at(world, Meters3::ZERO, Vec3::NEG_Z);
        kit::show(world, PauseStates::Unpaused);
    }
    let press = [CLEAR, CLEAR * 2.0]
        .iter()
        .any(|at| (*at..at + 0.12).contains(&into));
    kit::drive(world, "hud_cinematic", press);
    if kit::moment(beat, round, CLEAR * 3.0) {
        kit::open_pane(world, InterfacePaneType::Map);
    }
    if kit::moment(beat, round, CLEAR * 4.0) {
        kit::show(world, PauseStates::Unpaused);
    }
}

/// With the level off or a pane open no HUD root is drawn. With it on, each
/// element a flight always has is.
fn look_at_the_level(world: &mut World, beat: Beat) {
    let on = world.resource::<HudVisibility>().shows();
    let pane = *world.resource::<State<PauseStates>>().get() != PauseStates::Unpaused;
    let still = {
        let mut census = world.resource_mut::<Census>();
        if census.level != Some((on, pane)) {
            census.level = Some((on, pane));
            census.still = 0.0;
        }
        census.still += beat.dt;
        census.still
    };
    if still < SETTLE || !beat.every(0.25) {
        return;
    }
    let left: Vec<String> = world
        .query_filtered::<(&Name, &InheritedVisibility), (With<HudTier>, Without<HudInterfaceExempt>)>()
        .iter(world)
        .filter(|(_, seen)| seen.get())
        .map(|(name, _)| name.as_str().to_string())
        .collect();
    let drawn = drawn(world);
    let mut census = world.resource_mut::<Census>();
    if on && !pane {
        census.full += 1;
        for name in ALWAYS {
            if !drawn.contains_key(name) {
                census.wrong.insert(format!("{name} missing"));
            }
        }
    } else {
        census.clear += 1;
        census
            .wrong
            .extend(left.into_iter().map(|name| format!("{name} left on")));
    }
}
