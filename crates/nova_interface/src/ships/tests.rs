//! The Ships table's filter, order and pick, and the figures its cells write.

use bevy::prelude::*;
use nova_events::prelude::{GeneratedBodyId, SectorCoord};
use nova_ship::prelude::{
    AISpaceshipMarker, DockedHelmType, DockedShip, DockingConnection, ShipDesignSections,
    WorkerDealRefusalType,
};
use nova_ui::prelude::{StateChipType, TableSort, VerbGate};

use super::*;
use crate::deals::deal_gate;

/// A row of `job` named `name`, at no station.
fn row(name: &str, job: ShipJobType, index: u32) -> ShipRow {
    ShipRow {
        key: ShipKeyType::Ship(Entity::from_raw_u32(index).expect("a valid index")),
        name: name.to_string(),
        hull: HullText::default(),
        station: None,
        job,
        hired: false,
        state: "Docked",
        chip: StateChipType::Off,
        state_hint: None,
        place: String::new(),
        range: String::new(),
        from_you: String::new(),
        cargo_g: 0,
        capacity_g: 0,
        condition: None,
        fee: None,
        kind: ShipRowKindType::Parked {
            hull: None,
            rename: None,
            switch: VerbGate::Hidden,
        },
    }
}

/// The player's ships and two offers, out of name order.
fn rows() -> Vec<ShipRow> {
    vec![
        row("Zeta offer", ShipJobType::ForHire, 1),
        row("Miner", ShipJobType::Mine, 2),
        row("Alpha offer", ShipJobType::ForHire, 3),
        row("Escort", ShipJobType::Fleet, 4),
    ]
}

fn names(shown: &[&ShipRow]) -> Vec<String> {
    shown.iter().map(|row| row.name.clone()).collect()
}

fn filter(job: ShipJobFilterType) -> ShipFilter {
    ShipFilter { job, ..default() }
}

#[test]
fn all_lists_the_players_ships_by_the_sort_then_the_offers_by_name() {
    let rows = rows();
    let shown = shown_rows(
        &rows,
        &filter(ShipJobFilterType::All),
        Some(TableSort::ascending(0)),
    );
    assert_eq!(
        names(&shown),
        ["Escort", "Miner", "Alpha offer", "Zeta offer"]
    );
}

#[test]
fn for_hire_lists_only_the_offers() {
    let rows = rows();
    let shown = shown_rows(&rows, &filter(ShipJobFilterType::ForHire), None);
    assert_eq!(names(&shown), ["Alpha offer", "Zeta offer"]);
}

#[test]
fn a_job_filter_hides_the_offers() {
    let rows = rows();
    let shown = shown_rows(&rows, &filter(ShipJobFilterType::Mine), None);
    assert_eq!(names(&shown), ["Miner"]);
}

#[test]
fn a_station_pick_lists_only_that_stations_ships() {
    let home = GeneratedBodyId::new(SectorCoord::new(1, 0, 0), "home_station", 0);
    let mut rows = rows();
    rows[1].station = Some(StationTag {
        name: "Home".to_string(),
        owned: Some(home.clone()),
    });
    let shown = shown_rows(
        &rows,
        &ShipFilter {
            station: Some(home),
            ..default()
        },
        None,
    );
    assert_eq!(names(&shown), ["Miner"]);
}

#[test]
fn the_pick_holds_while_its_row_shows() {
    let rows = rows();
    let shown = shown_rows(&rows, &filter(ShipJobFilterType::All), None);
    let picked = rows[3].key.clone();
    assert_eq!(picked_row(&shown, Some(&picked)), Some(picked));
}

#[test]
fn a_pick_no_longer_shown_falls_to_the_first_row() {
    let rows = rows();
    let shown = shown_rows(&rows, &filter(ShipJobFilterType::ForHire), None);
    let miner = rows[1].key.clone();
    assert_eq!(picked_row(&shown, Some(&miner)), Some(rows[2].key.clone()));
    assert_eq!(picked_row(&[], Some(&miner)), None);
}

