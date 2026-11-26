//! The Stations list read off a world: the docked station and the owned
//! ones, never another station the chart holds.

use bevy::prelude::*;
use nova_events::prelude::{GeneratedBodyId, SectorCoord};
use nova_gameplay::test_support::test_items;
use nova_ship::prelude::*;
use nova_world_base::prelude::{StationLedger, StationLedgers};

use super::*;

/// What the read system saw on the last update.
#[derive(Resource, Default)]
struct Seen {
    rows: Vec<StationRowView>,
}

/// Read the list as the pane does.
fn read_stations(reads: StationsReads, mut seen: ResMut<Seen>) {
    seen.rows = reads.rows();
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

/// The player docked at DOCK, owning HOME, with a chart that also found
/// ZULU, live 1.5 km out, and ALPHA, seen docked and not live.
fn stations_app() -> App {
    let mut app = App::new();
    let items = test_items();
    app.insert_resource(items.clone());
    app.init_resource::<Seen>();
    app.add_systems(Update, read_stations);
    let mut ledgers = StationLedgers::default();
    ledgers.open(body("home"), StationLedger::open(0.0, Default::default()));
    app.insert_resource(ledgers);
    let mut chart = Chart::default();
    chart.find_station(&body("zulu"), false, false, Some(civilization()), 10.0);
    chart.find_station(&body("dock"), false, false, Some(civilization()), 20.0);
    chart.find_station(&body("alpha"), false, false, Some(civilization()), 30.0);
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
        ShipInventory::new(&items, 1_000_000, []),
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

#[test]
fn the_list_holds_only_the_docked_and_the_owned_stations() {
    let mut app = stations_app();
    app.update();
    let listed: Vec<(String, StationPickType)> = app
        .world()
        .resource::<Seen>()
        .rows
        .iter()
        .map(|row| (row.name.clone(), row.pick.clone()))
        .collect();
    assert_eq!(
        listed,
        vec![
            ("DOCK".to_string(), StationPickType::Docked),
            ("HOME".to_string(), StationPickType::Owned(body("home"))),
        ],
        "ZULU and ALPHA are charted but neither docked at nor owned"
    );
}
