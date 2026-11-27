//! The Ships pane's detail panel: the picked row's head, its figures and
//! every verb the row has.
//!
//! - A station ship: Hull, Where, Cargo; its Job, Mine, Trade, Patrol or
//!   Idle ([`StationLedgerCommand::Job`]), with the fee per run and its
//!   Repeat ([`StationLedgerCommand::Repeat`]); its Station with Move to
//!   another owned station ([`StationLedgerCommand::Move`]) and Release
//!   into the player's fleet ([`StationLedgerCommand::Release`]); a
//!   trader's Trade targets (`targets`).
//! - A fleet ship the player owns: Hull, Where, Hull %; Orders (Follow,
//!   Hold, Dock at: [`FleetOrderCommand`]); Station: an owned station's run
//!   with the run fee and Assign ([`StationLedgerCommand::Assign`]),
//!   disabled with the fee red while the station is short of it.
//! - A hired ship: From, Shift left, Next shift; Orders; Hire with Repeat
//!   and Dismiss ([`HireContractCommand`]).
//! - An owned ship docked to the player's ship or at the station the
//!   player is docked at, a fleet ship or a hull parked there: Switch
//!   ([`ShipSwitchCommand`]). A hired ship never shows it.
//! - A hull for sale: its price, Info and Buy ([`HullBuyCommand`]).
//! - A worker for hire: Hire with the fee per shift, the shift length and
//!   Repeat, and Buy with the hull price ([`WorkerDealCommand`]), and Info.

use bevy::{
    ecs::observer::IntoEntityObserver, picking::hover::Hovered, prelude::*, ui_widgets::Button,
};
use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::prelude::*;
use nova_ship::prelude::WorkerDealType;
use nova_sound::prelude::{SoundBank, UiSfx};
use nova_ui::{prelude::*, theme::UiColorType};
use nova_world_base::prelude::{FleetOrderCommand, FleetOrderType, StationLedgerCommand};

use super::{
    mass_pair, observe_repeat, raise, raise_clicked, spawn_hull_info_button,
    targets::spawn_targets, ShipJobType, ShipRow, ShipRowKindType, ShipsRuntime, HULL_SHORT,
};
use crate::{
    deals::{HullBuyCommand, ShipSwitchCommand, WorkerDealCommand},
    icons::InterfaceIcons,
    pane::gated_verb,
};

/// The name of a fleet ship's Follow.
pub const SHIPS_FOLLOW: &str = "ShipsFollow";
/// The name of a fleet ship's Hold.
pub const SHIPS_HOLD: &str = "ShipsHold";
/// The name of a fleet ship's Dock at list.
pub const SHIPS_DOCK: &str = "ShipsDock";
/// The name of a fleet ship's Station list.
pub const SHIPS_ASSIGN_PICK: &str = "ShipsAssignPick";
/// The name of a fleet ship's Assign.
pub const SHIPS_ASSIGN: &str = "ShipsAssign";
/// The name of the detail's Repeat box: a station run's or a hire's.
pub const SHIPS_REPEAT: &str = "ShipsRepeat";
/// The name of a hired ship's Dismiss.
pub const SHIPS_DISMISS: &str = "ShipsDismiss";
/// The name of an offer's Repeat box, read when Hire raises the deal.
pub const SHIPS_HIRE_REPEAT: &str = "ShipsHireRepeat";
/// The name of an offer's Hire.
pub const SHIPS_HIRE: &str = "ShipsHire";
/// The name of an offer's Buy.
pub const SHIPS_BUY: &str = "ShipsBuy";
/// The name of an owned ship's Switch.
pub const SHIPS_SWITCH: &str = "ShipsSwitch";
/// The name of an offer's Info.
pub const SHIPS_INFO: &str = "ShipsInfo";
/// The name prefix of a station ship's Job option; its word follows.
pub const SHIPS_WORKER_JOB_PREFIX: &str = "ShipsWorkerJob-";
/// The name of a station ship's Station list.
pub const SHIPS_MOVE_PICK: &str = "ShipsMovePick";
/// The name of a station ship's Move.
pub const SHIPS_MOVE: &str = "ShipsMove";
/// The name of a station ship's Release.
pub const SHIPS_RELEASE: &str = "ShipsRelease";

