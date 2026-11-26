//! The Management pane's "Workers" block: the docked station's workers on
//! offer, and the Buy and Hire actions.
//!
//! While the ship is docked at a living station that offers Refit and the
//! station has workers standing by ([`StationWorkersOnOffer`]: docked there, or flying no order
//! close by), each worker is a card: its own model turning
//! (`hull_preview`), its name, its length, its hull price, Buy, and Hire
//! labelled with one shift's fee. Buy and Hire are each disabled while the
//! fleet is full or the balance is short of their price; the hull price
//! paints Danger while it is short. A station whose side is not the
//! player's (its civilization no Ally) refuses every deal: both are
//! disabled beside an `ALLIES ONLY` tag. A click raises a
//! [`WorkerDealCommand`]; [`apply_station_worker_deal_commands`] plans it
//! with [`plan_worker_deal`], moves the credits, and raises the
//! [`WorkerJoinRequest`] the scenario crate makes the escort from.
//!
//! The block shows while it has a card. A hired escort's Repeat and
//! Dismiss are on its row of the Management list (`detail`), from anywhere.
//!
//! Touch this module when changing what the block shows or what a deal
//! moves.

use bevy::{prelude::*, ui_widgets::Activate};
use nova_events::prelude::{CreditChangeCauseType, EntityId};
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;
use nova_ui::prelude::{metrics, spawn_block, ButtonSpec, VerbGate};

use super::{
    offer_cell, offer_rows, shipyard::hull_length_text, spawn_card_foot, spawn_hull_card_head,
    spawn_hull_info_button, ManagementRuntime,
};
use crate::{
    icons::InterfaceIcons,
    pane::{gated_verb, ActionOutcomeType},
    ship::{ResolvedSite, StationSite},
};

/// A request to buy or hire the docked station's worker `worker`, raised by
/// a Buy or Hire button of the "Workers" block.
#[derive(Message, Clone, Copy, Debug)]
pub struct WorkerDealCommand {
    /// The worker's ship root.
    pub worker: Entity,
    /// Buy or hire.
    pub deal: WorkerDealType,
}

/// The block container, hidden while the refit gate does not hold or it
/// has no card.
#[derive(Component)]
pub(crate) struct StationEscortList;

/// The cards inside [`StationEscortList`], and what they were built from,
/// so they respawn only when one changes.
#[derive(Component, Default)]
pub(crate) struct StationEscortRows {
    rows: Vec<WorkerRow>,
}

impl StationEscortRows {
    /// The workers on offer the rows list, in list order.
    pub(crate) fn workers(&self) -> impl Iterator<Item = Entity> + '_ {
        self.rows.iter().map(|row| row.worker)
    }
}

/// One worker on offer as the block shows it.
#[derive(Clone, Debug, PartialEq)]
struct WorkerRow {
    worker: Entity,
    name: String,
    length: String,
    hull_cr: u64,
    fee_cr: u32,
    /// The balance is short of the hull price.
    short: bool,
    /// How Buy answers the row.
    buy: VerbGate,
    /// How Hire answers the row.
    hire: VerbGate,
}

/// How Buy or Hire answers a refused deal: hidden off a refit dock, tagged
/// when the civilization is no ally, disabled while the fleet is full or
/// the balance is short or would not fit.
fn deal_gate(refusal: Option<&WorkerDealRefusalType>) -> VerbGate {
    match refusal {
        None => VerbGate::Ready,
        Some(WorkerDealRefusalType::NotDocked | WorkerDealRefusalType::NoRefitService) => {
            VerbGate::Hidden
        }
        Some(WorkerDealRefusalType::NotAllied) => VerbGate::Tagged("ALLIES ONLY"),
        Some(
            WorkerDealRefusalType::FleetFull { .. }
            | WorkerDealRefusalType::InsufficientCredits { .. }
            | WorkerDealRefusalType::CreditOverflow,
        ) => VerbGate::Disabled,
    }
}

