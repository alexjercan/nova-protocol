//! system_interface_time: the world goes on behind the TAB interface.
//!
//! ONE SUBJECT: what the player keeps and what they lose while the interface is
//! open. The world and the messages go on, a message stands over the panes and
//! moves none, the Comms pane lists the objectives, the held burn key lets go, a
//! hit raises the danger strip, and the "World in Tab" setting holds the world
//! instead. The parts are unit-tested in `nova_gameplay`, `nova_hud` and
//! `nova_ship`; what no test asserts is the whole chain in a real app: the
//! clocks, the scenario pulse, the flight computer and the drawn HUD read the
//! same state through different gates.
//!
//! Each claim reads state. No timing is asserted. With `NOVA_CAPTURE=1` the
//! walk also writes two frames per shipped theme, for the eye.
//!
//! Smoke test (needs a display, e.g. `Xvfb :99 & DISPLAY=:99`):
//! ```text
//! NOVA_AUTOPILOT=1 cargo run --example system_interface_time --features debug
//! ```

#[path = "../screenshots/shared/hollow.rs"]
mod hollow;

use bevy::prelude::*;
use clap::Parser;
use nova_protocol::prelude::*;

#[derive(Parser)]
#[command(name = "system_interface_time")]
#[command(version = "1.0.0")]
#[command(about = "The world, the messages and the danger strip behind the open TAB interface. Autopilot-only correctness range", long_about = None)]
struct Cli;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new().with_game_plugins(custom_plugin).build();

    #[cfg(feature = "debug")]
    {
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        app.add_systems(Startup, (force_capture_resolution, hide_dev_overlays));
        app.add_plugins(time_script());
    }

    app.run()
}

fn custom_plugin(app: &mut App) {
    app.add_systems(OnEnter(GameAssetsStates::Loaded), load_scene);
}

fn load_scene(mut commands: Commands, game_assets: Res<GameAssets>, ships: Res<GameShipDesigns>) {
    commands.trigger(LoadScenario::strict(hollow::solo_hollow(
        &game_assets,
        &ships,
    )));
}

#[cfg(feature = "debug")]
const PHOSPHOR_SHOT: &str = "interface-time-phosphor.png";
#[cfg(feature = "debug")]
const HARDWARE_SHOT: &str = "interface-time-hardware.png";
#[cfg(feature = "debug")]
const COMMS_SHOT: &str = "interface-time-comms.png";
#[cfg(feature = "debug")]
const COMMS_HARDWARE_SHOT: &str = "interface-time-comms-hardware.png";

/// What the messages say while the interface is open.
#[cfg(feature = "debug")]
const TALK: [&str; 2] = [
    "The wreck is yours now. Open Hull, pick the broken plates and press Repair. I keep the lane clear.",
    "Then strip the other one for parts.",
];

/// Frames a world gets to move, or not to.
#[cfg(feature = "debug")]
const SETTLE_FRAMES: u32 = 30;

/// `Time<Virtual>` when a beat began.
#[cfg(feature = "debug")]
#[derive(Resource)]
struct ClockMark(std::time::Duration);

#[cfg(feature = "debug")]
fn mark_the_clock(world: &mut World) {
    let now = world.resource::<Time<Virtual>>().elapsed();
    world.insert_resource(ClockMark(now));
}

#[cfg(feature = "debug")]
fn the_clock_ran(world: &World) -> bool {
    world.resource::<Time<Virtual>>().elapsed() > world.resource::<ClockMark>().0
}

/// How hard the player ship's drives burn.
#[cfg(feature = "debug")]
fn burn(world: &mut World) -> f32 {
    world
        .query::<&ThrusterSectionInput>()
        .iter(world)
        .map(|input| input.0)
        .sum()
}

#[cfg(feature = "debug")]
fn words_on_screen(world: &World, wanted: &str) -> bool {
    world
        .try_query::<(&Text, &InheritedVisibility)>()
        .is_some_and(|mut query| {
            query
                .iter(world)
                .any(|(text, shown)| shown.get() && text.0 == wanted)
        })
}

#[cfg(feature = "debug")]
fn until_words(
    wanted: &'static str,
) -> std::sync::Arc<nova_protocol::nova_debug::harness::Predicate> {
    std::sync::Arc::new(move |world: &World| words_on_screen(world, wanted))
}

