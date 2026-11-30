//! station_switch_sandbox: take the helm of a station you own, docked at
//! it, and give it back to your ship.
//!
//! The void is `shared/ships_stations_void.rs`'s base cast, whose module
//! doc lists the DISCLOSED FIXTURE STATE: SHOP, a living station on your
//! side that you dock at, and HOME, a station you own 4 km off, with their
//! workers. Your tender spawns on SHOP's berth and docks.
//!
//! What to try:
//!
//! 1. `Tab`, the Stations tab: SHOP leads, Docked. Buy station, then
//!    Confirm: SHOP is yours;
//! 2. SHOP's detail shows Switch. Press it: your ship stays docked, the
//!    camera orbits SHOP and `D` (Undock) is gone from the hints;
//! 3. the Hull tab shows SHOP's sections under a `Station` tag, with no
//!    edit verbs; the Inventory tab shows SHOP's hold with your ship as
//!    the partner, Give and Take between them;
//! 4. the Ships tab lists your ship as `Docked` at SHOP: Switch on its row
//!    gives the helm back, and the camera orbits your ship again.
//!
//! ```text
//! nix develop --command cargo run --example station_switch_sandbox --features debug
//! ```
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then a smoke
//! walk buys SHOP through the Stations pane's deal, clicks Switch on its
//! detail and checks the helm, the camera anchor, the hidden Undock hint
//! and the Hull pane's subject, clicks Switch on the ship's Ships row and
//! checks the helm back on the ship. With `NOVA_CAPTURE=1` it shoots each
//! stage in both themes: `station-switch-stations-<theme>.png`,
//! `station-switch-camera-<theme>.png`, `station-switch-ship-<theme>.png`,
//! `station-switch-flown-<theme>.png` and `station-switch-back-<theme>.png`.

#[expect(dead_code, reason = "this example flies the tender and moors no spar")]
#[path = "shared/docking_pair.rs"]
mod docking_pair;
#[path = "../screenshots/shared/kit.rs"]
mod kit;
#[path = "shared/open_world_stage.rs"]
mod open_world_stage;
#[path = "shared/ships_stations_void.rs"]
mod ships_stations_void;
#[path = "shared/station_void.rs"]
mod station_void;

use bevy::prelude::*;
use clap::Parser;
use nova_protocol::{nova_debug::diagnostics, prelude::*};

#[derive(Parser)]
#[command(name = "station_switch_sandbox")]
#[command(version = "1.0.0")]
#[command(
    about = "Take the helm of a station you own, docked at it, and give it back to your ship",
    long_about = None
)]
struct Cli;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new()
        .with_game_plugins(ships_stations_void::plugin)
        .build();
    if std::env::var_os("NOVA_AUTOPILOT").is_none() {
        app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(
            "Tab, Stations: buy SHOP, then Switch takes its helm. Ships: Switch on your ship ends it.",
        ));
    } else {
        app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
            bevy::ecs::error::panic,
        ));
        app.add_systems(
            Startup,
            nova_protocol::nova_debug::harness::force_capture_resolution,
        );
    }
    app.add_plugins(smoke::script());
    app.run()
}

mod smoke {
    use std::sync::Arc;

    use avian3d::prelude::ComputedCenterOfMass;
    use nova_protocol::{
        nova_debug::harness::{shoot, AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS},
        nova_interface::{
            deals::prelude::StationBuyCommand,
            hull::{HullSubjectType, HullViewSubject},
            pane::InterfacePaneType,
            ships::prelude::{ShipJobFilterType, ShipKeyType, ShipsRuntime, SHIPS_SWITCH},
            stations::prelude::{StationPickType, StationsRuntime, STATIONS_SWITCH},
        },
        nova_ship::prelude::{
            live_structure_anchor, ChaseCameraInput, FlightVerbHints, StationHelm,
        },
    };
    use nova_ui::theme::{ActiveUiTheme, SelectedUiTheme};
    use ships_stations_void::{body_id, staged, Staging, SHOP_ID};

    use super::*;

