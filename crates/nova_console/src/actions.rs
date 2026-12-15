//! The Action commands, and the Jobs and market reads that name their
//! handles: the pane verbs a player could press, run through the operation
//! the verb runs.
//!
//! A command names a row the way the player sees it: an offer by the number
//! `jobs` lists it under, a held job by its `JOB-n`, an item by its name in
//! the seller's list. Each handle is read off the live list when the
//! command runs, never off an earlier read, and the operation then checks
//! its own rules again. Nothing here names an entity or a raw id.

use bevy::prelude::*;
use nova_command::prelude::*;
use nova_events::prelude::ItemTradeType;
use nova_gameplay::prelude::{
    cr_digits, GameItems, GameStates, Jobs, PauseStates, PlayerSpaceshipMarker, ShipInventory,
};
use nova_interface::{
    prelude::{
        jobs_view, listed_goods, market_view, run_job_command, run_trade, trade_refusal_reason,
        JobRowType, JobVerbType, MarketRowView, TradeRefusalType, VerbStateType, VerbView,
    },
    terminal::prelude::NovaOsCloseTransition,
};
use nova_scenario::prelude::{CurrentOutcome, GameStartRoles, ScenarioOutcomeKind};
use nova_ship::prelude::{DockedShip, DockingConnection};

use crate::inspect::table;

const CLASS: CommandClass = CommandClass::Action;

/// Refuse an Action outside live play: off a run, behind the pause menu or
/// the debug window, or after the run's outcome. The command monitor over
/// flight or over the interface is live play: it is where the player types.
/// `None` lets the action run.
pub(crate) fn refuse_out_of_play(world: &World, name: &str) -> Option<CommandResult> {
    let refuse = |why: &str| {
        Some(CommandResult::refused(
            name,
            CLASS,
            format!("{name}: {why}"),
        ))
    };
    let playing = world
        .get_resource::<State<GameStates>>()
        .is_some_and(|state| *state.get() == GameStates::Playing);
    if !playing {
        return refuse("no run is in play; start or load a game first");
    }
    let pause = world
        .get_resource::<State<PauseStates>>()
        .map_or(PauseStates::Unpaused, |state| *state.get());
    // The monitor freezes what it covers; the action judges what is under.
    let under = match pause {
        PauseStates::Commands => world
            .get_resource::<NovaOsCloseTransition>()
            .map_or(PauseStates::Unpaused, |close| close.return_to),
        other => other,
    };
    match under {
        PauseStates::Paused => return refuse("the game is paused; resume it first"),
        PauseStates::Debug => return refuse("the debug window is open; close it first"),
        PauseStates::Unpaused | PauseStates::Interface | PauseStates::Commands => {}
    }
    let outcome = world
        .get_resource::<CurrentOutcome>()
        .and_then(|outcome| outcome.0.as_ref().map(|config| config.outcome));
    match outcome {
        Some(ScenarioOutcomeKind::Victory) => {
            refuse("the run has ended in victory; start or load a game")
        }
        Some(ScenarioOutcomeKind::Defeat) => {
            refuse("the run has ended in defeat; start or load a game")
        }
        None => None,
    }
}

/// A verb as a cell: its word, and why it does not work or what it costs.
fn verb_cell(verb: &VerbView) -> String {
    let hint = |word: String| match verb.hint.as_str() {
        "" => word,
        hint => format!("{word}: {hint}"),
    };
    match verb.state {
        VerbStateType::Ready => hint(verb.verb.to_string()),
        VerbStateType::Disabled => hint(format!("{} (off)", verb.verb)),
        VerbStateType::Tagged | VerbStateType::Refused => {
            hint(format!("{} ({})", verb.verb, verb.tag.unwrap_or_default()))
        }
    }
}

/// The verbs a row lists, the Map icon and the ask steps left out: a
/// command has no map to open and asks nothing.
fn verbs_cell(verbs: &[VerbView]) -> String {
    let cells: Vec<String> = verbs
        .iter()
        .filter(|verb| !matches!(verb.verb, "Map" | "Confirm" | "Back"))
        .map(verb_cell)
        .collect();
    match cells.is_empty() {
        true => "-".to_string(),
        false => cells.join(" | "),
    }
}

