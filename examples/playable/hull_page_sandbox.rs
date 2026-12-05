//! hull_page_sandbox: start docked at a station that refits, with two hurt
//! plates and no hull plates aboard, and try the Hull page by hand: the
//! Sections view, Repair as a recipe card, and the Catalogue view.
//!
//! The shipped waystation (`block_waystation`) stands in a void; it offers
//! Refit, so the Sections | Catalogue switch shows over the view. The
//! player's hull is the tender from `shared/docking_pair.rs`. THE DAMAGE,
//! THE HOLD AND THE BALANCE ARE DISCLOSED FIXTURE STATE:
//!
//! | What | Fixture |
//! | - | - |
//! | `bow`, `shoulder_port` | at 40 % of their max integrity |
//! | hold | one Light Hull Section recipe, no hull plates |
//! | balance | 20,000 cr |
//!
//! What to do:
//!
//! 1. press Tab and open the Hull tab: the Hull panel shows the hull
//!    integrity and the damaged count;
//! 2. click a hurt plate: the Section panel shows its head and Repair as a
//!    recipe card. With no plates aboard the amount reads `0 / 0` and
//!    Repair is disabled;
//! 3. buy hull plates on the Inventory tab, then come back: the amount
//!    reads `1 / N`; Max, then Repair. The job shows under In progress;
//! 4. close Tab: the job runs on the game clock and the plate heals;
//! 5. Tab, Hull, click the plate again, then Catalogue in the switch: the
//!    parts table with its type filter and its Preparation column; the Light
//!    Hull Section reads Ready, a part the station sells reads Buy. Click a
//!    row: the detail shows its name with the Preparation chip at the right,
//!    its preview and facts, one verb (Place or Craft), Total time and Cost
//!    under Craft, and the part's recipe card. To change a fitted part,
//!    select it, Remove it, then Place the new one on its socket. On Buy the
//!    bought parts carry a credit tag and a
//!    Raw table lists them; on Craft and Unavailable a Craft head shows the
//!    component chain and Raw. In progress under the detail shows only while
//!    the craft queue holds a step.
//!
//! The diagnostics layer (F3) is on at start: in flight, the hull plates
//! aboard and the running jobs.
//!
//! ```text
//! nix develop --command cargo run --example hull_page_sandbox --features debug
//! ```
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then a smoke
//! walk checks the staging, opens the Hull tab and checks the Hull panel,
//! selects the bow plate and checks its head and its Repair at `0 / 0`,
//! disabled, puts [`PLATES`] hull plates in the hold the way a buy on the
//! Inventory tab does, presses Max and Repair and checks the job under In
//! progress, closes the interface until the job ends and checks the plate
//! healed, then selects the bow again and opens the Catalogue. It checks
//! the detail card's layout in each Preparation state, and that no card shows
//! a Swap or an Against text: Ready on the Light Hull Section with the bow
//! selected, Buy on the Basic Thruster Section,
//! then Unavailable on the Mining Beam Section, whose card it scrolls to the
//! Raw table. Before the scroll it checks the tagged verbs, each by walk
//! state it takes back: `HOLD` on Craft with the hold filled with Rations
//! and the Capacitor's inputs in the station's Storage, `PRICE` on Craft
//! with the chain's ores in the hold and the station's balance at the `u32`
//! limit, and at that balance `PRICE` on the Light Hull Section's Place. It
//! then puts the Graphite and Ceramic of one Capacitor in the hold
//! (disclosed walk state), checks Craft, presses Craft and checks that one
//! Capacitor and no section is queued and the card reads Queued, picks the
//! Twin PDC Turret and checks that In progress keeps its row and Cancel
//! under that tall detail, at its head and its end, then presses the step's
//! Cancel. It checks Buy on the kinetic PDC, presses Place, adds the part at a free
//! socket and checks the charge against the shown price. It checks that
//! Remove on that only gun is disabled and untagged under the gun's refund
//! card, that a click leaves it on, and that its tooltip reads `Last weapon`,
//! places a second kinetic PDC
//! from a recipe put in the hold (disclosed walk state), selects it, presses
//! Remove and checks the section count and the refund in the hold, puts the
//! rest of one recipe in the hold (disclosed walk state), picks the PDC in
//! the Catalogue, presses Place, clicks the vacated socket and checks the
//! count, the pose, the charge against the shown price and the parts taken.
//! In Sections it
//! adds [`LOST_PLATES`] plates to the ship's design that have no live
//! section, as a ship that lost them carries (disclosed walk state), checks
//! that the Missing table runs past the side column, and turns the wheel
//! over the column until the last Missing row is in view. Last, back in the
//! Catalogue, it picks every row and checks that the chip stays on the head
//! row at the right.
//! `NOVA_CAPTURE=1` shoots each view in Phosphor and Hardware:
//! `hull-sections-*.png`, `hull-repair-zero-*.png`,
//! `hull-repair-running-*.png`, `hull-catalogue-*.png` (Ready),
//! `hull-catalogue-buy-*.png`, `hull-catalogue-unavailable-*.png`,
//! `hull-catalogue-hold-*.png`, `hull-catalogue-price-craft-*.png`,
//! `hull-catalogue-price-place-*.png`,
//! `hull-catalogue-unavailable-raw-*.png` (the detail panel scrolled),
//! `hull-catalogue-in-progress-tall-*.png`,
//! `hull-catalogue-craft-*.png`, `hull-catalogue-queued-*.png`,
//! `hull-catalogue-buy-pdc-*.png`, `hull-catalogue-placed-*.png`,
//! `hull-catalogue-second-*.png`, `hull-second-placed-*.png`,
//! `hull-remove-offer-*.png`, `hull-removed-*.png`,
//! `hull-catalogue-replace-*.png`, `hull-replaced-*.png`,
//! `hull-scroll-overflow-*.png`, `hull-scroll-end-*.png` and
//! `hull-catalogue-long-name-*.png`.

#[expect(dead_code, reason = "this example flies the tender and moors no spar")]
#[path = "shared/docking_pair.rs"]
mod docking_pair;
#[path = "shared/open_world_stage.rs"]
mod open_world_stage;
#[path = "shared/station_void.rs"]
mod station_void;

use bevy::prelude::*;
use diagnostics::{DiagnosticsPanel, DiagnosticsSystems};
use nova_protocol::{nova_debug::diagnostics, prelude::*};

/// The waystation's park, meters.
const STATION_POSITION: Meters3 = Meters3::new(0.0, 0.0, -150.0);
/// The station's scenario id and name.
const STATION_ID: &str = "waystation";
const STATION_NAME: &str = "WAYSTATION";
/// The player's ship name.
const PLAYER_NAME: &str = "Tender";
/// The design ids of the plates the fixture hurts.
const HURT_SECTIONS: [&str; 2] = ["bow", "shoulder_port"];
/// The share of max integrity a hurt section keeps.
const HURT_SHARE: f32 = 0.4;
/// The part whose recipe the hold carries, so its Preparation reads Parts
/// ready.
const HELD_PART: &str = LIGHT_HULL_SECTION_ID;
/// The part the walk crafts parts for: its Capacitor is neither aboard
/// nor sold, and the ship makes one from Graphite and Ceramic.
const CRAFTED_PART: &str = "mining_beam_section";
/// What the walk puts in the hold for one Capacitor.
const CAPACITOR_INPUTS: [(&str, u32); 2] = [("Graphite", 2), ("Ceramic", 1)];
/// The ores of the whole chain of one Capacitor, whose steps charge fees.
const CAPACITOR_ORES: [(&str, u32); 3] = [("CarbonOre", 4), ("WaterIce", 1), ("StoneOre", 2)];
/// What fills the hold: no recipe of the Capacitor chain takes it.
const FILLER: &str = "Rations";
/// A part whose Unavailable card is taller than the detail's share.
const TALL_PART: &str = "pdc_twin_kinetic_turret_section";
/// The fixture balance.
const CREDITS: u32 = 20_000;
/// The hull plates the walk puts in the hold after the `0 / 0` check.
const PLATES: u32 = 4;
/// The plates the walk's last beat adds to the design as lost: more Missing
/// rows than the side column holds at the capture size.
const LOST_PLATES: usize = 30;

/// The intro line.
const INTRO: &str =
    "Docked and hurt: Tab, Hull, click a hurt plate, Repair; Catalogue in the switch.";