/// The Switch to the owned ship `target`, while the rule allows it: no
/// verb row at all while it is hidden.
fn spawn_switch(panel: &mut ChildSpawnerCommands, target: Entity, switch: &VerbGate) {
    if matches!(switch, VerbGate::Hidden) {
        return;
    }
    panel.spawn(detail_verbs()).with_children(|verbs| {
        gated_verb(
            verbs,
            SHIPS_SWITCH.to_string(),
            ButtonSpec::control("Switch").primary(),
            switch.clone(),
        )
        .observe(raise(ShipSwitchCommand { target }));
    });
}

/// The Dock at list's first option, shown while nothing is picked.
const DOCK_LABEL: &str = "Dock at";

/// What the detail shows: the picked row and the pane state its verbs read.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DetailView {
    pub(crate) row: ShipRow,
    pub(crate) hire_repeat: bool,
    pub(crate) assign_pick: usize,
    /// The station a station ship's Station list picks; `None` is its own.
    pub(crate) move_pick: Option<GeneratedBodyId>,
}

/// Spawn the detail of `view` into the panel.
pub(crate) fn spawn_detail(
    panel: &mut ChildSpawnerCommands,
    view: &DetailView,
    icons: &InterfaceIcons,
) {
    let row = &view.row;
    panel
        .spawn(detail_head(&row.name, ""))
        .with_children(|head| match &row.kind {
            ShipRowKindType::Worker { .. } => {
                if let Some(station) = &row.station {
                    head.spawn(tag(&station.name, UiColorType::Nav));
                }
                head.spawn(state_chip(row.state, row.chip));
            }
            ShipRowKindType::Fleet { hire: Some(_), .. } => {
                head.spawn(tag("Hired", UiColorType::Accent));
                head.spawn(state_chip(row.state, row.chip));
            }
            ShipRowKindType::Fleet { .. } | ShipRowKindType::Parked { .. } => {
                head.spawn(tag("No station", UiColorType::TextSecondary));
                head.spawn(state_chip(row.state, row.chip));
            }
            ShipRowKindType::Sale { .. } | ShipRowKindType::Hire { .. } => {
                head.spawn(tag(row.job.word(), UiColorType::Accent));
                if let Some(station) = &row.station {
                    head.spawn(tag(&station.name, UiColorType::TextSecondary));
                }
            }
        });
    match &row.kind {
        ShipRowKindType::Worker { .. } => {
            spawn_worker(panel, row, view.move_pick.as_ref(), icons);
        }
        ShipRowKindType::Fleet {
            ship,
            order,
            hire,
            docks,
            assign,
            switch,
        } => {
            panel.spawn(kv_list()).with_children(|kv| match hire {
                Some(hire) => {
                    spawn_kv(kv, "From", text(dash(&hire.from), TextRole::Value));
                    spawn_kv(kv, "Shift left", text(hire.left.clone(), TextRole::Value));
                    spawn_kv(
                        kv,
                        "Next shift",
                        value_unit(cr_digits(u64::from(hire.fee_cr)), "cr"),
                    );
                }
                None => {
                    spawn_hull_kv(kv, row);
                    spawn_where_kv(kv, row);
                    spawn_condition_kv(kv, row);
                }
            });
            spawn_orders(panel, *ship, order, docks);
            match (hire, assign) {
                (Some(hire), _) => spawn_hire_terms(panel, *ship, hire.repeat),
                (None, Some((fee_cr, options))) => {
                    spawn_assign(panel, *ship, *fee_cr, options, view.assign_pick);
                }
                (None, None) => {}
            }
            spawn_switch(panel, *ship, switch);
        }
        ShipRowKindType::Parked { hull, switch } => {
            panel.spawn(kv_list()).with_children(|kv| {
                spawn_hull_kv(kv, row);
                spawn_where_kv(kv, row);
                spawn_cargo_kv(kv, row);
            });
            if let Some(hull) = *hull {
                spawn_switch(panel, hull, switch);
            }
        }
        ShipRowKindType::Sale {
            hull,
            price_cr,
            buy,
        } => {
            panel.spawn(kv_list()).with_children(|kv| {
                spawn_hull_kv(kv, row);
                spawn_capacity_kv(kv, row);
                spawn_condition_kv(kv, row);
            });
            let short = row.fee.is_some_and(|(_, short)| short);
            spawn_buy(
                panel,
                row,
                *hull,
                *price_cr,
                buy,
                short,
                raise(HullBuyCommand { hull: *hull }),
            );
        }
        ShipRowKindType::Hire {
            worker,
            fee_cr,
            hull_cr,
            shift,
            run,
            hire,
            buy,
            short,
        } => {
            panel.spawn(kv_list()).with_children(|kv| {
                spawn_hull_kv(kv, row);
                spawn_capacity_kv(kv, row);
                spawn_kv(kv, "Job", text(run.word(), TextRole::Value));
                spawn_condition_kv(kv, row);
            });
            spawn_offer_hire(
                panel,
                *worker,
                *fee_cr,
                shift,
                hire,
                short.0,
                view.hire_repeat,
            );
            let worker = *worker;
            spawn_buy(
                panel,
                row,
                worker,
                *hull_cr,
                buy,
                short.1,
                move |_activate: On<bevy::ui_widgets::Activate>,
                      mut writer: MessageWriter<WorkerDealCommand>| {
                    writer.write(WorkerDealCommand {
                        worker,
                        deal: WorkerDealType::Buy,
                        repeat: false,
                    });
                },
            );
        }
    }
}

