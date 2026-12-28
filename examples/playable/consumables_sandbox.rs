//! consumables_sandbox: fly with repair kits aboard and a damaged hull, and
//! use a kit from the Inventory pane.
//!
//! The stage is a mod, [`CONTENT`], installed in this run's own profile: one
//! void scenario with a base Interceptor and an `on OnItemUsed` handler. A void
//! run gets no rule from base's `world` block, so the scenario authors the
//! repair itself, with base's numbers. THE HOLD AND THE HULL DAMAGE ARE
//! DISCLOSED FIXTURE STATE: three repair kits, and two hull plates set 35 HP
//! below their maximum.
//!
//! What to do:
//!
//! 1. press Tab, open Inventory and click the repair kit row: the inspector
//!    shows Use. It is enabled while a use would pass;
//! 2. click Use: one kit leaves the hold. Close the interface; the interface
//!    holds the clock, so the repair runs once it closes;
//! 3. read the speed chip: a kit ring shows while the kit heals the plates,
//!    the most damaged first;
//! 4. open the Inventory again while the kit runs, or once the hull is whole:
//!    Use is greyed, and a press plays the deny cue.
//!
//! The diagnostics layer (F3) is on at start: panel lines with the held kits,
//! the running effect and the damaged plates' health, and a detail line per
//! other section.
//!
//! ```text
//! nix develop --command cargo run --example consumables_sandbox --features debug
//! ```
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then a smoke
//! walk opens the Inventory, picks the kit row, clicks Use, closes the
//! interface, waits out the repair and opens the Inventory again to find Use
//! greyed. `NOVA_CAPTURE=1` hides the diagnostics panel and the status bar,
//! then shoots the ship at the start, the damaged plate in the Hull pane, the
//! Use button, the kit's chip in flight, the healed hull in flight and in the
//! Hull pane, and the greyed Use button.

use bevy::prelude::*;
use diagnostics::{DiagnosticsPanel, DiagnosticsSystems};
use nova_protocol::{nova_debug::diagnostics, prelude::*};

#[path = "shared/open_world_stage.rs"]
mod open_world_stage;

/// The mod this run installs, and the scenario it plays.
const MOD_ID: &str = "consumables_sandbox";
const SCENARIO: &str = "consumables_sandbox/repair_kit";

/// The mod's one content file.
const CONTENT: &str = r#"scenario consumables_sandbox/repair_kit {
  name = "Repair kit range"
  description = "Use a repair kit on a damaged hull."
  role = chapter
  cubemap = "dep://base/textures/cubemap.png"
  world = void(interface = [map, hull, inventory])
  on OnStart once start {
    spawn_scenario_object(
      base = { id = "player_spaceship", name = "Player", position = (0, 0, 0), rotation = (0, 0, 0, 1) },
      kind = spaceship(
        design = prototype(id = "base/interceptor"),
        controller = player(input_mapping = {
          pdc_port = [mouse(left), gamepad(right_trigger2)],
          pdc_starboard = [mouse(left), gamepad(right_trigger2)],
        }),
        initial_velocity = (0, 0, 0),
        inventory = { "base/RepairKit" = 3 },
        lootable = false,
        credits = 0,
      ),
    )
    spawn_scenario_object(
      base = { id = "key", name = "Key Light", position = (-600, 500, 600), rotation = (0, 0, 0, 1) },
      kind = light(
        directional(
          illuminance = 11000,
          color = srgba(red = 1, green = 0.96, blue = 0.9, alpha = 1),
          shadows = true,
          aim = (0, 0, 0),
        ),
      ),
    )
    spawn_scenario_object(
      base = { id = "rim", name = "Rim Light", position = (300, 400, -800), rotation = (0, 0, 0, 1) },
      kind = light(
        directional(
          illuminance = 16000,
          color = srgba(red = 0.72, green = 0.86, blue = 1, alpha = 1),
          shadows = false,
          aim = (0, 0, 0),
        ),
      ),
    )
    spawn_scenario_object(
      base = { id = "fill", name = "Fill Light", position = (700, -200, 400), rotation = (0, 0, 0, 1) },
      kind = light(
        directional(
          illuminance = 2600,
          color = srgba(red = 0.62, green = 0.72, blue = 0.95, alpha = 1),
          shadows = false,
          aim = (0, 0, 0),
        ),
      ),
    )
  }
  on OnItemUsed {
    filter item(id = base/RepairKit)
    consume_item(base/RepairKit, 1)
    repair_section(target = most_damaged, health = 80, duration = 10s)
  }
}
"#;

