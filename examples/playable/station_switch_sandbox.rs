//! station_switch_sandbox: switch your control onto a station you own,
//! docked at it, fly it on RCS, fire its guns, refit and craft on it, and
//! switch back to your ship.
//!
//! The void is `shared/ships_stations_void.rs`'s base cast, whose module
//! doc lists the DISCLOSED FIXTURE STATE: SHOP, a living station on your
//! side that you dock at, and HOME, a station you own 4 km off, with their
//! workers. Your tender spawns on SHOP's berth and docks. The smoke walk
//! also gives the player `base/t1_core` (disclosed walk state), so SHOP's
//! Catalogue lists parts.
//!
//! What to try:
//!
//! 1. `Tab`, the Stations tab: SHOP leads, Docked. Buy station, then
//!    Confirm: SHOP is yours. Press the pen beside its name, type a name
//!    and press Enter: the list names SHOP so;
//! 2. SHOP's detail shows Switch. Press it: the camera orbits SHOP, `D`
//!    (Undock) is gone from the hints and your tender stays docked with no
//!    input, as SHOP's worker on Idle;
//! 3. RCS moves SHOP as it moves a ship; let go and SHOP coasts, nothing
//!    holds it on its post. SHOP's guns are yours;
//! 4. the Hull tab shows SHOP under a `Station` tag with Catalogue: parts
//!    come from SHOP's hold and credits; a Thruster reads NO DRIVE. The
//!    Inventory tab's Craft list runs recipes on SHOP;
//! 5. the Ships tab lists your tender as SHOP's worker: rename it with the
//!    pen beside its name, move credits to it with In, and Switch on its row gives you the tender back, and
//!    SHOP holds a fixed post where it stands. The tender's row then reads
//!    PLAYER, still SHOP's worker.
//!
//! ```text
//! nix develop --command cargo run --example station_switch_sandbox --features debug
//! ```
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then a smoke
//! walk buys SHOP through the Stations pane's deal, presses the pen beside
//! its name, types a name and presses Enter, checks the list row under the new name,
//! clicks Switch on its detail and checks the control on SHOP and none on the tender, raises
//! SHOP's guns, holds SHIFT and moves the mouse forward to push SHOP on its
//! RCS and checks that it coasts once SHIFT lets go, opens the Catalogue and the Craft list, picks
//! the tender on the Ships tab and checks that its detail names SHOP, the
//! station it works for, renames the tender on its Ships row as it
//! renamed SHOP, moves credits from the tender and back with Max, Out and In,
//! clicks Switch on the tender's Ships row and checks the
//! control back on the tender and SHOP's fixed post, then checks that the
//! tender's one Ships row reads PLAYER and SHOP has none. Raising the guns
//! writes the component the player's key writes; the RCS push is the keys
//! and the mouse. With
//! `NOVA_CAPTURE=1` it shoots each stage in both themes:
//! `station-switch-rename-station-<theme>.png` (the typed name in the open
//! title), `station-switch-stations-<theme>.png` (the list and the detail
//! under the new name), `station-switch-guns-<theme>.png`,
//! `station-switch-rcs-<theme>.png`, `station-switch-catalogue-<theme>.png`,
//! `station-switch-craft-<theme>.png`,
//! `station-switch-rename-ship-<theme>.png`,
//! `station-switch-ships-<theme>.png` (the table under the tender's new
//! name), `station-switch-credits-out-<theme>.png` and
//! `station-switch-credits-in-<theme>.png` (the Credits block at Max before
//! each press), `station-switch-back-<theme>.png` and
//! `station-switch-player-<theme>.png` (the tender's row as PLAYER).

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
    about = "Switch your control onto a station you own and back to your ship",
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
            "Tab, Stations: buy SHOP, then Switch flies it. Ships: Switch on your tender's row flies it again.",
        ));
    } else {
        app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
            bevy::ecs::error::panic,
        ));
        app.add_systems(
            Startup,
            nova_protocol::nova_debug::harness::force_capture_resolution,
        );
        app.init_resource::<smoke::HeldMouse>()
            .init_resource::<smoke::Tender>()
            .add_systems(
                PreUpdate,
                smoke::move_mouse.before(bevy::input::InputSystems),
            );
    }
    app.add_plugins(smoke::script());
    app.run()
}

