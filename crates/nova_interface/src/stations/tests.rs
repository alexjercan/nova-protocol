//! The Stations list and detail read off a world: the Known switch and a
//! Known station's Prices seen.

use std::collections::BTreeMap;

use bevy::prelude::*;
use nova_events::prelude::{GeneratedBodyId, SectorCoord};
use nova_gameplay::test_support::test_items;
use nova_ship::prelude::*;
use nova_world_base::prelude::{standing, StationLedger, StationLedgers};

use super::*;

/// What the read system saw on the last update.
#[derive(Resource, Default)]
struct Seen {
    rows: Vec<StationRowView>,
    detail: Option<DetailView>,
}

/// Read the list and the picked row's detail as the pane does.
fn read_stations(runtime: Res<StationsRuntime>, reads: StationsReads, mut seen: ResMut<Seen>) {
    seen.rows = reads.rows(runtime.known);
    seen.detail = Some(reads.detail(runtime.picked.as_ref(), &[], false));
}

/// A price table that doubles the price of a starved item and leaves every
/// other factor at one.
fn starved_table() -> PriceTable {
    PriceTable {
        clamp: PriceClamp {
            min: 0.25,
            max: 3.0,
        },
        scarcity: ScarcityRule {
            starved: PriceFactor { ask: 2.0, bid: 2.0 },
            glut: PriceFactor::ONE,
            glut_share: 3.0,
            unkept: PriceFactor::ONE,
        },
        restock: RestockRule {
            recovery_seconds: 1_200.0,
        },
        jobs: JobOfferRule {
            offer_seconds: 1_200.0,
            escort_offer_seconds: 3_600.0,
        },
        stations: StationEconomyRule {
            fee_share_per_run: 0.02,
            patrol_shift_seconds: 3_600.0,
            settle_step_seconds: 60.0,
            mine_seconds: 600.0,
            unload_seconds: 60.0,
            worker_cruise_mps: 100.0,
            unkept_target: 1_000_000,
        },
        clusters: Vec::new(),
        roles: Vec::new(),
    }
}

fn body(name: &str) -> GeneratedBodyId {
    GeneratedBodyId::new(SectorCoord::new(1, 0, 0), name, 0)
}

fn civilization() -> CivilizationId {
    CivilizationId {
        world_seed: 1,
        node: [0, 0, 0],
    }
}

fn iron() -> ItemDesignId {
    ItemDesignId::from(ItemRoleType::IronOre)
}

/// ZULU's market: it keeps two iron ore.
fn zulu_market() -> TraderMarket {
    TraderMarket {
        profile: None,
        cluster: ClusterType::RockOnly,
        civilization: civilization(),
        role_preference: [1.0; 4],
        target: [(iron(), 2)].into_iter().collect::<BTreeMap<_, _>>(),
    }
}

fn summary(name: &str, stock: Vec<(ItemDesignId, u32)>) -> StationSummary {
    StationSummary {
        name: name.to_string(),
        services: vec![StationServiceType::Trade],
        stock,
        stored: Vec::new(),
    }
}