/// The two plates the fixture damages: the spine behind the bridge and the
/// bow.
const DAMAGED_SECTIONS: [&str; 2] = ["plate_6", "plate_1"];

/// The base repair kit item.
const KIT: &str = "base/RepairKit";

/// The repair kits [`CONTENT`] puts in the hold.
const HOLD_KITS: u32 = 3;
/// The fixture damage on each plate: under a light plate's 60 HP, and under
/// one kit's 80 HP in all.
const HULL_DAMAGE: f32 = 35.0;

/// The intro line.
const INTRO: &str = "Tab, Inventory, pick the repair kit, Use; close the interface to run it.";

fn main() -> bevy::app::AppExit {
    open_world_stage::isolate_the_profile(env!("CARGO_CRATE_NAME"));
    install_the_mod();

    let mut app = editor_app(true, None);
    app.init_resource::<Staging>();
    // The intro shows for a few seconds, over the first captured panes.
    if !nova_protocol::nova_debug::harness::capturing() {
        app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(INTRO));
    }
    app.add_systems(
        Update,
        (
            start_the_scenario.run_if(in_state(GameStates::MainMenu)),
            stage_the_damage.run_if(in_state(GameStates::Playing)),
        ),
    );
    app.add_systems(
        PostUpdate,
        draw_the_consumables
            .in_set(DiagnosticsSystems)
            .after(TransformSystems::Propagate)
            .run_if(in_state(GameStates::Playing).and_then(resource_exists::<ActiveEngineRules>)),
    );

    if std::env::var_os("NOVA_AUTOPILOT").is_some() {
        app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
            bevy::ecs::error::panic,
        ));
        app.add_systems(Startup, force_capture_resolution);
    }
    app.add_plugins(smoke::script());

    app.run()
}

/// Install [`CONTENT`] as a mod in this run's profile.
fn install_the_mod() {
    let bundle = format!("{MOD_ID}.bundle.nova");
    let file = format!("{MOD_ID}.nova");
    let manifest = format!(
        "bundle {{\n    content = [\"{file}\"],\n    meta = {{\n        name = \"Consumables Sandbox\",\n        \
         description = \"A repair kit on a damaged hull.\",\n        author = \"\",\n        \
         version = \"1.0.0\",\n        dependencies = [],\n    }},\n}}\n"
    );
    nova_assets::mod_cache::install_local(
        MOD_ID,
        "1.0.0",
        &bundle,
        &[
            (bundle.clone(), manifest.into_bytes()),
            (file, CONTENT.as_bytes().to_vec()),
        ],
    )
    .expect("the sandbox mod installs in the run's profile");
}

/// Enable the mod on the first menu frame, then start [`SCENARIO`] once the
/// merge registers it. A later Back to Main Menu stays on the menu.
fn start_the_scenario(world: &mut World, mut started: Local<bool>) {
    if *started {
        return;
    }
    if !world.resource::<EnabledMods>().0.contains(MOD_ID) {
        world
            .resource_mut::<EnabledMods>()
            .0
            .insert(MOD_ID.to_string());
        return;
    }
    if !world.resource::<GameScenarios>().contains_key(SCENARIO) {
        return;
    }
    *started = true;
    world.resource_mut::<NewGameScenario>().0 = Some(SCENARIO.to_string());
    *world.resource_mut::<GameMode>() = GameMode::NewGame;
    world
        .resource_mut::<NextState<GameStates>>()
        .set(GameStates::Playing);
}

/// Whether the fixture damage was put on the hull.
#[derive(Resource, Default)]
struct Staging {
    damaged: bool,
}

/// The player root, once it has spawned.
fn player_root(world: &World) -> Option<Entity> {
    let mut players = world.try_query_filtered::<Entity, With<PlayerSpaceshipMarker>>()?;
    players.iter(world).next()
}

/// The player's section with scenario id `id`.
fn player_section(world: &World, id: &str) -> Option<Entity> {
    let children = world.get::<Children>(player_root(world)?)?;
    children.iter().find(|child| {
        world
            .get::<EntityId>(*child)
            .is_some_and(|each| each.0 == id)
    })
}

