//! The Ships pane's detail panel: the picked row's head, its figures and
//! every verb the row has.
//!
//! - Every ship the player owns or hires, on a station's books or in the
//!   fleet: Assignment first, `Follow` and each owned station by name, its
//!   home picked. Picking another home Releases a station ship into the
//!   fleet, Moves it to another station ([`StationLedgerCommand::Release`],
//!   [`StationLedgerCommand::Move`]) or Assigns a fleet ship to a station
//!   ([`StationLedgerCommand::Assign`]); Follow is off while a station ship
//!   is frozen with its sector or the fleet is full.
//! - A ship on Follow: Hold and the Dock at list under its Assignment
//!   ([`FleetOrderCommand`]); Follow again ends a Hold or a Dock. It shows no
//!   Job.
//! - A ship homed at a station: Hull, Where, Cargo; its Job, Mine, Trade,
//!   Patrol or Idle ([`StationLedgerCommand::Job`]), a run its station
//!   cannot fly off, with the fee per run and its Repeat
//!   ([`StationLedgerCommand::Repeat`]); a miner's Ore under it, Nearest or
//!   an ore a rock in reach of its station yields; a trader's Trade targets
//!   (`targets`).
//! - A hired ship, in the fleet or homed: From, Shift left, Next shift; Hire
//!   with Repeat and Dismiss ([`HireContractCommand`] in the fleet,
//!   [`StationLedgerCommand::Hire`] homed).
//! - A fleet ship, hired or owned, an owned hull parked at a station, or a
//!   station's ship, while together with the hull the player controls:
//!   Switch ([`ShipSwitchCommand`]).
//! - A worker for hire: Hire with the fee per shift, the shift length and
//!   Repeat ([`WorkerDealCommand`]), and Info.

use bevy::{picking::hover::Hovered, prelude::*, ui_widgets::Button};
use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::prelude::*;
use nova_sound::prelude::{SoundBank, UiSfx};
use nova_ui::{prelude::*, theme::UiColorType};
use nova_world_base::prelude::{
    FleetOrderCommand, FleetOrderType, HullRenameTargetType, StationLedgerCommand,
};

use super::{
    assignment_command, mass_pair, observe_repeat, raise, raise_clicked, spawn_hull_info_button,
    targets::spawn_targets, AssignmentCommandType, HireRead, HomeOption, OreChoice, ShipHomeType,
    ShipJobType, ShipRow, ShipRowKindType, ShipsRuntime, HULL_SHORT,
};
use crate::{
    deals::{ShipSwitchCommand, WorkerDealCommand},
    icons::InterfaceIcons,
    pane::gated_verb,
    rename::{spawn_rename, RenamePlaceType},
};

/// The name prefix of an Assignment option; its label follows: `Follow`
/// or a station's name.
pub const SHIPS_HOME_PREFIX: &str = "ShipsHome-";
/// The name of a fleet ship's Hold.
pub const SHIPS_HOLD: &str = "ShipsHold";
/// The name of a fleet ship's Dock at list.
pub const SHIPS_DOCK: &str = "ShipsDock";
/// The name of the detail's Repeat box: a station run's or a fleet hire's.
pub const SHIPS_REPEAT: &str = "ShipsRepeat";
/// The name of a homed hire's Repeat box.
pub const SHIPS_HIRE_TERMS_REPEAT: &str = "ShipsHireTermsRepeat";
/// The name of a hired ship's Dismiss.
pub const SHIPS_DISMISS: &str = "ShipsDismiss";
/// The name of an offer's Repeat box, read when Hire raises the deal.
pub const SHIPS_HIRE_REPEAT: &str = "ShipsHireRepeat";
/// The name of an offer's Hire.
pub const SHIPS_HIRE: &str = "ShipsHire";
/// The name of a row's Switch.
pub const SHIPS_SWITCH: &str = "ShipsSwitch";
/// The name of an offer's Info.
pub const SHIPS_INFO: &str = "ShipsInfo";
/// The name prefix of a station ship's Job option; its word follows.
pub const SHIPS_WORKER_JOB_PREFIX: &str = "ShipsWorkerJob-";
/// The name of a miner's Ore select.
pub const SHIPS_ORE: &str = "ShipsOre";