    /// Seconds the walk gives the void to load, land and dock.
    const LOAD_SECS: f32 = 240.0;
    /// Seconds one beat gets.
    const BEAT_SECS: f32 = 120.0;
    /// Frames a pane or the camera gets to settle before a check or a shot.
    const SETTLE_FRAMES: u32 = 20;
    /// How far the chase anchor may stand from its subject's, engine units:
    /// the anchor is read the frame after the subject moved.
    const ANCHOR_SLACK: f32 = 0.01;
    /// The themes each stage is shot in, by id and file tag.
    const THEMES: [(&str, &str); 2] = [
        (nova_ui::theme::PHOSPHOR_THEME_ID, "phosphor"),
        (nova_ui::theme::HARDWARE_THEME_ID, "hardware"),
    ];

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    /// The player's ship root.
    fn player(world: &World) -> Option<Entity> {
        let mut players = world.try_query_filtered::<Entity, With<PlayerSpaceshipMarker>>()?;
        players.single(world).ok()
    }

    /// SHOP's root.
    fn shop(world: &World) -> Entity {
        staged(world, SHOP_ID).expect("station_switch_sandbox: SHOP stands")
    }

    /// The station the helm holds.
    fn helm(world: &World) -> Option<Entity> {
        world.resource::<StationHelm>().0
    }

    /// Whether the chase camera anchors on `root`'s live centre of mass.
    fn camera_on(world: &mut World, root: Entity) -> bool {
        let at = live_structure_anchor(
            world
                .get::<Transform>(root)
                .expect("a root has a transform"),
            world.get::<ComputedCenterOfMass>(root),
        );
        let mut cameras = world.query::<&ChaseCameraInput>();
        cameras
            .single(world)
            .is_ok_and(|input| input.anchor_pos.distance(at) < ANCHOR_SLACK)
    }

    /// Whether the node `name` is up and enabled.
    fn live(world: &mut World, name: &str) -> bool {
        let mut buttons = world.query::<(&Name, Has<bevy::ui::InteractionDisabled>)>();
        buttons
            .iter(world)
            .any(|(each, disabled)| each.as_str() == name && !disabled)
    }

    /// Close the interface: the world runs and the camera follows again.
    fn close(script: AutopilotPlugin<GameStates>, label: &str) -> AutopilotPlugin<GameStates> {
        script
            .step(format!(
                "station switch sandbox: close the interface {label}"
            ))
            .on_enter(|world: &mut World| {
                world
                    .resource_mut::<NextState<PauseStates>>()
                    .set(PauseStates::Unpaused);
            })
            .until(when(|world| {
                !station_void::interface_up(world.get_resource::<State<PauseStates>>())
            }))
            .deadline(BEAT_SECS)
            .add()
            .step(format!("station switch sandbox: settle {label}"))
            .until(frames(SETTLE_FRAMES))
            .add()
    }

    /// Shoot the frame as it stands in each of [`THEMES`] as
    /// `{prefix}-{theme}.png`, then go back to the default theme.
    fn shoot_in_themes(
        mut script: AutopilotPlugin<GameStates>,
        prefix: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        for (theme, tag) in THEMES {
            let shot = format!("{prefix}-{tag}.png");
            let wait = shot.clone();
            script = script
                .step(format!("station switch sandbox: {prefix} in {tag}"))
                .on_enter(move |world: &mut World| {
                    world.resource_mut::<SelectedUiTheme>().0 = theme.to_string();
                })
                .until(when(move |world| {
                    world.resource::<ActiveUiTheme>().id() == theme
                }))
                .deadline(BEAT_SECS)
                .add()
                .step(format!("station switch sandbox: settle {prefix} in {tag}"))
                .until(frames(SETTLE_FRAMES))
                .add()
                .step(format!("station switch sandbox: shoot {shot}"))
                .on_enter(move |world: &mut World| shoot(world, &shot))
                .until(shot_written(&wait))
                .deadline(SHOT_DEADLINE_SECS)
                .add();
        }
        script
            .step(format!(
                "station switch sandbox: {prefix} back to the default theme"
            ))
            .on_enter(|world: &mut World| {
                *world.resource_mut::<SelectedUiTheme>() = SelectedUiTheme::default();
            })
            .until(frames(SETTLE_FRAMES))
            .add()
    }