/// Put the fixture damage on the hull once its sections are up: each of
/// [`DAMAGED_SECTIONS`] [`HULL_DAMAGE`] below its maximum.
fn stage_the_damage(world: &mut World) {
    if world.resource::<Staging>().damaged {
        return;
    }
    let sections = DAMAGED_SECTIONS.map(|id| player_section(world, id));
    if sections
        .iter()
        .any(|section| section.is_none_or(|section| world.get::<Health>(section).is_none()))
    {
        return;
    }
    for section in sections.into_iter().flatten() {
        let mut health = world.get_mut::<Health>(section).expect("checked above");
        health.current = health.max - HULL_DAMAGE;
    }
    world.resource_mut::<Staging>().damaged = true;
    info!("consumables_sandbox: {DAMAGED_SECTIONS:?} are {HULL_DAMAGE} HP down");
}

/// The panel: the held kits, the running effect and each section.
fn draw_the_consumables(
    mut panel: ResMut<DiagnosticsPanel>,
    consumables: Res<ActiveEngineRules>,
    q_player: Query<
        (&ShipInventory, Option<&ShipConsumableEffect>, &Children),
        With<PlayerSpaceshipMarker>,
    >,
    q_section: Query<(&EntityId, &Health), With<SectionMarker>>,
) {
    let Ok((hold, effect, children)) = q_player.single() else {
        return;
    };
    panel.line(format!("Held: {} kits", hold.count(&KIT.into())));
    panel.line(match effect {
        Some(effect) => format!(
            "Running: {} {:.1} s",
            effect.item,
            effect.remaining_secs(
                consumables
                    .item_use(&effect.item)
                    .expect("the compiled item use")
            )
        ),
        None => "Running: none".to_string(),
    });
    for (id, health) in children
        .iter()
        .filter_map(|child| q_section.get(child).ok())
    {
        let line = format!(
            "Section {}: {:.0} / {:.0} HP",
            id.0, health.current, health.max
        );
        // The damaged plates on the panel itself, the rest under detail.
        if DAMAGED_SECTIONS.contains(&id.0.as_str()) {
            panel.line(line);
        } else {
            panel.detail(line);
        }
    }
    panel.hint("TAB", "Inventory, repair kit, Use");
}

mod smoke {
    use std::sync::Arc;

    use nova_protocol::{
        nova_debug::harness::{capturing, AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS},
        nova_interface::{
            hull::prelude::HullRuntime, inventory::INVENTORY_USE_BUTTON, pane::InterfacePaneType,
        },
    };
    use nova_ui::prelude::TooltipPanel;

    use super::*;

    /// Seconds the walk gives the menu, then the void, to load.
    const LOAD_SECS: f32 = 240.0;
    /// Seconds any later beat may stall before the walk fails it.
    const BEAT_SECS: f32 = 60.0;
    /// Real seconds the 10 s repair may take under a software renderer.
    const REPAIR_SECS: f32 = 300.0;
    /// Frames the HUD and the panes get to settle before a shot.
    const SETTLE_FRAMES: u32 = 10;

    /// Hide the diagnostics panel and the status bar on the capture path:
    /// the sandbox's dress, not the game's.
    fn hide_the_dress(world: &mut World) {
        if let Some(mut overlays) =
            world.get_resource_mut::<nova_protocol::nova_debug::hud::overlays::DebugOverlays>()
        {
            overlays.diagnostics = false;
        }
        nova_protocol::nova_debug::harness::hide_status_bar(world);
    }

    /// The frames the capture path writes.
    const FLIGHT_SHOT: &str = "consumables-sandbox-flight.png";
    const HULL_DAMAGED_SHOT: &str = "consumables-sandbox-hull-damaged.png";
    const HULL_HEALED_SHOT: &str = "consumables-sandbox-hull-healed.png";
    const USE_SHOT: &str = "consumables-sandbox-use.png";
    const RUNNING_SHOT: &str = "consumables-sandbox-running.png";
    const HEALED_SHOT: &str = "consumables-sandbox-healed.png";
    const REFUSED_SHOT: &str = "consumables-sandbox-refused.png";

    /// The Inventory row of the player's repair kits.
    const KIT_ROW: &str = "InventoryRowOwnbase/RepairKit";

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    fn player(world: &World) -> Entity {
        player_root(world).expect("consumables_sandbox: a player")
    }

    fn kits(world: &World) -> u32 {
        world
            .get::<ShipInventory>(player(world))
            .expect("consumables_sandbox: the player carries a hold")
            .count(&ItemDesignId::from(KIT))
    }

    fn running(world: &World) -> bool {
        world.get::<ShipConsumableEffect>(player(world)).is_some()
    }