#[test]
fn a_mass_reads_kilograms_under_a_tonne_and_tenths_of_a_tonne_above() {
    assert_eq!(mass_text(420_000), ("420".to_string(), "kg"));
    assert_eq!(mass_text(1_240_000), ("1.2".to_string(), "t"));
    assert_eq!(mass_text(2_000_000), ("2".to_string(), "t"));
}

#[test]
fn a_shift_reads_hours_and_minutes() {
    assert_eq!(shift_text(3_600.0), "1 h");
    assert_eq!(shift_text(4_800.0), "1 h 20 min");
    assert_eq!(shift_text(720.0), "12 min");
    assert_eq!(shift_text(30.0), "0 min");
}

#[test]
fn only_an_allies_refusal_tags_an_offer_row_allies() {
    let offer = |refusal: Option<WorkerDealRefusalType>| ShipRow {
        kind: ShipRowKindType::Hire {
            worker: Entity::PLACEHOLDER,
            fee_cr: 100,
            shift: String::new(),
            run: ShipJobType::Trade,
            hire: deal_gate(refusal.as_ref()),
            short: false,
        },
        ..row("Offer", ShipJobType::ForHire, 1)
    };
    assert!(offer(Some(WorkerDealRefusalType::NotAllied)).allies_only());
    assert!(!offer(Some(WorkerDealRefusalType::FleetFull { cap: 2 })).allies_only());
    assert!(!offer(None).allies_only());
}

/// The look of the row named `name` in the table under `job`: every word,
/// ink and paint in its subtree, in tree order, once the theme painted it.
fn painted_row(rows: &[ShipRow], job: ShipJobFilterType, name: &str) -> Vec<String> {
    use bevy::ecs::system::RunSystemOnce;
    use nova_ui::{
        prelude::TableRow,
        theme::{base::base_ui_themes, GameUiThemes, SelectedUiTheme, PHOSPHOR_THEME_ID},
        NovaUiPlugin,
    };

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, NovaUiPlugin));
    app.insert_resource(GameUiThemes(base_ui_themes()));
    app.insert_resource(SelectedUiTheme(PHOSPHOR_THEME_ID.to_string()));
    app.update();
    let shown: Vec<ShipRow> = shown_rows(rows, &filter(job), None)
        .into_iter()
        .cloned()
        .collect();
    let root = app.world_mut().spawn(Node::default()).id();
    app.world_mut()
        .run_system_once(move |mut commands: Commands| {
            commands
                .entity(root)
                .with_children(|scroll| spawn_table(scroll, &shown, None, None));
        })
        .expect("the table spawns");
    app.update();
    app.update();
    let world = app.world_mut();
    let row_name = format!("{SHIPS_ROW_PREFIX}{name}");
    let row = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .find(|(_, each)| each.as_str() == row_name)
        .map(|(entity, _)| entity)
        .unwrap_or_else(|| panic!("{name} shows under {job:?}"));
    let mut look = Vec::new();
    let mut stack = vec![row];
    while let Some(entity) = stack.pop() {
        let at = world.entity(entity);
        look.push(format!(
            "{:?} {:?} {:?} {:?} {:?}",
            at.get::<TableRow>(),
            at.get::<Text>(),
            at.get::<TextColor>(),
            at.get::<BackgroundColor>(),
            at.get::<BorderColor>(),
        ));
        if let Some(children) = at.get::<Children>() {
            stack.extend(children.iter().rev());
        }
    }
    look
}

#[test]
fn a_filter_never_changes_a_rows_content() {
    let rows = rows();
    for (name, filters) in [
        (
            "Zeta offer",
            [ShipJobFilterType::All, ShipJobFilterType::ForHire],
        ),
        (
            "Alpha offer",
            [ShipJobFilterType::All, ShipJobFilterType::ForHire],
        ),
        ("Miner", [ShipJobFilterType::All, ShipJobFilterType::Mine]),
    ] {
        let [first, second] = filters.map(|job| painted_row(&rows, job, name));
        assert_eq!(
            first, second,
            "{name} reads the same under {:?} and {:?}",
            filters[0], filters[1]
        );
    }
}