/// The player docked at DOCK, owning HOME, with a chart that found ZULU
/// (live, 1.5 km out, seen holding one iron ore and holding forty now),
/// DOCK, ALPHA (seen docked, not live) and HOME, in that order.
fn stations_app() -> App {
    let mut app = App::new();
    let items = test_items();
    app.insert_resource(items.clone());
    app.insert_resource(GamePriceTable(starved_table()));
    app.init_resource::<StationsRuntime>();
    app.init_resource::<Seen>();
    app.init_resource::<CivilizationStances>();
    app.add_systems(Update, read_stations);
    let mut ledgers = StationLedgers::default();
    ledgers.open(body("home"), StationLedger::open(0.0, Default::default()));
    app.insert_resource(ledgers);
    let mut chart = Chart::default();
    chart.record_station(
        &body("zulu"),
        false,
        false,
        Some(civilization()),
        summary("ZULU", vec![(iron(), 1)]),
        10.0,
    );
    chart.find_station(&body("dock"), false, false, Some(civilization()), 20.0);
    chart.record_station(
        &body("alpha"),
        false,
        false,
        Some(civilization()),
        summary("ALPHA", vec![(iron(), 3)]),
        30.0,
    );
    chart.find_station(&body("home"), false, true, Some(civilization()), 40.0);
    app.insert_resource(chart);

    let world = app.world_mut();
    let player = world
        .spawn((
            SpaceshipRootMarker,
            PlayerSpaceshipMarker,
            ShipCredits(1_000),
            GlobalTransform::default(),
        ))
        .id();
    let dock = world
        .spawn((
            StationMarker,
            body("dock"),
            Name::new("DOCK"),
            ShipInventory::new(&items, 100_000, []),
            GlobalTransform::default(),
        ))
        .id();
    world.spawn((
        StationMarker,
        OwnedStationMarker,
        body("home"),
        Name::new("HOME"),
        ShipCredits(500),
        ShipInventory::new(&items, 100_000, []),
        GlobalTransform::from_translation(Vec3::new(400.0, 0.0, 0.0)),
    ));
    world.spawn((
        StationMarker,
        body("zulu"),
        Name::new("ZULU"),
        zulu_market(),
        ShipInventory::new(&items, 1_000_000, [(iron(), 40)]),
        // 150 engine units: 1.5 km.
        GlobalTransform::from_translation(Vec3::new(150.0, 0.0, 0.0)),
    ));
    let connection = world
        .spawn(DockingConnection {
            first_ship: player,
            first_section: Entity::PLACEHOLDER,
            second_ship: dock,
            second_section: Entity::PLACEHOLDER,
            helm: DockedHelmType::Neutral,
            measurement_fault: false,
        })
        .id();
    world.entity_mut(player).insert(DockedShip {
        connection,
        helm: Quat::IDENTITY,
        drives: false,
    });
    app
}

fn listed(app: &App) -> Vec<(String, StationPickType)> {
    app.world()
        .resource::<Seen>()
        .rows
        .iter()
        .map(|row| (row.name.clone(), row.pick.clone()))
        .collect()
}

#[test]
fn known_off_lists_only_the_docked_and_the_owned_stations() {
    let mut app = stations_app();
    app.update();
    assert_eq!(
        listed(&app),
        vec![
            ("DOCK".to_string(), StationPickType::Docked),
            ("HOME".to_string(), StationPickType::Owned(body("home"))),
        ]
    );
}

#[test]
fn known_on_adds_every_other_chart_station_once_by_name_after_the_docked_and_owned() {
    let mut app = stations_app();
    app.world_mut().resource_mut::<StationsRuntime>().known = true;
    app.update();
    assert_eq!(
        listed(&app),
        vec![
            ("DOCK".to_string(), StationPickType::Docked),
            ("HOME".to_string(), StationPickType::Owned(body("home"))),
            ("ALPHA".to_string(), StationPickType::Known(body("alpha"))),
            ("ZULU".to_string(), StationPickType::Known(body("zulu"))),
        ]
    );
    let stance = standing(&CivilizationStances::default(), &civilization(), 0.0).table;
    let (word, tone) = stance_tag(stance);
    let rows = &app.world().resource::<Seen>().rows;
    let zulu = rows.last().expect("ZULU is listed");
    assert_eq!(
        zulu.line,
        vec![
            vec![(civilization().name(), UiColorType::TextSecondary)],
            vec![(word.to_string(), tone)],
            vec![("1.5 km".to_string(), UiColorType::TextBody)],
        ],
        "a live Known row reads its civilization, its standing and its range"
    );
}

#[test]
fn a_picked_known_station_shows_its_prices_at_the_stock_seen_on_the_last_dock() {
    let mut app = stations_app();
    {
        let mut runtime = app.world_mut().resource_mut::<StationsRuntime>();
        runtime.known = true;
        runtime.picked = Some(StationPickType::Known(body("zulu")));
    }
    app.update();
    let Some(DetailView::Known(view)) = app.world().resource::<Seen>().detail.clone() else {
        panic!("a Known pick shows the Known detail");
    };
    let items = test_items();
    let design = items.design(&iron());
    let table = starved_table();
    let at_seen = price(&table, design, &zulu_market(), 1).price;
    assert_ne!(
        at_seen,
        price(&table, design, &zulu_market(), 40).price,
        "the fixture's live stock prices apart from the stock seen"
    );
    assert_eq!(
        view.prices,
        vec![PriceSeenRow {
            name: design.name.clone(),
            category: design.category,
            seen: 1,
            price: Some(at_seen),
        }]
    );
    assert_eq!(view.services.as_deref(), Some("Trade"));
    assert_eq!(view.range, "1.5 km");
    assert_eq!(view.sector, "Sector 1, 0, 0");
}