/// `value`, or `-` while it is empty.
fn dash(value: &str) -> String {
    if value.is_empty() {
        "-".to_string()
    } else {
        value.to_string()
    }
}

/// The column the detail's key values stack in.
fn kv_list() -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        flex_shrink: 0.0,
        ..default()
    }
}

/// Hull: the hull's class and length, `Civilian, 38 m`.
fn spawn_hull_kv(kv: &mut ChildSpawnerCommands, row: &ShipRow) {
    spawn_kv(kv, "Hull", text(dash(&row.hull.full()), TextRole::Value));
}

/// Where: the place and how far from it, or, at the place, how far it is
/// from you.
fn spawn_where_kv(kv: &mut ChildSpawnerCommands, row: &ShipRow) {
    let range = if row.range.is_empty() {
        &row.from_you
    } else {
        &row.range
    };
    if range.is_empty() {
        spawn_kv(kv, "Where", text(dash(&row.place), TextRole::Value));
    } else {
        spawn_kv(kv, "Where", value_unit(row.place.clone(), range));
    }
}

/// Cargo: the hold used over its capacity.
fn spawn_cargo_kv(kv: &mut ChildSpawnerCommands, row: &ShipRow) {
    let (used, of) = mass_pair(row.cargo_g, row.capacity_g);
    spawn_kv(kv, "Cargo", value_unit(used, &of));
}

/// Cargo of an offer: the hold it comes with.
fn spawn_capacity_kv(kv: &mut ChildSpawnerCommands, row: &ShipRow) {
    let (value, unit) = super::mass_text(row.capacity_g);
    spawn_kv(kv, "Cargo", value_unit(value, unit));
}

/// Hull %: the hull's health, red under [`HULL_SHORT`].
fn spawn_condition_kv(kv: &mut ChildSpawnerCommands, row: &ShipRow) {
    let Some(condition) = row.condition else {
        return;
    };
    let tone = if condition < HULL_SHORT {
        UiColorType::Danger
    } else {
        UiColorType::Text
    };
    spawn_kv(
        kv,
        "Hull %",
        text_toned(format!("{:.0}%", condition * 100.0), TextRole::Value, tone),
    );
}

/// A figure and its unit in a block head's slot, after its label: `Fee
/// 152 cr`.
fn spawn_head_figure(slot: &mut ChildSpawnerCommands, label: &str, value: u64, short: bool) {
    slot.spawn(head_label(label));
    let tone = if short {
        UiColorType::Danger
    } else {
        UiColorType::Text
    };
    slot.spawn(value_unit_toned(cr_digits(value), "cr", tone));
}

/// A row of controls at the block's start.
fn start_row() -> Node {
    Node {
        flex_wrap: FlexWrap::Wrap,
        row_gap: px(metrics::GAP),
        ..control_row(JustifyContent::FlexStart)
    }
}