/// The hull a row's Rename names: a ship of the player's own, never a hire
/// or an offer.
fn rename_target(kind: &ShipRowKindType) -> Option<HullRenameTargetType> {
    match kind {
        ShipRowKindType::Worker {
            worker, hire: None, ..
        } => Some(HullRenameTargetType::Body(worker.clone())),
        ShipRowKindType::Fleet {
            ship, hire: None, ..
        } => Some(HullRenameTargetType::Live(*ship)),
        ShipRowKindType::Parked { rename, .. } => rename.clone(),
        _ => None,
    }
}

/// The row's last blocks: the Name block of a ship of the player's own,
/// then the Switch to its live root `hull`, while the rule allows it: no
/// verb row at all while it is hidden.
fn spawn_hull_verbs(
    panel: &mut ChildSpawnerCommands,
    row: &ShipRow,
    hull: Option<Entity>,
    switch: &VerbGate,
) {
    if let Some(target) = rename_target(&row.kind) {
        spawn_rename(panel, target, &row.name, RenamePlaceType::Ships);
    }
    let Some(target) = hull else {
        return;
    };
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
            ShipRowKindType::Worker { hire, .. } => {
                if let Some(station) = &row.station {
                    head.spawn(tag(&station.name, UiColorType::Nav));
                }
                if hire.is_some() {
                    head.spawn(tag("Hired", UiColorType::Accent));
                }
                head.spawn(state_chip(row.state, row.chip));
            }
            ShipRowKindType::Fleet { hire: Some(_), .. } => {
                head.spawn(tag("Hired", UiColorType::Accent));
                head.spawn(state_chip(row.state, row.chip));
            }
            ShipRowKindType::Fleet { .. } | ShipRowKindType::Parked { .. } => {
                match &row.station {
                    Some(station) if station.owned.is_some() => {
                        head.spawn(tag(&station.name, UiColorType::Nav));
                    }
                    Some(station) => {
                        head.spawn(tag(&station.name, UiColorType::TextSecondary));
                    }
                    None => {
                        head.spawn(tag("No station", UiColorType::TextSecondary));
                    }
                }
                head.spawn(state_chip(row.state, row.chip));
            }
            ShipRowKindType::Hire { .. } => {
                head.spawn(tag(row.job.word(), UiColorType::Accent));
                if let Some(station) = &row.station {
                    head.spawn(tag(&station.name, UiColorType::TextSecondary));
                }
            }
        });
    match &row.kind {
        ShipRowKindType::Worker { .. } => {
            spawn_worker(panel, row, icons);
        }
        ShipRowKindType::Fleet {
            ship,
            order,
            hire,
            docks,
            homes,
            switch,
        } => {
            panel.spawn(kv_list()).with_children(|kv| match hire {
                Some(hire) => spawn_hire_kv(kv, hire),
                None => {
                    spawn_hull_kv(kv, row);
                    spawn_where_kv(kv, row);
                    spawn_condition_kv(kv, row);
                }
            });
            spawn_assignment(
                panel,
                &row.kind,
                homes,
                &ShipHomeType::Follow,
                Some((*ship, order, docks.as_slice())),
            );
            if let Some(hire) = hire {
                spawn_hire_terms(panel, HireTermsType::Escort(*ship), hire.repeat);
            }
            spawn_hull_verbs(panel, row, Some(*ship), switch);
        }
        ShipRowKindType::Parked { hull, switch, .. } => {
            panel.spawn(kv_list()).with_children(|kv| {
                spawn_hull_kv(kv, row);
                spawn_where_kv(kv, row);
                spawn_cargo_kv(kv, row);
            });
            spawn_hull_verbs(panel, row, *hull, switch);
        }
        ShipRowKindType::Hire {
            worker,
            fee_cr,
            shift,
            run,
            hire,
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
                row,
                *worker,
                *fee_cr,
                shift,
                hire,
                *short,
                view.hire_repeat,
            );
        }
    }
}

