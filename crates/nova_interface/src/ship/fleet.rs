//! The Ship pane's Fleet block: one row per ship in the player's fleet, and
//! the owned hulls parked at stations.
//!
//! A fleet ship's row reads its name, what it does now and a `HIRED` tag
//! for a hired escort, over its orders: Follow and Hold
//! ([`FleetOrderCommand`]), the current one filled; a Dock list of the live
//! stations the player owns; for the player's own ship an Assign list of the
//! runs an owned station can put it on, with the one run fee beside it
//! ([`StationLedgerCommand::Assign`]); for a hired escort a Repeat box and
//! Dismiss ([`HireContractCommand`]). A parked hull's row reads its name and
//! its station.
//!
//! The block hides while the fleet is empty and no hull is parked, and while
//! the view draws another hull (`ShipViewSubject`). Its rows rebuild only
//! when what they show changes.

use bevy::{
    ecs::system::SystemParam,
    picking::hover::Hovered,
    prelude::*,
    ui_widgets::{Activate, Button},
};
use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;
use nova_ui::{prelude::*, theme::UiColorType};
use nova_world::prelude::{FrozenBodyType, FrozenSectors};
use nova_world_base::prelude::{
    roster_run, FleetOrderCommand, FleetOrderType, StationLedgerCommand, StationLedgers,
    FLEET_DOCK_KEY, FLEET_HOLD_KEY,
};

use super::ShipViewSubject;

/// The name of the Fleet block.
pub const SHIP_FLEET: &str = "ShipFleet";

/// The name prefix of a fleet row's Follow; the row's index follows.
pub const SHIP_FLEET_FOLLOW_PREFIX: &str = "ShipFleetFollow-";

/// The name prefix of a fleet row's Hold; the row's index follows.
pub const SHIP_FLEET_HOLD_PREFIX: &str = "ShipFleetHold-";

/// The name prefix of a fleet row's Dock list; the row's index follows.
pub const SHIP_FLEET_DOCK_PREFIX: &str = "ShipFleetDock-";

/// The name prefix of a fleet row's Assign list; the row's index follows.
pub const SHIP_FLEET_ASSIGN_PREFIX: &str = "ShipFleetAssign-";

/// The name prefix of a hired escort's Repeat box; the row's index follows.
pub const SHIP_FLEET_REPEAT_PREFIX: &str = "ShipFleetRepeat-";

/// The name prefix of a hired escort's Dismiss; the row's index follows.
pub const SHIP_FLEET_DISMISS_PREFIX: &str = "ShipFleetDismiss-";

/// The Dock list's first option, shown while the ship docks nowhere.
pub const FLEET_DOCK_LABEL: &str = "Dock at";

/// The Assign list's first option.
pub const FLEET_ASSIGN_LABEL: &str = "Assign to";

/// The Fleet block.
#[derive(Component)]
pub(crate) struct ShipFleetBlock;

/// The rows inside [`ShipFleetBlock`] and the view they were built for.
#[derive(Component, Default)]
pub(crate) struct ShipFleetRows(Option<FleetView>);

/// The block's rows as last built.
#[derive(Clone, Debug, PartialEq, Default)]
pub(crate) struct FleetView {
    ships: Vec<FleetShipView>,
    parked: Vec<(String, String)>,
}

/// One fleet ship's row.
#[derive(Clone, Debug, PartialEq)]
struct FleetShipView {
    ship: Entity,
    name: String,
    state: &'static str,
    order: FleetOrderType,
    /// A hired escort's Repeat; `None` for the player's own ship.
    hire: Option<bool>,
    /// The live owned stations it can dock at.
    docks: Vec<(GeneratedBodyId, String)>,
    /// The run fee and each run an owned station can assign it to, by
    /// option label; `None` for a hired escort.
    assign: Option<(u32, Vec<(String, GeneratedBodyId, WorkerRunType)>)>,
}

/// Everything the block reads.
#[derive(SystemParam)]
pub(crate) struct FleetReads<'w, 's> {
    items: Option<Res<'w, GameItems>>,
    table: Option<Res<'w, GamePriceTable>>,
    ledgers: Option<Res<'w, StationLedgers>>,
    sectors: Option<Res<'w, FrozenSectors>>,
    fleet: Query<
        'w,
        's,
        (
            Entity,
            Option<&'static Name>,
            Option<&'static HireContract>,
            Option<&'static ShipHelmOrder>,
            Has<DockedShip>,
            Has<OwnedShipMarker>,
            Option<&'static ShipDesignSections>,
        ),
        With<PlayerFleetMarker>,
    >,
    parked: Query<
        'w,
        's,
        (Option<&'static Name>, Option<&'static ParkedHull>),
        (
            With<OwnedShipMarker>,
            Without<PlayerFleetMarker>,
            Without<PlayerSpaceshipMarker>,
            Without<StationAssignment>,
            Without<StationMarker>,
        ),
    >,
    stations: Query<
        'w,
        's,
        (
            Entity,
            &'static GeneratedBodyId,
            Option<&'static Name>,
            &'static ShipCredits,
        ),
        With<StationMarker>,
    >,
    workers: Query<'w, 's, (&'static GeneratedBodyId, &'static StationAssignment)>,
}