#[test]
fn a_station_ship_s_job_lists_mine_trade_patrol_idle_and_a_run_its_station_cannot_fly_is_off() {
    let jobs = job_choices(
        None,
        Some(WorkerRunType::Trade),
        Some(WorkerRunType::Patrol),
    );
    assert_eq!(
        jobs,
        [
            (ShipJobType::Mine, None),
            (ShipJobType::Trade, Some(WorkerRunType::Trade)),
            (ShipJobType::Patrol, Some(WorkerRunType::Patrol)),
            (ShipJobType::Idle, Some(WorkerRunType::Idle)),
        ]
    );
}

#[test]
fn a_miner_s_ore_list_lists_nearest_then_its_ores_by_item_name_each_in_its_own_tone() {
    let ore = |id: &str| ItemDesignId::from(id);
    let iron = MineOreType::Ore(ore("base/IronOre"));
    let ores = vec![
        (
            ore("base/WaterIce"),
            "Water ice".to_string(),
            ItemCategoryType::Raw,
            true,
        ),
        // The kept ore, its last rock gone.
        (
            ore("base/IronOre"),
            "Iron ore".to_string(),
            ItemCategoryType::Raw,
            false,
        ),
        (
            ore("base/CarbonOre"),
            "Carbon ore".to_string(),
            ItemCategoryType::Raw,
            true,
        ),
        (
            ore("base/StoneOre"),
            "Stone ore".to_string(),
            ItemCategoryType::Raw,
            true,
        ),
    ];

    let choice = ore_choice(true, ores, &iron);

    let labels: Vec<&str> = choice
        .options
        .iter()
        .map(|option| option.label.as_str())
        .collect();
    assert_eq!(
        labels,
        [
            "Nearest",
            "Carbon ore",
            "Iron ore",
            "Stone ore",
            "Water ice"
        ]
    );
    assert_eq!(choice.chosen, 2, "the kept ore stays picked with no rock");
    assert!(choice.options[0].icon.is_none() && choice.options[0].open);
    assert!(
        !choice.options[2].open,
        "no iron rock: the pick starts nothing"
    );
    let tones: Vec<UiColorType> = choice.options[1..]
        .iter()
        .map(|option| option.icon.expect("an ore shows its glyph").1)
        .collect();
    let distinct: std::collections::BTreeSet<&str> = tones.iter().map(|tone| tone.name()).collect();
    assert_eq!(
        distinct.len(),
        tones.len(),
        "each ore its own tone: {tones:?}"
    );
}