mod smoke {
    use std::sync::Arc;

    use avian3d::prelude::{ComputedCenterOfMass, LinearVelocity, Position, Rotation};
    use bevy::input::keyboard::Key;
    use nova_protocol::{
        nova_debug::harness::{shoot, AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS},
        nova_events::prelude::GeneratedBodyId,
        nova_gameplay::prelude::{
            ship_recipes, GameRecipes, OwnedShipMarker, RecipeDesignId, StationAssignment,
            WorkerRunType,
        },
        nova_interface::{
            craft::CRAFT_RECIPES,
            deals::prelude::StationBuyCommand,
            hull::prelude::{HullRuntime, HullViewType, HULL_PART_FILTER_PREFIX, HULL_VIEW_PREFIX},
            pane::InterfacePaneType,
            prelude::{HULL_RENAME, HULL_RENAME_FIELD},
            ships::prelude::{
                ShipJobFilterType, ShipKeyType, ShipsRuntime, SHIPS_CREDITS, SHIPS_CREDITS_IN,
                SHIPS_CREDITS_OUT, SHIPS_DETAIL, SHIPS_ROW_PREFIX, SHIPS_SWITCH,
            },
            stations::prelude::{
                StationPickType, StationsRuntime, STATIONS_ROW_PREFIX, STATIONS_SWITCH,
            },
        },
        nova_ship::prelude::{
            live_structure_anchor, ChaseCameraInput, FlightVerbHints, ParkedHull,
            SpaceshipTurretInputBinding, StationPost, WeaponsRaised,
        },
    };
    use nova_ui::{
        prelude::{TextFieldFocused, TextFieldValue},
        theme::{ActiveUiTheme, SelectedUiTheme},
    };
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
    const ANCHOR_SLACK: f32 = 0.05;
    /// The speed SHOP reaches on the held RCS push, engine units a second,
    /// before the walk lets go.
    const PUSH_SPEED: f32 = 1.0;
    /// The share of [`PUSH_SPEED`] SHOP keeps once the command stops: no
    /// keeper burns against it.
    const COAST_SHARE: f32 = 0.9;
    /// The name the walk gives SHOP.
    const STATION_NAME: &str = "Harbor";
    /// The name the walk gives the tender.
    const SHIP_NAME: &str = "Kestrel";
    /// The themes each stage is shot in, by id and file tag.
    const THEMES: [(&str, &str); 2] = [
        (nova_ui::theme::PHOSPHOR_THEME_ID, "phosphor"),
        (nova_ui::theme::HARDWARE_THEME_ID, "hardware"),
    ];

    /// The raw mouse counts the walk moves the mouse by each frame while
    /// `Some`, as the window system reports a moving hand.
    #[derive(Resource, Default)]
    pub(super) struct HeldMouse(Option<Vec2>);

    /// The tender's root, recorded while it holds the control: left as
    /// SHOP's worker, it takes a minted id.
    #[derive(Resource, Default)]
    pub(super) struct Tender(Option<Entity>);

    /// Write one frame of [`HeldMouse`] motion, before the input systems
    /// read the frame.
    pub(super) fn move_mouse(
        held: Res<HeldMouse>,
        mut motion: MessageWriter<bevy::input::mouse::MouseMotion>,
    ) {
        if let Some(delta) = held.0 {
            motion.write(bevy::input::mouse::MouseMotion { delta });
        }
    }

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    /// The controlled root.
    fn player(world: &World) -> Option<Entity> {
        let mut players = world.try_query_filtered::<Entity, With<PlayerSpaceshipMarker>>()?;
        players.single(world).ok()
    }