impl FleetReads<'_, '_> {
    /// The name of the station `id`, live or frozen.
    fn station_name(&self, id: &GeneratedBodyId) -> String {
        if let Some((_, _, name, _)) = self.stations.iter().find(|(_, each, ..)| *each == id) {
            return name.map_or_else(|| id.to_string(), ToString::to_string);
        }
        self.sectors
            .as_deref()
            .and_then(|sectors| sectors.station(&id.to_string()))
            .and_then(|(body, _)| body.name().map(str::to_string))
            .unwrap_or_else(|| id.to_string())
    }

    /// The balance of the owned station `id`, live or frozen.
    fn station_credits(&self, id: &GeneratedBodyId) -> u32 {
        if let Some((_, _, _, credits)) = self.stations.iter().find(|(_, each, ..)| *each == id) {
            return credits.0;
        }
        self.sectors
            .as_deref()
            .and_then(|sectors| sectors.station(&id.to_string()))
            .map_or(0, |(_, station)| station.ship().credits())
    }

    /// The run of the worker `id`, live or frozen.
    fn worker_run(&self, id: &GeneratedBodyId) -> Option<WorkerRunType> {
        if let Some((_, assignment)) = self.workers.iter().find(|(worker, _)| *worker == id) {
            return Some(assignment.run.clone());
        }
        self.sectors
            .as_deref()?
            .ship(&id.to_string())?
            .1
            .assignment()
            .map(|assignment| assignment.run.clone())
    }

    /// The block's view.
    fn view(&self) -> FleetView {
        let ledgers: Vec<_> = self
            .ledgers
            .as_deref()
            .into_iter()
            .flat_map(StationLedgers::iter)
            .collect();
        let mut docks: Vec<(GeneratedBodyId, String)> = ledgers
            .iter()
            .filter(|(id, _)| self.stations.iter().any(|(_, each, ..)| each == *id))
            .map(|(id, _)| ((*id).clone(), self.station_name(id)))
            .collect();
        docks.sort_by(|a, b| a.1.cmp(&b.1));
        let mut ships: Vec<FleetShipView> = self
            .fleet
            .iter()
            .map(|(ship, name, hire, helm, docked, owned, design)| {
                let fee = match (owned, design, self.items.as_deref(), self.table.as_deref()) {
                    (true, Some(design), Some(items), Some(table)) => {
                        Some(worker_hire_fee_cr(&table.0.stations, items, &design.0))
                    }
                    _ => None,
                };
                let assign = fee.map(|fee_cr| {
                    let mut runs = Vec::new();
                    for (id, ledger) in &ledgers {
                        if self.station_credits(id) < fee_cr {
                            continue;
                        }
                        let peers: Vec<WorkerRunType> = ledger
                            .workers
                            .keys()
                            .filter_map(|worker| self.worker_run(worker))
                            .collect();
                        let station = self.station_name(id);
                        for worker in StationWorkerType::ALL {
                            if let Some(run) = roster_run(worker, &peers) {
                                runs.push((
                                    format!("{station} {}", worker_word(worker)),
                                    (*id).clone(),
                                    run,
                                ));
                            }
                        }
                    }
                    (fee_cr, runs)
                });
                let order = match helm.map(|helm| (helm.key.as_str(), &helm.directive)) {
                    Some((FLEET_HOLD_KEY, _)) => FleetOrderType::Hold,
                    Some((FLEET_DOCK_KEY, ShipOrderDirective::Dock { station })) => self
                        .stations
                        .get(*station)
                        .map_or(FleetOrderType::Follow, |(_, id, ..)| FleetOrderType::Dock {
                            station: id.clone(),
                        }),
                    _ => FleetOrderType::Follow,
                };
                FleetShipView {
                    ship,
                    name: name.map_or_else(|| "Escort".to_string(), ToString::to_string),
                    state: fleet_state(helm, docked),
                    order,
                    hire: hire.map(|contract| contract.repeat),
                    docks: docks.clone(),
                    assign,
                }
            })
            .collect();
        ships.sort_by(|a, b| a.name.cmp(&b.name));
        let mut parked: Vec<(String, String)> = self
            .parked
            .iter()
            .map(|(name, at)| {
                let station = at
                    .and_then(|at| self.stations.get(at.0).ok())
                    .map_or_else(String::new, |(_, id, ..)| self.station_name(id));
                (
                    name.map_or_else(|| "Hull".to_string(), ToString::to_string),
                    station,
                )
            })
            .collect();
        parked.extend(self.frozen_parked());
        parked.sort();
        FleetView { ships, parked }
    }

