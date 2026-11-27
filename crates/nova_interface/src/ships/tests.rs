//! The Ships table's filter, order and pick, and the figures its cells write.

use bevy::prelude::*;
use nova_events::prelude::{GeneratedBodyId, SectorCoord};
use nova_ship::prelude::WorkerDealRefusalType;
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
        place: String::new(),
        range: String::new(),
        from_you: String::new(),
        cargo_g: 0,
        capacity_g: 0,
        condition: None,
        fee: None,
        repeat: None,
        kind: ShipRowKindType::Parked {
            hull: None,
            switch: VerbGate::Hidden,
        },
    }
}

/// The player's ships and two offers, out of name order.
fn rows() -> Vec<ShipRow> {
    vec![
        row("Zeta offer", ShipJobType::ForHire, 1),
        row("Miner", ShipJobType::Mine, 2),
        row("Alpha offer", ShipJobType::ForSale, 3),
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
            hull_cr: 1_000,
            shift: String::new(),
            run: ShipJobType::Trade,
            hire: deal_gate(refusal.as_ref()),
            buy: deal_gate(refusal.as_ref()),
            short: (false, false),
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
