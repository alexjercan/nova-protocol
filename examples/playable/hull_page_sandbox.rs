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
//!    parts table with its
//!    type filter and its Source column; the Light Hull Section reads In
//!    hold, the rest Buy. Click a row: the detail shows its preview, the
//!    Craft card counted from the hold and the station, Against the picked
//!    section, Swap and Place.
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
//! healed, then selects the bow again, opens the Catalogue, filters it to
//! Structure, picks the Light Hull Section and checks its Source, its Craft
//! card and Recipe, and Swap for the bow. Last, back in Sections, it adds [`LOST_PLATES`]
//! plates to the ship's design that have no live section, as a ship that
//! lost them carries (disclosed walk state), checks that the Missing table
//! runs past the side column, and turns the wheel over the column until
//! the last Missing row is in view.
//! `NOVA_CAPTURE=1` shoots each view in Phosphor and Hardware:
//! `hull-sections-*.png`, `hull-repair-zero-*.png`,
//! `hull-repair-running-*.png`, `hull-catalogue-*.png`,
//! `hull-scroll-overflow-*.png` and `hull-scroll-end-*.png`.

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
/// The part whose recipe the hold carries, so its Source reads In hold.
const HELD_PART: &str = LIGHT_HULL_SECTION_ID;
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

    use nova_protocol::{
        nova_debug::harness::{
            press_action, release_action, AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS,
        },
        nova_interface::{
            craft::prelude::{CRAFT_CHAIN, CRAFT_RAW},
            hull::prelude::{
                design_section_code, HullRuntime, HullViewType, SectionCode, HULL_BUILD_CARD,
                HULL_PART_FILTER_PREFIX, HULL_PART_PREFIX, HULL_PART_PREVIEW_SCENE,
                HULL_REPAIR_CARD, HULL_REPAIR_JOBS, HULL_SECTION_HEAD, HULL_SIDE_COLUMN,
                HULL_SUMMARY, HULL_VIEW_PREFIX,
            },
            pane::InterfacePaneType,
        },
    };
    use nova_ui::{
        prelude::{Amount, Tooltip, VerbGate},
        theme::{SelectedUiTheme, HARDWARE_THEME_ID, PHOSPHOR_THEME_ID},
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

    /// Under All, the Light Hull Section's row reads In hold and the PDC,
    /// whose recipe is not aboard, reads Buy.
    fn assert_the_sources(world: &mut World) {
        let held = texts_under(world, &format!("{HULL_PART_PREFIX}{HELD_PART}"));
        assert!(
            held.iter().any(|text| text == "In hold"),
            "hull_page_sandbox: the held recipe reads In hold: {held:?}"
        );
        let bought = texts_under(
            world,
            &format!("{HULL_PART_PREFIX}{PDC_KINETIC_TURRET_SECTION_ID}"),
        );
        assert!(
            bought.iter().any(|text| text == "Buy"),
            "hull_page_sandbox: a part with no recipe aboard reads Buy: {bought:?}"
        );
        info!("hull_page_sandbox: PASS the Source column: {held:?}, {bought:?}");
    }

    /// The picked Light Hull Section's Craft card counts each part as `xN`
    /// with no held count; with every part held its Recipe chain and Raw
    /// still show; the detail renders one preview.
    fn assert_the_catalogue(world: &mut World) {
        let card = texts_under(world, HULL_BUILD_CARD);
        assert!(
            card.iter().any(|text| text.trim() == "x")
                && !card.iter().any(|text| text.trim() == "have"),
            "hull_page_sandbox: the Craft card counts each part as xN: {card:?}"
        );
        assert!(
            card.iter().any(|text| text == "RECIPE")
                && named(world, CRAFT_CHAIN).is_some()
                && named(world, CRAFT_RAW).is_some(),
            "hull_page_sandbox: a held part keeps its Recipe chain and Raw: {card:?}"
        );
        assert!(
            named(world, HULL_PART_PREVIEW_SCENE).is_some(),
            "hull_page_sandbox: the detail renders one preview"
        );
        let code = bow_code(world);
        let swap = texts_under(world, "HullSwap");
        assert!(
            swap.iter().any(|text| text.contains(&code)),
            "hull_page_sandbox: Swap names the selected {code}: {swap:?}"
        );
        info!("hull_page_sandbox: PASS the Craft card and Swap {code}: {card:?}");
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
            .step("hull page sandbox: check the Source column")
            .on_enter(assert_the_sources)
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
                        && ui_node_present(HULL_BUILD_CARD)(world)
                }),
                BEAT_SECS,
            )
            .step("hull page sandbox: let the preview render")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("hull page sandbox: check the Catalogue")
            .on_enter(assert_the_catalogue)
            .add();
        let script = shots(script, "hull-catalogue")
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
        shots(script, "hull-scroll-end")
    }
}