    /// Every owned hull parked at a frozen station: its name and the
    /// station's.
    fn frozen_parked(&self) -> Vec<(String, String)> {
        let Some(sectors) = self.sectors.as_deref() else {
            return Vec::new();
        };
        sectors
            .iter()
            .flat_map(|(_, sector)| sector.bodies())
            .filter_map(|body| match body.body() {
                FrozenBodyType::Station(station, _) => Some((body.name(), station)),
                _ => None,
            })
            .flat_map(|(name, station)| {
                let station_name = name.unwrap_or_default().to_string();
                station
                    .parked()
                    .iter()
                    .filter(|hull| hull.terms() == ParkedHullType::Owned)
                    .map(move |hull| (hull.name().to_string(), station_name.clone()))
            })
            .collect()
    }
}

/// A fleet ship's state word, read off its helm order.
fn fleet_state(order: Option<&ShipHelmOrder>, docked: bool) -> &'static str {
    match order.map(|order| order.key.as_str()) {
        Some(FLEET_HOLD_KEY) => "HOLD",
        Some(FLEET_DOCK_KEY) if docked => "DOCKED",
        Some(FLEET_DOCK_KEY) => "DOCKING",
        _ => "FOLLOW",
    }
}

/// The run a worker type flies, as an Assign option names it.
fn worker_word(worker: StationWorkerType) -> &'static str {
    match worker {
        StationWorkerType::Miner => "Mine",
        StationWorkerType::Trader => "Trade",
        StationWorkerType::Patrol => "Patrol",
    }
}

/// Build the Fleet block: the rows [`update_ship_fleet`] fills.
pub(crate) fn spawn_ship_fleet(panel: &mut ChildSpawnerCommands) {
    let mut block = spawn_block(panel, "Fleet", (ShipFleetBlock, Name::new(SHIP_FLEET)));
    block
        .entry::<Node>()
        .and_modify(|mut node| node.display = Display::None);
    block.with_children(|block| {
        block.spawn((
            ShipFleetRows::default(),
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: px(metrics::GAP_L),
                ..default()
            },
        ));
    });
}

/// Show the Fleet block while it has a row and the view draws the player
/// ship, and rebuild its rows when what they show changes.
pub(crate) fn update_ship_fleet(
    mut commands: Commands,
    reads: FleetReads,
    subject: Res<ShipViewSubject>,
    mut q_block: Query<&mut Node, With<ShipFleetBlock>>,
    mut q_rows: Query<(Entity, &mut ShipFleetRows)>,
) {
    let (Ok(mut block), Ok((rows, mut shown))) = (q_block.single_mut(), q_rows.single_mut()) else {
        return;
    };
    let view = reads.view();
    let display = if subject.0.is_none() && !(view.ships.is_empty() && view.parked.is_empty()) {
        Display::Flex
    } else {
        Display::None
    };
    if block.display != display {
        block.display = display;
    }
    if shown.0.as_ref() == Some(&view) {
        return;
    }
    commands.entity(rows).despawn_children();
    commands.entity(rows).with_children(|rows| {
        for (index, ship) in view.ships.iter().enumerate() {
            spawn_fleet_row(rows, index, ship);
        }
        for (name, station) in &view.parked {
            rows.spawn(control_row(JustifyContent::FlexStart))
                .with_children(|row| {
                    row.spawn(Node {
                        flex_grow: 1.0,
                        min_width: px(0),
                        overflow: Overflow::clip(),
                        ..default()
                    })
                    .with_child(text(name, TextRole::Value));
                    row.spawn(tag("PARKED", UiColorType::TextSecondary));
                    row.spawn(text_toned(
                        station.clone(),
                        TextRole::Body,
                        UiColorType::TextBody,
                    ));
                });
        }
    });
    shown.0 = Some(view);
}

/// Raise `command` when the control is activated.
fn raise<M: Message + Clone>(command: M) -> impl FnMut(On<Activate>, MessageWriter<M>) {
    move |_activate, mut writer| {
        writer.write(command.clone());
    }
}