/// From, Shift left and Next shift of a hire.
fn spawn_hire_kv(kv: &mut ChildSpawnerCommands, hire: &HireRead) {
    spawn_kv(kv, "From", text(dash(&hire.from), TextRole::Value));
    spawn_kv(kv, "Shift left", text(hire.left.clone(), TextRole::Value));
    spawn_kv(
        kv,
        "Next shift",
        value_unit(cr_digits(u64::from(hire.fee_cr)), "cr"),
    );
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

/// A station ship: Hull, Where, Cargo, a hire's terms; its Assignment;
/// its Job with the fee and Repeat; a hire's Repeat and Dismiss; a trader's
/// Trade targets.
fn spawn_worker(panel: &mut ChildSpawnerCommands, row: &ShipRow, icons: &InterfaceIcons) {
    let ShipRowKindType::Worker {
        station,
        worker,
        fee_cr,
        repeat,
        hire,
        homes,
        jobs,
        ores,
        targets,
        hull,
        switch,
    } = &row.kind
    else {
        return;
    };
    panel.spawn(kv_list()).with_children(|kv| {
        spawn_hull_kv(kv, row);
        spawn_where_kv(kv, row);
        spawn_cargo_kv(kv, row);
        spawn_condition_kv(kv, row);
        if let Some(hire) = hire {
            spawn_hire_kv(kv, hire);
        }
    });
    spawn_assignment(
        panel,
        &row.kind,
        homes,
        &ShipHomeType::Station(station.clone()),
        None,
    );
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
        if let Some(ores) = ores {
            block
                .spawn(start_row())
                .with_children(|line| spawn_ore_select(line, station, worker, ores, icons));
        }
    });
    if let Some(hire) = hire {
        spawn_hire_terms(
            panel,
            HireTermsType::Homed {
                station: station.clone(),
                worker: worker.clone(),
            },
            hire.repeat,
        );
    }
    if let Some(targets) = targets {
        spawn_targets(panel, targets, icons);
    }
    spawn_hull_verbs(panel, row, *hull, switch);
}

/// Ore: a station ship's Ore select, Nearest and each ore in reach of its
/// station with its item glyph in the ore's own tone, the ore its books
/// keep picked; another pick with a rock in reach raises its
/// [`StationLedgerCommand::Ore`].
fn spawn_ore_select(
    line: &mut ChildSpawnerCommands,
    station: &GeneratedBodyId,
    worker: &GeneratedBodyId,
    ores: &OreChoice,
    icons: &InterfaceIcons,
) {
    line.spawn((
        text("Ore", TextRole::Label),
        TextLayout::new(Justify::Left, LineBreak::NoWrap),
        Pickable::IGNORE,
    ));
    let options = ores
        .options
        .iter()
        .map(|option| {
            let icon = option.icon.map(|(category, tone)| SelectIcon {
                image: icons.category(category),
                tone,
            });
            (option.label.clone(), icon)
        })
        .collect();
    let picks: Vec<Option<MineOreType>> = ores
        .options
        .iter()
        .map(|option| option.open.then(|| option.ore.clone()))
        .collect();
    let (station, worker, chosen) = (station.clone(), worker.clone(), ores.chosen);
    line.spawn((
        Name::new(SHIPS_ORE),
        select_icons(options, ores.chosen, MENU_POPUP_Z),
    ))
    .observe(
        move |change: On<SelectChanged>, mut writer: MessageWriter<StationLedgerCommand>| {
            if change.chosen == chosen {
                return;
            }
            let Some(Some(ore)) = picks.get(change.chosen) else {
                return;
            };
            writer.write(StationLedgerCommand::Ore {
                station: station.clone(),
                worker: worker.clone(),
                ore: ore.clone(),
            });
        },
    );
}

/// Assignment: `Follow` and each owned station, `current` picked, an option
/// the ship cannot take now off; picking another raises its
/// [`assignment_command`]. A ship on Follow (`orders`) also has Hold, lit
/// while it holds, and the Dock at list under it; Follow, picked, ends a
/// Hold or a Dock.
fn spawn_assignment(
    panel: &mut ChildSpawnerCommands,
    kind: &ShipRowKindType,
    homes: &[HomeOption],
    current: &ShipHomeType,
    orders: Option<(Entity, &FleetOrderType, &[(GeneratedBodyId, String)])>,
) {
    panel.spawn(block()).with_children(|block| {
        block.spawn(block_header("Assignment", ""));
        block.spawn(start_row()).with_children(|line| {
            line.spawn(segmented_container()).with_children(|seg| {
                for option in homes {
                    let mut entity = seg.spawn((
                        Name::new(format!("{SHIPS_HOME_PREFIX}{}", option.label)),
                        segmented_option_fit(&option.label),
                        ButtonCueType::Owned,
                    ));
                    if option.home == *current {
                        entity.insert(Selected);
                    }
                    if !option.open {
                        entity.insert(bevy::ui::InteractionDisabled);
                        continue;
                    }
                    match assignment_command(kind, &option.home) {
                        Some(AssignmentCommandType::Ledger(command)) => {
                            entity.observe(raise_clicked(command));
                        }
                        Some(AssignmentCommandType::Fleet(command)) => {
                            entity.observe(raise_clicked(command));
                        }
                        None => {}
                    }
                }
            });
        });
        if let Some((ship, order, docks)) = orders {
            block
                .spawn(start_row())
                .with_children(|line| spawn_orders(line, ship, order, docks));
        }
    });
}