/// A press on an open Ore row other than the kept ore raises its Ore. The
/// kept ore's row is lit and an off row, out of reach, is dim with a hover;
/// a press on either raises nothing.
#[test]
fn an_ore_row_press_raises_its_ore_and_the_lit_and_off_rows_raise_nothing() {
    use nova_ui::prelude::{Selected, Tooltip};
    use nova_world_base::prelude::StationLedgerCommand;

    use super::detail::spawn_ore_list;
    use crate::icons::InterfaceIcons;

    let ore = |id: &str| ItemDesignId::from(id);
    let station = GeneratedBodyId::new(SectorCoord::new(0, 0, 0), "home", 0);
    let worker = GeneratedBodyId::new(SectorCoord::new(0, 0, 0), "home_worker", 0);
    let entry =
        |id: &str, name: &str, open: bool| (ore(id), name.to_string(), ItemCategoryType::Raw, open);
    // The kept iron lost its last rock; carbon is still in reach.
    let lost = ore_choice(
        true,
        vec![
            entry("base/CarbonOre", "Carbon ore", true),
            entry("base/IronOre", "Iron ore", false),
        ],
        &MineOreType::Ore(ore("base/IronOre")),
    );
    // Carbon is kept and in reach.
    let kept = ore_choice(
        true,
        vec![entry("base/CarbonOre", "Carbon ore", true)],
        &MineOreType::Ore(ore("base/CarbonOre")),
    );
    let mut app = App::new();
    app.add_message::<StationLedgerCommand>();
    let mut rows = |choice: &OreChoice| {
        let panel = app.world_mut().spawn(Node::default()).id();
        app.world_mut()
            .commands()
            .entity(panel)
            .with_children(|panel| {
                spawn_ore_list(panel, &station, &worker, choice, &InterfaceIcons::blank());
            });
        app.world_mut().flush();
        let world = app.world_mut();
        let mut named = world.query::<(Entity, &Name)>();
        let under_panel = |mut entity: Entity| loop {
            match world.get::<ChildOf>(entity) {
                Some(parent) if parent.parent() == panel => break true,
                Some(parent) => entity = parent.parent(),
                None => break false,
            }
        };
        named
            .iter(world)
            .filter(|(entity, name)| name.starts_with(SHIPS_ORE_PREFIX) && under_panel(*entity))
            .map(|(entity, name)| (name.to_string(), entity))
            .collect::<Vec<(String, Entity)>>()
    };
    let lost_rows = rows(&lost);
    let kept_rows = rows(&kept);
    let row = |rows: &[(String, Entity)], key: &str| {
        rows.iter()
            .find(|(name, _)| *name == format!("{SHIPS_ORE_PREFIX}{key}"))
            .map(|(_, entity)| *entity)
            .unwrap_or_else(|| panic!("no Ore row {key}"))
    };
    let iron = ore("base/IronOre").to_string();
    let carbon = ore("base/CarbonOre").to_string();
    let (lost_nearest, lost_carbon, lost_iron) = (
        row(&lost_rows, "Nearest"),
        row(&lost_rows, &carbon),
        row(&lost_rows, &iron),
    );
    let (kept_nearest, kept_carbon) = (row(&kept_rows, "Nearest"), row(&kept_rows, &carbon));
    let world = app.world();
    let lit = |entity: Entity| world.get::<Selected>(entity).is_some();
    let hover = |entity: Entity| world.get::<Tooltip>(entity).map(|tip| tip.0.clone());
    assert!(lit(lost_iron) && lit(kept_carbon), "the kept ore is lit");
    assert!(!lit(lost_nearest) && !lit(lost_carbon) && !lit(kept_nearest));
    assert_eq!(hover(lost_nearest), None);
    assert_eq!(hover(lost_iron).as_deref(), Some("No rock in reach"));
    assert_eq!(hover(kept_carbon), None, "a lit row in reach is not off");

    for entity in [
        lost_nearest,
        lost_carbon,
        lost_iron,
        kept_nearest,
        kept_carbon,
    ] {
        app.world_mut().trigger(Activate { entity });
    }

    let sent: Vec<StationLedgerCommand> = app
        .world()
        .resource::<Messages<StationLedgerCommand>>()
        .iter_current_update_messages()
        .cloned()
        .collect();
    let picked = |ore: MineOreType| StationLedgerCommand::Ore {
        station: station.clone(),
        worker: worker.clone(),
        ore,
    };
    assert_eq!(
        sent,
        [
            picked(MineOreType::Nearest),
            picked(MineOreType::Ore(ore("base/CarbonOre"))),
            picked(MineOreType::Nearest),
        ],
        "only the open rows other than the kept ore raise"
    );
}

/// The entities of [`fleet_app`].
struct FleetFixture {
    player: Entity,
    escort: Entity,
    hauler: Entity,
    depot: Entity,
}