/// One fleet ship: its name and state over its orders.
fn spawn_fleet_row(rows: &mut ChildSpawnerCommands, index: usize, view: &FleetShipView) {
    let ship = view.ship;
    rows.spawn(Node {
        flex_direction: FlexDirection::Column,
        row_gap: px(metrics::GAP_S),
        ..default()
    })
    .with_children(|row| {
        row.spawn(control_row(JustifyContent::FlexStart))
            .with_children(|head| {
                head.spawn(Node {
                    flex_grow: 1.0,
                    min_width: px(0),
                    overflow: Overflow::clip(),
                    ..default()
                })
                .with_child(text(&view.name, TextRole::Value));
                if view.hire.is_some() {
                    head.spawn(tag("HIRED", UiColorType::Info));
                }
                head.spawn(tag(view.state, UiColorType::Accent));
            });
        row.spawn(control_row(JustifyContent::FlexStart))
            .with_children(|orders| {
                for (prefix, word, order) in [
                    (SHIP_FLEET_FOLLOW_PREFIX, "Follow", FleetOrderType::Follow),
                    (SHIP_FLEET_HOLD_PREFIX, "Hold", FleetOrderType::Hold),
                ] {
                    let spec = ButtonSpec::control(word);
                    let spec = if view.order == order {
                        spec.primary()
                    } else {
                        spec
                    };
                    orders
                        .spawn((
                            Name::new(format!("{prefix}{index}")),
                            button(spec),
                            ButtonCueType::Owned,
                        ))
                        .observe(raise(FleetOrderCommand { ship, order }));
                }
                if view.docks.is_empty() {
                    return;
                }
                let mut options = vec![FLEET_DOCK_LABEL.to_string()];
                options.extend(view.docks.iter().map(|(_, name)| name.clone()));
                let chosen = match &view.order {
                    FleetOrderType::Dock { station } => view
                        .docks
                        .iter()
                        .position(|(id, _)| id == station)
                        .map_or(0, |at| at + 1),
                    _ => 0,
                };
                let docks: Vec<GeneratedBodyId> =
                    view.docks.iter().map(|(id, _)| id.clone()).collect();
                orders
                    .spawn((
                        Name::new(format!("{SHIP_FLEET_DOCK_PREFIX}{index}")),
                        select(options, chosen, MENU_POPUP_Z),
                        ButtonCueType::Owned,
                    ))
                    .observe(
                        move |change: On<SelectChanged>,
                              mut writer: MessageWriter<FleetOrderCommand>| {
                            let Some(station) =
                                change.chosen.checked_sub(1).and_then(|at| docks.get(at))
                            else {
                                return;
                            };
                            writer.write(FleetOrderCommand {
                                ship,
                                order: FleetOrderType::Dock {
                                    station: station.clone(),
                                },
                            });
                        },
                    );
            });
        if let Some(repeat) = view.hire {
            row.spawn(control_row(JustifyContent::FlexStart))
                .with_children(|hire| {
                    hire.spawn((
                        Name::new(format!("{SHIP_FLEET_REPEAT_PREFIX}{index}")),
                        checkbox(repeat),
                        Button,
                        Hovered::default(),
                        ButtonCueType::Owned,
                    ))
                    .observe(raise(HireContractCommand {
                        escort: ship,
                        order: HireOrderType::Repeat(!repeat),
                    }));
                    hire.spawn(text("Repeat", TextRole::Body));
                    hire.spawn(Node {
                        flex_grow: 1.0,
                        ..default()
                    });
                    hire.spawn((
                        Name::new(format!("{SHIP_FLEET_DISMISS_PREFIX}{index}")),
                        button(ButtonSpec::control("Dismiss")),
                        ButtonCueType::Owned,
                    ))
                    .observe(raise(HireContractCommand {
                        escort: ship,
                        order: HireOrderType::Dismiss,
                    }));
                });
        }
        let Some((fee_cr, runs)) = &view.assign else {
            return;
        };
        if runs.is_empty() {
            return;
        }
        row.spawn(control_row(JustifyContent::FlexStart))
            .with_children(|assign| {
                let mut options = vec![FLEET_ASSIGN_LABEL.to_string()];
                options.extend(runs.iter().map(|(label, ..)| label.clone()));
                let picks: Vec<(GeneratedBodyId, WorkerRunType)> = runs
                    .iter()
                    .map(|(_, station, run)| (station.clone(), run.clone()))
                    .collect();
                assign
                    .spawn((
                        Name::new(format!("{SHIP_FLEET_ASSIGN_PREFIX}{index}")),
                        select(options, 0, MENU_POPUP_Z),
                        ButtonCueType::Owned,
                    ))
                    .observe(
                        move |change: On<SelectChanged>,
                              mut writer: MessageWriter<StationLedgerCommand>| {
                            let Some((station, run)) =
                                change.chosen.checked_sub(1).and_then(|at| picks.get(at))
                            else {
                                return;
                            };
                            writer.write(StationLedgerCommand::Assign {
                                station: station.clone(),
                                ship,
                                run: run.clone(),
                            });
                        },
                    );
                assign.spawn(text_toned(
                    cr_text(*fee_cr),
                    TextRole::Value,
                    UiColorType::Accent,
                ));
            });
    });
}