    /// The smoke walk. Inert unless `NOVA_AUTOPILOT` is set.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let script = AutopilotPlugin::<GameStates>::new()
            .step("station switch sandbox: load the void and dock at SHOP")
            .enter(GameStates::Loading)
            .until(when(|world| {
                world
                    .get_resource::<Staging>()
                    .is_some_and(|staging| staging.docked && staging.owned)
            }))
            .diagnose(|world| format!("{:?}", world.get_resource::<Staging>()))
            .deadline(LOAD_SECS)
            .add()
            .step("station switch sandbox: buy SHOP")
            .on_enter(|world: &mut World| {
                world.write_message(StationBuyCommand);
            })
            .until(when(|world| {
                world.get::<OwnedStationMarker>(shop(world)).is_some()
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("station switch sandbox: open SHOP on the Stations tab")
            .on_enter(|world: &mut World| {
                world.resource_mut::<StationsRuntime>().picked =
                    Some(StationPickType::Owned(body_id(SHOP_ID)));
                station_void::open_pane(world, InterfacePaneType::Stations);
            })
            .until(ui_node_present(STATIONS_SWITCH))
            .deadline(BEAT_SECS)
            .add()
            .step("station switch sandbox: settle SHOP's detail")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station switch sandbox: check Switch on SHOP")
            .on_enter(|world: &mut World| {
                assert!(
                    live(world, STATIONS_SWITCH) && helm(world).is_none(),
                    "station_switch_sandbox: docked at an owned SHOP, its detail shows a live \
                     Switch and no helm holds"
                );
                info!("station_switch_sandbox: PASS an owned docked station shows Switch");
            })
            .until(frames(1))
            .add();
        let script = shoot_in_themes(script, "station-switch-stations").click_named(
            "station switch sandbox: take SHOP's helm",
            STATIONS_SWITCH,
            when(|world| helm(world) == Some(shop(world))),
            BEAT_SECS,
        );
        let script = close(script, "on SHOP's helm")
            .step("station switch sandbox: check the camera on SHOP")
            .on_enter(|world: &mut World| {
                let (shop, player) = (shop(world), player(world).expect("the player flies"));
                assert!(
                    station_void::docked_at(world, SHOP_ID),
                    "station_switch_sandbox: the ship stays docked at SHOP under its helm"
                );
                assert!(
                    camera_on(world, shop) && !camera_on(world, player),
                    "station_switch_sandbox: the chase camera orbits SHOP"
                );
                assert!(
                    !world.resource::<FlightVerbHints>().dock.shown,
                    "station_switch_sandbox: Undock is hidden under the station helm"
                );
                info!("station_switch_sandbox: PASS the helm moves the camera onto SHOP");
            })
            .until(frames(1))
            .add();
        let script = shoot_in_themes(script, "station-switch-camera")
            .step("station switch sandbox: open the Hull tab")
            .on_enter(|world: &mut World| {
                station_void::open_pane(world, InterfacePaneType::Hull);
            })
            .until(when(|world| {
                *world.resource::<HullViewSubject>()
                    == HullViewSubject(HullSubjectType::Station(shop(world)))
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("station switch sandbox: settle the Hull tab")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station switch sandbox: check the Hull tab")
            .on_enter(|_: &mut World| {
                info!("station_switch_sandbox: PASS the Hull tab shows SHOP");
            })
            .until(frames(1))
            .add();
        let script = shoot_in_themes(script, "station-switch-ship")
            .step("station switch sandbox: pick the ship on the Ships tab")
            .on_enter(|world: &mut World| {
                let player = player(world).expect("the player flies");
                let mut runtime = world.resource_mut::<ShipsRuntime>();
                runtime.show(ShipJobFilterType::All, None);
                runtime.picked = Some(ShipKeyType::Ship(player));
                station_void::open_pane(world, InterfacePaneType::Ships);
            })
            .until(ui_node_present(SHIPS_SWITCH))
            .deadline(BEAT_SECS)
            .add()
            .step("station switch sandbox: settle the ship's row")
            .until(frames(SETTLE_FRAMES))
            .add();
        let script = shoot_in_themes(script, "station-switch-flown").click_named(
            "station switch sandbox: give the helm back",
            SHIPS_SWITCH,
            when(|world| helm(world).is_none()),
            BEAT_SECS,
        );
        let script = close(script, "back on the ship")
            .step("station switch sandbox: check the camera on the ship")
            .on_enter(|world: &mut World| {
                let player = player(world).expect("the player flies");
                assert!(
                    camera_on(world, player),
                    "station_switch_sandbox: the chase camera orbits the ship again"
                );
                assert!(
                    world.resource::<FlightVerbHints>().dock.shown,
                    "station_switch_sandbox: Undock shows again on the ship"
                );
                info!("station_switch_sandbox: PASS Switch on the ship's row ends the helm");
            })
            .until(frames(1))
            .add();
        shoot_in_themes(script, "station-switch-back")
    }
}