fn main() -> bevy::app::AppExit {
    let mut app = AppBuilder::new()
        .with_game_plugins(ship_page_plugin)
        .build();
    app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(INTRO));
    app.add_systems(
        PostUpdate,
        draw_the_ship
            .in_set(DiagnosticsSystems)
            .after(TransformSystems::Propagate)
            .run_if(in_state(GameStates::Playing)),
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

fn ship_page_plugin(app: &mut App) {
    station_void::stand_in_for_the_open_world(app);
    // The production rename handler, so a rename on the Hull page lands on
    // the ship. Its owner, the world's station fleet, also brings the station
    // books and a world clock this void has no use for.
    app.add_systems(Update, apply_hull_renames);
    app.init_resource::<Staging>();
    app.add_systems(OnEnter(GameAssetsStates::Loaded), load_the_void);
    app.add_systems(Update, stage_the_dock.run_if(in_state(GameStates::Playing)));
}

/// Load the void with the tender on the waystation's berth, carrying one
/// recipe of [`HELD_PART`].
///
/// # Panics
///
/// When the catalog has no [`HELD_PART`].
fn load_the_void(
    mut commands: Commands,
    game_assets: Res<GameAssets>,
    sections: Res<GameSections>,
) {
    let held = sections
        .get_section(HELD_PART)
        .unwrap_or_else(|| panic!("hull_page_sandbox: the catalog has no '{HELD_PART}'"));
    let player = station_void::player(
        PLAYER_NAME,
        station_void::tender_berth(STATION_POSITION),
        SpaceshipConfig {
            controller: SpaceshipController::Player(PlayerControllerConfig::default()),
            design: ShipDesignSource::Inline(docking_pair::tender()),
            inventory: ShipInventoryStock::new(held.base.build.parts.clone()),
            credits: CREDITS,
            ..default()
        },
    );
    commands.trigger(LoadScenario(station_void::void(
        "hull_page_sandbox",
        "Ship Page Sandbox",
        vec![
            station_void::waystation(STATION_ID, STATION_NAME, STATION_POSITION),
            player,
        ],
        &[(STATION_POSITION, 1.0)],
        &game_assets,
    )));
}

/// Whether the damage was put on the hull and the first dock staged. The
/// staging stops there, so a repair is never undone and the player can
/// undock and fly.
#[derive(Resource, Default)]
struct Staging {
    damaged: bool,
    docked: bool,
}

/// The live section of `player` with design id `id`.
fn section_of(world: &mut World, player: Entity, id: &str) -> Option<Entity> {
    let mut sections = world.query_filtered::<(Entity, &EntityId, &ChildOf), With<SectionMarker>>();
    sections
        .iter(world)
        .find(|(_, found, child)| found.0 == id && child.parent() == player)
        .map(|(entity, ..)| entity)
}

/// Hurt the plates once their health is up, then put the player on the
/// waystation's berth and ask to dock, each frame until the dock takes.
fn stage_the_dock(world: &mut World) {
    if !world.resource::<Staging>().damaged {
        let Some(player) = station_void::player_root(world) else {
            return;
        };
        let mut targets = Vec::new();
        for id in HURT_SECTIONS {
            match section_of(world, player, id) {
                Some(section) if world.get::<Health>(section).is_some() => targets.push(section),
                _ => return,
            }
        }
        for section in targets {
            let mut health = world
                .get_mut::<Health>(section)
                .expect("hull_page_sandbox: a section carries its health");
            health.current = health.max * HURT_SHARE;
        }
        world.resource_mut::<Staging>().damaged = true;
    }
    if world.resource::<Staging>().docked {
        return;
    }
    if station_void::berth_and_dock_at(world, STATION_ID) {
        world.resource_mut::<Staging>().docked = true;
        info!("hull_page_sandbox: hurt {HURT_SECTIONS:?}, docked at {STATION_NAME}; TAB opens the interface");
    }
}

/// The panel: the hull plates aboard and the running jobs.
fn draw_the_ship(
    mut panel: ResMut<DiagnosticsPanel>,
    pause: Option<Res<State<PauseStates>>>,
    q_player: Query<(&ShipInventory, Option<&ShipRepairJobs>), With<PlayerSpaceshipMarker>>,
) {
    let Ok((hold, jobs)) = q_player.single() else {
        return;
    };
    // The Hull pane's legend stands where the panel drops to while the
    // interface is up, so the lines show in flight only.
    if station_void::interface_up(pause.as_deref()) {
        panel.hint(
            "Hull",
            "click a hurt plate, Repair; Catalogue in the switch",
        );
        return;
    }
    let plate = ItemDesignId::from(ItemRoleType::HullPlate);
    panel.line(format!("Hold: {} hull plates", hold.count(&plate)));
    let jobs = jobs.map_or(&[][..], |jobs| jobs.0.as_slice());
    if jobs.is_empty() {
        panel.line("Jobs: none".to_string());
    }
    for job in jobs {
        panel.line(format!(
            "Job {}: {:.0} %, {:.0} s left",
            job.code,
            job.progress() * 100.0,
            job.remaining_secs()
        ));
    }
    panel.hint("TAB", "Ship");
    panel.hint("D", "undock");
}

mod smoke {
    use std::sync::Arc;

    use bevy::ui::InteractionDisabled;
    use nova_protocol::{
        nova_debug::harness::{
            press_action, release_action, AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS,
        },
        nova_interface::{
            craft::prelude::{craft_cancel_name, CRAFT_CHAIN, CRAFT_RAW},
            hull::prelude::{
                design_section_code, hull_ghost_aim, hull_view_window_px, HullRuntime,
                HullViewType, SectionCode, HULL_CRAFT, HULL_CRAFT_CARD, HULL_PART_FILTER_PREFIX,
                HULL_PART_PREFIX, HULL_PART_PREVIEW_SCENE, HULL_PROGRESS_PANEL, HULL_REPAIR_CARD,
                HULL_REPAIR_JOBS, HULL_SECTION_HEAD, HULL_SIDE_COLUMN, HULL_SUMMARY,
                HULL_VIEW_PREFIX,
            },
            pane::InterfacePaneType,
        },
    };
    use nova_ui::{
        prelude::{
            Amount, GateTagOf, RecipeArrowOver, RecipeNeedTile, StateChip, TableRow, ThemedBorder,
            Tooltip, TooltipPanel, VerbGate,
        },
        theme::{SelectedUiTheme, UiColorType, HARDWARE_THEME_ID, PHOSPHOR_THEME_ID},
    };

    use super::*;

    /// Game seconds of flight past which the diagnostics intro has faded:
    /// it holds 6 s and fades over 1.5 s.
    const INTRO_GONE_SECS: f32 = 8.0;

    /// Seconds the walk gives the void to load and the dock to take.
    const LOAD_SECS: f32 = 120.0;
    /// Seconds any later beat may stall before the walk fails it.
    const BEAT_SECS: f32 = 60.0;
    /// Real seconds the plate job may take under a software renderer.
    const REPAIR_SECS: f32 = 600.0;
    /// Frames a view gets to build its rows and cards.
    const SETTLE_FRAMES: u32 = 10;
    /// Frames a theme switch gets to re-tint.
    const THEME_FRAMES: u32 = 30;
    /// The Repair verb, and its amount row's Max.
    const REPAIR_BUTTON: &str = "HullRepair";
    const REPAIR_MAX: &str = "HullRepairMax";
    /// The design section the lost plates copy, and the prefix of their ids,
    /// which sort after every live plate's so the live codes hold.
    const LOST_FROM: &str = "shoulder_starboard";
    const LOST_PREFIX: &str = "wing_";

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    fn player(world: &World) -> Option<Entity> {
        world
            .try_query_filtered::<Entity, With<PlayerSpaceshipMarker>>()?
            .iter(world)
            .next()
    }

    /// The bow plate, the section the walk repairs.
    fn bow(world: &World) -> Option<Entity> {
        let player = player(world)?;
        world
            .try_query_filtered::<(Entity, &EntityId, &ChildOf), With<SectionMarker>>()?
            .iter(world)
            .find(|(_, id, child)| id.0 == HURT_SECTIONS[0] && child.parent() == player)
            .map(|(entity, ..)| entity)
    }

    fn bow_share(world: &World) -> f32 {
        let health = bow(world)
            .and_then(|bow| world.get::<Health>(bow))
            .expect("hull_page_sandbox: the bow carries its health");
        health.current / health.max
    }

    fn bow_code(world: &World) -> String {
        bow(world)
            .and_then(|bow| world.get::<SectionCode>(bow))
            .map(|code| code.0.clone())
            .expect("hull_page_sandbox: the bow has a code")
    }

    fn jobs(world: &World) -> Vec<RepairJob> {
        player(world)
            .and_then(|player| world.get::<ShipRepairJobs>(player))
            .map_or_else(Vec::new, |jobs| jobs.0.clone())
    }

    fn named(world: &World, name: &str) -> Option<Entity> {
        world
            .try_query::<(Entity, &Name)>()?
            .iter(world)
            .find(|(_, each)| each.as_str() == name)
            .map(|(entity, _)| entity)
    }

    /// Every text and span under the UI node named `name`, depth first.
    fn texts_under(world: &World, name: &str) -> Vec<String> {
        let root =
            named(world, name).unwrap_or_else(|| panic!("hull_page_sandbox: a node named {name}"));
        let mut texts = Vec::new();
        let mut stack = vec![root];
        while let Some(entity) = stack.pop() {
            if let Some(text) = world.get::<Text>(entity) {
                texts.push(text.0.clone());
            }
            if let Some(span) = world.get::<TextSpan>(entity) {
                texts.push(span.0.clone());
            }
            if let Some(children) = world.get::<Children>(entity) {
                stack.extend(children.iter().rev());
            }
        }
        texts
    }

    fn gate(world: &World, name: &str) -> Option<VerbGate> {
        named(world, name).and_then(|entity| world.get::<VerbGate>(entity).cloned())
    }

    /// The Repair amount row's [`Amount`].
    fn repair_amount(world: &World) -> Amount {
        let mut entity = named(world, &format!("{REPAIR_BUTTON}Field"))
            .expect("hull_page_sandbox: the repair amount field");
        loop {
            if let Some(amount) = world.get::<Amount>(entity) {
                return *amount;
            }
            entity = world
                .get::<ChildOf>(entity)
                .expect("hull_page_sandbox: the field sits in an amount row")
                .parent();
        }
    }

    /// Docked at the waystation, which refits, both plates hurt, no plates
    /// aboard and no job.
    fn assert_the_staging(world: &mut World) {
        let station = station_void::station_root(world, STATION_ID)
            .expect("hull_page_sandbox: the waystation is up");
        assert!(
            station_void::docked_at(world, STATION_ID),
            "hull_page_sandbox: the player starts docked"
        );
        let services = world
            .get::<StationServices>(station)
            .expect("hull_page_sandbox: a station root carries its services");
        assert!(
            services.0.contains(&StationServiceType::Refit),
            "hull_page_sandbox: the waystation must refit: {services:?}"
        );
        let player = station_void::player_root(world).expect("hull_page_sandbox: a player");
        for id in HURT_SECTIONS {
            let section = section_of(world, player, id)
                .unwrap_or_else(|| panic!("hull_page_sandbox: {id} is live"));
            let health = world.get::<Health>(section).expect("a section has health");
            assert!(
                health.current < health.max,
                "hull_page_sandbox: {id} is hurt: {health:?}"
            );
        }
        let plates = world
            .get::<ShipInventory>(player)
            .expect("hull_page_sandbox: a hold")
            .count(&ItemDesignId::from(ItemRoleType::HullPlate));
        assert_eq!(plates, 0, "hull_page_sandbox: no plates aboard");
        assert!(
            jobs(world).is_empty(),
            "hull_page_sandbox: no job at the start"
        );
        station_void::assert_at_rest(world, player, station);
        info!("hull_page_sandbox: PASS staged docked, two plates hurt, no plates aboard");
    }

    /// The Hull panel: the hull integrity under 100 % and two sections
    /// damaged; the view switch offers Catalogue.
    fn assert_the_ship_panel(world: &mut World) {
        let summary = texts_under(world, HULL_SUMMARY);
        assert!(
            summary.iter().any(|text| text == "Damaged"),
            "hull_page_sandbox: the summary counts the damage: {summary:?}"
        );
        assert!(
            summary
                .windows(2)
                .any(|pair| pair[0] == "Damaged" && pair[1] == "2"),
            "hull_page_sandbox: two sections are damaged: {summary:?}"
        );
        let hull = summary
            .iter()
            .find_map(|text| text.strip_suffix('%')?.parse::<u32>().ok())
            .unwrap_or_else(|| panic!("hull_page_sandbox: the summary shows hull %: {summary:?}"));
        assert!(hull < 100, "hull_page_sandbox: the hull reads {hull}%");
        assert!(
            ui_node_present(format!("{HULL_VIEW_PREFIX}Catalogue"))(world),
            "hull_page_sandbox: a refit dock offers the Catalogue view"
        );
        info!("hull_page_sandbox: PASS the Hull panel: {summary:?}");
    }

    /// The bow's head names it at 40 %, and with no plates its Repair reads
    /// `0 / 0`, disabled.
    fn assert_the_zero_repair(world: &mut World) {
        let code = bow_code(world);
        let head = texts_under(world, HULL_SECTION_HEAD);
        assert!(
            head.contains(&code) && head.iter().any(|text| text == "40%"),
            "hull_page_sandbox: the head names {code} at 40%: {head:?}"
        );
        let card = texts_under(world, HULL_REPAIR_CARD);
        let root = named(world, HULL_REPAIR_CARD).expect("hull_page_sandbox: the Repair card");
        let short_none = world
            .try_query::<(Entity, &Tooltip)>()
            .expect("hull_page_sandbox: tooltips")
            .iter(world)
            .filter(|(_, tooltip)| tooltip.0 == "Hull plate\nShort, have 0")
            .any(|(entity, _)| {
                std::iter::successors(Some(entity), |at| {
                    world.get::<ChildOf>(*at).map(ChildOf::parent)
                })
                .any(|at| at == root)
            });
        assert!(
            short_none && !card.iter().any(|text| text.trim() == "need"),
            "hull_page_sandbox: the card counts xN and has no plates: {card:?}"
        );
        assert_eq!(
            repair_amount(world),
            Amount {
                value: 0,
                min: 1,
                max: 0
            },
            "hull_page_sandbox: no plates reads 0 / 0"
        );
        assert_eq!(
            gate(world, REPAIR_BUTTON),
            Some(VerbGate::Disabled),
            "hull_page_sandbox: Repair is disabled at 0 / 0"
        );
        info!("hull_page_sandbox: PASS {code} reads 0 / 0 with Repair disabled: {card:?}");
    }

    /// Put [`PLATES`] hull plates in the hold, as a buy on the Inventory
    /// tab does.
    fn hand_the_plates(world: &mut World) {
        let player = station_void::player_root(world).expect("hull_page_sandbox: a player");
        let items = world.resource::<GameItems>().clone();
        world
            .get_mut::<ShipInventory>(player)
            .expect("hull_page_sandbox: a hold")
            .add(&items, &ItemRoleType::HullPlate.into(), PLATES);
    }

    /// One plate job on the bow, listed under In progress.
    fn assert_the_job(world: &mut World) {
        let code = bow_code(world);
        let jobs = jobs(world);
        assert!(
            matches!(jobs.as_slice(), [job] if job.code == code),
            "hull_page_sandbox: one job runs on {code}: {jobs:?}"
        );
        let listed = texts_under(world, HULL_REPAIR_JOBS);
        assert!(
            listed.contains(&code),
            "hull_page_sandbox: In progress lists {code}: {listed:?}"
        );
        info!("hull_page_sandbox: PASS the repair runs: {listed:?}");
    }

    /// `root` and every UI node under it, depth first, hover panels left out.
    fn nodes_under(world: &World, root: Entity) -> Vec<Entity> {
        let mut nodes = Vec::new();
        let mut stack = vec![root];
        while let Some(entity) = stack.pop() {
            if world.get::<TooltipPanel>(entity).is_some() {
                continue;
            }
            nodes.push(entity);
            if let Some(children) = world.get::<Children>(entity) {
                stack.extend(children.iter().rev());
            }
        }
        nodes
    }

    /// The texts and spans of `nodes`.
    fn words(world: &World, nodes: &[Entity]) -> Vec<String> {
        nodes
            .iter()
            .filter_map(|&entity| {
                world
                    .get::<Text>(entity)
                    .map(|text| text.0.clone())
                    .or_else(|| world.get::<TextSpan>(entity).map(|span| span.0.clone()))
            })
            .filter(|text| !text.trim().is_empty())
            .collect()
    }

    /// The node named `name` under `root`.
    fn found(world: &World, root: Entity, name: &str) -> Option<Entity> {
        nodes_under(world, root).into_iter().find(|&entity| {
            world
                .get::<Name>(entity)
                .is_some_and(|each| each.as_str() == name)
        })
    }

    /// The first text node under `root` that reads `word`, case ignored.
    fn text_node(world: &World, nodes: &[Entity], word: &str) -> Option<Entity> {
        nodes.iter().copied().find(|&entity| {
            world
                .get::<Text>(entity)
                .is_some_and(|text| text.0.eq_ignore_ascii_case(word))
        })
    }

    /// The box of the UI node `entity`, logical pixels.
    fn rect(world: &World, entity: Entity) -> Rect {
        let node = world.get::<ComputedNode>(entity).expect("a laid-out node");
        let at = world
            .get::<UiGlobalTransform>(entity)
            .expect("a placed UI node")
            .translation;
        let scale = node.inverse_scale_factor();
        Rect::from_center_size(at * scale, node.size() * scale)
    }

    fn part_name(world: &World, part: &str) -> String {
        world
            .resource::<GameSections>()
            .get_section(part)
            .unwrap_or_else(|| panic!("hull_page_sandbox: the catalog has '{part}'"))
            .base
            .name
            .clone()
    }

    fn item_name(world: &World, item: &ItemDesignId) -> String {
        world.resource::<GameItems>().design(item).name.clone()
    }

    /// The hold and balance of `ship`.
    fn books(world: &World, ship: Entity) -> (ShipInventory, u32) {
        (
            world
                .get::<ShipInventory>(ship)
                .expect("hull_page_sandbox: a hold")
                .clone(),
            world
                .get::<ShipCredits>(ship)
                .expect("hull_page_sandbox: a balance")
                .0,
        )
    }

    /// What Place pays for `part` from the live holds and balances, with no
    /// research bonus: the void gives none.
    fn payment_of(world: &mut World, part: &str) -> RecipePayment {
        let station = station_void::station_root(world, STATION_ID)
            .expect("hull_page_sandbox: the waystation is up");
        let player = station_void::player_root(world).expect("hull_page_sandbox: a player");
        let (own, own_cr) = books(world, player);
        let (stock, stock_cr) = books(world, station);
        let recipe = world
            .resource::<GameSections>()
            .get_section(part)
            .expect("hull_page_sandbox: the part")
            .base
            .build
            .clone();
        plan_recipe_payment(
            world.resource::<GameItems>(),
            (&recipe, 0),
            &stock,
            stock_cr,
            &own,
            own_cr,
        )
        .unwrap_or_else(|refusal| panic!("hull_page_sandbox: Place pays {part}: {refusal:?}"))
    }

    /// Every chip drawn carries no hover, on itself, inside it or around it.
    fn assert_no_chip_hover(world: &mut World) -> usize {
        let chips: Vec<Entity> = world
            .query_filtered::<Entity, With<StateChip>>()
            .iter(world)
            .collect();
        for &chip in &chips {
            let inside = nodes_under(world, chip);
            let around = std::iter::successors(Some(chip), |&at| {
                world.get::<ChildOf>(at).map(ChildOf::parent)
            });
            let hover: Vec<&str> = inside
                .into_iter()
                .chain(around)
                .filter_map(|at| world.get::<Tooltip>(at).map(|tip| tip.0.as_str()))
                .collect();
            assert!(
                hover.is_empty(),
                "hull_page_sandbox: a chip has a hover: {hover:?}"
            );
        }
        chips.len()
    }

    /// The detail card's head: whether the chip stands on the name's row, at
    /// the head's right end, clear of the name; with the boxes read.
    fn head_row(world: &World, name: &str) -> (bool, String) {
        let area = named(world, HULL_CRAFT_CARD).expect("hull_page_sandbox: the recipe area");
        let detail = world
            .get::<ChildOf>(area)
            .expect("the area sits in the detail")
            .parent();
        let head = world.get::<Children>(detail).expect("a built detail")[0];
        let nodes = nodes_under(world, head);
        let title = text_node(world, &nodes, name)
            .unwrap_or_else(|| panic!("hull_page_sandbox: the head names {name}"));
        let chips: Vec<Entity> = nodes
            .iter()
            .copied()
            .filter(|&at| world.get::<StateChip>(at).is_some())
            .collect();
        assert_eq!(chips.len(), 1, "hull_page_sandbox: one chip in the head");
        let [head, title, chip, detail] =
            [head, title, chips[0], detail].map(|entity| rect(world, entity));
        let on_row = chip.center().y >= title.min.y
            && chip.center().y <= title.max.y
            && (chip.max.x - head.max.x).abs() <= 0.5
            && title.max.x <= chip.min.x + 0.5
            && head.max.x <= detail.max.x + 0.5;
        (
            on_row,
            format!("head {head:?}, name {title:?}, chip {chip:?}, detail {detail:?}"),
        )
    }

    /// What the detail card shows in one Preparation state.
    #[derive(Clone)]
    struct Card {
        part: &'static str,
        chip: &'static str,
        /// The verb is Craft, not Place.
        craft: bool,
        gate: VerbGate,
    }

    /// The Raw table under `area`: its head words, then each row's words.
    fn raw_table(world: &World, area: Entity) -> Option<(Vec<String>, Vec<Vec<String>>)> {
        let table = found(world, area, CRAFT_RAW)?;
        let (mut head, mut rows) = (Vec::new(), Vec::new());
        for &child in world.get::<Children>(table).expect("a built table") {
            let said = words(world, &nodes_under(world, child));
            if world.get::<TableRow>(child).is_some() {
                rows.push(said);
            } else {
                head.extend(said);
            }
        }
        Some((head, rows))
    }

    /// The need tiles under `root` that wear the credit tag: the item and the
    /// count in the tag, which stands at the tile's top right with the mark.
    fn tagged_tiles(world: &World, root: Entity) -> Vec<(String, u32)> {
        let mut tagged = Vec::new();
        for tile in nodes_under(world, root) {
            if world.get::<RecipeNeedTile>(tile).is_none() {
                continue;
            }
            let Some(tag) = world.get::<Children>(tile).and_then(|children| {
                children.iter().find(|&child| {
                    world
                        .get::<ThemedBorder>(child)
                        .is_some_and(|border| border.color == UiColorType::Accent)
                })
            }) else {
                continue;
            };
            let item = world
                .get::<Tooltip>(tile)
                .and_then(|tip| tip.0.lines().next().map(str::to_string))
                .expect("hull_page_sandbox: a tile names its item");
            let inside = nodes_under(world, tag);
            let mark = inside
                .iter()
                .copied()
                .find(|&at| world.get::<ImageNode>(at).is_some())
                .expect("hull_page_sandbox: the tag has its credit mark");
            let count = inside
                .iter()
                .copied()
                .find(|&at| world.get::<Text>(at).is_some())
                .expect("hull_page_sandbox: the tag has its count");
            let [tile_box, mark_box, count_box] = [tile, mark, count].map(|at| rect(world, at));
            assert!(
                mark_box.width() > 0.0
                    && mark_box.max.x <= count_box.min.x + 0.5
                    && tile_box.max.x - count_box.max.x <= 6.5
                    && count_box.min.y - tile_box.min.y <= 6.5,
                "hull_page_sandbox: the tag of {item} stands at the top right: tile {tile_box:?}, \
                 mark {mark_box:?}, count {count_box:?}"
            );
            let count = world
                .get::<Text>(count)
                .and_then(|text| text.0.parse().ok())
                .expect("hull_page_sandbox: the tag counts");
            tagged.push((item, count));
        }
        tagged.sort();
        tagged
    }

    /// A [`VerbGate::Tagged`] verb shows its word right before itself, on its
    /// row and inside the detail; any other verb has no tag there.
    fn assert_the_gate_tag(world: &World, detail: Entity, button: Entity, gate: &VerbGate) {
        let row = world
            .get::<ChildOf>(button)
            .expect("a verb sits in its row")
            .parent();
        let siblings = world.get::<Children>(row).expect("a filled verb row");
        let before = siblings
            .iter()
            .position(|each| each == button)
            .and_then(|at| at.checked_sub(1))
            .map(|at| siblings[at])
            .filter(|&at| world.get::<GateTagOf>(at).is_some());
        let VerbGate::Tagged(word) = gate else {
            assert_eq!(
                before, None,
                "hull_page_sandbox: a {gate:?} verb has no tag"
            );
            return;
        };
        let tag = before.unwrap_or_else(|| panic!("hull_page_sandbox: the verb is tagged {word}"));
        let said = words(world, &nodes_under(world, tag));
        assert_eq!(said, [*word], "hull_page_sandbox: the tag word");
        let [tag, verb, detail] = [tag, button, detail].map(|at| rect(world, at));
        assert!(
            tag.width() > 0.0
                && tag.max.x <= verb.min.x + 0.5
                && (tag.center().y - verb.center().y).abs() <= 2.0
                && tag.min.x >= detail.min.x
                && verb.max.x <= detail.max.x + 0.5
                && verb.max.y <= detail.max.y + 0.5,
            "hull_page_sandbox: {word} stands before its verb: tag {tag:?}, verb {verb:?}, \
             detail {detail:?}"
        );
        info!("hull_page_sandbox: PASS the verb is tagged {said:?}: tag {tag:?}, verb {verb:?}");
    }

    /// The balance the station had before [`refused_crafts`] filled it.
    #[derive(Resource)]
    struct StationBalance(u32);

    fn change_the_hold(world: &mut World, items: &[(&str, u32)], add: bool) {
        let player = station_void::player_root(world).expect("hull_page_sandbox: a player");
        let designs = world.resource::<GameItems>().clone();
        let mut hold = world
            .get_mut::<ShipInventory>(player)
            .expect("hull_page_sandbox: a hold");
        for &(item, count) in items {
            if add {
                hold.add(&designs, &item.into(), count);
            } else {
                hold.remove(&item.into(), count);
            }
        }
    }

    fn change_the_storage(world: &mut World, add: bool) {
        let station = station_void::station_root(world, STATION_ID)
            .expect("hull_page_sandbox: the waystation is up");
        let designs = world.resource::<GameItems>().clone();
        let mut storage = world
            .get_mut::<StationStorage>(station)
            .expect("hull_page_sandbox: the waystation stores");
        for (item, count) in CAPACITOR_INPUTS {
            if add {
                storage.add(&designs, &item.into(), count);
            } else {
                storage.remove(&item.into(), count);
            }
        }
    }

    /// The rations that [`fill_the_hold`] added.
    #[derive(Resource)]
    struct Filler(u32);

    /// Leave less room in the hold than one Capacitor weighs, with Rations,
    /// and put its inputs in the station's Storage: crafting from there adds
    /// the Capacitor to the load and takes nothing off it.
    fn fill_the_hold(world: &mut World) {
        let player = station_void::player_root(world).expect("hull_page_sandbox: a player");
        let items = world.resource::<GameItems>();
        let hold = world
            .get::<ShipInventory>(player)
            .expect("hull_page_sandbox: a hold");
        let each = items.design(&FILLER.into()).mass_g;
        let count = hold.free_g(items) / each;
        let free = hold.free_g(items) - count * each;
        let made = items.design(&"Capacitor".into()).mass_g;
        assert!(
            count > 0 && free < made,
            "hull_page_sandbox: {count} {FILLER} leave {free} g, under {made} g"
        );
        info!("hull_page_sandbox: filling the hold with {count} {FILLER}, {free} g free");
        world.insert_resource(Filler(count));
        change_the_hold(world, &[(FILLER, count)], true);
        change_the_storage(world, true);
    }

    fn empty_the_filler(world: &mut World) {
        let count = world.resource::<Filler>().0;
        change_the_hold(world, &[(FILLER, count)], false);
        change_the_storage(world, false);
    }

    fn set_station_balance(world: &mut World, credits: u32) -> u32 {
        let station = station_void::station_root(world, STATION_ID)
            .expect("hull_page_sandbox: the waystation is up");
        let mut balance = world
            .get_mut::<ShipCredits>(station)
            .expect("hull_page_sandbox: a station balance");
        std::mem::replace(&mut balance.0, credits)
    }

    /// A step that waits for the verb `name` to read `wanted`.
    fn wait_for_gate(
        script: AutopilotPlugin<GameStates>,
        step: &'static str,
        act: fn(&mut World),
        name: &'static str,
        wanted: VerbGate,
    ) -> AutopilotPlugin<GameStates> {
        let seen = wanted.clone();
        script
            .step(format!("hull page sandbox: {step}"))
            .on_enter(act)
            .until(when(move |world| gate(world, name).as_ref() == Some(&seen)))
            .diagnose(move |world| format!("{name} {:?}, wanted {wanted:?}", gate(world, name)))
            .deadline(BEAT_SECS)
            .add()
    }

    /// The three refusals that tag a verb, from the Unavailable Mining Beam,
    /// each by disclosed walk state that is taken back after its frame:
    /// `HOLD` on Craft with a full hold, `PRICE` on Craft when the craft fees
    /// would not fit the station's balance, and `PRICE` on Place when the
    /// price of a covered part would not.
    fn refused_crafts(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        let script = wait_for_gate(
            script,
            "fill the hold, the Capacitor inputs in Storage",
            fill_the_hold,
            HULL_CRAFT,
            VerbGate::Tagged("HOLD"),
        );
        let script = check_card(
            script,
            Card {
                part: CRAFTED_PART,
                chip: "Unavailable",
                craft: true,
                gate: VerbGate::Tagged("HOLD"),
            },
            "hull-catalogue-hold",
        );
        let script = wait_for_gate(
            script,
            "empty the filler",
            empty_the_filler,
            HULL_CRAFT,
            VerbGate::Disabled,
        );
        let script = wait_for_gate(
            script,
            "put the Capacitor chain's ores in the hold",
            |world| change_the_hold(world, &CAPACITOR_ORES, true),
            HULL_CRAFT,
            VerbGate::Ready,
        );
        let script = wait_for_gate(
            script,
            "fill the station's balance",
            |world| {
                let before = set_station_balance(world, u32::MAX);
                world.insert_resource(StationBalance(before));
            },
            HULL_CRAFT,
            VerbGate::Tagged("PRICE"),
        );
        let script = check_card(
            script,
            Card {
                part: CRAFTED_PART,
                chip: "Unavailable",
                craft: true,
                gate: VerbGate::Tagged("PRICE"),
            },
            "hull-catalogue-price-craft",
        );
        let script = check_card(
            pick(script, "All", HELD_PART),
            Card {
                part: HELD_PART,
                chip: "Unavailable",
                craft: false,
                gate: VerbGate::Tagged("PRICE"),
            },
            "hull-catalogue-price-place",
        );
        let script = wait_for_gate(
            script,
            "give the station its balance back",
            |world| {
                let before = world.resource::<StationBalance>().0;
                set_station_balance(world, before);
            },
            "HullPlace",
            VerbGate::Ready,
        );
        let script = wait_for_gate(
            pick(script, "Structure", CRAFTED_PART),
            "see Craft ready with the ores",
            |_| {},
            HULL_CRAFT,
            VerbGate::Ready,
        );
        wait_for_gate(
            script,
            "take the ores back",
            |world| change_the_hold(world, &CAPACITOR_ORES, false),
            HULL_CRAFT,
            VerbGate::Disabled,
        )
    }

    /// In progress keeps its whole height under a detail taller than its
    /// share: every row and Cancel stand inside the panel, the column and the
    /// window, and the detail above takes the rest, at least half, and has
    /// more content than it shows.
    fn assert_the_queue_under_a_tall_detail(world: &mut World) {
        let progress = named(world, HULL_PROGRESS_PANEL).expect("hull_page_sandbox: In progress");
        let detail = named(world, DETAIL).expect("hull_page_sandbox: the detail");
        let column = world
            .get::<ChildOf>(progress)
            .expect("In progress sits in the column")
            .parent();
        assert_eq!(
            world.get::<ChildOf>(detail).map(ChildOf::parent),
            Some(column),
            "hull_page_sandbox: the detail and In progress share a column"
        );
        assert_eq!(progress_display(world), Some(Display::Flex));
        let cancel = named(world, &craft_cancel_name(0)).expect("hull_page_sandbox: Cancel");
        let nodes = nodes_under(world, progress);
        assert!(
            nodes.contains(&cancel),
            "hull_page_sandbox: Cancel is its row's"
        );
        let window = Rect::new(0.0, 0.0, 1920.0, 1080.0);
        let [panel, held, above] = [progress, column, detail].map(|at| rect(world, at));
        let inside = |outer: Rect, inner: Rect| {
            inner.min.x >= outer.min.x - 0.5
                && inner.min.y >= outer.min.y - 0.5
                && inner.max.x <= outer.max.x + 0.5
                && inner.max.y <= outer.max.y + 0.5
        };
        assert!(
            inside(held, panel) && inside(window, held) && above.max.y <= panel.min.y + 0.5,
            "hull_page_sandbox: In progress stands at the column's foot: panel {panel:?}, \
             column {held:?}, detail {above:?}"
        );
        let mut texts = Vec::new();
        for &at in &nodes {
            if let Some(text) = world
                .get::<Text>(at)
                .filter(|text| !text.0.trim().is_empty())
            {
                let shown = rect(world, at);
                assert!(
                    shown.height() > 0.0 && inside(panel, shown),
                    "hull_page_sandbox: '{}' shows inside In progress: {shown:?}, {panel:?}",
                    text.0
                );
                texts.push(text.0.clone());
            }
            // A text span is a child with no box of its own.
            let Some(computed) = world.get::<ComputedNode>(at) else {
                continue;
            };
            let scrolls = world
                .get::<Node>(at)
                .is_some_and(|node| node.overflow.y == OverflowAxis::Scroll);
            assert!(
                !scrolls || computed.content_size().y <= computed.size().y + 0.5,
                "hull_page_sandbox: the queue rows are not clipped: {} in {}",
                computed.content_size().y,
                computed.size().y
            );
        }
        assert!(
            texts.iter().any(|text| text == "Capacitor")
                && texts.iter().any(|text| text == "Cancel"),
            "hull_page_sandbox: the row and Cancel: {texts:?}"
        );
        let button = rect(world, cancel);
        assert!(
            button.height() > 0.0 && inside(panel, button) && inside(window, button),
            "hull_page_sandbox: Cancel shows whole: {button:?}, {panel:?}"
        );
        let squeezed = world
            .get::<ComputedNode>(progress)
            .expect("a laid-out panel");
        assert!(
            squeezed.content_size().y <= squeezed.size().y + 0.5,
            "hull_page_sandbox: In progress is not squeezed: {} in {}",
            squeezed.content_size().y,
            squeezed.size().y
        );
        let computed = world
            .get::<ComputedNode>(detail)
            .expect("a laid-out detail");
        let spare =
            (computed.content_size().y - computed.size().y) * computed.inverse_scale_factor();
        assert!(
            spare > 0.0 && above.height() >= held.height() * 0.5 - 1.0,
            "hull_page_sandbox: the tall detail overflows its share: {spare} px, {above:?} of \
             {held:?}"
        );
        info!(
            "hull_page_sandbox: PASS In progress whole under a tall detail at scroll {}: panel \
             {panel:?}, Cancel {button:?}, texts {texts:?}; detail {above:?} of column {held:?}, \
             {spare} px past it",
            detail_scroll(world)
        );
    }

    fn detail_spare(world: &World) -> f32 {
        named(world, DETAIL)
            .and_then(|detail| world.get::<ComputedNode>(detail))
            .map_or(0.0, |node| {
                (node.content_size().y - node.size().y) * node.inverse_scale_factor()
            })
    }

    /// With the Capacitor queued, pick the Twin PDC Turret, whose Unavailable
    /// card is taller than the detail's share: check In progress at the
    /// detail's head and at its end, and shoot it.
    fn queue_under_a_tall_detail(
        script: AutopilotPlugin<GameStates>,
    ) -> AutopilotPlugin<GameStates> {
        let script = pick(script, "All", TALL_PART)
            .step("hull page sandbox: settle the tall detail")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("hull page sandbox: check In progress under the tall detail")
            .on_enter(|world: &mut World| {
                let row = format!("{HULL_PART_PREFIX}{TALL_PART}");
                let said = texts_under(world, &row);
                assert!(
                    said.iter().any(|text| text == "Unavailable"),
                    "hull_page_sandbox: the Twin PDC reads Unavailable: {said:?}"
                );
                assert_the_queue_under_a_tall_detail(world);
            })
            .add();
        shots(script, "hull-catalogue-in-progress-tall")
            .step("hull page sandbox: point at the tall detail")
            .each(|world, _, _| keep_hovering_named(DETAIL)(world))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("hull page sandbox: scroll the tall detail to its end")
            .each(|world, _, frame| {
                keep_hovering_named(DETAIL)(world);
                if frame % 2 == 1 && detail_scroll(world) < detail_spare(world) - 0.5 {
                    scroll_lines(-1.0)(world);
                }
            })
            .until(when(|world| {
                detail_scroll(world) >= detail_spare(world) - 0.5
            }))
            .diagnose(|world| format!("{} of {}", detail_scroll(world), detail_spare(world)))
            .deadline(BEAT_SECS)
            .add()
            .step("hull page sandbox: settle the detail's end")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("hull page sandbox: check In progress at the detail's end")
            .on_enter(assert_the_queue_under_a_tall_detail)
            .add()
            .step("hull page sandbox: scroll the tall detail back")
            .each(|world, _, frame| {
                keep_hovering_named(DETAIL)(world);
                if frame % 2 == 1 && detail_scroll(world) > 0.0 {
                    scroll_lines(1.0)(world);
                }
            })
            .until(when(|world| detail_scroll(world) == 0.0))
            .diagnose(|world| format!("scroll {}", detail_scroll(world)))
            .deadline(BEAT_SECS)
            .add()
    }

    /// The detail card of `card`, top to bottom, as the approved layout draws
    /// its Preparation state.
    fn assert_card(world: &mut World, card: Card) {
        let chips = assert_no_chip_hover(world);
        let name = part_name(world, card.part);
        let payment = (card.chip == "Buy").then(|| payment_of(world, card.part));
        let state = card.chip;
        let (on_row, boxes) = head_row(world, &name);
        assert!(
            on_row,
            "hull_page_sandbox: {state} {name}: the chip stands on the head row: {boxes}"
        );
        let area = named(world, HULL_CRAFT_CARD).expect("hull_page_sandbox: the recipe area");
        let detail = world
            .get::<ChildOf>(area)
            .expect("the area sits in the detail")
            .parent();
        let parts = world
            .get::<Children>(detail)
            .expect("a built detail")
            .to_vec();
        let nodes = nodes_under(world, detail);
        let said = words(world, &nodes);
        let head_words = words(world, &nodes_under(world, parts[0]));
        assert!(
            head_words.iter().any(|word| word == state),
            "hull_page_sandbox: the chip reads {state}: {head_words:?}"
        );
        let (verb, other) = if card.craft {
            (HULL_CRAFT, "HullPlace")
        } else {
            ("HullPlace", HULL_CRAFT)
        };
        assert!(
            found(world, detail, other).is_none(),
            "hull_page_sandbox: {state} shows one verb, not {other}"
        );
        let button = found(world, detail, verb)
            .unwrap_or_else(|| panic!("hull_page_sandbox: {state} shows {verb}"));
        let gate = world.get::<VerbGate>(button).cloned();
        assert_eq!(
            gate,
            Some(card.gate.clone()),
            "hull_page_sandbox: {state} {verb}"
        );
        assert_eq!(
            world.get::<InteractionDisabled>(button).is_some(),
            card.gate != VerbGate::Ready,
            "hull_page_sandbox: {state} {verb} takes a press only while Ready"
        );
        assert_the_gate_tag(world, detail, button, &card.gate);
        let selection = assert_no_swap_or_against(world);
        // An Unavailable Place has every part covered: nothing to craft.
        let craft_state = card.craft && matches!(state, "Craft" | "Unavailable");
        let figures = ["Total time", "Cost"].map(|word| said.iter().any(|each| each == word));
        assert_eq!(
            figures, [craft_state; 2],
            "hull_page_sandbox: {state} Total time and Cost: {said:?}"
        );
        assert!(
            !said.iter().any(|word| {
                let word = word.to_ascii_lowercase();
                word == "needs"
                    || word == "makes"
                    || word.starts_with("buys")
                    || word.contains("materials needed")
            }),
            "hull_page_sandbox: {state} has no old label: {said:?}"
        );
        let recipe = world.get::<Children>(area).expect("a built recipe area")[0];
        let tags = tagged_tiles(world, recipe);
        let mut bought: Vec<(String, u32)> = payment.as_ref().map_or_else(Vec::new, |payment| {
            payment
                .bought
                .iter()
                .map(|(item, &count)| (item_name(world, item), count))
                .collect()
        });
        bought.sort();
        assert_eq!(
            tags, bought,
            "hull_page_sandbox: {state} tags what Place buys"
        );
        assert_eq!(
            tagged_tiles(world, area),
            bought,
            "hull_page_sandbox: {state} tags the section recipe alone"
        );
        let raw = raw_table(world, area);
        assert_eq!(
            raw.is_some(),
            craft_state || state == "Buy",
            "hull_page_sandbox: {state} Raw table"
        );
        if let (Some(payment), Some((head, rows))) = (&payment, &raw) {
            let column = |word: &str| {
                head.iter()
                    .position(|each| each == word)
                    .unwrap_or_else(|| {
                        panic!("hull_page_sandbox: the Raw head has {word}: {head:?}")
                    })
            };
            let mut items: Vec<ItemDesignId> = payment
                .from_hold
                .keys()
                .chain(payment.bought.keys())
                .cloned()
                .collect();
            items.sort();
            items.dedup();
            assert_eq!(
                rows.len(),
                items.len(),
                "hull_page_sandbox: Buy Raw rows: {rows:?}"
            );
            for (item, row) in items.iter().zip(rows) {
                let held = payment.from_hold.get(item).copied().unwrap_or(0);
                let buys = payment.bought.get(item).copied().unwrap_or(0);
                let cell = |count: u32| {
                    if count == 0 {
                        "-".to_string()
                    } else {
                        count.to_string()
                    }
                };
                assert_eq!(row.len(), head.len(), "hull_page_sandbox: {head:?} {row:?}");
                assert_eq!(
                    [
                        &row[column("Item")],
                        &row[column("Need")],
                        &row[column("Storage")],
                        &row[column("Craft")],
                        &row[column("Buy")],
                        &row[column("Missing")],
                    ],
                    [
                        &item_name(world, item),
                        &cell(held + buys),
                        &cell(held),
                        &"-".to_string(),
                        &cell(buys),
                        &"-".to_string(),
                    ],
                    "hull_page_sandbox: the Buy Raw row"
                );
            }
        }
        // The Craft head and the chain, outside the Raw table, whose head has
        // a Craft column.
        let table = found(world, area, CRAFT_RAW);
        let chain = found(world, area, CRAFT_CHAIN);
        let outside: Vec<Entity> = nodes_under(world, area)
            .into_iter()
            .filter(|&at| {
                !std::iter::successors(Some(at), |&at| {
                    world.get::<ChildOf>(at).map(ChildOf::parent)
                })
                .any(|at| Some(at) == table)
            })
            .collect();
        let craft_head = text_node(world, &outside, "Craft");
        assert_eq!(
            (craft_head.is_some(), chain.is_some()),
            (craft_state, craft_state),
            "hull_page_sandbox: {state} Craft head and chain"
        );
        let mut order = vec![("head", parts[0])];
        let mut mark = |word: &'static str, at: Option<Entity>| {
            if let Some(at) = at {
                order.push((word, at));
            }
        };
        mark("preview", found(world, detail, "HullPartPreview"));
        mark("Size", text_node(world, &nodes, "Size"));
        mark("verb", Some(button));
        mark("Total time", text_node(world, &nodes, "Total time"));
        mark(
            "Cost",
            text_node(world, &nodes, "Cost").filter(|_| craft_state),
        );
        mark("recipe", Some(recipe));
        mark("Craft", craft_head);
        mark("chain", chain);
        mark("Raw", text_node(world, &nodes_under(world, area), "Raw"));
        mark("Raw table", table);
        let tops: Vec<(&str, f32)> = order
            .iter()
            .map(|&(word, at)| (word, rect(world, at).min.y))
            .collect();
        assert!(
            tops.windows(2).all(|pair| pair[0].1 < pair[1].1),
            "hull_page_sandbox: {state} order: {tops:?}"
        );
        let panel = world
            .get::<ComputedNode>(detail)
            .expect("a laid-out detail");
        let scale = panel.inverse_scale_factor();
        let spare = (panel.content_size().y - panel.size().y) * scale;
        let figures: Vec<&String> = said
            .iter()
            .skip_while(|word| *word != "Total time")
            .take_while(|_| craft_state)
            .take(6)
            .collect();
        let tiles: Vec<String> = nodes_under(world, recipe)
            .into_iter()
            .filter(|&at| world.get::<RecipeNeedTile>(at).is_some())
            .filter_map(|at| {
                world
                    .get::<Tooltip>(at)
                    .map(|tip| tip.0.replace('\n', ", "))
            })
            .collect();
        let over = nodes_under(world, recipe)
            .into_iter()
            .find(|&at| world.get::<RecipeArrowOver>(at).is_some())
            .and_then(|at| world.get::<Text>(at))
            .map(|text| text.0.clone());
        let chain_words = chain.map(|chain| words(world, &nodes_under(world, chain)));
        info!(
            "hull_page_sandbox: PASS {state} card of {name}: {verb} {:?}, {selection}, figures \
             {figures:?}, tiles {tiles:?}, over {over:?}, tags {tags:?}, chain {chain_words:?}, \
             Raw {raw:?}; order {tops:?}; {boxes}; detail content minus panel {spare} px; \
             {chips} chips with no hover",
            gate
        );
    }

    /// No node offers a swap or compares against the selection: no text or
    /// span starts `Swap` or `Against`, and no node is named for the verb.
    /// Returns the selection and the picked part it was read with.
    fn assert_no_swap_or_against(world: &mut World) -> String {
        let mut said: Vec<String> = world
            .query::<&Text>()
            .iter(world)
            .map(|text| text.0.clone())
            .collect();
        said.extend(
            world
                .query::<&TextSpan>()
                .iter(world)
                .map(|span| span.0.clone()),
        );
        let found: Vec<&String> = said
            .iter()
            .filter(|text| {
                let text = text.trim().to_ascii_lowercase();
                text.starts_with("swap") || text.starts_with("against")
            })
            .collect();
        assert!(
            found.is_empty(),
            "hull_page_sandbox: a Swap or Against text is up: {found:?}"
        );
        assert!(
            named(world, "HullSwap").is_none(),
            "hull_page_sandbox: a Swap verb is up"
        );
        let runtime = world.resource::<HullRuntime>();
        let (selected, picked) = (
            runtime.selected(),
            runtime.catalogue_picked().map(str::to_string),
        );
        let code = selected
            .and_then(|section| world.get::<SectionCode>(section))
            .map(|code| code.0.clone());
        format!(
            "no Swap or Against among {} texts with {code:?} selected and {picked:?} picked",
            said.len()
        )
    }

    const DETAIL: &str = "HullCatalogueDetail";

    /// The whole Raw table stands inside the detail panel.
    fn raw_in_view(world: &World) -> bool {
        match (ui_node_rect(world, CRAFT_RAW), ui_node_rect(world, DETAIL)) {
            (Some(raw), Some(detail)) => raw.min.y >= detail.min.y && raw.max.y <= detail.max.y,
            _ => false,
        }
    }

    fn detail_scroll(world: &World) -> f32 {
        named(world, DETAIL)
            .and_then(|detail| world.get::<ScrollPosition>(detail))
            .map_or(0.0, |scroll| scroll.0.y)
    }

    /// The Unavailable card is taller than the panel: turn the wheel over it
    /// until the whole Raw table shows, check its Missing cells, shoot it and
    /// turn back to the head.
    fn scroll_to_the_raw_table(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        let script = script
            .step("hull page sandbox: point at the detail panel")
            .each(|world, _, _| keep_hovering_named(DETAIL)(world))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("hull page sandbox: scroll the detail to the Raw table")
            .each(|world, _, frame| {
                keep_hovering_named(DETAIL)(world);
                if frame % 2 == 1 && !raw_in_view(world) {
                    scroll_lines(-1.0)(world);
                }
            })
            .until(when(raw_in_view))
            .diagnose(|world| {
                format!(
                    "raw {:?}, detail {:?}",
                    ui_node_rect(world, CRAFT_RAW),
                    ui_node_rect(world, DETAIL)
                )
            })
            .deadline(BEAT_SECS)
            .add()
            .step("hull page sandbox: settle the Raw table")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("hull page sandbox: check the Missing cells")
            .on_enter(|world: &mut World| {
                assert!(
                    raw_in_view(world),
                    "hull_page_sandbox: the Raw table stays in view"
                );
                let area =
                    named(world, HULL_CRAFT_CARD).expect("hull_page_sandbox: the recipe area");
                let (head, rows) = raw_table(world, area).expect("hull_page_sandbox: a Raw table");
                let missing = head
                    .iter()
                    .position(|word| word == "Missing")
                    .expect("hull_page_sandbox: the Raw head has Missing");
                let short: Vec<&Vec<String>> =
                    rows.iter().filter(|row| row[missing] != "-").collect();
                assert!(
                    !short.is_empty(),
                    "hull_page_sandbox: Unavailable lists what is missing: {rows:?}"
                );
                info!(
                    "hull_page_sandbox: PASS the wheel brought the Raw table into the detail \
                     panel at scroll {}: Missing {short:?}",
                    detail_scroll(world)
                );
            })
            .add();
        shots(script, "hull-catalogue-unavailable-raw")
            .step("hull page sandbox: scroll the detail back to its head")
            .each(|world, _, frame| {
                keep_hovering_named(DETAIL)(world);
                if frame % 2 == 1 && detail_scroll(world) > 0.0 {
                    scroll_lines(1.0)(world);
                }
            })
            .until(when(|world| detail_scroll(world) == 0.0))
            .diagnose(|world| format!("scroll {}", detail_scroll(world)))
            .deadline(BEAT_SECS)
            .add()
    }

    /// The check of one card as a script step.
    fn check_card(
        script: AutopilotPlugin<GameStates>,
        card: Card,
        stem: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        let script = script
            .step(format!("hull page sandbox: settle {stem} card"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step(format!("hull page sandbox: check {stem} card"))
            .on_enter(move |world: &mut World| assert_card(world, card.clone()))
            .add();
        shots(script, stem)
    }

    /// Click the filter option `label`, then the row of `part`.
    fn pick(
        script: AutopilotPlugin<GameStates>,
        label: &'static str,
        part: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        script
            .click_named(
                &format!("hull page sandbox: filter to {label} for {part}"),
                &format!("{HULL_PART_FILTER_PREFIX}{label}"),
                when(move |world| ui_node_present(format!("{HULL_PART_PREFIX}{part}"))(world)),
                BEAT_SECS,
            )
            .step(format!(
                "hull page sandbox: let the {label} rows fill for {part}"
            ))
            .until(frames(SETTLE_FRAMES))
            .add()
            .click_named(
                &format!("hull page sandbox: pick {part} under {label}"),
                &format!("{HULL_PART_PREFIX}{part}"),
                when(move |world| {
                    world.resource::<HullRuntime>().catalogue_picked() == Some(part)
                        && ui_node_present(HULL_CRAFT_CARD)(world)
                }),
                BEAT_SECS,
            )
    }

    /// What a Place from the catalogue starts from.
    #[derive(Resource, Clone)]
    struct Placing {
        payment: RecipePayment,
        own: (ShipInventory, u32),
        stock: (ShipInventory, u32),
        sections: usize,
        shown: String,
        aims: Vec<Vec3>,
        /// The design section and socket the ghost stood on at the click.
        aimed: Option<(String, String)>,
    }

    fn live_sections(world: &World) -> usize {
        let Some(player) = player(world) else {
            return 0;
        };
        world.get::<Children>(player).map_or(0, |children| {
            children
                .iter()
                .filter(|&child| world.get::<SectionMarker>(child).is_some())
                .count()
        })
    }

    /// A point beside each free socket of each live design section.
    fn free_socket_aims(world: &mut World) -> Vec<Vec3> {
        let (design, children) = world
            .query_filtered::<(&ShipDesignSections, &Children), With<PlayerSpaceshipMarker>>()
            .iter(world)
            .next()
            .expect("hull_page_sandbox: the player's design");
        let live: Vec<&str> = children
            .iter()
            .filter_map(|child| world.get::<EntityId>(child))
            .map(|id| id.0.as_str())
            .collect();
        let placed: Vec<RefitPlacedSection<'_>> = design
            .0
            .iter()
            .map(|section| RefitPlacedSection {
                position: section.position,
                rotation: section.rotation,
                config: &section.config,
                working: true,
            })
            .collect();
        design
            .0
            .iter()
            .enumerate()
            .filter(|(_, section)| live.contains(&section.id.as_str()))
            .flat_map(|(index, section)| {
                free_link_points(&placed, index)
                    .into_iter()
                    .map(move |point| {
                        let (socket, _) = link_point_pose(
                            section.position,
                            section.rotation,
                            &section.config.base.link_points[point],
                        );
                        socket.lerp(section.position, 0.15)
                    })
            })
            .collect()
    }

    /// Read the books, the shown price and the free sockets before Place.
    fn note_the_place(world: &mut World) {
        let part = PDC_KINETIC_TURRET_SECTION_ID;
        let payment = payment_of(world, part);
        let station = station_void::station_root(world, STATION_ID)
            .expect("hull_page_sandbox: the waystation is up");
        let player = station_void::player_root(world).expect("hull_page_sandbox: a player");
        let area = named(world, HULL_CRAFT_CARD).expect("hull_page_sandbox: the recipe area");
        let shown = nodes_under(world, area)
            .into_iter()
            .find(|&at| world.get::<RecipeArrowOver>(at).is_some())
            .and_then(|at| world.get::<Text>(at))
            .map(|text| text.0.clone())
            .expect("hull_page_sandbox: the card shows a price");
        let digits: String = shown.chars().filter(char::is_ascii_digit).collect();
        assert_eq!(
            digits.parse::<u32>().ok(),
            Some(payment.price_cr),
            "hull_page_sandbox: the card shows the price Place charges: {shown}"
        );
        let placing = Placing {
            own: books(world, player),
            stock: books(world, station),
            sections: live_sections(world),
            aims: free_socket_aims(world),
            aimed: None,
            payment,
            shown,
        };
        world.insert_resource(placing);
    }

    /// The add took the shown price, the hold's parts and the bought parts.
    fn assert_the_charge(world: &mut World) {
        let before = world.resource::<Placing>().clone();
        let station = station_void::station_root(world, STATION_ID)
            .expect("hull_page_sandbox: the waystation is up");
        let player = station_void::player_root(world).expect("hull_page_sandbox: a player");
        let (own, own_cr) = books(world, player);
        let (stock, stock_cr) = books(world, station);
        let price = before.payment.price_cr;
        assert_eq!(
            (own_cr, stock_cr),
            (before.own.1 - price, before.stock.1 + price),
            "hull_page_sandbox: Place charged the shown {}",
            before.shown
        );
        for (item, &count) in &before.payment.from_hold {
            assert_eq!(
                own.count(item),
                before.own.0.count(item) - count,
                "hold {item:?}"
            );
        }
        for (item, &count) in &before.payment.bought {
            assert_eq!(
                stock.count(item),
                before.stock.0.count(item) - count,
                "stock {item:?}"
            );
            assert_eq!(
                own.count(item),
                before.own.0.count(item),
                "hold keeps {item:?}"
            );
        }
        assert_eq!(live_sections(world), before.sections + 1);
        info!(
            "hull_page_sandbox: PASS Place charged {} (shown {}): balance {} to {own_cr}, \
             station {} to {stock_cr}, from hold {:?}, bought {:?}, sections {} to {}",
            price,
            before.shown,
            before.own.1,
            before.stock.1,
            before.payment.from_hold,
            before.payment.bought,
            before.sections,
            live_sections(world)
        );
    }

    /// Buy on the kinetic PDC, then Place: add it at a free socket, check the
    /// charge and put the part away.
    fn place_a_bought_part(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        let part = PDC_KINETIC_TURRET_SECTION_ID;
        let script = check_card(
            pick(script, "All", part),
            Card {
                part,
                chip: "Buy",
                craft: false,
                gate: VerbGate::Ready,
            },
            "hull-catalogue-buy-pdc",
        );
        click_the_ghost(
            take_in_hand(script, "on Buy"),
            "the free socket",
            "hull-catalogue-placed",
        )
    }

    /// Note the books, then press Place on the picked kinetic PDC.
    fn take_in_hand(
        script: AutopilotPlugin<GameStates>,
        beat: &str,
    ) -> AutopilotPlugin<GameStates> {
        script
            .step(format!(
                "hull page sandbox: note the books before Place {beat}"
            ))
            .on_enter(note_the_place)
            .until(frames(1))
            .add()
            .click_named(
                &format!("hull page sandbox: press Place {beat}"),
                "HullPlace",
                when(|world| {
                    world.resource::<HeldPart>().id() == Some(PDC_KINETIC_TURRET_SECTION_ID)
                }),
                BEAT_SECS,
            )
            .step(format!(
                "hull page sandbox: let the Sections view return {beat}"
            ))
            .until(frames(SETTLE_FRAMES))
            .add()
    }

    /// The ghost stands valid; after a Remove, on the vacated socket.
    fn ghost_ready(world: &World) -> bool {
        let Some((section, point, valid)) = hull_ghost_aim(world) else {
            return false;
        };
        valid
            && world
                .get_resource::<Vacated>()
                .and_then(|vacated| vacated.refill.clone())
                .is_none_or(|wanted| wanted == (section, point))
    }

    /// Aim the ghost with the pointer, click `what`, check the charge, shoot
    /// `stem` and put the part away.
    fn click_the_ghost(
        script: AutopilotPlugin<GameStates>,
        what: &str,
        stem: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        let script = script
            .step(format!("hull page sandbox: aim the ghost at {what}"))
            .each(|world, _, frame| {
                if ghost_ready(world) || frame % 6 != 0 {
                    return;
                }
                let aims = &world.resource::<Placing>().aims;
                let aim = aims[(frame / 6) as usize % aims.len()];
                if let Some(pixel) = hull_view_window_px(world, aim) {
                    move_cursor(pixel)(world);
                }
            })
            .until(when(ghost_ready))
            .diagnose(|world| format!("aim {:?}", hull_ghost_aim(world)))
            .deadline(BEAT_SECS)
            .add()
            .step(format!("hull page sandbox: press on the ghost at {what}"))
            .on_enter(|world: &mut World| {
                let aimed = hull_ghost_aim(world).map(|(section, point, _)| (section, point));
                world.resource_mut::<Placing>().aimed = aimed;
                press_mouse(MouseButton::Left)(world);
            })
            .until(pointer_pressed())
            .deadline(BEAT_SECS)
            .add()
            .step(format!("hull page sandbox: release on the ghost at {what}"))
            .on_enter(release_mouse(MouseButton::Left))
            .until(when(|world| {
                live_sections(world) > world.resource::<Placing>().sections
            }))
            .deadline(BEAT_SECS)
            .add()
            .step(format!("hull page sandbox: settle the part on {what}"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step(format!("hull page sandbox: check the charge on {what}"))
            .on_enter(assert_the_charge)
            .add();
        shots(script, stem)
            .step(format!(
                "hull page sandbox: Esc puts the part away after {what}"
            ))
            .on_enter(press_key(KeyCode::Escape))
            .until(when(|world| world.resource::<HeldPart>().id().is_none()))
            .deadline(BEAT_SECS)
            .add()
            .step(format!("hull page sandbox: let Esc up after {what}"))
            .on_enter(release_key(KeyCode::Escape))
            .until(frames(SETTLE_FRAMES))
            .add()
    }

    /// The Remove then Place flow's notes.
    #[derive(Resource, Default)]
    struct Vacated {
        /// The live kinetic PDCs before the refused Remove was clicked.
        guns: usize,
        /// The live kinetic PDCs before the second one.
        first: Vec<Entity>,
        /// The second PDC, its design id and its design pose.
        second: Option<(Entity, String, Vec3, Quat)>,
        /// The design section and socket the second PDC was placed on: the
        /// socket its Remove vacates, which the replacement must fill.
        socket: Option<(String, String)>,
        /// [`Self::socket`] once the section is gone.
        refill: Option<(String, String)>,
        /// The live sections and the hold before the Remove, and the parts
        /// the verdict gives back.
        sections: usize,
        hold: Option<ShipInventory>,
        refund: Vec<(ItemDesignId, u32)>,
    }

    /// The live sections of the kinetic PDC.
    fn kinetic_pdcs(world: &World) -> Vec<Entity> {
        let Some(player) = player(world) else {
            return Vec::new();
        };
        let Some(design) = world.get::<ShipDesignSections>(player) else {
            return Vec::new();
        };
        world
            .get::<Children>(player)
            .into_iter()
            .flatten()
            .copied()
            .filter(|&child| {
                world.get::<EntityId>(child).is_some_and(|id| {
                    design.get(&id.0).is_some_and(|section| {
                        section.config.base.id == PDC_KINETIC_TURRET_SECTION_ID
                    })
                })
            })
            .collect()
    }

    /// The design pose of the live section `section`.
    fn design_pose(world: &World, section: Entity) -> (String, Vec3, Quat) {
        let player = player(world).expect("hull_page_sandbox: a player");
        let id = world
            .get::<EntityId>(section)
            .expect("hull_page_sandbox: a live section has its id")
            .0
            .clone();
        let found = world
            .get::<ShipDesignSections>(player)
            .and_then(|design| design.get(&id))
            .expect("hull_page_sandbox: the design has the section");
        (id, found.position, found.rotation)
    }

    /// Disclosed walk state: put `parts` in the player's hold.
    fn put_in_the_hold(world: &mut World, parts: &[(ItemDesignId, u32)]) {
        let player = station_void::player_root(world).expect("hull_page_sandbox: a player");
        let items = world.resource::<GameItems>().clone();
        let mut hold = world
            .get_mut::<ShipInventory>(player)
            .expect("hull_page_sandbox: a hold");
        for (item, count) in parts {
            hold.add(&items, item, *count);
        }
        info!("hull_page_sandbox: walk state, into the hold: {parts:?}");
    }

    /// The parts of one kinetic PDC recipe.
    fn pdc_recipe(world: &World) -> Vec<(ItemDesignId, u32)> {
        world
            .resource::<GameSections>()
            .get_section(PDC_KINETIC_TURRET_SECTION_ID)
            .expect("hull_page_sandbox: the catalog has the kinetic PDC")
            .base
            .build
            .parts
            .iter()
            .map(|(item, &count)| (item.clone(), count))
            .collect()
    }

    /// Tap the select key until `wanted` names the selected section.
    fn select(
        script: AutopilotPlugin<GameStates>,
        beat: &str,
        wanted: fn(&World) -> Option<Entity>,
    ) -> AutopilotPlugin<GameStates> {
        script
            .step(format!("hull page sandbox: select {beat}"))
            .each(move |world, _, frame| {
                let selected = world.resource::<HullRuntime>().selected();
                if frame % 2 == 0 && selected != wanted(world) {
                    press_action("viewer_next")(world);
                } else {
                    release_action("viewer_next")(world);
                }
            })
            .until(when(move |world| {
                let wanted = wanted(world);
                wanted.is_some() && world.resource::<HullRuntime>().selected() == wanted
            }))
            .deadline(BEAT_SECS)
            .add()
            .step(format!(
                "hull page sandbox: let the select key up on {beat}"
            ))
            .on_enter(release_action("viewer_next"))
            .until(frames(SETTLE_FRAMES))
            .add()
    }

    fn first_pdc(world: &World) -> Option<Entity> {
        world.resource::<Vacated>().first.first().copied()
    }

    fn second_pdc(world: &World) -> Option<Entity> {
        world
            .resource::<Vacated>()
            .second
            .as_ref()
            .map(|second| second.0)
    }

    const REMOVE_BUTTON: &str = "HullDelete";
    const LAST_WEAPON: &str = "Last weapon";

    /// The text of the hover panel under Remove while it shows.
    fn remove_hint_shown(world: &World) -> Option<String> {
        let button = named(world, REMOVE_BUTTON)?;
        let panel = world.get::<Children>(button)?.iter().find(|&child| {
            world.get::<TooltipPanel>(child).is_some()
                && world
                    .get::<Node>(child)
                    .is_some_and(|node| node.display == Display::Flex)
        })?;
        world
            .get::<Children>(panel)?
            .iter()
            .find_map(|child| world.get::<Text>(child))
            .map(|text| text.0.clone())
    }

    /// Remove on the only gun: disabled and untagged, hinting why, under the
    /// card of what the gun would give back.
    fn assert_the_last_gun_refused(world: &mut World) {
        assert_eq!(
            gate(world, REMOVE_BUTTON),
            Some(VerbGate::Disabled),
            "hull_page_sandbox: Remove keeps the last gun"
        );
        let button = named(world, REMOVE_BUTTON).expect("hull_page_sandbox: Remove");
        assert!(world.get::<InteractionDisabled>(button).is_some());
        assert_eq!(
            world.get::<Tooltip>(button).map(|hint| hint.0.as_str()),
            Some(LAST_WEAPON)
        );
        let block = named(world, "HullSalvage").expect("hull_page_sandbox: the Remove block");
        let nodes = nodes_under(world, block);
        assert!(
            !nodes.iter().any(|&at| world.get::<GateTagOf>(at).is_some()),
            "hull_page_sandbox: Remove wears no tag"
        );
        let said = words(world, &nodes);
        // An out tile's `x` and count are spans of their own.
        let joined = said.concat();
        let items = world.resource::<GameItems>();
        for (item, count) in pdc_recipe_strip(world) {
            let name = &items.design(&item).name;
            assert!(
                joined.contains(&format!("{name}x{count}")),
                "hull_page_sandbox: the card gives back {name} x{count}: {said:?}"
            );
        }
        info!("hull_page_sandbox: PASS Remove refuses the only gun with {LAST_WEAPON:?}: {said:?}");
    }

    /// What a whole kinetic PDC strips to.
    fn pdc_recipe_strip(world: &World) -> Vec<(ItemDesignId, u32)> {
        let parts: Vec<(ItemDesignId, u32)> = world
            .resource::<GameSections>()
            .get_section(PDC_KINETIC_TURRET_SECTION_ID)
            .expect("hull_page_sandbox: the catalog has the kinetic PDC")
            .base
            .build
            .strip_parts_at(1.0)
            .map(|(item, count)| (item.clone(), count))
            .collect();
        assert!(
            !parts.is_empty(),
            "hull_page_sandbox: the gun gives parts back"
        );
        parts
    }

    /// The only gun stays: place a second, Remove it, then Place another from
    /// the Catalogue on the socket it left.
    fn remove_then_place(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        let part = PDC_KINETIC_TURRET_SECTION_ID;
        let script = script
            .step("hull page sandbox: note the first PDC")
            .on_enter(|world: &mut World| {
                let first = kinetic_pdcs(world);
                assert_eq!(first.len(), 1, "hull_page_sandbox: one kinetic PDC so far");
                world.insert_resource(Vacated { first, ..default() });
            })
            .add();
        let script = select(script, "the only gun", first_pdc)
            .step("hull page sandbox: the only gun is refused")
            .on_enter(|world: &mut World| {
                assert_the_last_gun_refused(world);
                let sections = kinetic_pdcs(world).len();
                world.resource_mut::<Vacated>().guns = sections;
            })
            .until(frames(1))
            .add()
            .click_named(
                "hull page sandbox: click the disabled Remove of the only gun",
                REMOVE_BUTTON,
                pointer_released(),
                BEAT_SECS,
            )
            .step("hull page sandbox: settle the refused click")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("hull page sandbox: hover the disabled Remove")
            .on_enter(hover_named(REMOVE_BUTTON))
            .each(|world, _, _| keep_hovering_named(REMOVE_BUTTON)(world))
            .until(when(|world| {
                remove_hint_shown(world).as_deref() == Some(LAST_WEAPON)
            }))
            .diagnose(|world| format!("hint {:?}", remove_hint_shown(world)))
            .deadline(BEAT_SECS)
            .add();
        let script = shots(script, "hull-remove-last-weapon")
            .step("hull page sandbox: the click left the only gun on")
            .on_enter(|world: &mut World| {
                assert_the_last_gun_refused(world);
                assert_eq!(
                    kinetic_pdcs(world).len(),
                    world.resource::<Vacated>().guns,
                    "hull_page_sandbox: a refused Remove takes nothing off"
                );
                info!("hull_page_sandbox: PASS a click on the disabled Remove changed no gun");
                let recipe = pdc_recipe(world);
                put_in_the_hold(world, &recipe);
            })
            .until(frames(SETTLE_FRAMES))
            .add()
            .click_named(
                "hull page sandbox: open the Catalogue for a second gun",
                &format!("{HULL_VIEW_PREFIX}Catalogue"),
                when(|world| ui_node_present(format!("{HULL_PART_FILTER_PREFIX}All"))(world)),
                BEAT_SECS,
            );
        let script = check_card(
            pick(script, "All", part),
            Card {
                part,
                chip: "Ready",
                craft: false,
                gate: VerbGate::Ready,
            },
            "hull-catalogue-second",
        );
        let script = click_the_ghost(
            take_in_hand(script, "for a second gun"),
            "a second free socket",
            "hull-second-placed",
        )
        .step("hull page sandbox: note the second PDC")
        .on_enter(|world: &mut World| {
            let first = world.resource::<Vacated>().first.clone();
            let added: Vec<Entity> = kinetic_pdcs(world)
                .into_iter()
                .filter(|pdc| !first.contains(pdc))
                .collect();
            assert_eq!(added.len(), 1, "hull_page_sandbox: one more kinetic PDC");
            let (id, position, rotation) = design_pose(world, added[0]);
            let socket = world.resource::<Placing>().aimed.clone();
            let mut vacated = world.resource_mut::<Vacated>();
            vacated.second = Some((added[0], id, position, rotation));
            vacated.socket = socket;
        })
        .add();
        let script = select(script, "the second gun", second_pdc)
            .step("hull page sandbox: read the Remove offer")
            .on_enter(|world: &mut World| {
                assert_eq!(gate(world, "HullDelete"), Some(VerbGate::Ready));
                let refund: Vec<(ItemDesignId, u32)> = world
                    .resource::<HullRuntime>()
                    .delete_verdict()
                    .and_then(Result::ok)
                    .expect("hull_page_sandbox: the second gun may come off")
                    .iter()
                    .filter(|(_, count)| **count > 0)
                    .map(|(item, &count)| (item.clone(), count))
                    .collect();
                assert!(
                    !refund.is_empty(),
                    "hull_page_sandbox: the PDC gives parts back"
                );
                let sections = live_sections(world);
                let player = player(world).expect("hull_page_sandbox: a player");
                let hold = world.get::<ShipInventory>(player).cloned();
                let mut vacated = world.resource_mut::<Vacated>();
                (vacated.refund, vacated.sections, vacated.hold) = (refund, sections, hold);
            })
            .add();
        let script = shots(script, "hull-remove-offer")
            .click_named(
                "hull page sandbox: press Remove",
                "HullDelete",
                when(|world| {
                    let gone = second_pdc(world).is_some_and(|pdc| world.get_entity(pdc).is_err());
                    gone && live_sections(world) < world.resource::<Vacated>().sections
                }),
                BEAT_SECS,
            )
            .step("hull page sandbox: settle the removal")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("hull page sandbox: check the removal")
            .on_enter(|world: &mut World| {
                let player = player(world).expect("hull_page_sandbox: a player");
                let hold = world
                    .get::<ShipInventory>(player)
                    .cloned()
                    .expect("hull_page_sandbox: a hold");
                let sections = live_sections(world);
                let vacated = world.resource::<Vacated>();
                let before = vacated.hold.as_ref().expect("the hold before");
                assert_eq!(sections, vacated.sections - 1, "one section fewer");
                for (item, count) in &vacated.refund {
                    assert_eq!(
                        hold.count(item),
                        before.count(item) + count,
                        "hull_page_sandbox: the refund of {item:?} is aboard"
                    );
                }
                let held: Vec<(ItemDesignId, u32, u32)> = vacated
                    .refund
                    .iter()
                    .map(|(item, _)| (item.clone(), before.count(item), hold.count(item)))
                    .collect();
                info!(
                    "hull_page_sandbox: PASS Remove took the second gun off: sections {} to \
                     {sections}, refund {:?}, hold (item, before, after) {held:?}",
                    vacated.sections, vacated.refund
                );
                // Disclosed walk state: the rest of one recipe, so the Place
                // takes the refunded parts with it from the hold.
                let rest: Vec<(ItemDesignId, u32)> = pdc_recipe(world)
                    .into_iter()
                    .filter_map(|(item, count)| {
                        count
                            .checked_sub(hold.count(&item))
                            .filter(|&short| short > 0)
                            .map(|short| (item, short))
                    })
                    .collect();
                put_in_the_hold(world, &rest);
                let mut vacated = world.resource_mut::<Vacated>();
                vacated.refill = vacated.socket.clone();
                assert!(vacated.refill.is_some(), "the vacated socket is known");
            })
            .until(frames(SETTLE_FRAMES))
            .add();
        let script = shots(script, "hull-removed").click_named(
            "hull page sandbox: open the Catalogue for the replacement",
            &format!("{HULL_VIEW_PREFIX}Catalogue"),
            when(|world| ui_node_present(format!("{HULL_PART_FILTER_PREFIX}All"))(world)),
            BEAT_SECS,
        );
        let script = check_card(
            pick(script, "All", part),
            Card {
                part,
                chip: "Ready",
                craft: false,
                gate: VerbGate::Ready,
            },
            "hull-catalogue-replace",
        );
        let script = take_in_hand(script, "for the replacement")
            .step("hull page sandbox: the replacement takes the refunded parts")
            .on_enter(|world: &mut World| {
                let from_hold = world.resource::<Placing>().payment.from_hold.clone();
                for (item, count) in &world.resource::<Vacated>().refund {
                    assert!(
                        from_hold.get(item).is_some_and(|taken| taken >= count),
                        "hull_page_sandbox: Place takes the refunded {item:?}: {from_hold:?}"
                    );
                }
                assert!(world.resource::<Placing>().payment.bought.is_empty());
            })
            .add();
        let script = click_the_ghost(script, "the vacated socket", "hull-replaced")
            .step("hull page sandbox: check the replacement")
            .on_enter(|world: &mut World| {
                let first = world.resource::<Vacated>().first.clone();
                let added: Vec<Entity> = kinetic_pdcs(world)
                    .into_iter()
                    .filter(|pdc| !first.contains(pdc))
                    .collect();
                assert_eq!(added.len(), 1, "hull_page_sandbox: the gun is replaced");
                let (id, position, rotation) = design_pose(world, added[0]);
                let sections = live_sections(world);
                let vacated = world.resource::<Vacated>();
                let (old, old_id, old_position, old_rotation) =
                    vacated.second.clone().expect("the removed gun");
                assert_ne!(added[0], old);
                assert!(
                    position.abs_diff_eq(old_position, 1e-4)
                        && rotation.abs_diff_eq(old_rotation, 1e-4),
                    "hull_page_sandbox: the new gun stands where the old one did: {position:?} \
                     {rotation:?}, was {old_position:?} {old_rotation:?}"
                );
                assert_eq!(sections, vacated.sections, "the count is back");
                let placing = world.resource::<Placing>();
                info!(
                    "hull_page_sandbox: PASS Place filled the vacated socket {:?}: '{old_id}' out, \
                     '{id}' in at {position:?}, sections {sections}, shown {} and charged {}, \
                     from hold {:?}",
                    vacated.refill,
                    placing.shown,
                    placing.payment.price_cr,
                    placing.payment.from_hold
                );
                world.resource_mut::<Vacated>().refill = None;
            })
            .add();
        // The sweep's frames read the gun the first placement left, as before.
        select(script, "the first gun again", first_pdc)
    }

    /// The rows of the sweep: each part, then whether its head held the chip.
    #[derive(Resource, Default)]
    struct Sweep {
        parts: Vec<String>,
        at: usize,
        since: u32,
        read: Vec<(String, bool, String)>,
    }

    /// Pick one row after another and read each card's head.
    fn sweep_the_heads(world: &mut World, _elapsed: f32, frame: u32) {
        let (parts, at, since) = {
            let sweep = world.resource::<Sweep>();
            (sweep.parts.clone(), sweep.at, sweep.since)
        };
        let Some(part) = parts.get(at) else {
            return;
        };
        let row = format!("{HULL_PART_PREFIX}{part}");
        match frame - since {
            0 => hover_named(row)(world),
            3 => press_mouse(MouseButton::Left)(world),
            6 => release_mouse(MouseButton::Left)(world),
            15 => {
                assert_eq!(
                    world.resource::<HullRuntime>().catalogue_picked(),
                    Some(part.as_str()),
                    "hull_page_sandbox: the click picks {part}"
                );
                let name = part_name(world, part);
                let (on_row, boxes) = head_row(world, &name);
                let mut sweep = world.resource_mut::<Sweep>();
                sweep.read.push((name, on_row, boxes));
                sweep.at += 1;
                sweep.since = frame + 1;
            }
            _ => {}
        }
    }

    /// Every listed part's card keeps its chip on the head row at the right.
    fn assert_the_sweep(world: &mut World) {
        assert!(
            world.resource::<HullRuntime>().selected().is_some(),
            "hull_page_sandbox: the long-name card is read with a selection"
        );
        let read = assert_no_swap_or_against(world);
        info!("hull_page_sandbox: PASS the long-name card: {read}");
        let read = &world.resource::<Sweep>().read;
        for (name, on_row, boxes) in read {
            let verdict = if *on_row { "PASS" } else { "FAIL" };
            info!("hull_page_sandbox: {verdict} head row of {name}: {boxes}");
        }
        let off: Vec<&String> = read
            .iter()
            .filter(|(_, on_row, _)| !on_row)
            .map(|(name, ..)| name)
            .collect();
        assert!(
            off.is_empty(),
            "hull_page_sandbox: the chip leaves the head row for {off:?}"
        );
        info!(
            "hull_page_sandbox: PASS the chip holds the head row on all {} parts",
            read.len()
        );
    }

    /// Open the Catalogue again, sweep every row's head, shoot the longest
    /// name and judge the sweep.
    fn sweep_the_catalogue(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        let script = script
            .click_named(
                "hull page sandbox: open the Catalogue for the sweep",
                &format!("{HULL_VIEW_PREFIX}Catalogue"),
                when(|world| ui_node_present(format!("{HULL_PART_FILTER_PREFIX}All"))(world)),
                BEAT_SECS,
            )
            .step("hull page sandbox: settle the reopened Catalogue")
            .until(frames(SETTLE_FRAMES))
            .add()
            .click_named(
                "hull page sandbox: filter to All for the sweep",
                &format!("{HULL_PART_FILTER_PREFIX}All"),
                when(|world| ui_node_present(format!("{HULL_PART_PREFIX}{HELD_PART}"))(world)),
                BEAT_SECS,
            )
            .step("hull page sandbox: list the rows")
            .on_enter(|world: &mut World| {
                let mut parts: Vec<String> = world
                    .query::<&Name>()
                    .iter(world)
                    .filter_map(|name| name.as_str().strip_prefix(HULL_PART_PREFIX))
                    .map(str::to_string)
                    .collect();
                parts.sort_by_key(|part| std::cmp::Reverse(part_name(world, part).len()));
                info!("hull_page_sandbox: {} rows to sweep", parts.len());
                world.insert_resource(Sweep {
                    parts,
                    // Step frames count from 1.
                    since: 1,
                    ..default()
                });
            })
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("hull page sandbox: sweep the heads")
            .each(sweep_the_heads)
            .until(when(|world| {
                let sweep = world.resource::<Sweep>();
                sweep.at == sweep.parts.len()
            }))
            .diagnose(|world| {
                let sweep = world.resource::<Sweep>();
                format!("row {} of {:?}", sweep.at, sweep.parts)
            })
            .deadline(BEAT_SECS * 3.0)
            .add()
            .step("hull page sandbox: pick the longest name")
            .on_enter(|world: &mut World| {
                let first = world.resource::<Sweep>().parts[0].clone();
                click_named(format!("{HULL_PART_PREFIX}{first}"))(world);
            })
            .until(pointer_pressed())
            .deadline(BEAT_SECS)
            .add()
            .step("hull page sandbox: let the longest name up")
            .on_enter(release_mouse(MouseButton::Left))
            .until(frames(SETTLE_FRAMES))
            .add();
        shots(script, "hull-catalogue-long-name")
            .step("hull page sandbox: judge the sweep")
            .on_enter(assert_the_sweep)
            .add()
    }

    /// Under All, the Light Hull Section's row reads Ready and the PDC,
    /// whose recipe is not aboard, reads Buy; the legend and the rows' chips
    /// have no hover.
    fn assert_the_preparation(world: &mut World) {
        let held = texts_under(world, &format!("{HULL_PART_PREFIX}{HELD_PART}"));
        assert!(
            held.iter().any(|text| text == "Ready"),
            "hull_page_sandbox: the held recipe reads Ready: {held:?}"
        );
        let pdc = format!("{HULL_PART_PREFIX}{PDC_KINETIC_TURRET_SECTION_ID}");
        let bought = texts_under(world, &pdc);
        assert!(
            bought.iter().any(|text| text == "Buy"),
            "hull_page_sandbox: a part with no recipe aboard reads Buy: {bought:?}"
        );
        let chips = assert_no_chip_hover(world);
        info!("hull_page_sandbox: PASS the Preparation column: {held:?}, {bought:?}; {chips} chips with no hover");
    }

    /// With an empty craft queue no In progress shows under the picked held
    /// part; the detail renders one preview and, with the bow selected and a
    /// fitting part picked, offers no swap and no comparison.
    fn assert_the_catalogue(world: &mut World) {
        let progress = named(world, HULL_PROGRESS_PANEL)
            .expect("hull_page_sandbox: the side column has its In progress panel");
        assert_eq!(
            world.get::<Node>(progress).map(|node| node.display),
            Some(Display::None),
            "hull_page_sandbox: In progress hides while the craft queue is empty"
        );
        assert!(
            named(world, HULL_PART_PREVIEW_SCENE).is_some(),
            "hull_page_sandbox: the detail renders one preview"
        );
        assert_eq!(
            world.resource::<HullRuntime>().selected(),
            bow(world),
            "hull_page_sandbox: the bow stays selected under the Catalogue"
        );
        assert_eq!(
            world.resource::<HullRuntime>().catalogue_picked(),
            Some(HELD_PART)
        );
        let read = assert_no_swap_or_against(world);
        info!("hull_page_sandbox: PASS one preview, no In progress; {read}");
    }

    /// The player ship's craft queue: each step's id and recipe.
    fn queue(world: &World) -> Vec<(u32, String)> {
        player(world)
            .and_then(|player| world.get::<ShipCraftQueue>(player))
            .map_or_else(Vec::new, |queue| {
                queue
                    .steps
                    .iter()
                    .map(|step| (step.id, step.recipe.to_string()))
                    .collect()
            })
    }

    /// The display of the Catalogue's In progress panel.
    fn progress_display(world: &World) -> Option<Display> {
        named(world, HULL_PROGRESS_PANEL)
            .and_then(|panel| world.get::<Node>(panel))
            .map(|node| node.display)
    }

    /// One Craft queued the Capacitor alone, an ordinary component and never
    /// the section; the row reads Queued and In progress shows the step.
    fn assert_the_queued_part(world: &mut World) {
        let steps = queue(world);
        assert!(
            matches!(steps.as_slice(), [(_, recipe)] if recipe == "base/capacitor"),
            "hull_page_sandbox: Craft queued one Capacitor and no section: {steps:?}"
        );
        let row = format!("{HULL_PART_PREFIX}{CRAFTED_PART}");
        assert!(
            texts_under(world, &row).iter().any(|text| text == "Queued"),
            "hull_page_sandbox: the part reads Queued"
        );
        assert_eq!(
            progress_display(world),
            Some(Display::Flex),
            "hull_page_sandbox: In progress shows with a queued step"
        );
        let progress = texts_under(world, HULL_PROGRESS_PANEL);
        assert!(
            progress
                .iter()
                .any(|text| text.eq_ignore_ascii_case("in progress"))
                && progress.iter().any(|text| text == "Capacitor")
                && progress.iter().any(|text| text == "Cancel")
                && !progress.iter().any(|text| text.contains("Mining Beam")),
            "hull_page_sandbox: In progress lists the Capacitor, not the section: {progress:?}"
        );
        assert!(
            steps
                .iter()
                .all(|(_, recipe)| !recipe.contains(CRAFTED_PART)),
            "hull_page_sandbox: no step makes the section: {steps:?}"
        );
        info!(
            "hull_page_sandbox: PASS Craft queued {steps:?}, no section, In progress: {progress:?}"
        );
    }

    /// Cancel emptied the queue: In progress hides and the part reads Craft.
    fn assert_the_cancelled_part(world: &mut World) {
        assert_eq!(
            progress_display(world),
            Some(Display::None),
            "hull_page_sandbox: In progress hides once the queue is empty"
        );
        let row = format!("{HULL_PART_PREFIX}{CRAFTED_PART}");
        assert!(
            texts_under(world, &row).iter().any(|text| text == "Craft"),
            "hull_page_sandbox: the part reads Craft again"
        );
        info!("hull_page_sandbox: PASS Cancel empties the queue and In progress hides");
    }

    /// Add [`LOST_PLATES`] copies of [`LOST_FROM`] to the player's design,
    /// a cell apart past its starboard side, with no live section: the
    /// Missing table lists each.
    fn lose_the_wing(world: &mut World) {
        let player = station_void::player_root(world).expect("hull_page_sandbox: a player");
        let mut design = world
            .get_mut::<ShipDesignSections>(player)
            .expect("hull_page_sandbox: an authored ship has its design");
        let from = design
            .get(LOST_FROM)
            .cloned()
            .unwrap_or_else(|| panic!("hull_page_sandbox: the design has '{LOST_FROM}'"));
        for index in 0..LOST_PLATES {
            let mut plate = from.clone();
            plate.id = format!("{LOST_PREFIX}{index:02}");
            plate.config.base.id = plate.id.clone();
            plate.position += Vec3::X * (index + 1) as f32;
            design.0.push(plate);
        }
    }

    /// The Missing row of the last lost plate.
    fn last_lost_row(world: &World) -> String {
        let player = player(world).expect("hull_page_sandbox: a player");
        let design = world
            .get::<ShipDesignSections>(player)
            .expect("hull_page_sandbox: an authored ship has its design");
        let id = format!("{LOST_PREFIX}{:02}", LOST_PLATES - 1);
        let code = design_section_code(design, &id)
            .unwrap_or_else(|| panic!("hull_page_sandbox: the design has '{id}'"));
        format!("HullMissing-{code}")
    }

    /// Whether the last Missing row lies in the side column, to half a pixel.
    fn last_row_shown(world: &World) -> bool {
        match (
            ui_node_rect(world, &last_lost_row(world)),
            ui_node_rect(world, HULL_SIDE_COLUMN),
        ) {
            (Some(row), Some(column)) => {
                row.min.y >= column.min.y - 0.5 && row.max.y <= column.max.y + 0.5
            }
            _ => false,
        }
    }

    /// The Missing table runs past the side column: its last row starts
    /// below the column's foot.
    fn assert_the_overflow(world: &mut World) {
        let name = last_lost_row(world);
        let row = ui_node_rect(world, &name)
            .unwrap_or_else(|| panic!("hull_page_sandbox: the Missing table has {name}"));
        let column =
            ui_node_rect(world, HULL_SIDE_COLUMN).expect("hull_page_sandbox: the side column");
        assert!(
            row.min.y > column.max.y,
            "hull_page_sandbox: {name} {row:?} starts below the column {column:?}"
        );
        info!("hull_page_sandbox: PASS {LOST_PLATES} lost plates run past the column: {name} at {row:?}, the column {column:?}");
    }

    /// Settle, shoot `{stem}-phosphor.png`, then `{stem}-hardware.png` in
    /// Hardware, then go back to Phosphor.
    fn shots(
        script: AutopilotPlugin<GameStates>,
        stem: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        let phosphor: &'static str = Box::leak(format!("{stem}-phosphor.png").into_boxed_str());
        let hardware: &'static str = Box::leak(format!("{stem}-hardware.png").into_boxed_str());
        script
            .step(format!("hull page sandbox: settle {stem}"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step(format!("hull page sandbox: shoot {stem}"))
            .on_enter(move |world: &mut World| shoot(world, phosphor))
            .until(shot_written(phosphor))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step(format!("hull page sandbox: {stem} in Hardware"))
            .on_enter(|world: &mut World| {
                world.resource_mut::<SelectedUiTheme>().0 = HARDWARE_THEME_ID.to_string();
            })
            .until(frames(THEME_FRAMES))
            .add()
            .step(format!("hull page sandbox: shoot {stem} in Hardware"))
            .on_enter(move |world: &mut World| shoot(world, hardware))
            .until(shot_written(hardware))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step(format!("hull page sandbox: {stem} back in Phosphor"))
            .on_enter(|world: &mut World| {
                world.resource_mut::<SelectedUiTheme>().0 = PHOSPHOR_THEME_ID.to_string();
            })
            .until(frames(THEME_FRAMES))
            .add()
    }

    /// Tap the select key until the bow plate is the selected section.
    fn select_the_bow(
        script: AutopilotPlugin<GameStates>,
        beat: &str,
    ) -> AutopilotPlugin<GameStates> {
        script
            .step(format!("hull page sandbox: select {beat}"))
            .each(|world, _, frame| {
                let selected = world.resource::<HullRuntime>().selected();
                if frame % 2 == 0 && selected != bow(world) {
                    press_action("viewer_next")(world);
                } else {
                    release_action("viewer_next")(world);
                }
            })
            .until(when(|world| {
                world.resource::<HullRuntime>().selected() == bow(world)
            }))
            .deadline(BEAT_SECS)
            .add()
            .step(format!(
                "hull page sandbox: let the select key up after {beat}"
            ))
            .on_enter(release_action("viewer_next"))
            .until(frames(SETTLE_FRAMES))
            .add()
    }

    /// The smoke walk. Inert unless `NOVA_AUTOPILOT` is set.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let script = AutopilotPlugin::<GameStates>::new()
            .step("hull page sandbox: load the void, hurt the plates and dock")
            .enter(GameStates::Loading)
            .until(when(|world| {
                world
                    .get_resource::<Staging>()
                    .is_some_and(|staging| staging.damaged && staging.docked)
            }))
            .deadline(LOAD_SECS)
            .add()
            .step("hull page sandbox: check the staging")
            .on_enter(assert_the_staging)
            .until(frames(SETTLE_FRAMES))
            .add()
            // The intro fades on the game clock, which the interface holds:
            // opened first, it would stand over the Hull legend in the shots.
            .step("hull page sandbox: let the intro fade")
            .until(elapsed(INTRO_GONE_SECS))
            .deadline(BEAT_SECS)
            .add()
            .step("hull page sandbox: open the Hull tab")
            .on_enter(|world: &mut World| {
                station_void::open_pane(world, InterfacePaneType::Hull);
            })
            .until(ui_node_present(format!("{HULL_VIEW_PREFIX}Catalogue")))
            .deadline(BEAT_SECS)
            .add()
            .step("hull page sandbox: settle the Hull tab")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("hull page sandbox: check the Hull panel")
            .on_enter(assert_the_ship_panel)
            .add();
        let script = select_the_bow(shots(script, "hull-sections"), "the hurt bow");
        let script = script
            .step("hull page sandbox: wait for the Repair block")
            .until(ui_node_present(REPAIR_BUTTON))
            .deadline(BEAT_SECS)
            .add()
            .step("hull page sandbox: check the Repair at 0 / 0")
            .on_enter(assert_the_zero_repair)
            .add();
        let script = shots(script, "hull-repair-zero")
            .step("hull page sandbox: put plates in the hold")
            .on_enter(hand_the_plates)
            .until(when(|world| {
                gate(world, REPAIR_BUTTON) == Some(VerbGate::Ready) && repair_amount(world).max > 0
            }))
            .deadline(BEAT_SECS)
            .add()
            .click_named(
                "hull page sandbox: press Max",
                REPAIR_MAX,
                when(|world| {
                    let amount = repair_amount(world);
                    amount.max > 1 && amount.value == amount.max
                }),
                BEAT_SECS,
            )
            .click_named(
                "hull page sandbox: press Repair",
                REPAIR_BUTTON,
                when(|world| !jobs(world).is_empty()),
                BEAT_SECS,
            )
            .step("hull page sandbox: let In progress list the job")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("hull page sandbox: check the job")
            .on_enter(assert_the_job)
            .add();
        let script = shots(script, "hull-repair-running")
            .step("hull page sandbox: close the interface until the job ends")
            .on_enter(|world: &mut World| {
                world
                    .resource_mut::<NextState<PauseStates>>()
                    .set(PauseStates::Unpaused);
            })
            .until(when(|world| jobs(world).is_empty() && bow_share(world) > HURT_SHARE))
            .diagnose(|world| format!("jobs {:?}, bow {:.2}", jobs(world), bow_share(world)))
            .deadline(REPAIR_SECS)
            .add()
            .step("hull page sandbox: check the bow healed")
            .on_enter(|world: &mut World| {
                info!(
                    "hull_page_sandbox: PASS the repair ran: the bow went from {HURT_SHARE:.2} to {:.2}",
                    bow_share(world)
                );
            })
            .add()
            .step("hull page sandbox: open the Hull tab again")
            .on_enter(|world: &mut World| {
                station_void::open_pane(world, InterfacePaneType::Hull);
            })
            .until(ui_node_present(format!("{HULL_VIEW_PREFIX}Catalogue")))
            .deadline(BEAT_SECS)
            .add();
        let script = select_the_bow(script, "the healed bow")
            .click_named(
                "hull page sandbox: open the Catalogue",
                &format!("{HULL_VIEW_PREFIX}Catalogue"),
                when(|world| {
                    world.resource::<HullRuntime>().view() == HullViewType::Catalogue
                        && ui_node_present(format!("{HULL_PART_FILTER_PREFIX}Structure"))(world)
                }),
                BEAT_SECS,
            )
            .step("hull page sandbox: let the parts table fill")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("hull page sandbox: check the Preparation column")
            .on_enter(assert_the_preparation)
            .add()
            .click_named(
                "hull page sandbox: filter to Structure",
                &format!("{HULL_PART_FILTER_PREFIX}Structure"),
                when(|world| ui_node_present(format!("{HULL_PART_PREFIX}{HELD_PART}"))(world)),
                BEAT_SECS,
            )
            .click_named(
                "hull page sandbox: pick the Light Hull Section",
                &format!("{HULL_PART_PREFIX}{HELD_PART}"),
                when(|world| {
                    world.resource::<HullRuntime>().catalogue_picked() == Some(HELD_PART)
                        && ui_node_present(HULL_CRAFT_CARD)(world)
                }),
                BEAT_SECS,
            )
            .step("hull page sandbox: let the preview render")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("hull page sandbox: check the Catalogue")
            .on_enter(assert_the_catalogue)
            .add();
        let script = check_card(
            script,
            Card {
                part: HELD_PART,
                chip: "Ready",
                craft: false,
                gate: VerbGate::Ready,
            },
            "hull-catalogue",
        );
        let script = check_card(
            pick(script, "All", BASIC_THRUSTER_SECTION_ID),
            Card {
                part: BASIC_THRUSTER_SECTION_ID,
                chip: "Buy",
                craft: false,
                gate: VerbGate::Ready,
            },
            "hull-catalogue-buy",
        );
        let script = check_card(
            pick(script, "Structure", CRAFTED_PART),
            Card {
                part: CRAFTED_PART,
                chip: "Unavailable",
                craft: true,
                gate: VerbGate::Disabled,
            },
            "hull-catalogue-unavailable",
        );
        let script = scroll_to_the_raw_table(refused_crafts(script));
        let script = script
            .step("hull page sandbox: hand the Capacitor inputs")
            .on_enter(|world: &mut World| {
                let player = station_void::player_root(world).expect("hull_page_sandbox: a player");
                let items = world.resource::<GameItems>().clone();
                let mut hold = world
                    .get_mut::<ShipInventory>(player)
                    .expect("hull_page_sandbox: a hold");
                for (item, count) in CAPACITOR_INPUTS {
                    hold.add(&items, &item.into(), count);
                }
            })
            .until(when(|world| {
                texts_under(world, &format!("{HULL_PART_PREFIX}{CRAFTED_PART}"))
                    .iter()
                    .any(|text| text == "Craft")
            }))
            .deadline(BEAT_SECS)
            .add()
            .click_named(
                "hull page sandbox: pick the part to craft",
                &format!("{HULL_PART_PREFIX}{CRAFTED_PART}"),
                when(|world| {
                    world.resource::<HullRuntime>().catalogue_picked() == Some(CRAFTED_PART)
                        && gate(world, HULL_CRAFT) == Some(VerbGate::Ready)
                }),
                BEAT_SECS,
            );
        let script = check_card(
            script,
            Card {
                part: CRAFTED_PART,
                chip: "Craft",
                craft: true,
                gate: VerbGate::Ready,
            },
            "hull-catalogue-craft",
        )
        .click_named(
            "hull page sandbox: Craft the missing part",
            HULL_CRAFT,
            when(|world| !queue(world).is_empty()),
            BEAT_SECS,
        )
        .step("hull page sandbox: let In progress show")
        .until(ui_node_present(HULL_PROGRESS_PANEL))
        .deadline(BEAT_SECS)
        .add()
        .step("hull page sandbox: settle In progress")
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("hull page sandbox: check Queued and In progress")
        .on_enter(assert_the_queued_part)
        .add();
        let script = check_card(
            script,
            Card {
                part: CRAFTED_PART,
                chip: "Queued",
                craft: false,
                gate: VerbGate::Disabled,
            },
            "hull-catalogue-queued",
        );
        let script = queue_under_a_tall_detail(script)
            // The walk queues no other craft, so the Capacitor is step 0.
            .step("hull page sandbox: find the step's Cancel")
            .until(when(|world| {
                queue(world).first().is_some_and(|(id, _)| *id == 0)
                    && named(world, &craft_cancel_name(0)).is_some()
            }))
            .deadline(BEAT_SECS)
            .add()
            .click_named(
                "hull page sandbox: Cancel the Capacitor",
                &craft_cancel_name(0),
                when(|world| queue(world).is_empty()),
                BEAT_SECS,
            )
            .step("hull page sandbox: let In progress hide")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("hull page sandbox: check the cancel")
            .on_enter(assert_the_cancelled_part)
            .add();
        let script = remove_then_place(place_a_bought_part(script))
            .click_named(
                "hull page sandbox: back to Sections",
                &format!("{HULL_VIEW_PREFIX}Sections"),
                when(|world| world.resource::<HullRuntime>().view() == HullViewType::Sections),
                BEAT_SECS,
            )
            .step("hull page sandbox: lose the wing plates")
            .on_enter(lose_the_wing)
            .until(when(|world| {
                ui_node_rect(world, &last_lost_row(world)).is_some()
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("hull page sandbox: let the Missing table fill")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("hull page sandbox: check the column overflows")
            .on_enter(assert_the_overflow)
            .add();
        let script = shots(script, "hull-scroll-overflow")
            // The pointer settles over the column before the first notch, as
            // a player's does: a notch on the frame the pointer arrives finds
            // no hover yet and zooms the view.
            .step("hull page sandbox: point at the side column")
            .each(|world, _, _| keep_hovering_named(HULL_SIDE_COLUMN)(world))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("hull page sandbox: scroll the column to the last Missing row")
            .each(|world, _, frame| {
                keep_hovering_named(HULL_SIDE_COLUMN)(world);
                if frame % 2 == 1 && !last_row_shown(world) {
                    scroll_lines(-1.0)(world);
                }
            })
            .until(when(last_row_shown))
            .diagnose(|world| {
                format!(
                    "row {:?}, column {:?}",
                    ui_node_rect(world, &last_lost_row(world)),
                    ui_node_rect(world, HULL_SIDE_COLUMN)
                )
            })
            .deadline(BEAT_SECS)
            .add()
            .step("hull page sandbox: settle the scroll")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("hull page sandbox: check the last Missing row shows")
            .on_enter(|world: &mut World| {
                assert!(
                    last_row_shown(world),
                    "hull_page_sandbox: the last Missing row stays in the column"
                );
                info!(
                    "hull_page_sandbox: PASS the wheel brought {} into the column",
                    last_lost_row(world)
                );
            })
            .add();
        sweep_the_catalogue(shots(script, "hull-scroll-end"))
    }
}