/// A Repeat box named `name` with its word after it; returns the box.
fn spawn_check<'a>(
    row: &'a mut ChildSpawnerCommands,
    name: &str,
    on: bool,
    enabled: bool,
) -> EntityCommands<'a> {
    let mut check = row.spawn((
        Name::new(name.to_string()),
        checkbox(on),
        Button,
        Hovered::default(),
        ButtonCueType::Owned,
    ));
    if !enabled {
        check.insert(bevy::ui::InteractionDisabled);
    }
    let check = check.id();
    row.spawn((
        text("Repeat", TextRole::Value),
        TextLayout::new(Justify::Left, LineBreak::NoWrap),
        Pickable::IGNORE,
    ));
    row.commands_mut().entity(check)
}

/// A station ship: Hull, Where, Cargo; its Job with the fee and Repeat;
/// its Station with Move and Release; a trader's Trade targets.
fn spawn_worker(
    panel: &mut ChildSpawnerCommands,
    row: &ShipRow,
    move_to: Option<&GeneratedBodyId>,
    icons: &InterfaceIcons,
) {
    panel.spawn(kv_list()).with_children(|kv| {
        spawn_hull_kv(kv, row);
        spawn_where_kv(kv, row);
        spawn_cargo_kv(kv, row);
        spawn_condition_kv(kv, row);
    });
    let ShipRowKindType::Worker {
        station,
        worker,
        fee_cr,
        repeat,
        jobs,
        stations,
        release,
        targets,
    } = &row.kind
    else {
        return;
    };
    panel.spawn(block()).with_children(|block| {
        let short = row.fee.is_some_and(|(_, short)| short);
        spawn_block_header(block, "Job", "", |slot| {
            if let (Some(fee), false) = (fee_cr, row.job == ShipJobType::Idle) {
                spawn_head_figure(slot, "Fee per run", u64::from(*fee), short);
            }
        });
        block.spawn(start_row()).with_children(|line| {
            line.spawn(segmented_container()).with_children(|seg| {
                for (job, run) in jobs {
                    let mut option = seg.spawn((
                        Name::new(format!("{SHIPS_WORKER_JOB_PREFIX}{}", job.word())),
                        segmented_option_fit(job.word()),
                        ButtonCueType::Owned,
                    ));
                    match run {
                        _ if *job == row.job => {
                            option.insert(Selected);
                        }
                        Some(run) => {
                            option.observe(raise_clicked(StationLedgerCommand::Job {
                                station: station.clone(),
                                worker: worker.clone(),
                                run: run.clone(),
                            }));
                        }
                        None => {
                            option.insert(bevy::ui::InteractionDisabled);
                        }
                    }
                }
            });
            line.spawn(Node {
                flex_grow: 1.0,
                ..default()
            });
            let idle = row.job == ShipJobType::Idle;
            let mut check = spawn_check(line, SHIPS_REPEAT, *repeat && !idle, !idle);
            observe_repeat(&mut check, &row.kind, *repeat);
        });
    });
    spawn_worker_station(panel, (station, worker), stations, move_to, release);
    if let Some(targets) = targets {
        spawn_targets(panel, targets, icons);
    }
}

