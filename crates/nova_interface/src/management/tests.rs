//! The Management pane's buy results, the one cue a result or a refusal
//! plays, with no pane body spawned; and the list and detail it builds.

use core::time::Duration;

use bevy::{asset::AssetPlugin, prelude::*, time::TimeUpdateStrategy};
use nova_events::prelude::{EntityId, GeneratedBodyId, SectorCoord};
use nova_gameplay::{prelude::*, test_support::test_items};
use nova_ship::prelude::*;
use nova_sound::prelude::*;

use super::*;
use crate::{
    pane::InterfacePaneType,
    pointer_rig::{hear_ui_cues, take_cues},
};

/// The buy handler and the cue player on a manual real clock, with the UI
/// sound bank captured and no UI tree: the cue must not need the slot.
fn station_app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()));
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
        0.5,
    )));
    app.insert_resource(test_items());
    app.init_resource::<ManagementRuntime>();
    app.add_message::<StationBuyCommand>();
    app.add_systems(
        Update,
        (apply_station_buy_commands, play_management_cue).chain(),
    );
    hear_ui_cues(&mut app);
    // The first frame advances the clock by nothing.
    app.update();
    app
}

/// A player ship with 100 cr docked at a generated station named STATION of
/// `side`, holding 50 cr and nothing else: it is worth 100 cr at the
/// ownership factor.
fn dock_at_station(world: &mut World, side: Allegiance) -> Entity {
    let items = test_items();
    let player = world
        .spawn((
            SpaceshipRootMarker,
            PlayerSpaceshipMarker,
            ShipCredits(100),
            ShipInventoryReports::default(),
        ))
        .id();
    let station = world
        .spawn((
            StationMarker,
            Name::new("STATION"),
            ShipInventory::new(&items, 1_000, Vec::<(ItemDesignId, u32)>::new()),
            ShipCredits(50),
            ShipInventoryReports::default(),
            side,
            GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_0_0_0_station", 0),
            EntityId("cluster_0_0_0_station".to_string()),
        ))
        .id();
    let connection = world
        .spawn(DockingConnection {
            first_ship: player,
            first_section: Entity::PLACEHOLDER,
            second_ship: station,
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
    player
}

/// A refused buy buzzes once; the frames after it stay silent. A refusal
/// raised before the sound bank lands waits for it and buzzes once then, not
/// never.
#[test]
fn a_refused_station_buy_buzzes_once() {
    let mut app = station_app();
    let player = dock_at_station(app.world_mut(), Allegiance::Neutral);

    app.world_mut().write_message(StationBuyCommand);
    app.update();
    assert_eq!(
        app.world().get::<ShipCredits>(player),
        Some(&ShipCredits(100)),
        "a refusal spends nothing"
    );
    assert_eq!(take_cues(&mut app), [UiSfx::EditorDeny]);
    app.update();
    assert!(take_cues(&mut app).is_empty(), "the cue plays once");

    let bank = app
        .world_mut()
        .remove_resource::<SoundBank<UiSfx>>()
        .expect("the rig loaded the UI bank");
    app.world_mut().write_message(StationBuyCommand);
    app.update();
    assert!(
        take_cues(&mut app).is_empty(),
        "no bank: nothing plays, the cue waits"
    );
    app.insert_resource(bank);
    app.update();
    assert_eq!(take_cues(&mut app), [UiSfx::EditorDeny]);
    app.update();
    assert!(take_cues(&mut app).is_empty(), "the waited cue plays once");
}

/// A buy that goes through pays the price and clicks once; the frame after
/// is silent.
#[test]
fn a_station_buy_pays_and_clicks_once() {
    let mut app = station_app();
    let player = dock_at_station(app.world_mut(), Allegiance::Player);

    app.world_mut().write_message(StationBuyCommand);
    app.update();
    assert_eq!(
        app.world().get::<ShipCredits>(player),
        Some(&ShipCredits(0))
    );
    assert_eq!(take_cues(&mut app), [UiSfx::MenuSelect]);
    app.update();
    assert!(take_cues(&mut app).is_empty(), "the cue plays once");
}

/// Every text under the entity named `name`, depth first.
fn texts_under(world: &mut World, name: &str) -> Vec<String> {
    let root = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .find(|(_, n)| n.as_str() == name)
        .map(|(entity, _)| entity)
        .unwrap_or_else(|| panic!("a node named {name}"));
    let mut texts = Vec::new();
    let mut stack = vec![root];
    while let Some(entity) = stack.pop() {
        if let Some(text) = world.get::<Text>(entity) {
            texts.push(text.0.clone());
        }
        if let Some(children) = world.get::<Children>(entity) {
            stack.extend(children.iter());
        }
    }
    texts
}

/// The first press on Buy station arms it and spends nothing: the button
/// reads Confirm and a line asks `Buy station?`. The second press buys.
#[test]
fn buying_a_station_needs_a_second_press() {
    use bevy::ui_widgets::Activate;

    let mut app = station_app();
    app.insert_resource(crate::icons::InterfaceIcons::blank());
    app.add_systems(
        Update,
        update_station_sale_block.before(apply_station_buy_commands),
    );
    app.world_mut()
        .commands()
        .spawn(Node::default())
        .with_children(spawn_station_sale_block);
    app.world_mut().flush();
    let player = dock_at_station(app.world_mut(), Allegiance::Player);
    app.update();
    app.update();

    let press = |app: &mut App| {
        let button = app
            .world_mut()
            .query::<(Entity, &Name)>()
            .iter(app.world())
            .find(|(_, name)| name.as_str() == STATION_BUY_BUTTON)
            .map(|(entity, _)| entity)
            .expect("the Buy button");
        app.world_mut().trigger(Activate { entity: button });
        app.update();
        app.update();
    };

    press(&mut app);
    assert_eq!(
        app.world().get::<ShipCredits>(player),
        Some(&ShipCredits(100)),
        "the first press spends nothing"
    );
    let texts = texts_under(app.world_mut(), STATION_BUY_BUTTON);
    assert!(texts.iter().any(|text| text == "Confirm"), "{texts:?}");
    let asked = app
        .world_mut()
        .query::<&Text>()
        .iter(app.world())
        .any(|text| text.0 == "Buy station?");
    assert!(asked, "the line asks to confirm the buy");

    press(&mut app);
    assert_eq!(
        app.world().get::<ShipCredits>(player),
        Some(&ShipCredits(0)),
        "the second press buys"
    );
}

/// Offer cards fill their grid row evenly: at 1000 px three 280 px cards fit,
/// so each takes a third of the width less the gaps, and every verb on a
/// card's foot is one control high.
#[test]
fn offer_cards_share_the_width_evenly_with_control_high_verbs() {
    use nova_ui::prelude::{metrics, ButtonSpec, ThemedButton};

    use crate::pointer_rig::{pane_pointer_rig, settle};

    let mut rig = pane_pointer_rig();
    rig.app.add_plugins(nova_ui::NovaUiPlugin);
    let icons = crate::icons::InterfaceIcons::blank();
    let content = rig.content_root;
    let width = 1000.0;
    rig.app
        .world_mut()
        .commands()
        .entity(content)
        .with_children(|content| {
            content
                .spawn(Node {
                    width: px(width),
                    ..offer_rows()
                })
                .with_children(|grid| {
                    for (index, price) in [Some((120, false)), Some((90_000, true)), None]
                        .into_iter()
                        .enumerate()
                    {
                        grid.spawn((Name::new(format!("Card-{index}")), offer_cell()))
                            .with_children(|cell| {
                                cell.spawn(text("A hull", TextRole::Value));
                                spawn_card_foot(cell, &icons, price, |verbs| {
                                    verbs.spawn(nova_ui::prelude::button(ButtonSpec::control(
                                        "Info",
                                    )));
                                    verbs.spawn(nova_ui::prelude::button(ButtonSpec::control(
                                        "Buy",
                                    )));
                                });
                            });
                    }
                });
        });
    settle(&mut rig.app);
    settle(&mut rig.app);

    let world = rig.app.world_mut();
    let widths: Vec<f32> = (0..3)
        .map(|index| {
            let name = format!("Card-{index}");
            world
                .query::<(&Name, &ComputedNode)>()
                .iter(world)
                .find(|(each, _)| each.as_str() == name)
                .map(|(_, node)| node.size().x)
                .unwrap_or_else(|| panic!("a laid-out {name}"))
        })
        .collect();
    let even = (width - 2.0 * metrics::GAP_L) / 3.0;
    for card in &widths {
        assert!(
            (card - even).abs() < 1.0,
            "every card takes an even share {even}: {widths:?}"
        );
    }
    let heights: Vec<f32> = world
        .query_filtered::<&ComputedNode, With<ThemedButton>>()
        .iter(world)
        .map(|node| node.size().y)
        .collect();
    assert_eq!(heights.len(), 6, "two verbs per card: {heights:?}");
    for height in &heights {
        assert!(
            (height - metrics::CONTROL_H).abs() < 0.5,
            "a card verb is one control high: {heights:?}"
        );
    }
}

/// The deal handler reads each worker's balance for the offer and pays
/// from the player's and the station's: its parameters must not conflict,
/// or Bevy refuses the system when the app first runs it.
#[test]
fn the_worker_deal_handler_reads_the_offer_and_pays_without_a_conflict() {
    let mut world = World::new();
    let mut system = IntoSystem::into_system(escorts::apply_station_worker_deal_commands);
    system.initialize(&mut world);
}

/// A row lights its ring outside its box, and the first row stands on the
/// list's top edge: the list's clip cut the ring's top line.
#[test]
fn the_first_list_row_keeps_its_whole_ring() {
    use bevy::{
        ui::{Pressed, UiGlobalTransform},
        ui_widgets::Button,
    };
    use nova_ui::prelude::tool_list_row;

    use crate::pointer_rig::{pane_pointer_rig, settle};

    let mut rig = pane_pointer_rig();
    rig.app.add_plugins(nova_ui::NovaUiPlugin);
    let content = rig.content_root;
    rig.app
        .world_mut()
        .commands()
        .entity(content)
        .with_children(|content| {
            content
                .spawn(Node {
                    width: percent(100),
                    height: percent(100),
                    ..default()
                })
                .with_children(|split| spawn_management_split(split, |_| {}));
        });
    settle(&mut rig.app);
    let world = rig.app.world_mut();
    let list = world
        .query_filtered::<Entity, With<ManagementList>>()
        .single(world)
        .expect("one list");
    let row = world
        .spawn((tool_list_row(), Button, Hovered::default(), Pressed))
        .id();
    world.entity_mut(list).add_child(row);
    settle(&mut rig.app);

    let world = rig.app.world();
    let top = |entity: Entity, local: Rect| {
        world
            .get::<UiGlobalTransform>(entity)
            .unwrap()
            .translation
            .y
            + local.min.y
    };
    let computed = world.get::<ComputedNode>(row).unwrap();
    let ring = top(
        row,
        Rect::from_center_size(Vec2::ZERO, computed.outlined_node_size()),
    );
    assert!(
        ring < top(row, computed.border_box()),
        "the pressed row lights a ring outside its box"
    );
    let node = world.get::<Node>(list).unwrap();
    let clip = top(
        list,
        world
            .get::<ComputedNode>(list)
            .unwrap()
            .resolve_clip_rect(node.overflow, node.overflow_clip_margin),
    );
    assert!(
        clip <= ring,
        "the list clip starts at {clip}, below the ring top at {ring}"
    );
}

/// The Management list and detail over [`station_app`]: the pane open on
/// Management, a body spawned, and every ledger command the pane raises
/// kept in [`Raised`].
fn management_app() -> App {
    use nova_gameplay::prelude::{
        JobOfferRule, PriceClamp, PriceFactor, PriceTable, RestockRule, ScarcityRule,
    };
    use nova_world_base::prelude::{StationLedgerCommand, StationLedgers};

    let mut app = station_app();
    app.add_plugins(bevy::state::app::StatesPlugin);
    app.insert_state(PauseStates::Interface);
    app.insert_resource(InterfacePaneType::Management);
    app.init_resource::<crate::terminal::NovaOsCloseTransition>();
    app.insert_resource(crate::icons::InterfaceIcons::blank());
    app.init_resource::<StationLedgers>();
    app.insert_resource(GamePriceTable(PriceTable {
        clamp: PriceClamp {
            min: 0.25,
            max: 3.0,
        },
        scarcity: ScarcityRule {
            starved: PriceFactor::ONE,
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
            unkept_target: 1_000,
        },
        clusters: Vec::new(),
        roles: Vec::new(),
    }));
    app.add_message::<StationLedgerCommand>();
    app.add_message::<nova_world_base::prelude::FleetOrderCommand>();
    app.add_message::<HireContractCommand>();
    app.init_resource::<Raised>();
    app.add_systems(
        Update,
        (
            update_management_view.after(apply_station_buy_commands),
            keep_raised.after(update_management_view),
        ),
    );
    app.world_mut()
        .commands()
        .spawn(Node::default())
        .with_children(management_body);
    app.world_mut().flush();
    app
}

/// Every ledger command raised so far.
#[derive(Resource, Default)]
struct Raised(Vec<nova_world_base::prelude::StationLedgerCommand>);

fn keep_raised(
    mut commands: MessageReader<nova_world_base::prelude::StationLedgerCommand>,
    mut raised: ResMut<Raised>,
) {
    raised.0.extend(commands.read().cloned());
}

/// The entity named `name`.
fn named(world: &mut World, name: &str) -> Option<Entity> {
    world
        .query::<(Entity, &Name)>()
        .iter(world)
        .find(|(_, n)| n.as_str() == name)
        .map(|(entity, _)| entity)
}

/// Activate the entity named `name` and run two frames.
fn press(app: &mut App, name: &str) {
    let entity = named(app.world_mut(), name).unwrap_or_else(|| panic!("a node named {name}"));
    app.world_mut()
        .trigger(bevy::ui_widgets::Activate { entity });
    app.update();
    app.update();
}

/// Docked at a station the player does not own, the list pins it first
/// with DOCKED, then the owned station with its ships at work over its
/// ships; the fleet escort is not listed. The docked row's detail is its
/// name and Trade with the docked blocks shown; an owned station's detail
/// keeps its books with the docked blocks hidden, hides Trade away from it,
/// and settles them on read; In moves the picked step; a Stock row raises
/// its keep target. Buying the docked station turns the same row into the
/// owned station's detail in place.
#[test]
fn the_list_pins_the_docked_station_and_a_bought_one_turns_owned_in_place() {
    use std::collections::BTreeMap;

    use nova_world_base::prelude::{StationLedger, StationLedgerCommand, StationLedgers};

    let mut app = management_app();
    let items = test_items();
    let player = dock_at_station(app.world_mut(), Allegiance::Player);
    let yard = GeneratedBodyId::new(SectorCoord::new(2, 0, 0), "cluster_2_0_0_station", 0);
    let miner = GeneratedBodyId::new(SectorCoord::new(2, 0, 0), "station_worker", 3);
    let site = GeneratedBodyId::new(SectorCoord::new(2, 0, 0), "rock", 1);
    let iron = ItemDesignId::from(ItemRoleType::IronOre.id());
    app.world_mut().spawn((
        StationMarker,
        OwnedStationMarker,
        Name::new("Kestrel Yard"),
        yard.clone(),
        ShipCredits(5_000),
        ShipInventory::new(&items, 1_000_000, [(iron.clone(), 40)]),
    ));
    app.world_mut().spawn((
        SpaceshipRootMarker,
        Name::new("Mule-3"),
        miner.clone(),
        StationAssignment {
            station: yard.clone(),
            run: WorkerRunType::Mine { site },
        },
    ));
    app.world_mut().spawn((
        PlayerFleetMarker,
        OwnedShipMarker,
        Name::new("Lark"),
        AIFollow {
            leader: player,
            side: FLEET_SIDES[0],
        },
        ShipDesignSections(Vec::new()),
    ));
    {
        let mut ledgers = app.world_mut().resource_mut::<StationLedgers>();
        ledgers.open(
            yard.clone(),
            StationLedger::open(0.0, BTreeMap::from([(iron.clone(), 30)])),
        );
        ledgers.enlist(&yard, miner.clone());
    }
    app.update();
    app.update();

    let row = |app: &mut App, index: usize| {
        texts_under(app.world_mut(), &format!("{MANAGEMENT_ROW_PREFIX}{index}"))
    };
    let shown = |app: &mut App, name: &str| named(app.world_mut(), name).is_some();
    let docked_blocks = |app: &mut App| {
        let world = app.world_mut();
        world
            .query_filtered::<&Node, With<ManagementDockedBlocks>>()
            .single(world)
            .expect("one docked container")
            .display
    };
    let row0 = row(&mut app, 0);
    assert!(row0.contains(&"STATION".to_string()), "{row0:?}");
    assert!(row0.contains(&"DOCKED".to_string()), "{row0:?}");
    let row1 = row(&mut app, 1);
    for word in ["Kestrel Yard", "0/1", "ships", "40%", "hold"] {
        assert!(row1.contains(&word.to_string()), "{word} in {row1:?}");
    }
    assert!(
        !shown(&mut app, &format!("{MANAGEMENT_ROW_PREFIX}2")),
        "the list holds stations only"
    );
    assert!(shown(&mut app, MANAGEMENT_TRADE));
    assert!(!shown(&mut app, MANAGEMENT_TRANSFER_IN), "no books unowned");
    assert_eq!(docked_blocks(&mut app), Display::Flex);
    let settle = StationLedgerCommand::Settle {
        station: yard.clone(),
    };
    assert_eq!(
        app.world().resource::<Raised>().0,
        vec![settle.clone()],
        "the open settles every ledger once"
    );

    press(&mut app, &format!("{MANAGEMENT_ROW_PREFIX}1"));
    assert_eq!(docked_blocks(&mut app), Display::None);
    assert!(!shown(&mut app, MANAGEMENT_TRADE), "Trade needs the dock");
    let detail = texts_under(app.world_mut(), "ManagementDetail");
    for word in [
        "Kestrel Yard",
        "OWNED",
        "SHIPS",
        "Mule-3",
        "Mine",
        "PRODUCTION",
        MAKE_NONE,
        "STOCK",
        "Iron ore",
        "Keep",
        "Sell",
    ] {
        assert!(detail.contains(&word.to_string()), "{word} in {detail:?}");
    }
    press(&mut app, &format!("{MANAGEMENT_STEP_PREFIX}1"));
    assert_eq!(app.world().resource::<ManagementRuntime>().transfer_step, 1);
    press(&mut app, MANAGEMENT_TRANSFER_IN);
    press(&mut app, &format!("{MANAGEMENT_KEEP_MORE_PREFIX}{iron}"));
    assert_eq!(
        app.world().resource::<Raised>().0,
        vec![
            settle.clone(),
            settle.clone(),
            StationLedgerCommand::Transfer {
                station: yard.clone(),
                credits_cr: 100,
            },
            StationLedgerCommand::Keep {
                station: yard.clone(),
                item: iron,
                count: 40,
            },
        ],
        "the pick settles again; In moves what the player holds, short of the \
         step; + raises the keep target a step"
    );

    press(&mut app, &format!("{MANAGEMENT_ROW_PREFIX}0"));
    app.world_mut().write_message(StationBuyCommand);
    app.update();
    app.update();
    let row0 = row(&mut app, 0);
    assert!(row0.contains(&"DOCKED".to_string()), "{row0:?}");
    assert!(
        shown(&mut app, MANAGEMENT_TRANSFER_IN),
        "the bought station's row shows its books in place"
    );
    assert!(shown(&mut app, MANAGEMENT_TRADE), "docked, Trade shows");
    assert_eq!(docked_blocks(&mut app), Display::Flex);
}

/// The Ship pane's Fleet block lists the fleet escort the Management list
/// leaves out: its state, Follow and Hold, a Dock list of the live owned
/// stations, and an Assign list of the runs the station's roster can copy,
/// each raising its command. A Patrol needs a patrol peer, so it is not
/// offered.
#[test]
fn the_ship_pane_fleet_block_orders_and_assigns_a_fleet_escort() {
    use std::collections::BTreeMap;

    use nova_world_base::prelude::{
        FleetOrderCommand, FleetOrderType, StationLedger, StationLedgerCommand, StationLedgers,
    };

    use crate::ship::{spawn_ship_fleet, update_ship_fleet, ShipViewSubject};

    #[derive(Resource, Default)]
    struct Orders(Vec<FleetOrderCommand>);

    let mut app = management_app();
    app.init_resource::<ShipViewSubject>();
    app.init_resource::<Orders>();
    app.add_systems(
        Update,
        (
            update_ship_fleet,
            |mut read: MessageReader<FleetOrderCommand>, mut orders: ResMut<Orders>| {
                orders.0.extend(read.read().cloned());
            },
        ),
    );
    app.world_mut()
        .commands()
        .spawn(Node::default())
        .with_children(spawn_ship_fleet);
    let items = test_items();
    let player = dock_at_station(app.world_mut(), Allegiance::Player);
    let yard = GeneratedBodyId::new(SectorCoord::new(2, 0, 0), "cluster_2_0_0_station", 0);
    let miner = GeneratedBodyId::new(SectorCoord::new(2, 0, 0), "station_worker", 3);
    let site = GeneratedBodyId::new(SectorCoord::new(2, 0, 0), "rock", 1);
    app.world_mut().spawn((
        StationMarker,
        OwnedStationMarker,
        Name::new("Kestrel Yard"),
        yard.clone(),
        ShipCredits(5_000),
        ShipInventory::new(&items, 1_000_000, Vec::<(ItemDesignId, u32)>::new()),
    ));
    app.world_mut().spawn((
        SpaceshipRootMarker,
        Name::new("Mule-3"),
        miner.clone(),
        StationAssignment {
            station: yard.clone(),
            run: WorkerRunType::Mine { site: site.clone() },
        },
    ));
    let lark = app
        .world_mut()
        .spawn((
            PlayerFleetMarker,
            OwnedShipMarker,
            Name::new("Lark"),
            AIFollow {
                leader: player,
                side: FLEET_SIDES[0],
            },
            ShipDesignSections(Vec::new()),
        ))
        .id();
    {
        let mut ledgers = app.world_mut().resource_mut::<StationLedgers>();
        ledgers.open(yard.clone(), StationLedger::open(0.0, BTreeMap::new()));
        ledgers.enlist(&yard, miner);
    }
    app.update();
    app.update();

    let block = named(app.world_mut(), crate::ship::SHIP_FLEET).expect("the Fleet block");
    assert_eq!(
        app.world().get::<Node>(block).map(|node| node.display),
        Some(Display::Flex)
    );
    let texts = texts_under(app.world_mut(), crate::ship::SHIP_FLEET);
    for word in ["Lark", "FOLLOW", "Follow", "Hold"] {
        assert!(texts.contains(&word.to_string()), "{word} in {texts:?}");
    }
    let options = |app: &mut App, name: &str| {
        let entity = named(app.world_mut(), name).unwrap_or_else(|| panic!("{name}"));
        let select = app
            .world()
            .get::<nova_ui::prelude::Select>(entity)
            .expect("a select");
        (entity, select.options.clone())
    };
    let (_, docks) = options(
        &mut app,
        &format!("{}0", crate::ship::SHIP_FLEET_DOCK_PREFIX),
    );
    assert_eq!(docks, ["Dock at", "Kestrel Yard"]);
    let (assign, runs) = options(
        &mut app,
        &format!("{}0", crate::ship::SHIP_FLEET_ASSIGN_PREFIX),
    );
    assert_eq!(
        runs,
        ["Assign to", "Kestrel Yard Mine", "Kestrel Yard Trade"]
    );

    press(
        &mut app,
        &format!("{}0", crate::ship::SHIP_FLEET_HOLD_PREFIX),
    );
    assert_eq!(
        app.world().resource::<Orders>().0,
        vec![FleetOrderCommand {
            ship: lark,
            order: FleetOrderType::Hold,
        }]
    );
    app.world_mut().trigger(nova_ui::prelude::SelectChanged {
        entity: assign,
        chosen: 1,
    });
    app.update();
    assert_eq!(
        app.world().resource::<Raised>().0.last(),
        Some(&StationLedgerCommand::Assign {
            station: yard,
            ship: lark,
            run: WorkerRunType::Mine { site },
        })
    );
}
