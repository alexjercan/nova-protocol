//! scenario_interface_sandbox: fly a void whose scenario lists the TAB
//! interface features it shows, and see the interface keep only those.
//!
//! The player's hull is the tender from `shared/docking_pair.rs`, alone in a
//! void. `NOVA_INTERFACE_SET` picks the scenario's `interface` list:
//!
//! | Set | `world` | What TAB shows |
//! | - | - | - |
//! | `three` (default) | `Void((interface: [Map, Hull, Inventory]))` | three tabs, as the tutorial and the chapters; no Craft switch in Inventory |
//! | `craft` | `Void((interface: [Map, Hull, Inventory, Craft]))` | three tabs and the Items / Craft switch |
//! | `one` | `Void((interface: [Map]))` | the Map tab alone, with no Next hint |
//! | `none` | `Void((interface: []))` | nothing: TAB does nothing, and the flight hints do not name it |
//! | `every` | the `craft` void, then every feature | the eight tabs of a generated world |
//!
//! THE `every` SET IS DISCLOSED FIXTURE STATE: a void may list only Map,
//! Hull, Inventory and Craft, so the staging swaps in every feature after
//! the load, as a generated world shows. A generated world streams for
//! minutes on a software GPU; this void loads in seconds.
//!
//! What to do:
//!
//! 1. press Tab: the title row holds the tabs of the set;
//! 2. press M: it steps through those tabs only, and back to Map;
//! 3. with `none`, press Tab: nothing opens.
//!
//! ```text
//! nix develop --command cargo run --example scenario_interface_sandbox --features debug
//! env NOVA_INTERFACE_SET=one nix develop --command cargo run --example scenario_interface_sandbox --features debug
//! ```
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then a smoke
//! walk loads each set in turn: `three` (the tabs, M through the three, no
//! Craft switch), `one` (one tab, no Next hint), `none` (TAB refused, no
//! interface hint) and `every` (eight tabs). `NOVA_CAPTURE=1` shoots each
//! state in Phosphor and Hardware as `scenario-features-<state>-<theme>.png`.

#[expect(dead_code, reason = "this example flies the tender and moors no spar")]
#[path = "shared/docking_pair.rs"]
mod docking_pair;
#[path = "shared/open_world_stage.rs"]
mod open_world_stage;
#[path = "shared/station_void.rs"]
mod station_void;

use bevy::prelude::*;
use nova_protocol::{nova_debug::diagnostics, prelude::*};

/// The player's ship name.
const PLAYER_NAME: &str = "Tender";

/// The intro line.
const INTRO: &str = "A scenario's interface list: Tab shows only its tabs, M steps through them.";

/// One `interface` list the sandbox loads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InterfaceSetType {
    Three,
    Craft,
    One,
    Empty,
    Every,
}

impl InterfaceSetType {
    fn from_env() -> Self {
        match std::env::var("NOVA_INTERFACE_SET").as_deref() {
            Err(_) | Ok("three") => Self::Three,
            Ok("craft") => Self::Craft,
            Ok("one") => Self::One,
            Ok("none") => Self::Empty,
            Ok("every") => Self::Every,
            Ok(other) => panic!(
                "scenario_interface_sandbox: NOVA_INTERFACE_SET={other} is not three, craft, \
                 one, none or every"
            ),
        }
    }

    /// The list the scenario writes.
    fn list(self) -> &'static [InterfaceFeatureType] {
        use InterfaceFeatureType::{Craft, Hull, Inventory, Map};
        match self {
            Self::Three => &[Map, Hull, Inventory],
            Self::Craft | Self::Every => &[Map, Hull, Inventory, Craft],
            Self::One => &[Map],
            Self::Empty => &[],
        }
    }

    /// The features the run shows once loaded.
    fn shown(self) -> InterfaceFeatures {
        match self {
            Self::Every => InterfaceFeatures::every(),
            _ => InterfaceFeatures::from_list(self.list()),
        }
    }
}

/// The set the next load writes, and the one the staging keeps.
#[derive(Resource)]
struct WantedSet(InterfaceSetType);

