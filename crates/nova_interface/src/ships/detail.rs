//! The Ships pane's detail panel: the picked row's head, its name and
//! state, then every verb the row has. The table holds the row's figures, so
//! the detail repeats none of them.
//!
//! - Every row: Info, which shows the ship's hull in the Hull pane: the
//!   controlled ship's to edit, any other live ship's read-only (`hull_info`),
//!   off with the hover `Out of sector` for a ship frozen with its sector.
//!   Switch ([`ShipSwitchCommand`]) stands at the row's end while the player
//!   may move to the hull: a fleet ship, hired or owned, an owned hull parked
//!   at a station, or a station's ship, together with the controlled hull.
//! - Every ship the player owns or hires, on a station's books or in the
//!   fleet: Job, its job lit. A press on the lit option sends nothing. An own
//!   ship has Mine, Trade, Patrol, Idle and Fleet; a hire has Fleet only. A
//!   run its station cannot fly is off.
//! - A ship homed at a station: another station job puts it on that run
//!   ([`StationLedgerCommand::Job`]); Mine starts on the nearest rock of any
//!   ore ([`StationLedgerCommand::Ore`]); Fleet takes it into the fleet
//!   ([`StationLedgerCommand::Release`]), off with the hover
//!   [`OUT_OF_SECTOR`] while it is frozen with its sector and
//!   [`FLEET_FULL`](super::FLEET_FULL) while the fleet is full. While the
//!   player owns two stations or more, Station moves it to another
//!   ([`StationLedgerCommand::Move`]). A miner's Ore list, Nearest then each
//!   ore a rock in reach of its station yields, changes the target; a kept
//!   ore with no rock in reach shows off. A trader's Trade targets
//!   (`targets`) follow.
//! - A ship in the fleet: a station job homes it on that run at the nearest
//!   owned station ([`StationLedgerCommand::Assign`]), off with the hover
//!   [`NEEDS_STATION`] while the player owns none. Order, Follow or Hold,
//!   shows its fleet order lit ([`FleetOrderCommand`]): Hold stops it,
//!   Follow ends a Hold.
//! - A hired ship in the fleet: From and the Shift bar of the time left,
//!   its hover the shift length and fee; Hire with Dismiss
//!   ([`HireDismissCommand`]). A hire renews each shift while the player can
//!   pay; a shift the player cannot pay ends it like Dismiss.
//! - A worker for hire: Hire, beside its fee and the shift. Hire asks once:
//!   a confirm and a cancel take its place, and the confirm raises
//!   [`WorkerDealCommand`], whose handler plans the deal again.

use bevy::{
    picking::hover::Hovered,
    prelude::*,
    ui_widgets::{Activate, Button},
};
use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::prelude::*;
use nova_sound::prelude::{SoundBank, UiSfx};
use nova_ui::{prelude::*, theme::UiColorType};
use nova_world_base::prelude::{
    FleetOrderCommand, FleetOrderType, HullRenameTargetType, StationLedgerCommand,
};

use super::{
    raise, raise_clicked, spawn_hull_info_button, targets::spawn_targets, HireRead, OreChoice,
    ShipJobType, ShipRow, ShipRowKindType, ShipsRuntime, NEEDS_STATION, OUT_OF_SECTOR,
};
use crate::{
    deals::{ShipSwitchCommand, WorkerDealCommand},
    hull::HullSubjectType,
    icons::InterfaceIcons,
    pane::gated_verb,
    rename::{rename_title, RenamePlaceType},
};