/// The workers the block reads: each one's name and design.
type WorkerQuery<'w, 's> = Query<'w, 's, (&'static Name, &'static ShipDesignSections)>;

/// The fleet the block reads: each escort's slot and name.
type FleetQuery<'w, 's> =
    Query<'w, 's, (&'static AIFollow, &'static Name), With<PlayerFleetMarker>>;

/// The [`FLEET_SIDES`] entries the escorts of `player` hold, as
/// [`plan_worker_deal`] reads them.
///
/// # Panics
///
/// On an escort whose side is not one of [`FLEET_SIDES`]: invalid content.
fn held_sides(player: Entity, q_fleet: &FleetQuery) -> Vec<Vec3> {
    q_fleet
        .iter()
        .filter(|(follow, _)| follow.leader == player)
        .map(|(follow, name)| {
            assert!(
                FLEET_SIDES.contains(&follow.side),
                "fleet: escort {name} flies side {}, not one of FLEET_SIDES",
                follow.side
            );
            follow.side
        })
        .collect()
}

/// Plan `deal` at `price` for the resolved player ship. The partner is
/// allied while it flies the player's side: an Ally civilization's station.
fn plan_offer(
    resolved: &ResolvedSite<'_>,
    deal: WorkerDealType,
    price: u64,
    held: &[Vec3],
    q_credits: &Query<&ShipCredits>,
    q_sides: &Query<&Allegiance>,
) -> Result<WorkerDealPlan, WorkerDealRefusalType> {
    let own_cr = q_credits
        .get(resolved.player)
        .expect("the player ship carries ShipCredits")
        .0;
    let partner = resolved.partner.and_then(|(partner, offers, _)| {
        Some(WorkerDealPartner {
            offers,
            allied: q_sides.get(partner).ok() == Some(&Allegiance::Player),
            credits_cr: q_credits.get(partner).ok()?.0,
        })
    });
    plan_worker_deal(deal, price, partner, held, own_cr)
}

/// Build the "Workers" block under the hull list: its heading and the cards
/// [`update_station_escort_list`] fills.
pub(crate) fn spawn_station_escort_list(panel: &mut ChildSpawnerCommands) {
    let mut list = spawn_block(panel, "Workers", StationEscortList);
    list.entry::<Node>()
        .and_modify(|mut node| node.display = Display::None);
    list.with_children(|list| {
        list.spawn((
            StationEscortRows::default(),
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: px(metrics::GAP),
                ..default()
            },
        ));
    });
}