#[cfg(feature = "debug")]
fn say_the_lines(world: &mut World) {
    let mut events = world.resource_mut::<NovaEventWorld>();
    for text in TALK {
        events.push_narrative_cue(NarrativeCueActionConfig {
            objective: None,
            speaker: "Range Control".to_string(),
            text: text.to_string(),
            hint: None,
            dwell: Some(COMMS_DWELL_MAX_SECS),
            icon: Some(AssetRef::from("base/portraits/range-control.png")),
        });
    }
}

/// Where the interface root and its panes stand, by entity.
#[cfg(feature = "debug")]
#[derive(Resource, PartialEq, Debug)]
struct PanePlaces(Vec<(Entity, Vec2, Vec2)>);

/// Every laid-out node of the open interface, two levels down: the head and the
/// pane body. A node under them changes with the world.
#[cfg(feature = "debug")]
fn pane_places(world: &mut World) -> PanePlaces {
    let root = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .find(|(_, name)| name.as_str() == "InterfaceRoot")
        .map(|(root, _)| root)
        .expect("the interface is open");
    let mut places = Vec::new();
    let mut level = vec![root];
    for _ in 0..2 {
        level = level
            .iter()
            .filter_map(|node| world.get::<Children>(*node))
            .flat_map(|children| children.iter())
            .collect();
        for node in &level {
            if let (Some(laid_out), Some(place)) = (
                world.get::<ComputedNode>(*node),
                world.get::<UiGlobalTransform>(*node),
            ) {
                places.push((*node, place.translation, laid_out.size()));
            }
        }
    }
    PanePlaces(places)
}

/// Give the run two objectives, one of them completed.
#[cfg(feature = "debug")]
fn post_the_objectives(world: &mut World) {
    let mut events = world.resource_mut::<NovaEventWorld>();
    for (id, text) in [
        ("dock", "Dock with the wreck."),
        ("strip", "Strip the other wreck for parts."),
    ] {
        events.push_objective(ObjectiveActionConfig::new(id, text));
    }
    events.remove_objective("dock");
}

/// A round of a stranger in the player's hull.
#[cfg(feature = "debug")]
fn take_a_hit(world: &mut World) {
    let player = hollow::player_root(world).expect("the player ship is live");
    let section = world
        .query_filtered::<(Entity, &ChildOf), With<Health>>()
        .iter(world)
        .find(|(_, parent)| parent.parent() == player)
        .map(|(section, _)| section)
        .expect("the hull has a section with health");
    let stranger = world
        .spawn((SpaceshipRootMarker, Name::new("Stranger")))
        .id();
    let round = world.spawn(ProjectileOwner(stranger)).id();
    world.trigger(HealthApplyDamage {
        entity: section,
        source: Some(round),
        amount: 1.0,
    });
}