/// The name prefix of a fleet ship's Order option; its word follows:
/// `Follow` or `Hold`.
pub const SHIPS_ORDER_PREFIX: &str = "ShipsOrder-";
/// The name of a station ship's Station select.
pub const SHIPS_STATION: &str = "ShipsStation";
/// The name of a hired ship's Dismiss.
pub const SHIPS_DISMISS: &str = "ShipsDismiss";
/// The name of an offer's Hire.
pub const SHIPS_HIRE: &str = "ShipsHire";
/// The name of the confirm that stands in Hire's place while it asks.
pub const SHIPS_HIRE_CONFIRM: &str = "ShipsHireConfirm";
/// The name of the cancel beside the confirm while Hire asks.
pub const SHIPS_HIRE_CANCEL: &str = "ShipsHireCancel";
/// The name of the Info row's Switch.
pub const SHIPS_SWITCH: &str = "ShipsSwitch";
/// The name of the Info row's Info.
pub const SHIPS_INFO: &str = "ShipsInfo";
/// The name prefix of a ship's Job option; its word follows.
pub const SHIPS_WORKER_JOB_PREFIX: &str = "ShipsWorkerJob-";
/// The name prefix of a row of a miner's Ore list; `Nearest` or the ore's
/// item id follows.
pub const SHIPS_ORE_PREFIX: &str = "ShipsOre-";
/// The note of the Ore list's Nearest row.
const NEAREST_NOTE: &str = "Nearest rock of any ore";
/// The note and hover of an Ore list row with no rock in reach.
const NO_ROCK: &str = "No rock in reach";

/// The hull a row's title renames: a ship of the player's own, never a hire
/// or an offer.
fn rename_target(kind: &ShipRowKindType) -> Option<HullRenameTargetType> {
    match kind {
        ShipRowKindType::Worker { worker, .. } => Some(HullRenameTargetType::Body(worker.clone())),
        ShipRowKindType::Fleet {
            ship, hire: None, ..
        } => Some(HullRenameTargetType::Live(*ship)),
        ShipRowKindType::Parked { rename, .. } => rename.clone(),
        _ => None,
    }
}

/// Switch to the row's live root `hull`, while the rule allows it: none while
/// it is hidden.
fn spawn_switch(status: &mut ChildSpawnerCommands, hull: Option<Entity>, switch: &VerbGate) {
    let Some(target) = hull else {
        return;
    };
    if matches!(switch, VerbGate::Hidden) {
        return;
    }
    gated_verb(
        status,
        SHIPS_SWITCH.to_string(),
        ButtonSpec::control("Switch").primary(),
        switch.clone(),
    )
    .observe(raise(ShipSwitchCommand { target }));
}

/// What the detail shows: the picked row and the pane state its verbs read.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DetailView {
    pub(crate) row: ShipRow,
    pub(crate) hire_confirm: bool,
}

/// The detail's head: the name, then the status at the end. A long name ends
/// in an ellipsis.
fn head_tracks() -> Node {
    Node {
        display: Display::Grid,
        grid_template_columns: vec![RepeatedGridTrack::flex(1, 1.0), RepeatedGridTrack::auto(1)],
        align_items: AlignItems::Center,
        column_gap: px(metrics::GAP),
        min_height: px(metrics::CONTROL_H),
        flex_shrink: 0.0,
        ..default()
    }
}

/// The head's name cell, which cuts its one-line text to fit.
fn head_cell() -> impl Bundle {
    (
        Node {
            min_width: px(0),
            overflow: Overflow::clip(),
            ..default()
        },
        Pickable::IGNORE,
    )
}

/// The Info row: Info, then Switch at its end.
fn spawn_info_row(panel: &mut ChildSpawnerCommands, row: &ShipRow) {
    let switch = match &row.kind {
        ShipRowKindType::Worker { switch, .. }
        | ShipRowKindType::Fleet { switch, .. }
        | ShipRowKindType::Parked { switch, .. } => switch.clone(),
        ShipRowKindType::Hire { .. } => VerbGate::Hidden,
    };
    panel.spawn(start_row()).with_children(|line| {
        match row.live_hull() {
            Some(_) if row.controlled() => {
                spawn_hull_info_button(
                    line,
                    SHIPS_INFO.to_string(),
                    HullSubjectType::Player,
                    String::new(),
                );
            }
            Some(hull) => {
                spawn_hull_info_button(
                    line,
                    SHIPS_INFO.to_string(),
                    HullSubjectType::Info(hull),
                    format!("{} {}", row.name, dash(&row.hull.full())),
                );
            }
            None => {
                gated_verb(
                    line,
                    SHIPS_INFO.to_string(),
                    ButtonSpec::control("Info"),
                    VerbGate::Disabled,
                )
                .insert(Tooltip(OUT_OF_SECTOR.to_string()));
            }
        }
        line.spawn(Node {
            flex_grow: 1.0,
            ..default()
        });
        spawn_switch(line, row.live_hull(), &switch);
    });
}