/// `jobs`: the Jobs pane's rows as it would list them now, the pane open
/// or not. An offer's number is the handle `job accept` and `job refresh`
/// take; a held job's code is the one `job hand-in` and `job drop` take.
pub fn jobs(world: &mut World) -> CommandResult {
    const READ: CommandClass = CommandClass::ReadOnly;
    let Some(view) = jobs_view(world) else {
        return CommandResult::ok("jobs", READ, "no jobs list")
            .with_rows(vec![TerminalRow::warn("No run lists jobs.")]);
    };
    let mut rows = vec![TerminalRow::info(format!(
        "BOARD ........ {}",
        view.board
            .as_deref()
            .unwrap_or("none: dock at a station that posts jobs")
    ))];
    if view.available.is_empty() {
        rows.push(TerminalRow::output("No offers."));
    } else {
        rows.extend(table(
            &["#", "KIND", "JOB", "LEFT", "REWARD", "VERBS"],
            view.available
                .iter()
                .enumerate()
                .map(|(at, offer)| {
                    vec![
                        (at + 1).to_string(),
                        if offer.hail {
                            format!("{} (hail)", offer.kind)
                        } else {
                            offer.kind.to_string()
                        },
                        offer.title.clone(),
                        offer.time_left.clone(),
                        offer.reward.clone(),
                        verbs_cell(&offer.verbs),
                    ]
                })
                .collect(),
        ));
    }
    if view.assigned.is_empty() {
        rows.push(TerminalRow::output("No held jobs."));
    } else {
        rows.extend(table(
            &["CODE", "KIND", "JOB", "PROGRESS", "REWARD", "VERBS"],
            view.assigned
                .iter()
                .map(|held| {
                    vec![
                        held.code.clone(),
                        held.kind.to_string(),
                        held.title.clone(),
                        held.progress.clone(),
                        held.reward.clone(),
                        verbs_cell(&held.verbs),
                    ]
                })
                .collect(),
        ));
    }
    CommandResult::ok(
        "jobs",
        READ,
        format!(
            "{} offers, {} held",
            view.available.len(),
            view.assigned.len()
        ),
    )
    .with_rows(rows)
}

/// `job accept|refresh|decline <offer>` and `job hand-in|drop <job>`: one
/// Jobs verb on the row the handle names now. A hail row answers through
/// the hail's own answer, as the pane's hail verbs do.
pub fn job(world: &mut World, name: &str, verb: JobVerbType, handle: &str) -> CommandResult {
    let row = match verb {
        JobVerbType::Accept | JobVerbType::Refresh | JobVerbType::Decline => {
            match handle.parse::<usize>() {
                Ok(number) if number >= 1 => JobRowType::Offer(number - 1),
                _ => {
                    return CommandResult::error(
                        name,
                        Some(CLASS),
                        format!(
                            "{name}: '{handle}' is not an offer number; `jobs` numbers them from 1"
                        ),
                    )
                }
            }
        }
        JobVerbType::HandIn | JobVerbType::Drop => JobRowType::Held(handle.to_string()),
    };
    match run_job_command(world, verb, &row) {
        Ok(done) => {
            let code = done
                .code
                .as_deref()
                .map_or_else(String::new, |code| format!("{code} "));
            let detail = match verb {
                JobVerbType::Accept => format!("accepted {code}{}", done.title),
                JobVerbType::HandIn => format!(
                    "handed in {code}{} for {} cr",
                    done.title,
                    cr_digits(done.credits_cr.into())
                ),
                JobVerbType::Drop => format!("dropped {code}{}", done.title),
                JobVerbType::Refresh => format!(
                    "paid {} cr to refresh the offer {}",
                    cr_digits(done.credits_cr.into()),
                    done.title
                ),
                JobVerbType::Decline => format!("declined the hail offer {}", done.title),
            };
            CommandResult::ok(name, CLASS, detail.clone())
                .with_rows(vec![TerminalRow::output(detail)])
        }
        Err(refusal) => CommandResult::refused(name, CLASS, format!("{name}: {}", refusal.reason)),
    }
}

/// A price per lot: `40 cr`, or `40 cr / 10` for a lot of ten.
fn lot_price(price_cr: Option<u32>, lot: u32) -> String {
    match (price_cr, lot) {
        (None, _) => "-".to_string(),
        (Some(price_cr), 1) => format!("{} cr", cr_digits(price_cr.into())),
        (Some(price_cr), lot) => format!("{} cr / {lot}", cr_digits(price_cr.into())),
    }
}