/// The Ships pane's own view system and body, open, over the undocked
/// player ship `Player ship`; its own escort `Escort`, 1.2 km off at three
/// quarters integrity; a hired escort `Wing`, 0.1 km off, on a 120 cr shift;
/// and the unowned living station `Depot`, which refits, with its worker
/// `Hauler` docked there for hire.
fn fleet_app() -> (App, FleetFixture) {
    use bevy::{ecs::system::RunSystemOnce, state::app::StatesPlugin};
    use nova_world_base::prelude::StationLedgerCommand;

    use crate::{icons::InterfaceIcons, terminal::NovaOsCloseTransition};

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin));
    app.insert_state(PauseStates::Interface);
    app.init_resource::<NovaOsCloseTransition>();
    app.insert_resource(InterfacePaneType::Ships);
    app.insert_resource(InterfaceIcons::blank());
    app.insert_resource(nova_gameplay::test_support::test_items());
    app.init_resource::<nova_gameplay::prelude::GamePricingConsts>();
    // A docked row reads the station's Refit fitting, which needs a recipe
    // catalog; the fleet fixture builds nothing.
    app.insert_resource(nova_gameplay::prelude::GameRecipes::new([]));
    app.init_resource::<GameResearchTree>();
    app.init_resource::<PlayerResearch>();
    app.init_resource::<ShipsRuntime>();
    nova_gameplay::test_support::show_every_interface_feature(&mut app);
    app.add_message::<StationLedgerCommand>();
    app.add_systems(Update, update_ships_view);
    app.world_mut()
        .run_system_once(|mut commands: Commands| {
            commands.spawn(Node::default()).with_children(ships_body);
        })
        .expect("the body spawns");

    let at = |x: f32| GlobalTransform::from(Transform::from_xyz(x, 0.0, 0.0));
    let world = app.world_mut();
    let depot_id = GeneratedBodyId::new(SectorCoord::new(0, 0, 0), "depot", 0);
    let depot = world
        .spawn((
            SpaceshipRootMarker,
            StationMarker,
            depot_id.clone(),
            Name::new("Depot"),
            ShipCredits(1_000),
            at(0.0),
            StationBuilds(Vec::new()),
            StationAdvancement(0.0),
            Allegiance::Player,
        ))
        .id();
    let player = world
        .spawn((
            SpaceshipRootMarker,
            PlayerSpaceshipMarker,
            Name::new("Player ship"),
            ShipCredits(5_000),
            ShipDesignSections(Vec::new()),
            at(0.0),
        ))
        .id();
    let mut health = Health::new(200.0);
    health.current = 150.0;
    let escort = world
        .spawn((
            SpaceshipRootMarker,
            PlayerFleetMarker,
            OwnedShipMarker,
            Name::new("Escort"),
            health,
            at(120.0),
        ))
        .id();
    world.spawn((
        SpaceshipRootMarker,
        PlayerFleetMarker,
        Name::new("Wing"),
        HireContract::first_shift(120, 3_600.0, 0.0),
        at(10.0),
    ));
    let hauler = world
        .spawn((
            SpaceshipRootMarker,
            AISpaceshipMarker,
            GeneratedBodyId::new(SectorCoord::new(0, 0, 0), "depot_hauler", 0),
            StationAssignment {
                station: depot_id,
                run: WorkerRunType::Trade,
            },
            Name::new("Hauler"),
            ShipDesignSections(Vec::new()),
            at(0.0),
        ))
        .id();
    dock(world, hauler, depot);
    app.update();
    app.update();
    (
        app,
        FleetFixture {
            player,
            escort,
            hauler,
            depot,
        },
    )
}

/// Dock `ship` with `station` port to port.
fn dock(world: &mut World, ship: Entity, station: Entity) {
    let port = world.spawn(ChildOf(ship)).id();
    let station_port = world.spawn(ChildOf(station)).id();
    let connection = world
        .spawn(DockingConnection {
            first_ship: ship,
            first_section: port,
            second_ship: station,
            second_section: station_port,
            helm: DockedHelmType::Neutral,
            measurement_fault: false,
        })
        .id();
    world.entity_mut(ship).insert(DockedShip {
        connection,
        helm: Quat::IDENTITY,
        drives: false,
    });
}

/// The pane's block of the player view.
fn ships_export(app: &mut App) -> crate::observe::ShipsPaneView {
    crate::observe::observe_pane(app.world_mut())
        .expect("the Ships pane is shown")
        .ships
        .expect("the Ships block")
}