/// Spawn the detail of `view` into the panel.
pub(crate) fn spawn_detail(
    panel: &mut ChildSpawnerCommands,
    view: &DetailView,
    icons: &InterfaceIcons,
) {
    let row = &view.row;
    panel.spawn(head_tracks()).with_children(|head| {
        match rename_target(&row.kind) {
            Some(target) => {
                head.spawn(rename_title(target, &row.name, RenamePlaceType::Ships));
            }
            None => {
                head.spawn(head_cell()).with_child((
                    DetailName,
                    text_toned(row.name.clone(), TextRole::Title, UiColorType::Text),
                    TextLayout::new(Justify::Left, LineBreak::NoWrap),
                    EllipsisText(row.name.clone()),
                ));
            }
        }
        head.spawn(Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: px(metrics::GAP_S),
            justify_self: JustifySelf::End,
            ..default()
        })
        .with_children(|status| {
            if row.hired {
                status.spawn(tag("Hired", UiColorType::Accent));
            }
            let mut chip = status.spawn(state_chip(row.state, row.chip));
            // The chip spawns unpickable; the hover takes it.
            if let Some(hint) = &row.state_hint {
                chip.insert((
                    Tooltip(hint.clone()),
                    Pickable {
                        should_block_lower: false,
                        is_hoverable: true,
                    },
                ));
            }
        });
    });
    spawn_info_row(panel, row);
    match &row.kind {
        ShipRowKindType::Worker { .. } => {
            spawn_worker(panel, row, icons);
        }
        ShipRowKindType::Fleet {
            ship,
            order,
            hire,
            home,
            ..
        } => {
            if let Some(hire) = hire {
                panel
                    .spawn(kv_list())
                    .with_children(|kv| spawn_hire_kv(kv, hire));
            }
            let mut jobs = Vec::new();
            if hire.is_none() {
                match home {
                    Some((station, runs)) => {
                        jobs.extend(runs.iter().map(|(job, run)| {
                            let press = match run {
                                Some(run) => JobPressType::Raise(StationLedgerCommand::Assign {
                                    station: station.clone(),
                                    ship: *ship,
                                    run: run.clone(),
                                }),
                                None => JobPressType::Off(None),
                            };
                            (*job, press)
                        }));
                    }
                    None => jobs.extend(
                        STATION_JOBS.map(|job| (job, JobPressType::Off(Some(NEEDS_STATION)))),
                    ),
                }
            }
            jobs.push((ShipJobType::Fleet, JobPressType::Lit));
            panel.spawn(block()).with_children(|block| {
                block.spawn(block_header("Job", ""));
                block
                    .spawn(start_row())
                    .with_children(|line| spawn_job_segment(line, jobs));
                block
                    .spawn(start_row())
                    .with_children(|line| spawn_order_segment(line, *ship, order));
            });
            if hire.is_some() {
                spawn_hire_terms(panel, *ship);
            }
        }
        ShipRowKindType::Parked { .. } => {}
        ShipRowKindType::Hire {
            worker,
            fee_cr,
            shift,
            hire,
            short,
            ..
        } => {
            spawn_offer_hire(
                panel,
                OfferHire {
                    worker: *worker,
                    fee_cr: *fee_cr,
                    shift,
                    gate: hire,
                    short: *short,
                },
                view.hire_confirm,
            );
        }
    }
}