/// `market`: the docked trader's market now, as the Inventory pane deals
/// it: both holds, both balances and the prices.
pub fn market(world: &mut World) -> CommandResult {
    const READ: CommandClass = CommandClass::ReadOnly;
    let view = match market_view(world) {
        Ok(view) => view,
        Err(refusal) => {
            let reason = trade_refusal_reason(ItemTradeType::Buy, &refusal);
            return CommandResult::ok("market", READ, reason.clone())
                .with_rows(vec![TerminalRow::warn(format!("{reason}."))]);
        }
    };
    let mut rows = vec![
        TerminalRow::info(format!("TRADER ....... {}", view.trader)),
        TerminalRow::output(format!(
            "BALANCES ..... trader {} cr / you {} cr",
            cr_digits(view.trader_cr.into()),
            cr_digits(view.own_cr.into())
        )),
    ];
    rows.extend(table(
        &["ITEM", "TRADER", "YOU", "BUY AT", "SELL AT"],
        view.rows
            .iter()
            .map(|row: &MarketRowView| {
                vec![
                    row.item.clone(),
                    row.trader_count.to_string(),
                    row.own_count.to_string(),
                    lot_price(row.ask_cr, row.lot),
                    lot_price(row.bid_cr, row.lot),
                ]
            })
            .collect(),
    ));
    CommandResult::ok("market", READ, format!("{} items", view.rows.len())).with_rows(rows)
}

/// `buy|sell <count> <item>`: the Inventory pane's Buy or Sell confirm on
/// the item the seller lists under that name, at the price quoted now.
pub fn trade(
    world: &mut World,
    name: &str,
    trade: ItemTradeType,
    count: &str,
    item: &str,
) -> CommandResult {
    let Ok(quantity) = count.parse::<u32>() else {
        return CommandResult::error(
            name,
            Some(CLASS),
            format!("{name}: '{count}' is not a whole count"),
        );
    };
    let refused = |refusal: &TradeRefusalType| {
        CommandResult::refused(
            name,
            CLASS,
            format!("{name}: {}", trade_refusal_reason(trade, refusal)),
        )
    };
    let id = match listed_goods(world, trade, item) {
        Ok(id) => id,
        Err(refusal) => return refused(&refusal),
    };
    match run_trade(world, trade, &id, quantity) {
        Ok(done) => {
            let verb = match trade {
                ItemTradeType::Buy => "bought",
                ItemTradeType::Sell => "sold",
            };
            let item = world.get_resource::<GameItems>().map_or_else(
                || item.trim().to_string(),
                |items| items.design(&id).name.clone(),
            );
            let detail = format!(
                "{verb} {} {item} for {} cr",
                done.count,
                cr_digits(done.price_cr.into())
            );
            CommandResult::ok(name, CLASS, detail.clone())
                .with_rows(vec![TerminalRow::output(detail)])
        }
        Err(refusal) => refused(&refusal),
    }
}

/// Publish what the Action and world commands complete against: the codes
/// of the held jobs, the names of the items in the player's hold and in the
/// docked partner's, as the Inventory pane lists both, and the start role
/// ids `world new` takes.
pub(crate) fn publish_action_values(
    mut terminal: ResMut<CommandTerminal>,
    jobs: Option<Res<Jobs>>,
    items: Option<Res<GameItems>>,
    q_player: Query<(Entity, Option<&DockedShip>), With<PlayerSpaceshipMarker>>,
    q_connections: Query<&DockingConnection>,
    q_holds: Query<&ShipInventory>,
    roles: Option<Res<GameStartRoles>>,
) {
    let codes = jobs.map_or_else(Vec::new, |jobs| {
        jobs.held()
            .iter()
            .filter_map(|job| jobs.mark_code(&job.id))
            .collect()
    });
    let goods = items.map_or_else(Vec::new, |items| {
        let Ok((player, docked)) = q_player.single() else {
            return Vec::new();
        };
        let partner = docked
            .and_then(|docked| q_connections.get(docked.connection).ok())
            .map(|connection| {
                if connection.first_ship == player {
                    connection.second_ship
                } else {
                    connection.first_ship
                }
            });
        let mut names: Vec<String> = [Some(player), partner]
            .into_iter()
            .flatten()
            .filter_map(|ship| q_holds.get(ship).ok())
            .flat_map(|hold| {
                hold.stacks()
                    .map(|(item, _)| items.design(item).name.clone())
            })
            .collect();
        names.sort_unstable();
        names.dedup();
        names
    });
    let roles = roles.map_or_else(Vec::new, |roles| {
        roles.iter().map(|role| role.id.to_string()).collect()
    });
    terminal.merge_live_values([
        (live::JOB, codes),
        (live::GOODS, goods),
        (live::ROLE, roles),
    ]);
}