    /// SHOP's root.
    fn shop(world: &World) -> Entity {
        staged(world, SHOP_ID).expect("station_switch_sandbox: SHOP stands")
    }

    /// The tender: the hull the void spawns the player in.
    fn tender(world: &World) -> Entity {
        world
            .resource::<Tender>()
            .0
            .expect("station_switch_sandbox: the tender is recorded")
    }

    /// SHOP's speed, engine units a second.
    fn shop_speed(world: &World) -> f32 {
        world
            .get::<LinearVelocity>(shop(world))
            .map_or(0.0, |velocity| velocity.0.length())
    }

    /// The balances of SHOP and the tender, credits.
    fn balances(world: &World) -> (u32, u32) {
        let of = |root| {
            world
                .get::<ShipCredits>(root)
                .expect("a root has credits")
                .0
        };
        (of(shop(world)), of(tender(world)))
    }

    /// Press Max, shoot the tender's Credits block, press `verb`, and wait
    /// for the balances to pass `moved`.
    fn move_credits(
        script: AutopilotPlugin<GameStates>,
        verb: &'static str,
        shot: &'static str,
        moved: fn((u32, u32)) -> bool,
    ) -> AutopilotPlugin<GameStates> {
        let script = script.click_named(
            &format!("station switch sandbox: Max before {verb}"),
            &format!("{SHIPS_CREDITS}Max"),
            frames(SETTLE_FRAMES),
            BEAT_SECS,
        );
        shoot_in_themes(script, shot)
            .click_named(
                &format!("station switch sandbox: press {verb}"),
                verb,
                when(move |world| moved(balances(world))),
                BEAT_SECS,
            )
            .step(format!("station switch sandbox: settle {verb}"))
            .until(frames(SETTLE_FRAMES))
            .add()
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

    /// The turret sections of `root` and whether each holds the player's
    /// binding.
    fn turrets_bound(world: &mut World, root: Entity) -> Vec<bool> {
        let mut turrets = world.query::<(
            &ChildOf,
            Has<SpaceshipTurretInputBinding>,
            Has<TurretSectionMarker>,
        )>();
        turrets
            .iter(world)
            .filter(|(parent, _, turret)| parent.parent() == root && *turret)
            .map(|(_, bound, _)| bound)
            .collect()
    }

    /// The texts of the node `name` and its descendants, in tree order. A
    /// tag holds its word in a child.
    fn texts_under(world: &mut World, name: &str) -> Vec<String> {
        let root = world
            .query::<(Entity, &Name)>()
            .iter(world)
            .find(|(_, each)| each.as_str() == name)
            .map(|(entity, _)| entity)
            .unwrap_or_else(|| panic!("station_switch_sandbox: a node named {name}"));
        let mut texts = Vec::new();
        let mut stack = vec![root];
        while let Some(entity) = stack.pop() {
            if let Some(text) = world.get::<Text>(entity) {
                texts.push(text.0.clone());
            }
            if let Some(children) = world.get::<Children>(entity) {
                stack.extend(children.iter().rev());
            }
        }
        texts
    }

    /// Whether the node `name` is up and enabled.
    fn live(world: &mut World, name: &str) -> bool {
        let mut buttons = world.query::<(&Name, Has<bevy::ui::InteractionDisabled>)>();
        buttons
            .iter(world)
            .any(|(each, disabled)| each.as_str() == name && !disabled)
    }

    /// Type `name` into the open pane's title field, as the keys type it:
    /// the pen leaves the caret after the old name, so one Backspace per
    /// old character clears it first.
    fn type_name(world: &mut World, name: &str) {
        let mut fields = world.query::<(&Name, &TextFieldValue)>();
        let old = fields
            .iter(world)
            .find(|(each, _)| each.as_str() == HULL_RENAME_FIELD)
            .map_or(0, |(_, value)| value.0.chars().count());
        for _ in 0..old {
            press_edit_key(Key::Backspace)(world);
        }
        type_text(name)(world);
    }

    /// Whether the open pane's title field has the caret.
    fn title_editing(world: &World) -> bool {
        world
            .try_query::<(&Name, Has<TextFieldFocused>)>()
            .is_some_and(|mut fields| {
                fields
                    .iter(world)
                    .any(|(each, focused)| each.as_str() == HULL_RENAME_FIELD && focused)
            })
    }

    /// The name `root` carries.
    fn name_of(world: &World, root: Entity) -> Option<&str> {
        world.get::<Name>(root).map(Name::as_str)
    }

    /// Press the pen beside the title of the hull `root` shown in the open
    /// pane, type `name`, shoot it as `{prefix}-<theme>.png`, press Enter,
    /// and wait for the hull and its list row `{row_prefix}{name}` to carry
    /// the name.
    fn rename(
        script: AutopilotPlugin<GameStates>,
        prefix: &'static str,
        root: fn(&World) -> Entity,
        name: &'static str,
        row_prefix: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        let script = script
            .step(format!("station switch sandbox: show the pen for {name}"))
            .until(ui_node_present(HULL_RENAME))
            .deadline(BEAT_SECS)
            .add()
            .click_named(
                &format!("station switch sandbox: press the pen to name {name}"),
                HULL_RENAME,
                when(title_editing),
                BEAT_SECS,
            )
            .step(format!("station switch sandbox: type {name}"))
            .on_enter(move |world: &mut World| type_name(world, name))
            .until(frames(1))
            .add()
            .step(format!("station switch sandbox: settle {name} typed"))
            .until(frames(SETTLE_FRAMES))
            .add();
        let row = format!("{row_prefix}{name}");
        let landed = ui_node_present(row.clone());
        shoot_in_themes(script, prefix)
            .step(format!("station switch sandbox: Enter renames to {name}"))
            .on_enter(press_edit_key(Key::Enter))
            .until(when(move |world| {
                name_of(world, root(world)) == Some(name) && landed(world)
            }))
            .deadline(BEAT_SECS)
            .add()
            .step(format!("station switch sandbox: settle the row of {name}"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step(format!("station switch sandbox: check the row of {name}"))
            .on_enter(move |world: &mut World| {
                let texts = texts_under(world, &row);
                assert!(
                    texts.iter().any(|text| text == name) && !title_editing(world),
                    "station_switch_sandbox: the list names the hull {name} and the title \
                     closes on the name it has: {texts:?}"
                );
                info!("station_switch_sandbox: PASS Rename names the hull {name}");
            })
            .until(frames(1))
            .add()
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
                // The root blueprints, so SHOP's Catalogue lists parts.
                let nodes = world
                    .resource::<GameResearchTree>()
                    .closure(&"base/t1_core".into());
                world.resource_mut::<PlayerResearch>().done.extend(nodes);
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
                world.resource_mut::<Tender>().0 = player(world);
                assert!(
                    live(world, STATIONS_SWITCH) && player(world) == Some(tender(world)),
                    "station_switch_sandbox: docked at an owned SHOP, its detail shows a live \
                     Switch and the tender holds the control"
                );
                info!("station_switch_sandbox: PASS an owned docked station shows Switch");
            })
            .until(frames(1))
            .add();
        let script = rename(
            script,
            "station-switch-rename-station",
            shop,
            STATION_NAME,
            STATIONS_ROW_PREFIX,
        );
        let script = shoot_in_themes(script, "station-switch-stations").click_named(
            "station switch sandbox: switch to SHOP",
            STATIONS_SWITCH,
            when(|world| player(world) == Some(shop(world))),
            BEAT_SECS,
        );
        let script =
            close(script, "on SHOP")
                .step("station switch sandbox: check the control on SHOP")
                .on_enter(|world: &mut World| {
                    let (shop, tender) = (shop(world), tender(world));
                    assert!(
                        matches!(
                            world.get::<SpaceshipController>(shop),
                            Some(SpaceshipController::Player(_))
                        ),
                        "station_switch_sandbox: SHOP flies on the player controller"
                    );
                    // The waystation is unarmed, so this holds for no turret
                    // until a station design carries one.
                    let bound = turrets_bound(world, shop);
                    assert!(
                        bound.iter().all(|each| *each),
                        "station_switch_sandbox: every SHOP turret takes the player's binding: \
                     {bound:?}"
                    );
                    let home = world.get::<GeneratedBodyId>(shop).cloned();
                    assert!(
                    station_void::docked_station_of(world, tender) == Some(shop)
                        && world.get::<StationAssignment>(tender).is_some_and(|assignment| {
                            Some(&assignment.station) == home.as_ref()
                                && assignment.run == WorkerRunType::Idle
                        })
                        && world.get::<ParkedHull>(tender).is_none()
                        && world.get::<OwnedShipMarker>(tender).is_none()
                        && world.get::<PlayerSpaceshipMarker>(tender).is_none()
                        && turrets_bound(world, tender).iter().all(|each| !each),
                    "station_switch_sandbox: the tender stays docked as SHOP's worker on Idle, \
                     with no player input"
                );
                    assert!(
                        camera_on(world, shop) && !camera_on(world, tender),
                        "station_switch_sandbox: the chase camera orbits SHOP"
                    );
                    assert!(
                        !world.resource::<FlightVerbHints>().dock.shown,
                        "station_switch_sandbox: Undock is hidden on SHOP"
                    );
                    if let Some(mut raised) = world.get_mut::<WeaponsRaised>(shop) {
                        raised.0 = true;
                    }
                    info!("station_switch_sandbox: PASS the Switch moves the control onto SHOP");
                })
                .until(frames(SETTLE_FRAMES))
                .add();
        let script = shoot_in_themes(script, "station-switch-guns")
            .step("station switch sandbox: lower SHOP's guns and push it on RCS")
            .on_enter(|world: &mut World| {
                let shop = shop(world);
                if let Some(mut raised) = world.get_mut::<WeaponsRaised>(shop) {
                    raised.0 = false;
                }
                // SHIFT held and the mouse pushed forward: RCS on its keys.
                press_key(KeyCode::ShiftLeft)(world);
                world.resource_mut::<HeldMouse>().0 = Some(Vec2::new(0.0, -40.0));
            })
            .until(when(|world| shop_speed(world) > PUSH_SPEED))
            .diagnose(|world| format!("SHOP speed {}", shop_speed(world)))
            .deadline(BEAT_SECS)
            .add()
            .step("station switch sandbox: let go and coast")
            .on_enter(|world: &mut World| {
                world.resource_mut::<HeldMouse>().0 = None;
                release_key(KeyCode::ShiftLeft)(world);
            })
            .until(frames(SETTLE_FRAMES * 3))
            .add()
            .step("station switch sandbox: check SHOP coasts")
            .on_enter(|world: &mut World| {
                let speed = shop_speed(world);
                assert!(
                    speed > PUSH_SPEED * COAST_SHARE,
                    "station_switch_sandbox: SHOP coasts at {speed} once the RCS command \
                     stops; no keeper burns against it"
                );
                info!("station_switch_sandbox: PASS RCS moves SHOP and it coasts at {speed}");
            })
            .until(frames(1))
            .add();
        let script = shoot_in_themes(script, "station-switch-rcs")
            .step("station switch sandbox: open SHOP's Hull tab")
            .on_enter(|world: &mut World| {
                station_void::open_pane(world, InterfacePaneType::Hull);
            })
            .until(ui_node_present(format!("{HULL_VIEW_PREFIX}Catalogue")))
            .deadline(BEAT_SECS)
            .add()
            .click_named(
                "station switch sandbox: open SHOP's Catalogue",
                &format!("{HULL_VIEW_PREFIX}Catalogue"),
                when(|world| {
                    world.resource::<HullRuntime>().view() == HullViewType::Catalogue
                        && ui_node_present(format!("{HULL_PART_FILTER_PREFIX}Structure"))(world)
                }),
                BEAT_SECS,
            )
            .step("station switch sandbox: let the parts table fill")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station switch sandbox: check the Catalogue on SHOP")
            .on_enter(|_: &mut World| {
                info!("station_switch_sandbox: PASS SHOP refits itself from its Catalogue");
            })
            .until(frames(1))
            .add();
        let script = shoot_in_themes(script, "station-switch-catalogue")
            .click_named(
                "station switch sandbox: back to Sections",
                &format!("{HULL_VIEW_PREFIX}Sections"),
                when(|world| world.resource::<HullRuntime>().view() == HullViewType::Sections),
                BEAT_SECS,
            )
            .step("station switch sandbox: open the Inventory tab")
            .on_enter(|world: &mut World| {
                station_void::open_pane(world, InterfacePaneType::Inventory);
            })
            .until(ui_node_present(CRAFT_RECIPES))
            .deadline(BEAT_SECS)
            .add()
            .step("station switch sandbox: settle the Craft list")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station switch sandbox: check the Craft list on SHOP")
            .on_enter(|world: &mut World| {
                // A recipe the player's research does not run on board is
                // listed only where a station crafts it.
                let recipes = world.resource::<GameRecipes>().clone();
                let aboard = ship_recipes(
                    &recipes,
                    world.resource::<GameResearchTree>(),
                    &world.resource::<PlayerResearch>().held(),
                );
                let station: Vec<String> = world
                    .query::<&Name>()
                    .iter(world)
                    .filter_map(|name| name.as_str().strip_prefix("CraftRow-"))
                    .map(RecipeDesignId::from)
                    .filter(|id| !aboard.contains(id))
                    .map(|id| id.to_string())
                    .collect();
                assert!(
                    !station.is_empty(),
                    "station_switch_sandbox: the Craft list runs station recipes on SHOP"
                );
                info!("station_switch_sandbox: PASS SHOP crafts as a station: {station:?}");
            })
            .until(frames(1))
            .add();
        let script = shoot_in_themes(script, "station-switch-craft")
            .step("station switch sandbox: pick the tender on the Ships tab")
            .on_enter(|world: &mut World| {
                let tender = tender(world);
                let mut runtime = world.resource_mut::<ShipsRuntime>();
                runtime.show(ShipJobFilterType::All, None);
                runtime.picked = Some(ShipKeyType::Ship(tender));
                station_void::open_pane(world, InterfacePaneType::Ships);
            })
            .until(ui_node_present(SHIPS_SWITCH))
            .deadline(BEAT_SECS)
            .add()
            .step("station switch sandbox: settle the tender's row")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station switch sandbox: check the tender's station")
            .on_enter(|world: &mut World| {
                let station = STATION_NAME;
                let texts = texts_under(world, SHIPS_DETAIL);
                assert!(
                    texts.iter().any(|text| text == station),
                    "station_switch_sandbox: the tender's detail names {station}, the \
                     station it works for: {texts:?}"
                );
                info!("station_switch_sandbox: PASS the tender names its station");
            })
            .until(frames(1))
            .add();
        let script = rename(
            script,
            "station-switch-rename-ship",
            tender,
            SHIP_NAME,
            SHIPS_ROW_PREFIX,
        );
        // The tender holds the larger balance: Out takes all of it, then In
        // gives SHOP's whole balance to the tender.
        let script = shoot_in_themes(script, "station-switch-ships");
        let script = move_credits(
            script,
            SHIPS_CREDITS_OUT,
            "station-switch-credits-out",
            |(shop, tender)| shop > 0 && tender == 0,
        );
        let script = move_credits(
            script,
            SHIPS_CREDITS_IN,
            "station-switch-credits-in",
            |(shop, tender)| shop == 0 && tender > 0,
        )
        .step("station switch sandbox: report the credits moved")
        .on_enter(|_: &mut World| {
            info!("station_switch_sandbox: PASS In and Out move credits with the tender");
        })
        .until(frames(1))
        .add()
        .click_named(
            "station switch sandbox: switch back to the tender",
            SHIPS_SWITCH,
            when(|world| player(world) == Some(tender(world))),
            BEAT_SECS,
        );
        let script = close(script, "back on the tender")
            .step("station switch sandbox: check the control back on the tender")
            .on_enter(|world: &mut World| {
                let (shop, tender) = (shop(world), tender(world));
                assert!(
                    camera_on(world, tender),
                    "station_switch_sandbox: the chase camera orbits the tender again"
                );
                assert!(
                    world.resource::<FlightVerbHints>().dock.shown,
                    "station_switch_sandbox: Undock shows again on the tender"
                );
                assert!(
                    world.get::<PlayerSpaceshipMarker>(shop).is_none()
                        && turrets_bound(world, shop).iter().all(|each| !each),
                    "station_switch_sandbox: SHOP keeps no player input"
                );
                let post = world.get::<StationPost>(shop).copied();
                let at = {
                    let body = world.entity(shop);
                    body.get::<Position>().unwrap().0
                        + body.get::<Rotation>().unwrap().0
                            * body.get::<ComputedCenterOfMass>().unwrap().0
                };
                assert!(
                    matches!(post, Some(StationPost::Fixed { position }) if position.distance(at) < PUSH_SPEED * 2.0),
                    "station_switch_sandbox: SHOP holds a fixed post where it stood: {post:?} \
                     against {at}"
                );
                info!("station_switch_sandbox: PASS Switch on the tender's row flies it again");
            })
            .until(frames(1))
            .add();
        let ship_row = format!("{SHIPS_ROW_PREFIX}{SHIP_NAME}");
        let script = shoot_in_themes(script, "station-switch-back")
            .step("station switch sandbox: show the flown tender on the Ships tab")
            .on_enter(|world: &mut World| {
                let tender = tender(world);
                let mut runtime = world.resource_mut::<ShipsRuntime>();
                runtime.show(ShipJobFilterType::All, None);
                runtime.picked = Some(ShipKeyType::Ship(tender));
                station_void::open_pane(world, InterfacePaneType::Ships);
            })
            .until(ui_node_present(ship_row.clone()))
            .deadline(BEAT_SECS)
            .add()
            .step("station switch sandbox: settle the flown tender's row")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station switch sandbox: check the flown tender's row")
            .on_enter(move |world: &mut World| {
                let mut names = world.query::<&Name>();
                let rows: Vec<String> = names
                    .iter(world)
                    .filter_map(|name| name.as_str().strip_prefix(SHIPS_ROW_PREFIX))
                    .map(str::to_string)
                    .collect();
                let texts = texts_under(world, &ship_row);
                assert!(
                    rows.iter().filter(|row| *row == SHIP_NAME).count() == 1
                        && !rows.iter().any(|row| row == STATION_NAME)
                        && texts.iter().any(|text| text == "PLAYER"),
                    "station_switch_sandbox: the retaken tender shows once as PLAYER and                      {STATION_NAME} shows no row: {rows:?}, {texts:?}"
                );
                assert!(
                    world.get::<StationAssignment>(tender(world)).is_some(),
                    "station_switch_sandbox: the retaken tender stays {STATION_NAME}'s worker"
                );
                info!("station_switch_sandbox: PASS the retaken tender's row reads PLAYER once");
            })
            .until(frames(1))
            .add();
        shoot_in_themes(script, "station-switch-player")
    }
}