/// From and the Shift bar of a hire: it fills with the time left, and its
/// hover gives the shift length and the renewal fee.
fn spawn_hire_kv(kv: &mut ChildSpawnerCommands, hire: &HireRead) {
    spawn_kv(kv, "From", text(dash(&hire.from), TextRole::Value));
    spawn_kv(
        kv,
        "Shift",
        (
            Node {
                align_items: AlignItems::Center,
                column_gap: px(8),
                flex_grow: 1.0,
                ..default()
            },
            Tooltip(format!(
                "{} of {} left. Renews for {} cr.",
                hire.left, hire.shift, hire.fee_cr
            )),
        ),
    )
    .with_children(|value| {
        value
            .spawn((
                Node {
                    flex_grow: 1.0,
                    min_width: px(0),
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_child(bar(hire.fill, UiColorType::Text));
        value.spawn((
            text(format!("{} left", hire.left), TextRole::Value),
            TextLayout::new(Justify::Right, LineBreak::NoWrap),
            Pickable::IGNORE,
        ));
    });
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

/// A row of controls at the block's start.
fn start_row() -> Node {
    Node {
        flex_wrap: FlexWrap::Wrap,
        row_gap: px(metrics::GAP),
        ..control_row(JustifyContent::FlexStart)
    }
}

/// The station jobs, in Job order.
const STATION_JOBS: [ShipJobType; 4] = [
    ShipJobType::Mine,
    ShipJobType::Trade,
    ShipJobType::Patrol,
    ShipJobType::Idle,
];

/// What a press on a Job option does.
enum JobPressType {
    /// The ship's job: lit, and a press sends nothing.
    Lit,
    /// Off, with its hover while it has one.
    Off(Option<&'static str>),
    /// A press raises the command.
    Raise(StationLedgerCommand),
}

/// The Job segment: each option with what a press on it does.
fn spawn_job_segment(line: &mut ChildSpawnerCommands, jobs: Vec<(ShipJobType, JobPressType)>) {
    line.spawn(segmented_container()).with_children(|seg| {
        for (job, press) in jobs {
            let mut option = seg.spawn((
                Name::new(format!("{SHIPS_WORKER_JOB_PREFIX}{}", job.word())),
                segmented_option_fit(job.word()),
                ButtonCueType::Owned,
            ));
            match press {
                JobPressType::Lit => {
                    option.insert(Selected);
                }
                JobPressType::Off(why) => {
                    option.insert(bevy::ui::InteractionDisabled);
                    if let Some(why) = why {
                        option.insert(Tooltip(why.to_string()));
                    }
                }
                JobPressType::Raise(command) => {
                    option.observe(raise_clicked(command));
                }
            }
        }
    });
}

/// Order: a fleet ship's Follow and Hold, its order lit. A press on the lit
/// option sends nothing.
fn spawn_order_segment(line: &mut ChildSpawnerCommands, ship: Entity, order: &FleetOrderType) {
    spawn_row_label(line, "Order");
    line.spawn(segmented_container()).with_children(|seg| {
        for (option, word, hint) in [
            (FleetOrderType::Follow, "Follow", "Follow your ship"),
            (FleetOrderType::Hold, "Hold", "Hold position"),
        ] {
            let mut entity = seg.spawn((
                Name::new(format!("{SHIPS_ORDER_PREFIX}{word}")),
                segmented_option_fit(word),
                ButtonCueType::Owned,
                Tooltip(hint.to_string()),
            ));
            if option == *order {
                entity.insert(Selected);
            } else {
                entity.observe(raise_clicked(FleetOrderCommand {
                    ship,
                    order: option,
                }));
            }
        }
    });
}

/// A label at the start of a control row.
fn spawn_row_label(line: &mut ChildSpawnerCommands, label: &str) {
    line.spawn((
        text(label, TextRole::Label),
        TextLayout::new(Justify::Left, LineBreak::NoWrap),
        Pickable::IGNORE,
    ));
}

/// Station: a station ship's select of the owned stations by name, its own
/// picked; another pick raises [`StationLedgerCommand::Move`].
fn spawn_station_select(
    line: &mut ChildSpawnerCommands,
    station: &GeneratedBodyId,
    worker: &GeneratedBodyId,
    stations: &[(GeneratedBodyId, String)],
) {
    spawn_row_label(line, "Station");
    let options = stations.iter().map(|(_, name)| name.clone()).collect();
    let chosen = stations
        .iter()
        .position(|(id, _)| id == station)
        .unwrap_or(0);
    let ids: Vec<GeneratedBodyId> = stations.iter().map(|(id, _)| id.clone()).collect();
    let (station, worker) = (station.clone(), worker.clone());
    line.spawn((
        Name::new(SHIPS_STATION),
        select(options, chosen, MENU_POPUP_Z),
    ))
    .observe(
        move |change: On<SelectChanged>, mut writer: MessageWriter<StationLedgerCommand>| {
            let Some(to) = ids.get(change.chosen).filter(|to| **to != station) else {
                return;
            };
            writer.write(StationLedgerCommand::Move {
                station: station.clone(),
                worker: worker.clone(),
                to: to.clone(),
            });
        },
    );
}

/// A station ship: its Job, Station while the player owns two
/// stations or more, a miner's Ore list, and a trader's Trade targets.
fn spawn_worker(panel: &mut ChildSpawnerCommands, row: &ShipRow, icons: &InterfaceIcons) {
    let ShipRowKindType::Worker {
        station,
        worker,
        jobs,
        fleet_off,
        stations,
        ores,
        targets,
        ..
    } = &row.kind
    else {
        return;
    };
    let mut options: Vec<(ShipJobType, JobPressType)> = jobs
        .iter()
        .map(|(job, run)| {
            let press = match run {
                _ if *job == row.job => JobPressType::Lit,
                // Mine raises Ore: Job would keep the ore the books hold,
                // which may have no rock in reach.
                Some(_) if *job == ShipJobType::Mine => {
                    JobPressType::Raise(StationLedgerCommand::Ore {
                        station: station.clone(),
                        worker: worker.clone(),
                        ore: MineOreType::Nearest,
                    })
                }
                Some(run) => JobPressType::Raise(StationLedgerCommand::Job {
                    station: station.clone(),
                    worker: worker.clone(),
                    run: run.clone(),
                }),
                None => JobPressType::Off(None),
            };
            (*job, press)
        })
        .collect();
    options.push((
        ShipJobType::Fleet,
        match fleet_off {
            Some(why) => JobPressType::Off(Some(why)),
            None => JobPressType::Raise(StationLedgerCommand::Release {
                station: station.clone(),
                worker: worker.clone(),
            }),
        },
    ));
    panel.spawn(block()).with_children(|block| {
        block.spawn(block_header("Job", ""));
        block.spawn(start_row()).with_children(|line| {
            spawn_job_segment(line, options);
        });
        if !stations.is_empty() {
            block.spawn(start_row()).with_children(|line| {
                spawn_station_select(line, station, worker, stations);
            });
        }
    });
    if let Some(ores) = ores {
        spawn_ore_list(panel, station, worker, ores, icons);
    }
    if let Some(targets) = targets {
        spawn_targets(panel, targets, icons);
    }
}

/// Ore: a station miner's Ore list, one row per option of `ores`: Nearest
/// first, then each ore with its item glyph in the ore's own tone. The row
/// of the ore its books keep is lit and sends nothing; a kept ore with no
/// rock in reach is off, dim, and sends nothing; any other row raises its
/// [`StationLedgerCommand::Ore`].
pub(super) fn spawn_ore_list(
    panel: &mut ChildSpawnerCommands,
    station: &GeneratedBodyId,
    worker: &GeneratedBodyId,
    ores: &OreChoice,
    icons: &InterfaceIcons,
) {
    panel.spawn(block()).with_children(|block| {
        block.spawn(block_header("Ore", ""));
        block
            .spawn(Node {
                flex_direction: FlexDirection::Column,
                ..default()
            })
            .with_children(|list| {
                for (index, option) in ores.options.iter().enumerate() {
                    let key = match &option.ore {
                        MineOreType::Nearest => "Nearest".to_string(),
                        MineOreType::Ore(id) => id.to_string(),
                    };
                    let ink = if option.open {
                        UiColorType::Text
                    } else {
                        UiColorType::TextMuted
                    };
                    let mut row =
                        list.spawn((Name::new(format!("{SHIPS_ORE_PREFIX}{key}")), list_row()));
                    if index == ores.chosen {
                        row.insert(Selected);
                    }
                    if !option.open {
                        row.insert(Tooltip(NO_ROCK.to_string()));
                    } else if index != ores.chosen {
                        row.insert((Button, Hovered::default(), ButtonCueType::Owned))
                            .observe(raise_clicked(StationLedgerCommand::Ore {
                                station: station.clone(),
                                worker: worker.clone(),
                                ore: option.ore.clone(),
                            }));
                    }
                    row.with_children(|cells| {
                        if let Some((category, tone)) = option.icon {
                            let tone = if option.open { tone } else { ink };
                            cells.spawn(cell_icon(icons.category(category), tone));
                        }
                        cells.spawn((
                            text_toned(option.label.clone(), TextRole::Body, ink),
                            Node {
                                flex_grow: 1.0,
                                ..default()
                            },
                            Pickable::IGNORE,
                        ));
                        let note = match (&option.ore, option.open) {
                            (_, false) => NO_ROCK,
                            (MineOreType::Nearest, true) => NEAREST_NOTE,
                            (MineOreType::Ore(_), true) => "",
                        };
                        if !note.is_empty() {
                            cells.spawn((
                                text(note, TextRole::Label),
                                TextLayout::new(Justify::Right, LineBreak::NoWrap),
                                Pickable::IGNORE,
                            ));
                        }
                    });
                }
            });
    });
}

/// Hire of the hired escort `escort`: Dismiss.
fn spawn_hire_terms(panel: &mut ChildSpawnerCommands, escort: Entity) {
    panel.spawn(block()).with_children(|block| {
        block.spawn(block_header("Hire", ""));
        block.spawn(start_row()).with_children(|line| {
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
            .observe(raise_clicked(HireDismissCommand { escort }));
        });
    });
}

/// The offer a Hire block hires: the worker, its shift fee and length, the
/// deal's gate, and whether the balance is short of the fee.
struct OfferHire<'a> {
    worker: Entity,
    fee_cr: u32,
    shift: &'a str,
    gate: &'a VerbGate,
    short: bool,
}

/// The hover of an offer's Hire: what the hire does.
const HIRE_HINT: &str = "Joins your fleet and follows you. Each shift renews while you can pay; a shift you cannot pay ends the hire.";

/// Hire of a worker on offer: one line of the fee, red while the balance is
/// short, the shift it pays for, and Hire, which asks: the confirm raises the
/// deal, the cancel puts Hire back. The ask's two icons fit in Hire's box, so
/// the second press of a double click lands on the one under it.
fn spawn_offer_hire(panel: &mut ChildSpawnerCommands, offer: OfferHire, confirm: bool) {
    let OfferHire {
        worker,
        fee_cr,
        shift,
        gate,
        short,
    } = offer;
    panel.spawn(block()).with_children(|block| {
        block.spawn(block_header("Hire", ""));
        block.spawn(pay_line()).with_children(|line| {
            line.spawn(control_row(JustifyContent::FlexStart))
                .with_children(|quote| {
                    quote.spawn((value_unit(cr_digits(u64::from(fee_cr)), "cr"), Short(short)));
                    quote.spawn(dim_line(format!("{shift} shift")));
                });
            line.spawn(Node {
                min_width: px(metrics::VERB_MIN_W),
                ..pay_verbs()
            })
            .with_children(|verbs| {
                if !confirm {
                    gated_verb(
                        verbs,
                        SHIPS_HIRE.to_string(),
                        ButtonSpec::control("Hire").primary(),
                        gate.clone(),
                    )
                    .insert(Tooltip(HIRE_HINT.to_string()))
                    .observe(
                        |_activate: On<Activate>,
                         mut runtime: ResMut<ShipsRuntime>,
                         bank: Option<Res<SoundBank<UiSfx>>>,
                         mut commands: Commands| {
                            runtime.hire_confirm = true;
                            play_menu_select(&mut commands, bank.as_deref());
                        },
                    );
                    return;
                }
                verbs
                    .spawn((
                        Name::new(SHIPS_HIRE_CONFIRM),
                        icon_button(IconButtonType::Confirm, CHECK_GLYPH, "Hire"),
                        ButtonCueType::Owned,
                        gate.clone(),
                    ))
                    .observe(
                        move |_activate: On<Activate>,
                              mut runtime: ResMut<ShipsRuntime>,
                              mut writer: MessageWriter<WorkerDealCommand>| {
                            runtime.hire_confirm = false;
                            writer.write(WorkerDealCommand { worker });
                        },
                    );
                verbs
                    .spawn((
                        Name::new(SHIPS_HIRE_CANCEL),
                        icon_button(IconButtonType::Dismiss, CLOSE_GLYPH, "Cancel"),
                        ButtonCueType::Back,
                    ))
                    .observe(
                        |_activate: On<Activate>, mut runtime: ResMut<ShipsRuntime>| {
                            runtime.hire_confirm = false;
                        },
                    );
            });
        });
    });
}