fn main() -> bevy::app::AppExit {
    let mut app = AppBuilder::new().with_game_plugins(sandbox_plugin).build();
    app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(INTRO));

    if std::env::var_os("NOVA_AUTOPILOT").is_some() {
        app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
            bevy::ecs::error::panic,
        ));
        app.add_systems(Startup, force_capture_resolution);
    }
    app.add_plugins(smoke::script());

    app.run()
}

fn sandbox_plugin(app: &mut App) {
    // The walk starts from `three`, whatever the variable says.
    let set = if std::env::var_os("NOVA_AUTOPILOT").is_some() {
        InterfaceSetType::Three
    } else {
        InterfaceSetType::from_env()
    };
    app.insert_resource(WantedSet(set));
    app.add_systems(OnEnter(GameAssetsStates::Loaded), |world: &mut World| {
        load(world);
    });
    app.add_systems(PreUpdate, show_every_feature);
}

/// Load the void on the [`WantedSet`]'s list.
fn load(world: &mut World) {
    let set = world.resource::<WantedSet>().0;
    let player = station_void::player(
        PLAYER_NAME,
        Meters3::ZERO,
        SpaceshipConfig {
            controller: SpaceshipController::Player(PlayerControllerConfig::default()),
            look: ShipLook::styled("base/industrial"),
            design: ShipDesignSource::Inline(docking_pair::tender()),
            ..default()
        },
    );
    let mut scenario = station_void::void(
        "scenario_interface_sandbox",
        "Scenario Interface Sandbox",
        vec![player],
        &[(Meters3::ZERO, 1.0)],
        world.resource::<GameAssets>(),
    );
    scenario.world = ScenarioWorldType::void(set.list());
    info!(
        "scenario_interface_sandbox: loading {set:?}: {:?}",
        set.list()
    );
    world.trigger(LoadScenario::strict(scenario));
}

/// The `every` set's stand-in for a generated world: every feature, each
/// time the loader's set lands.
fn show_every_feature(wanted: Res<WantedSet>, features: Option<ResMut<InterfaceFeatures>>) {
    if wanted.0 != InterfaceSetType::Every {
        return;
    }
    if let Some(mut features) = features.filter(|features| features.is_changed()) {
        features.set_if_neq(InterfaceFeatures::every());
    }
}

mod smoke {
    use std::sync::Arc;

    use nova_protocol::{
        nova_debug::harness::{AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS},
        nova_interface::{
            craft::CRAFT_RECIPES, inventory::INVENTORY_LIST_PREFIX, pane::InterfacePaneType,
        },
    };
    use nova_ui::theme::{SelectedUiTheme, HARDWARE_THEME_ID, PHOSPHOR_THEME_ID};

    use super::*;

    /// Seconds the walk gives a void to load.
    const LOAD_SECS: f32 = 120.0;
    /// Seconds any later beat may stall before the walk fails it.
    const BEAT_SECS: f32 = 60.0;
    /// Frames a view gets to build and lay out.
    const SETTLE_FRAMES: u32 = 10;
    /// Frames a refused TAB gets to open anything.
    const REFUSE_FRAMES: u32 = 30;

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    fn pane_is(pane: InterfacePaneType) -> Arc<Predicate> {
        when(move |world| *world.resource::<InterfacePaneType>() == pane)
    }

    /// Whether the set `set` stands loaded: its features, a player ship and
    /// no loading screen over the frame.
    fn loaded(set: InterfaceSetType) -> Arc<Predicate> {
        when(move |world| {
            world.get_resource::<InterfaceFeatures>().copied() == Some(set.shown())
                && world
                    .try_query_filtered::<(), With<PlayerSpaceshipMarker>>()
                    .is_some_and(|mut query| query.iter(world).next().is_some())
                && world.try_query::<&Name>().is_some_and(|mut query| {
                    !query
                        .iter(world)
                        .any(|name| name.as_str() == "Scenario Loading Screen")
                })
        })
    }