/// The node named `name`, if the pane drew one.
fn drawn(app: &mut App, name: &str) -> Option<Entity> {
    app.world_mut()
        .query::<(Entity, &Name)>()
        .iter(app.world())
        .find_map(|(entity, each)| (each.as_str() == name).then_some(entity))
}

/// `choice` as the node named by its button draws it: lit, off, and its
/// hover.
fn drawn_choice(app: &mut App, choice: &crate::observe::ChoiceView) -> (bool, bool, String) {
    use nova_ui::prelude::{Selected, Tooltip};

    let node =
        drawn(app, &choice.button).unwrap_or_else(|| panic!("the pane draws {}", choice.button));
    let world = app.world();
    (
        world.get::<Selected>(node).is_some(),
        world.get::<bevy::ui::InteractionDisabled>(node).is_some(),
        world
            .get::<Tooltip>(node)
            .map(|hint| hint.0.clone())
            .unwrap_or_default(),
    )
}

/// The verb `verb` as its node draws it: its gate and its hover; `None`
/// with no node or a hidden gate.
fn drawn_verb(app: &mut App, word: &'static str, name: &str) -> Option<crate::observe::VerbView> {
    use nova_ui::prelude::Tooltip;

    let node = drawn(app, name)?;
    let world = app.world();
    let gate = world
        .get::<VerbGate>(node)
        .cloned()
        .unwrap_or(VerbGate::Ready);
    let hint = world
        .get::<Tooltip>(node)
        .map(|hint| hint.0.clone())
        .unwrap_or_default();
    crate::observe::VerbView::gated(word, name.to_string(), &gate, hint)
}

/// The block names no entity of `entities`.
fn assert_no_entity(view: &crate::observe::ShipsPaneView, entities: &[Entity]) {
    let text = format!("{view:?}");
    for entity in entities {
        assert!(!text.contains(&format!("{entity:?}")), "no entity: {text}");
        assert!(
            !text.contains(&entity.to_bits().to_string()),
            "no entity: {text}"
        );
    }
}