/// Station: the list of owned stations, the worker's own picked until
/// another is, Move to the picked one and Release into the player's fleet.
fn spawn_worker_station(
    panel: &mut ChildSpawnerCommands,
    (station, worker): (&GeneratedBodyId, &GeneratedBodyId),
    stations: &[(GeneratedBodyId, String)],
    move_to: Option<&GeneratedBodyId>,
    release: &VerbGate,
) {
    let picked = move_to.unwrap_or(station);
    let chosen = stations.iter().position(|(id, _)| id == picked);
    panel.spawn(block()).with_children(|block| {
        block.spawn(block_header("Station", ""));
        block.spawn(start_row()).with_children(|line| {
            let labels: Vec<String> = stations.iter().map(|(_, name)| name.clone()).collect();
            let ids: Vec<GeneratedBodyId> = stations.iter().map(|(id, _)| id.clone()).collect();
            if let Some(chosen) = chosen {
                line.spawn((
                    Name::new(SHIPS_MOVE_PICK),
                    select(labels, chosen, MENU_POPUP_Z),
                ))
                .entry::<Node>()
                .and_modify(|mut node| node.flex_grow = 1.0)
                .entity()
                .observe(
                    move |change: On<SelectChanged>, mut runtime: ResMut<ShipsRuntime>| {
                        runtime.move_pick = ids.get(change.chosen).cloned();
                    },
                );
            }
            let gate = if picked == station {
                VerbGate::Disabled
            } else {
                VerbGate::Ready
            };
            gated_verb(
                line,
                SHIPS_MOVE.to_string(),
                ButtonSpec::control("Move"),
                gate,
            )
            .observe(raise_clicked(StationLedgerCommand::Move {
                station: station.clone(),
                worker: worker.clone(),
                to: picked.clone(),
            }));
            gated_verb(
                line,
                SHIPS_RELEASE.to_string(),
                ButtonSpec::control("Release"),
                release.clone(),
            )
            .observe(raise_clicked(StationLedgerCommand::Release {
                station: station.clone(),
                worker: worker.clone(),
            }));
        });
    });
}