    /// The health the damaged plates miss, each.
    fn missing(world: &World) -> [f32; 2] {
        DAMAGED_SECTIONS.map(|id| {
            let section =
                player_section(world, id).expect("consumables_sandbox: the damaged plate is up");
            let health = world
                .get::<Health>(section)
                .expect("consumables_sandbox: a section carries health");
            health.max - health.current
        })
    }

    fn pause_is(state: PauseStates) -> Arc<Predicate> {
        when(move |world| {
            world
                .get_resource::<State<PauseStates>>()
                .is_some_and(|pause| *pause.get() == state)
        })
    }

    /// The Use button is shown, and whether it is enabled.
    fn use_button(world: &World) -> Option<bool> {
        let mut query = world.try_query::<(&Name, &Node, Has<bevy::ui::InteractionDisabled>)>()?;
        query
            .iter(world)
            .find(|(name, node, _)| {
                name.as_str() == INVENTORY_USE_BUTTON && node.display != Display::None
            })
            .map(|(_, _, disabled)| !disabled)
    }

    fn kit_tooltip_hidden(world: &World) -> bool {
        world
            .try_query_filtered::<(&ChildOf, &Node), With<TooltipPanel>>()
            .is_some_and(|mut query| {
                query.iter(world).any(|(parent, node)| {
                    node.display == Display::None
                        && world
                            .get::<Name>(parent.parent())
                            .is_some_and(|name| name.as_str() == KIT_ROW)
                })
            })
    }

    fn open_pane(world: &mut World, pane: InterfacePaneType) {
        *world.resource_mut::<InterfacePaneType>() = pane;
        world
            .resource_mut::<NextState<PauseStates>>()
            .set(PauseStates::Interface);
    }

    fn open_the_inventory(world: &mut World) {
        open_pane(world, InterfacePaneType::Inventory);
    }

    fn the_plate_is_selected(world: &World) -> bool {
        world
            .get_resource::<HullRuntime>()
            .and_then(HullRuntime::selected)
            .is_some_and(|selected| player_section(world, DAMAGED_SECTIONS[0]) == Some(selected))
    }

    /// Step the Hull pane's selection with `viewer_next` until it is the first
    /// damaged plate.
    fn select_the_plate(world: &mut World, frame: u32) {
        if frame.is_multiple_of(2) && !the_plate_is_selected(world) {
            press_action("viewer_next")(world);
        } else {
            release_action("viewer_next")(world);
        }
    }