/// The player view's Ships block is what the pane drew: each row the table
/// shows with its cells as printed and its row name, the picked escort's
/// detail with its Info, its Job segment off for want of an owned station,
/// Fleet lit, and its Order, each by its drawn name, gate and hover.
#[test]
fn the_ships_export_reads_the_drawn_rows_and_the_picked_escorts_verbs() {
    use nova_ui::prelude::Selected;

    use crate::observe::VerbStateType;

    let (mut app, fixture) = fleet_app();
    app.world_mut().resource_mut::<ShipsRuntime>().picked = Some(ShipKeyType::Ship(fixture.escort));
    app.update();

    let ships = ships_export(&mut app);
    let cells: Vec<(&str, &str, &str, &str, &str, &str, &str, bool)> = ships
        .rows
        .iter()
        .map(|row| {
            (
                row.ship.as_str(),
                row.station.as_str(),
                row.job,
                row.state,
                row.place.as_str(),
                row.integrity.as_str(),
                row.fee.as_str(),
                row.picked,
            )
        })
        .collect();
    assert_eq!(
        cells,
        [
            (
                "Escort",
                "Fleet",
                "Fleet",
                "Following",
                "You 1.2 km",
                "75%",
                "-",
                true
            ),
            (
                "Player ship",
                "None",
                "None",
                "PLAYER",
                "-",
                "-",
                "-",
                false
            ),
            (
                "Wing",
                "Fleet",
                "Fleet",
                "Following",
                "You 0.1 km",
                "-",
                "120 cr",
                false
            ),
        ],
        "the player's ships by name; the undocked player sees no offer"
    );
    assert_eq!(ships.rows[2].tags, ["Hired"]);
    for row in &ships.rows {
        let node = drawn(&mut app, &row.row).unwrap_or_else(|| panic!("{} is drawn", row.row));
        assert_eq!(
            app.world().get::<Selected>(node).is_some(),
            row.picked,
            "{} lit as drawn",
            row.row
        );
    }
    let jobs: Vec<&str> = ships
        .job
        .options
        .iter()
        .map(|option| option.label.as_str())
        .collect();
    assert_eq!(jobs, ["All", "Mine", "Trade", "Patrol", "Idle", "Fleet"]);
    assert_eq!(ships.job.select, SHIPS_JOB_FILTER);
    assert!(ships.job.options[0].selected);

    let detail = ships.detail.clone().expect("the escort is picked");
    assert_eq!(
        (detail.name.as_str(), detail.rename.as_deref(), detail.hired),
        ("Escort", Some(crate::rename::HULL_RENAME), false)
    );
    drawn(&mut app, crate::rename::HULL_RENAME).expect("the title's pen is drawn");
    assert_eq!(
        Some(detail.info.clone()),
        drawn_verb(&mut app, "Info", SHIPS_INFO)
    );
    assert_eq!(detail.info.state, VerbStateType::Ready);
    assert_eq!(detail.switch, drawn_verb(&mut app, "Switch", SHIPS_SWITCH));
    let jobs: Vec<(&str, bool, VerbStateType, &str)> = detail
        .jobs
        .iter()
        .map(|job| {
            (
                job.label.as_str(),
                job.selected,
                job.state,
                job.hint.as_str(),
            )
        })
        .collect();
    let off = (false, VerbStateType::Disabled, NEEDS_STATION);
    assert_eq!(
        jobs,
        [
            ("Mine", off.0, off.1, off.2),
            ("Trade", off.0, off.1, off.2),
            ("Patrol", off.0, off.1, off.2),
            ("Idle", off.0, off.1, off.2),
            ("Fleet", true, VerbStateType::Ready, ""),
        ]
    );
    for choice in detail.jobs.iter().chain(&detail.order) {
        assert_eq!(
            drawn_choice(&mut app, choice),
            (
                choice.selected,
                choice.state == VerbStateType::Disabled,
                choice.hint.clone()
            ),
            "{} as drawn",
            choice.button
        );
    }
    let order: Vec<(&str, bool)> = detail
        .order
        .iter()
        .map(|option| (option.button.as_str(), option.selected))
        .collect();
    assert_eq!(
        order,
        [("ShipsOrder-Follow", true), ("ShipsOrder-Hold", false)]
    );
    assert_eq!((&detail.dismiss, &detail.hire), (&None, &None));
    assert_eq!(drawn(&mut app, SHIPS_DISMISS), None);
    assert_no_entity(&ships, &[fixture.player, fixture.escort]);
}