/// Hold, lit while the ship holds, and the Dock at list.
fn spawn_orders(
    line: &mut ChildSpawnerCommands,
    ship: Entity,
    order: &FleetOrderType,
    docks: &[(GeneratedBodyId, String)],
) {
    let mut spec = ButtonSpec::control("Hold");
    if *order == FleetOrderType::Hold {
        spec = spec.primary();
    }
    gated_verb(line, SHIPS_HOLD.to_string(), spec, VerbGate::Ready).observe(raise_clicked(
        FleetOrderCommand {
            ship,
            order: FleetOrderType::Hold,
        },
    ));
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
            move |change: On<SelectChanged>, mut writer: MessageWriter<FleetOrderCommand>| {
                let Some(station) = change.chosen.checked_sub(1).and_then(|at| stations.get(at))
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
}

/// Whose hire a Hire block's Repeat and Dismiss change.
enum HireTermsType {
    /// A hired escort in the fleet, by its root.
    Escort(Entity),
    /// A hire homed at an owned station, on its books.
    Homed {
        station: GeneratedBodyId,
        worker: GeneratedBodyId,
    },
}

impl HireTermsType {
    /// The Repeat box's name: the fleet hire's is the detail's one Repeat.
    fn repeat_name(&self) -> &'static str {
        match self {
            Self::Escort(_) => SHIPS_REPEAT,
            Self::Homed { .. } => SHIPS_HIRE_TERMS_REPEAT,
        }
    }

    /// Make `button` raise `order` for this hire.
    fn observe(&self, button: &mut EntityCommands, order: HireOrderType) {
        match self {
            Self::Escort(escort) => {
                button.observe(raise_clicked(HireContractCommand {
                    escort: *escort,
                    order,
                }));
            }
            Self::Homed { station, worker } => {
                button.observe(raise_clicked(StationLedgerCommand::Hire {
                    station: station.clone(),
                    worker: worker.clone(),
                    order,
                }));
            }
        }
    }
}

/// Hire of a hired ship: Repeat and Dismiss.
fn spawn_hire_terms(panel: &mut ChildSpawnerCommands, terms: HireTermsType, repeat: bool) {
    panel.spawn(block()).with_children(|block| {
        block.spawn(block_header("Hire", ""));
        block.spawn(start_row()).with_children(|line| {
            let mut check = spawn_check(line, terms.repeat_name(), repeat, true);
            terms.observe(&mut check, HireOrderType::Repeat(!repeat));
            line.spawn(Node {
                flex_grow: 1.0,
                ..default()
            });
            let mut dismiss = gated_verb(
                line,
                SHIPS_DISMISS.to_string(),
                ButtonSpec::control("Dismiss").danger(),
                VerbGate::Ready,
            );
            terms.observe(&mut dismiss, HireOrderType::Dismiss);
        });
    });
}

/// Hire of a worker on offer: the fee per shift, the shift, Info, Repeat
/// and Hire.
#[expect(
    clippy::too_many_arguments,
    reason = "one block reading the row, the worker, the fee, the shift, the gate, the balance and Repeat"
)]
fn spawn_offer_hire(
    panel: &mut ChildSpawnerCommands,
    row: &ShipRow,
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
            spawn_hull_info_button(
                line,
                SHIPS_INFO.to_string(),
                worker,
                format!("{} {}", row.name, dash(&row.hull.full())),
            );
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
                        repeat: runtime.hire_repeat,
                    });
                },
            );
        });
    });
}