#[cfg(feature = "debug")]
fn time_script() -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    use nova_protocol::nova_debug::harness::{BEAT_DEADLINE_SECS, STEP_DEADLINE_SECS};

    nova_protocol::nova_debug::harness::AutopilotPlugin::<GameStates>::new()
        .step("interface time: load the hollow")
        .enter(GameStates::Loading)
        .until(player_ship_present())
        .deadline(STEP_DEADLINE_SECS)
        .add()
        .step("interface time: hold the burn key")
        .on_enter(press_key(KeyCode::KeyW))
        .until(elapsed(1.0))
        .add()
        .step("interface time: open the interface with the key held")
        .on_enter(|world| {
            assert!(burn(world) > 0.0, "the ship burns while the key is held");
            press_key(KeyCode::Tab)(world);
        })
        .until(state_is(PauseStates::Interface))
        .deadline(BEAT_DEADLINE_SECS)
        .add()
        .step("interface time: let the world run")
        .on_enter(|world| {
            release_key(KeyCode::Tab)(world);
            mark_the_clock(world);
        })
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("interface time: the world ran and the burn let go")
        .on_enter(|world| {
            assert!(the_clock_ran(world), "the world goes on behind the panes");
            assert_eq!(burn(world), 0.0, "nobody holds the drive");
            assert!(!world.resource::<ClockFreeze>().is_held());
            nova_probe::probe_marker(
                world,
                "outcome: the world runs behind the interface",
                serde_json::json!({}),
            );
        })
        .add()
        .step("interface time: say two lines")
        .on_enter(|world| {
            let places = pane_places(world);
            assert!(!places.0.is_empty(), "the panes are laid out");
            world.insert_resource(places);
            say_the_lines(world);
        })
        .until(until_words(TALK[0]))
        .deadline(STEP_DEADLINE_SECS)
        .add()
        .step("interface time: the panes stay where they are")
        .on_enter(|world| {
            assert_eq!(
                pane_places(world),
                *world.resource::<PanePlaces>(),
                "the message stands over the panes"
            );
            nova_probe::probe_marker(
                world,
                "outcome: a message moves no pane",
                serde_json::json!({}),
            );
        })
        .add()
        .step("interface time: take a hit")
        .on_enter(take_a_hit)
        .until(until_words("SHIP UNDER FIRE"))
        .deadline(BEAT_DEADLINE_SECS)
        .add()
        .step("interface time: capture it in Phosphor")
        .on_enter(|world| {
            nova_probe::probe_marker(
                world,
                "outcome: a hit raises the danger strip",
                serde_json::json!({}),
            );
            shoot(world, PHOSPHOR_SHOT);
        })
        .until(shot_written(PHOSPHOR_SHOT))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
        .step("interface time: change to the Hardware theme")
        .on_enter(|world| {
            world.resource_mut::<nova_ui::theme::SelectedUiTheme>().0 =
                nova_ui::theme::HARDWARE_THEME_ID.to_string();
        })
        .until(elapsed(1.0))
        .add()
        .step("interface time: take another hit")
        .on_enter(take_a_hit)
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("interface time: capture it in Hardware")
        .on_enter(|world| shoot(world, HARDWARE_SHOT))
        .until(shot_written(HARDWARE_SHOT))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
        .step("interface time: open the Comms pane with objectives")
        .on_enter(|world| {
            post_the_objectives(world);
            *world.resource_mut::<nova_protocol::nova_interface::pane::InterfacePaneType>() =
                nova_protocol::nova_interface::pane::InterfacePaneType::Comms;
        })
        .until(until_words("Dock with the wreck."))
        .deadline(BEAT_DEADLINE_SECS)
        .add()
        .step("interface time: let the Comms pane settle")
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("interface time: capture the Comms pane in Hardware")
        .on_enter(|world| {
            nova_probe::probe_marker(
                world,
                "outcome: the Comms pane lists a completed objective",
                serde_json::json!({}),
            );
            shoot(world, COMMS_HARDWARE_SHOT);
        })
        .until(shot_written(COMMS_HARDWARE_SHOT))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
        .step("interface time: change back to the Phosphor theme")
        .on_enter(|world| {
            world.resource_mut::<nova_ui::theme::SelectedUiTheme>().0 =
                nova_ui::theme::PHOSPHOR_THEME_ID.to_string();
        })
        .until(elapsed(1.0))
        .add()
        .step("interface time: capture the Comms pane in Phosphor")
        .on_enter(|world| shoot(world, COMMS_SHOT))
        .until(shot_written(COMMS_SHOT))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
        .step("interface time: the key goes to the next message")
        .on_enter(press_key(KeyCode::Enter))
        .until(until_words(TALK[1]))
        .deadline(BEAT_DEADLINE_SECS)
        .add()
        .step("interface time: close the interface")
        .on_enter(|world| {
            nova_probe::probe_marker(
                world,
                "outcome: the next key works over the interface",
                serde_json::json!({}),
            );
            release_key(KeyCode::Enter)(world);
            press_key(KeyCode::Tab)(world);
        })
        .until(state_is(PauseStates::Unpaused))
        .deadline(BEAT_DEADLINE_SECS)
        .add()
        .step("interface time: have the interface stop the world")
        .on_enter(|world| {
            release_key(KeyCode::Tab)(world);
            release_key(KeyCode::KeyW)(world);
            world.insert_resource(InterfaceTimeType::Stops);
        })
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("interface time: open it again")
        .on_enter(press_key(KeyCode::Tab))
        .until(resource_where::<Time<Virtual>>(|clock| clock.is_paused()))
        .deadline(BEAT_DEADLINE_SECS)
        .add()
        .step("interface time: let frames pass")
        .on_enter(|world| {
            release_key(KeyCode::Tab)(world);
            mark_the_clock(world);
        })
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("interface time: the world stood still")
        .on_enter(|world| {
            assert!(!the_clock_ran(world), "the setting holds the world");
            nova_probe::probe_marker(
                world,
                "outcome: the setting holds the world",
                serde_json::json!({}),
            );
        })
        .add()
}