/// The Credits block shows on an own ship docked to the player's, reads as
/// drawn, keeps its amount under a rebuild, and In raises the amount; a ship
/// flying apart has none.
#[test]
fn the_credits_block_shows_only_on_an_own_ship_at_hand_and_in_raises_its_amount() {
    use bevy::{ecs::system::RunSystemOnce, ui_widgets::Activate};
    use nova_ui::prelude::Amount;

    use crate::{credits::sync_credits, deals::ShipCreditsCommand, observe::VerbStateType};

    let (mut app, fixture) = fleet_app();
    app.add_message::<ShipCreditsCommand>();
    let FleetFixture { player, escort, .. } = fixture;
    app.world_mut().resource_mut::<ShipsRuntime>().picked = Some(ShipKeyType::Ship(escort));
    app.world_mut().entity_mut(escort).insert(ShipCredits(700));
    app.update();
    let credits = |app: &mut App| ships_export(app).detail.expect("the escort").credits;
    assert_eq!(credits(&mut app), None, "the escort flies apart");
    assert_eq!(drawn(&mut app, SHIPS_CREDITS_IN), None);

    dock(app.world_mut(), escort, player);
    let docked = app.world().get::<DockedShip>(escort).unwrap().clone();
    app.world_mut().entity_mut(player).insert(docked);
    app.world_mut().resource_mut::<ShipsRuntime>().amount = 1_000;
    app.update();
    app.world_mut().run_system_once(sync_credits).unwrap();
    let block = credits(&mut app).expect("docked, the block shows");
    assert_eq!(
        (block.balance.as_str(), block.short, block.amount),
        ("700 cr", true, 1_000)
    );
    let states: Vec<_> = block.verbs.iter().map(|verb| verb.state).collect();
    assert_eq!(states, [VerbStateType::Ready, VerbStateType::Disabled]);
    for (verb, name) in block
        .verbs
        .iter()
        .zip([SHIPS_CREDITS_IN, SHIPS_CREDITS_OUT])
    {
        assert_eq!(Some(verb.clone()), drawn_verb(&mut app, verb.verb, name));
    }
    let mut rows = app
        .world_mut()
        .query_filtered::<&Amount, With<crate::credits::CreditsRow>>();
    let row = *rows.single(app.world()).expect("one Credits row");
    assert_eq!((row.value, row.max), (1_000, 5_000), "Max is the larger");

    let inward = drawn(&mut app, SHIPS_CREDITS_IN).expect("In is drawn");
    app.world_mut().trigger(Activate { entity: inward });
    let sent: Vec<_> = app
        .world()
        .resource::<Messages<ShipCreditsCommand>>()
        .iter_current_update_messages()
        .cloned()
        .collect();
    assert_eq!(
        sent,
        [ShipCreditsCommand {
            ship: escort,
            credits_cr: 1_000
        }]
    );
}

/// A worker for hire is no row while the player is not docked at its
/// station; docked there, the table lists it muted at the end, For hire
/// joins the Job select, and its Hire reads as drawn, with no hull id.
#[test]
fn a_run_without_refit_still_lists_the_workers_for_hire() {
    use InterfaceFeatureType::{Map, Ships};
    let (mut app, fixture) = fleet_app();
    app.insert_resource(InterfaceFeatures::from_list(&[Map, Ships]));
    dock(app.world_mut(), fixture.player, fixture.depot);
    app.update();
    assert!(ships_export(&mut app).rows.iter().any(|row| row.offer));
}

#[test]
fn a_hire_offer_appears_only_while_docked_at_its_station() {
    let (mut app, fixture) = fleet_app();
    let away = ships_export(&mut app);
    assert!(
        away.rows
            .iter()
            .all(|row| !row.offer && row.ship != "Hauler"),
        "undocked, no offer shows: {:?}",
        away.rows
    );
    assert!(away
        .job
        .options
        .iter()
        .all(|option| option.label != "For hire"));
    assert!(!format!("{away:?}").contains("Hauler"));

    dock(app.world_mut(), fixture.player, fixture.depot);
    app.update();
    let docked = ships_export(&mut app);
    let offer = docked.rows.last().expect("rows show");
    assert_eq!(
        (
            offer.ship.as_str(),
            offer.station.as_str(),
            offer.job,
            offer.offer
        ),
        ("Hauler", "Depot", "For hire", true)
    );
    drawn(&mut app, &offer.row).expect("the offer row is drawn");
    assert!(docked
        .job
        .options
        .iter()
        .any(|option| option.label == "For hire"));

    app.world_mut().resource_mut::<ShipsRuntime>().picked = Some(ShipKeyType::Ship(fixture.hauler));
    app.update();
    let picked = ships_export(&mut app);
    let detail = picked.detail.clone().expect("the offer is picked");
    assert_eq!(
        (detail.name.as_str(), detail.rename.as_deref()),
        ("Hauler", None)
    );
    let hire = detail.hire.clone().expect("an offer has Hire");
    assert_eq!((hire.shift.as_str(), hire.asking), ("1 h shift", false));
    assert_eq!(hire.hire, drawn_verb(&mut app, "Hire", SHIPS_HIRE));
    assert!(hire.hire.is_some(), "Hire is drawn");
    assert!(detail.jobs.is_empty() && detail.order.is_empty());
    assert_no_entity(&picked, &[fixture.hauler, fixture.player, fixture.depot]);
}