/// Show the block while the refit gate holds and it has a card, and respawn
/// its rows when an offer, a price, a refusal or the fleet changes.
#[expect(
    clippy::too_many_arguments,
    reason = "one system reading the hulls, the prices, the site, the balances, the sides, the fleet, the icons and the list"
)]
pub(crate) fn update_station_escort_list(
    mut commands: Commands,
    items: Option<Res<GameItems>>,
    table: Option<Res<GamePriceTable>>,
    site: StationSite,
    on_offer: StationWorkersOnOffer,
    q_workers: WorkerQuery,
    q_credits: Query<&ShipCredits>,
    q_sides: Query<&Allegiance>,
    q_fleet: FleetQuery,
    icons: Res<InterfaceIcons>,
    mut q_list: Query<&mut Node, With<StationEscortList>>,
    mut q_rows: Query<(Entity, &mut StationEscortRows)>,
) {
    let Ok(mut list) = q_list.single_mut() else {
        return;
    };
    let Ok((rows_entity, mut shown)) = q_rows.single_mut() else {
        return;
    };
    let resolved = if site.gate(StationServiceType::Refit) {
        site.resolve(StationServiceType::Refit)
    } else {
        None
    };
    let mut rows = Vec::new();
    if let (Some(resolved), Some(items), Some(table)) = (resolved, items, table) {
        if let Some((partner, ..)) = resolved.partner {
            let held = held_sides(resolved.player, &q_fleet);
            rows = on_offer
                .of(partner)
                .into_iter()
                .filter_map(|worker| {
                    let (name, design) = q_workers.get(worker).ok()?;
                    let hull_cr = worker_hull_cr(&items, &design.0);
                    let fee_cr = worker_hire_fee_cr(&table.0.stations, &items, &design.0);
                    let plan = |deal, price| {
                        plan_offer(&resolved, deal, price, &held, &q_credits, &q_sides).err()
                    };
                    let buy = plan(WorkerDealType::Buy, hull_cr);
                    let hire = plan(WorkerDealType::Hire, u64::from(fee_cr));
                    Some(WorkerRow {
                        worker,
                        name: name.to_string(),
                        length: hull_length_text(&design.0),
                        hull_cr,
                        fee_cr,
                        short: matches!(
                            buy,
                            Some(WorkerDealRefusalType::InsufficientCredits { .. })
                        ),
                        buy: deal_gate(buy.as_ref()),
                        hire: deal_gate(hire.as_ref()),
                    })
                })
                .collect();
        }
    }
    let display = if rows.is_empty() {
        Display::None
    } else {
        Display::Flex
    };
    if list.display != display {
        list.display = display;
    }
    if shown.rows == rows {
        return;
    }
    commands.entity(rows_entity).despawn_children();
    commands.entity(rows_entity).with_children(|parent| {
        parent.spawn(offer_rows()).with_children(|cards| {
            for (index, row) in rows.iter().enumerate() {
                cards.spawn(offer_cell()).with_children(|cell| {
                    spawn_hull_card_head(cell, row.worker, &row.name, &row.length);
                    spawn_card_foot(cell, &icons, Some((row.hull_cr, row.short)), |verbs| {
                        spawn_hull_info_button(
                            verbs,
                            format!("EscortInfo-{index}"),
                            row.worker,
                            format!("{}  {}, {}", row.name, row.length, cr_text(row.hull_cr)),
                        );
                        gated_verb(
                            verbs,
                            format!("EscortBuy-{index}"),
                            ButtonSpec::control("Buy"),
                            row.buy.clone(),
                        )
                        .observe(on_deal_button(row.worker, WorkerDealType::Buy));
                        gated_verb(
                            verbs,
                            format!("EscortHire-{index}"),
                            ButtonSpec::control(format!("Hire {}", cr_text(row.fee_cr))),
                            row.hire.clone(),
                        )
                        .observe(on_deal_button(row.worker, WorkerDealType::Hire));
                    });
                });
            }
        });
    });
    shown.rows = rows;
}

/// Raise a [`WorkerDealCommand`] for `worker` when its Buy or Hire button is
/// clicked. The press is silent: the outcome plays the one cue.
fn on_deal_button(
    worker: Entity,
    deal: WorkerDealType,
) -> impl FnMut(On<Activate>, MessageWriter<WorkerDealCommand>) {
    move |_activate, mut deals| {
        deals.write(WorkerDealCommand { worker, deal });
    }
}