/// Orders: Follow and Hold, the current one primary, and the Dock at list.
fn spawn_orders(
    panel: &mut ChildSpawnerCommands,
    ship: Entity,
    order: &FleetOrderType,
    docks: &[(GeneratedBodyId, String)],
) {
    panel.spawn(block()).with_children(|block| {
        block.spawn(block_header("Orders", ""));
        block.spawn(start_row()).with_children(|line| {
            for (name, label, verb) in [
                (SHIPS_FOLLOW, "Follow", FleetOrderType::Follow),
                (SHIPS_HOLD, "Hold", FleetOrderType::Hold),
            ] {
                let mut spec = ButtonSpec::control(label);
                if *order == verb {
                    spec = spec.primary();
                }
                gated_verb(line, name.to_string(), spec, VerbGate::Ready)
                    .observe(raise_clicked(FleetOrderCommand { ship, order: verb }));
            }
            let mut options = vec![DOCK_LABEL.to_string()];
            options.extend(docks.iter().map(|(_, name)| name.clone()));
            let chosen = match order {
                FleetOrderType::Dock { station } => docks
                    .iter()
                    .position(|(id, _)| id == station)
                    .map_or(0, |at| at + 1),
                _ => 0,
            };
            let stations: Vec<_> = docks.iter().map(|(id, _)| id.clone()).collect();
            line.spawn((Name::new(SHIPS_DOCK), select(options, chosen, MENU_POPUP_Z)))
                .observe(
                    move |change: On<SelectChanged>,
                          mut writer: MessageWriter<FleetOrderCommand>| {
                        let Some(station) =
                            change.chosen.checked_sub(1).and_then(|at| stations.get(at))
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
    });
}

/// Station: the run fee, the list of owned stations' runs and Assign.
fn spawn_assign(
    panel: &mut ChildSpawnerCommands,
    ship: Entity,
    fee_cr: u32,
    options: &[super::AssignOption],
    pick: usize,
) {
    let picked = options.get(pick).or(options.first());
    let short = picked.is_some_and(|option| !option.paid);
    panel.spawn(block()).with_children(|block| {
        spawn_block_header(block, "Station", "", |slot| {
            spawn_head_figure(slot, "Fee", u64::from(fee_cr), short);
        });
        block.spawn(start_row()).with_children(|line| {
            let labels: Vec<String> = options.iter().map(|option| option.label.clone()).collect();
            if !labels.is_empty() {
                line.spawn((
                    Name::new(SHIPS_ASSIGN_PICK),
                    select(labels, pick.min(options.len() - 1), MENU_POPUP_Z),
                ))
                .entry::<Node>()
                .and_modify(|mut node| node.flex_grow = 1.0)
                .entity()
                .observe(
                    |change: On<SelectChanged>, mut runtime: ResMut<ShipsRuntime>| {
                        runtime.assign_pick = change.chosen;
                    },
                );
            }
            let gate = match picked {
                Some(option) if option.paid => VerbGate::Ready,
                _ => VerbGate::Disabled,
            };
            let mut verb = gated_verb(
                line,
                SHIPS_ASSIGN.to_string(),
                ButtonSpec::control("Assign"),
                gate,
            );
            if let Some(option) = picked {
                verb.observe(raise_clicked(StationLedgerCommand::Assign {
                    station: option.station.clone(),
                    ship,
                    run: option.run.clone(),
                }));
            }
        });
    });
}

/// Hire of a hired ship: Repeat and Dismiss.
fn spawn_hire_terms(panel: &mut ChildSpawnerCommands, ship: Entity, repeat: bool) {
    panel.spawn(block()).with_children(|block| {
        block.spawn(block_header("Hire", ""));
        block.spawn(start_row()).with_children(|line| {
            spawn_check(line, SHIPS_REPEAT, repeat, true).observe(raise_clicked(
                HireContractCommand {
                    escort: ship,
                    order: HireOrderType::Repeat(!repeat),
                },
            ));
            line.spawn(Node {
                flex_grow: 1.0,
                ..default()
            });
            gated_verb(
                line,
                SHIPS_DISMISS.to_string(),
                ButtonSpec::control("Dismiss").danger(),
                VerbGate::Ready,
            )
            .observe(raise_clicked(HireContractCommand {
                escort: ship,
                order: HireOrderType::Dismiss,
            }));
        });
    });
}

/// Hire of a worker on offer: the fee per shift, the shift, Repeat and Hire.
fn spawn_offer_hire(
    panel: &mut ChildSpawnerCommands,
    worker: Entity,
    fee_cr: u32,
    shift: &str,
    gate: &VerbGate,
    short: bool,
    repeat: bool,
) {
    panel.spawn(block()).with_children(|block| {
        spawn_block_header(block, "Hire", "", |slot| {
            spawn_head_figure(slot, "Per shift", u64::from(fee_cr), short);
        });
        block.spawn(kv_list()).with_children(|kv| {
            spawn_kv(kv, "Shift", text(shift.to_string(), TextRole::Value));
        });
        block.spawn(start_row()).with_children(|line| {
            spawn_check(line, SHIPS_HIRE_REPEAT, repeat, true).observe(
                |_activate: On<bevy::ui_widgets::Activate>,
                 mut runtime: ResMut<ShipsRuntime>,
                 bank: Option<Res<SoundBank<UiSfx>>>,
                 mut commands: Commands| {
                    runtime.hire_repeat = !runtime.hire_repeat;
                    play_menu_select(&mut commands, bank.as_deref());
                },
            );
            line.spawn(Node {
                flex_grow: 1.0,
                ..default()
            });
            gated_verb(
                line,
                SHIPS_HIRE.to_string(),
                ButtonSpec::control("Hire").primary(),
                gate.clone(),
            )
            .observe(
                move |_activate: On<bevy::ui_widgets::Activate>,
                      runtime: Res<ShipsRuntime>,
                      mut writer: MessageWriter<WorkerDealCommand>| {
                    writer.write(WorkerDealCommand {
                        worker,
                        deal: WorkerDealType::Hire,
                        repeat: runtime.hire_repeat,
                    });
                },
            );
        });
    });
}

/// Buy of an offer: its price, Info and Buy, raising `on_buy`.
fn spawn_buy<M>(
    panel: &mut ChildSpawnerCommands,
    row: &ShipRow,
    hull: Entity,
    price_cr: u64,
    gate: &VerbGate,
    short: bool,
    on_buy: impl IntoEntityObserver<M>,
) {
    panel.spawn(block()).with_children(|block| {
        spawn_block_header(block, "Buy", "", |slot| {
            spawn_head_figure(slot, "Price", price_cr, short);
        });
        block.spawn(start_row()).with_children(|line| {
            spawn_hull_info_button(
                line,
                SHIPS_INFO.to_string(),
                hull,
                format!("{} {}", row.name, dash(&row.hull.full())),
            );
            line.spawn(Node {
                flex_grow: 1.0,
                ..default()
            });
            gated_verb(
                line,
                SHIPS_BUY.to_string(),
                ButtonSpec::control("Buy"),
                gate.clone(),
            )
            .observe(on_buy);
        });
    });
}