    /// Open the Hull pane, select the first damaged plate and shoot `shot`.
    fn shoot_the_hull(
        script: AutopilotPlugin<GameStates>,
        shot: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        script
            .step(format!(
                "consumables sandbox: open the Hull pane for {shot}"
            ))
            .on_enter(|world: &mut World| open_pane(world, InterfacePaneType::Hull))
            .until(and(pause_is(PauseStates::Interface), frames(SETTLE_FRAMES)))
            .deadline(BEAT_SECS)
            .add()
            .step(format!("consumables sandbox: select the plate for {shot}"))
            .each(|world, _, frame| select_the_plate(world, frame))
            .until(when(the_plate_is_selected))
            .deadline(BEAT_SECS)
            .add()
            .step(format!("consumables sandbox: settle {shot}"))
            .on_enter(release_action("viewer_next"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step(format!("consumables sandbox: shoot {shot}"))
            .on_enter(move |world: &mut World| shoot(world, shot))
            .until(shot_written(shot))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
    }

    fn close_the_interface(world: &mut World) {
        world
            .resource_mut::<NextState<PauseStates>>()
            .set(PauseStates::Unpaused);
    }

    fn assert_the_staging(world: &mut World) {
        assert_eq!(kits(world), HOLD_KITS, "consumables_sandbox: kits aboard");
        let missing = missing(world);
        assert!(
            missing.iter().all(|hp| (hp - HULL_DAMAGE).abs() < 1e-3),
            "consumables_sandbox: each plate is {HULL_DAMAGE} HP down: {missing:?}"
        );
        assert!(
            !running(world),
            "consumables_sandbox: nothing runs at the start"
        );
        info!("consumables_sandbox: PASS staged with three kits and two damaged plates");
    }

    fn assert_the_use(world: &mut World) {
        assert!(
            running(world),
            "consumables_sandbox: the Use button started a repair"
        );
        assert_eq!(
            use_button(world),
            Some(false),
            "consumables_sandbox: Use is greyed while the kit runs"
        );
        info!("consumables_sandbox: PASS the Use button used one kit");
    }

    fn assert_the_repair(world: &mut World) {
        let missing = missing(world);
        assert!(
            missing.iter().all(|hp| hp.abs() < 1e-3),
            "consumables_sandbox: the kit healed both plates: {missing:?}"
        );
        assert_eq!(
            kits(world),
            HOLD_KITS - 1,
            "consumables_sandbox: one kit spent"
        );
        info!("consumables_sandbox: PASS the kit healed both plates");
    }

    /// The smoke walk. Inert unless `NOVA_AUTOPILOT` is set.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let script = AutopilotPlugin::<GameStates>::new()
            .step("consumables sandbox: start the scenario")
            .until(state_is(GameStates::Playing))
            .deadline(LOAD_SECS)
            .add()
            .step("consumables sandbox: load the void")
            .until(when(|world| {
                world
                    .get_resource::<Staging>()
                    .is_some_and(|staging| staging.damaged)
            }))
            .deadline(LOAD_SECS)
            .add()
            .step("consumables sandbox: settle the HUD")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("consumables sandbox: check the staging")
            .on_enter(|world: &mut World| {
                assert_the_staging(world);
                if capturing() {
                    hide_the_dress(world);
                }
            })
            .until(frames(1))
            .add()
            .step("consumables sandbox: shoot the ship")
            .on_enter(|world: &mut World| shoot(world, FLIGHT_SHOT))
            .until(shot_written(FLIGHT_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add();
        let script = shoot_the_hull(script, HULL_DAMAGED_SHOT)
            .step("consumables sandbox: open the Inventory")
            .on_enter(open_the_inventory)
            .until(ui_node_present(KIT_ROW))
            .deadline(BEAT_SECS)
            .add()
            .click_named(
                "consumables sandbox: pick the repair kit row",
                KIT_ROW,
                when(|world| use_button(world) == Some(true)),
                BEAT_SECS,
            )
            .step("consumables sandbox: settle the inspector")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("consumables sandbox: dismiss the repair kit tooltip for capture")
            .on_enter(|world: &mut World| {
                if capturing() {
                    // The interface's top-left padding has no hover target.
                    move_cursor(Vec2::ONE)(world);
                }
            })
            .until(when(|world| !capturing() || kit_tooltip_hidden(world)))
            .deadline(BEAT_SECS)
            .add()
            .step("consumables sandbox: shoot the Use button")
            .on_enter(|world: &mut World| shoot(world, USE_SHOT))
            .until(shot_written(USE_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .click_named(
                "consumables sandbox: use a kit",
                INVENTORY_USE_BUTTON,
                when(|world| kits(world) == HOLD_KITS - 1 && use_button(world) == Some(false)),
                BEAT_SECS,
            )
            .step("consumables sandbox: check the Use")
            .on_enter(assert_the_use)
            .until(frames(1))
            .add()
            .step("consumables sandbox: close the interface")
            .on_enter(close_the_interface)
            .until(pause_is(PauseStates::Unpaused))
            .deadline(BEAT_SECS)
            .add()
            .step("consumables sandbox: settle the status chip")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("consumables sandbox: shoot the KIT status chip")
            .on_enter(|world: &mut World| {
                assert!(
                    running(world),
                    "consumables_sandbox: the kit runs in flight"
                );
                shoot(world, RUNNING_SHOT);
            })
            .until(shot_written(RUNNING_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("consumables sandbox: run the repair out")
            .until(when(|world| !running(world)))
            .deadline(REPAIR_SECS)
            .add()
            .step("consumables sandbox: check the repair")
            .on_enter(assert_the_repair)
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("consumables sandbox: shoot the healed hull")
            .on_enter(|world: &mut World| shoot(world, HEALED_SHOT))
            .until(shot_written(HEALED_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add();
        shoot_the_hull(script, HULL_HEALED_SHOT)
            // The inspector keeps the kit row picked while the interface is
            // closed, so Use shows again at once.
            .step("consumables sandbox: open the Inventory on a whole hull")
            .on_enter(open_the_inventory)
            .until(when(|world| use_button(world) == Some(false)))
            .deadline(BEAT_SECS)
            .add()
            .step("consumables sandbox: settle the greyed Use")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("consumables sandbox: shoot the greyed Use")
            .on_enter(|world: &mut World| {
                assert_eq!(
                    kits(world),
                    HOLD_KITS - 1,
                    "consumables_sandbox: no kit spent"
                );
                info!("consumables_sandbox: PASS Use is greyed with nothing to repair");
                shoot(world, REFUSED_SHOT);
            })
            .until(shot_written(REFUSED_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
    }
}