/// Apply [`WorkerDealCommand`]s by the [`plan_worker_deal`] rule.
///
/// A buy charges the hull price with `EscortBuy` credit changes on both
/// sides and queues one `EscortBought` report. A hire charges one shift's
/// fee with an `EscortHire` credit change on the player's ship only, queues
/// one `EscortHired` report, and starts the [`HireContract`]'s first shift
/// ([`StationEconomyRule::patrol_shift_seconds`] long) now. Either raises
/// the [`WorkerJoinRequest`] that makes the escort. A refusal changes
/// nothing and plays the deny cue, and so does a worker the station no
/// longer offers: it left on its run since the block was built.
///
/// # Panics
///
/// On a worker with no name, design or scenario id: a generated ship
/// carries all three. On an escort whose side is not one of
/// [`FLEET_SIDES`].
#[expect(
    clippy::too_many_arguments,
    reason = "one system reading the catalogs, the clock, the site, the fleet, the ids, the sides and both balances"
)]
#[expect(
    clippy::type_complexity,
    reason = "both balances and report queues in one query"
)]
pub(crate) fn apply_station_worker_deal_commands(
    mut messages: MessageReader<WorkerDealCommand>,
    mut runtime: ResMut<ManagementRuntime>,
    mut commands: Commands,
    (items, table, clock): (
        Option<Res<GameItems>>,
        Option<Res<GamePriceTable>>,
        Res<WorldClock>,
    ),
    site: StationSite,
    q_workers: WorkerQuery,
    q_ids: Query<&EntityId>,
    q_sides: Query<&Allegiance>,
    q_fleet: FleetQuery,
    // The offer reads a worker's balance; the payment writes the player's
    // and the station's.
    mut q_credits: ParamSet<(
        StationWorkersOnOffer,
        Query<&ShipCredits>,
        Query<(&mut ShipCredits, &mut ShipInventoryReports)>,
    )>,
) {
    if messages.is_empty() {
        return;
    }
    let (Some(resolved), Some(items), Some(table)) =
        (site.resolve(StationServiceType::Refit), items, table)
    else {
        messages.clear();
        return;
    };
    // One deal per frame: the second would plan against a fleet whose new
    // escort has not spawned yet and take the same side.
    let Some(command) = messages.read().last().copied() else {
        return;
    };
    let Some((station, ..)) = resolved.partner else {
        runtime.cue.raise(ActionOutcomeType::Refused);
        return;
    };
    if !q_credits.p0().includes(station, command.worker) {
        debug!(
            "nova_interface: refused: {:?} is no longer on offer",
            command.worker
        );
        runtime.cue.raise(ActionOutcomeType::Refused);
        return;
    }
    let (name, design) = q_workers
        .get(command.worker)
        .unwrap_or_else(|_| panic!("deal: worker {:?} has no name or design", command.worker));
    let name = name.to_string();
    let escort = q_ids
        .get(command.worker)
        .unwrap_or_else(|_| panic!("deal: worker {:?} has no scenario id", command.worker))
        .0
        .clone();
    let held = held_sides(resolved.player, &q_fleet);
    let rule = &table.0.stations;
    let fee_cr = worker_hire_fee_cr(rule, &items, &design.0);
    let price = match command.deal {
        WorkerDealType::Buy => worker_hull_cr(&items, &design.0),
        WorkerDealType::Hire => u64::from(fee_cr),
    };
    let plan = match plan_offer(
        &resolved,
        command.deal,
        price,
        &held,
        &q_credits.p1(),
        &q_sides,
    ) {
        Ok(plan) => plan,
        Err(refusal) => {
            debug!("nova_interface: refused: {refusal:?}");
            runtime.cue.raise(ActionOutcomeType::Refused);
            return;
        }
    };
    let mut q_credits = q_credits.p2();
    let Ok([(mut own_cr, mut own_reports), (mut station_cr, mut station_reports)]) =
        q_credits.get_many_mut([resolved.player, station])
    else {
        panic!("deal: the player ship and station {station:?} each carry credits");
    };
    let contract = match command.deal {
        WorkerDealType::Buy => {
            own_reports.change_credits(&mut own_cr, plan.own_cr, CreditChangeCauseType::EscortBuy);
            station_reports.change_credits(
                &mut station_cr,
                plan.station_cr,
                CreditChangeCauseType::EscortBuy,
            );
            own_reports.0.push(ShipInventoryReport::EscortBought {
                escort,
                hull: name,
                price_cr: plan.price_cr,
            });
            None
        }
        WorkerDealType::Hire => {
            own_reports.change_credits(&mut own_cr, plan.own_cr, CreditChangeCauseType::EscortHire);
            own_reports.0.push(ShipInventoryReport::EscortHired {
                escort,
                hull: name,
                price_cr: plan.price_cr,
            });
            Some(HireContract::first_shift(
                fee_cr,
                f64::from(rule.patrol_shift_seconds),
                clock.play_seconds,
            ))
        }
    };
    runtime.cue.raise(ActionOutcomeType::Done);
    commands.trigger(WorkerJoinRequest {
        entity: resolved.player,
        station,
        worker: command.worker,
        side: plan.side,
        contract,
    });
}