    /// Every tab label, in title-row order.
    const TAB_LABELS: [&str; 9] = [
        "Map",
        "Hull",
        "Inventory",
        "Jobs",
        "Ships",
        "Stations",
        "Production",
        "Research",
        "Factions",
    ];

    /// The panes whose tab stands in the title row, in row order.
    fn tabs(world: &mut World) -> Vec<String> {
        let names: Vec<String> = world
            .query::<&Name>()
            .iter(world)
            .map(|name| name.to_string())
            .collect();
        TAB_LABELS
            .into_iter()
            .filter(|label| {
                names
                    .iter()
                    .any(|name| *name == format!("InterfaceTab{label}"))
            })
            .map(str::to_string)
            .collect()
    }

    fn named(world: &mut World, wanted: &str) -> bool {
        world
            .query::<&Name>()
            .iter(world)
            .any(|name| name.as_str() == wanted)
    }

    fn assert_tabs(world: &mut World, set: InterfaceSetType, expected: &[&str]) {
        let tabs = tabs(world);
        assert_eq!(
            tabs, expected,
            "scenario_interface_sandbox: the {set:?} tabs"
        );
        info!("scenario_interface_sandbox: PASS {set:?} shows the tabs {tabs:?}");
    }

    /// Ask for the load of `set` once the beat starts.
    fn load_set(set: InterfaceSetType) -> impl Fn(&mut World) + Send + Sync + 'static {
        move |world: &mut World| {
            world.resource_mut::<WantedSet>().0 = set;
            load(world);
        }
    }

    /// Press and let go of the binding `action`, then wait for `until`.
    fn tap(
        script: AutopilotPlugin<GameStates>,
        label: &str,
        action: &'static str,
        until: Arc<Predicate>,
    ) -> AutopilotPlugin<GameStates> {
        script
            .step(format!("scenario interface: {label}: press {action}"))
            .on_enter(press_action(action))
            .until(frames(1))
            .add()
            .step(format!("scenario interface: {label}: let {action} up"))
            .on_enter(release_action(action))
            .until(until)
            .deadline(BEAT_SECS)
            .add()
    }

    /// Shoot the screen as `scenario-features-<state>-<theme>.png` in both
    /// themes, Phosphor first.
    fn shots(
        script: AutopilotPlugin<GameStates>,
        state: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        let phosphor: &'static str =
            Box::leak(format!("scenario-features-{state}-phosphor.png").into_boxed_str());
        let hardware: &'static str =
            Box::leak(format!("scenario-features-{state}-hardware.png").into_boxed_str());
        script
            .step(format!("scenario interface: settle {state}"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step(format!("scenario interface: shoot {state}"))
            .on_enter(move |world: &mut World| shoot(world, phosphor))
            .until(shot_written(phosphor))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step(format!("scenario interface: {state} in Hardware"))
            .on_enter(|world: &mut World| {
                world.resource_mut::<SelectedUiTheme>().0 = HARDWARE_THEME_ID.to_string();
            })
            .until(frames(30))
            .add()
            .step(format!("scenario interface: shoot {state} in Hardware"))
            .on_enter(move |world: &mut World| shoot(world, hardware))
            .until(shot_written(hardware))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step(format!("scenario interface: {state} back in Phosphor"))
            .on_enter(|world: &mut World| {
                world.resource_mut::<SelectedUiTheme>().0 = PHOSPHOR_THEME_ID.to_string();
            })
            .until(frames(30))
            .add()
    }

    /// The smoke walk. Inert unless `NOVA_AUTOPILOT` is set.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        use InterfaceSetType::*;

        let interface_up = || state_is(PauseStates::Interface);
        let flight = || state_is(PauseStates::Unpaused);

        let script = AutopilotPlugin::<GameStates>::new()
            .step("scenario interface: load the three-tab void")
            .enter(GameStates::Loading)
            .until(loaded(Three))
            .deadline(LOAD_SECS)
            .add()
            .step("scenario interface: settle the void")
            .until(frames(SETTLE_FRAMES))
            .add();
        let script = tap(script, "three", "interface_toggle", interface_up())
            .step("scenario interface: settle the three tabs")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("scenario interface: three tabs")
            .on_enter(|world: &mut World| assert_tabs(world, Three, &["Map", "Hull", "Inventory"]))
            .until(frames(1))
            .add();
        let script = shots(script, "three");
        let script = tap(
            script,
            "M to Hull",
            "interface_next_tab",
            pane_is(InterfacePaneType::Hull),
        );
        let script = tap(
            script,
            "M to Inventory",
            "interface_next_tab",
            pane_is(InterfacePaneType::Inventory),
        )
        .step("scenario interface: settle the Inventory pane")
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("scenario interface: no Craft list")
        .on_enter(|world: &mut World| {
            assert!(
                !named(world, &format!("{INVENTORY_LIST_PREFIX}Craft"))
                    && !named(world, CRAFT_RECIPES),
                "scenario_interface_sandbox: a set without Craft has no Craft option or list"
            );
            info!("scenario_interface_sandbox: PASS Inventory without Craft has no Craft list");
        })
        .until(frames(1))
        .add();
        let script = shots(script, "three-inventory");
        let script = tap(
            script,
            "M to Map",
            "interface_next_tab",
            pane_is(InterfacePaneType::Map),
        )
        .step("scenario interface: M stepped through the three")
        .on_enter(|_: &mut World| {
            info!("scenario_interface_sandbox: PASS M steps Map, Hull, Inventory, Map");
        })
        .until(frames(1))
        .add();
        let script = tap(script, "close three", "interface_toggle", flight())
            .step("scenario interface: load the one-tab void")
            .on_enter(load_set(One))
            .until(loaded(One))
            .deadline(LOAD_SECS)
            .add()
            .step("scenario interface: settle the one-tab void")
            .until(frames(SETTLE_FRAMES))
            .add();
        let script = tap(script, "one", "interface_toggle", interface_up())
            .step("scenario interface: settle the one tab")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("scenario interface: one tab, no Next hint")
            .on_enter(|world: &mut World| {
                assert_tabs(world, One, &["Map"]);
                assert!(
                    !named(world, "InterfaceNextHint"),
                    "scenario_interface_sandbox: one tab has no Next hint"
                );
                info!("scenario_interface_sandbox: PASS one tab has no Next hint");
            })
            .until(frames(1))
            .add();
        let script = shots(script, "one");
        let script = tap(script, "close one", "interface_toggle", flight())
            .step("scenario interface: load the empty void")
            .on_enter(load_set(Empty))
            .until(loaded(Empty))
            .deadline(LOAD_SECS)
            .add()
            .step("scenario interface: settle the empty void")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("scenario interface: press TAB over the empty set")
            .on_enter(press_action("interface_toggle"))
            .until(frames(1))
            .add()
            .step("scenario interface: let TAB up")
            .on_enter(release_action("interface_toggle"))
            .until(frames(REFUSE_FRAMES))
            .add()
            .step("scenario interface: TAB opened nothing")
            .on_enter(|world: &mut World| {
                assert_eq!(
                    *world.resource::<State<PauseStates>>().get(),
                    PauseStates::Unpaused,
                    "scenario_interface_sandbox: an empty set refuses TAB"
                );
                assert!(
                    !world.resource::<FlightVerbHints>().interface.shown,
                    "scenario_interface_sandbox: an empty set has no interface hint"
                );
                info!(
                    "scenario_interface_sandbox: PASS an empty set refuses TAB and hides its hint"
                );
            })
            .until(frames(1))
            .add();
        let script = shots(script, "none")
            .step("scenario interface: load the every-feature stand-in")
            .on_enter(load_set(Every))
            .until(loaded(Every))
            .deadline(LOAD_SECS)
            .add()
            .step("scenario interface: settle the every-feature void")
            .until(frames(SETTLE_FRAMES))
            .add();
        let script = tap(script, "every", "interface_toggle", interface_up())
            .step("scenario interface: settle the eight tabs")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("scenario interface: eight tabs")
            .on_enter(|world: &mut World| {
                assert_tabs(world, Every, &TAB_LABELS);
            })
            .until(frames(1))
            .add();
        shots(script, "every")
    }
}
