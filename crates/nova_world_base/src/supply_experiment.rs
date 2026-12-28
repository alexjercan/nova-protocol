//! EXPERIMENT (#947): station-issued Supply trips for the miners of a public
//! station. Measurement candidate only, not a balance rollout.
//!
//! Inactive unless a fixture inserts [`SupplyExperiment`] and
//! [`StationSupplyBook`], or a debug build runs with
//! [`SUPPLY_EXPERIMENT_ENV`] set: with neither, [`drive_worker_runs`] flies
//! every miner exactly as before. No save writes the book, and the world's
//! `Cleanup` empties it, so a Load or a new world starts with no open trip.
//! Remove this module, its hooks in `station_fleet`, the variable and its
//! roster and doc rows when #944 lands a shipped design, or when the owner
//! rejects it.
//!
//! The rules are the #945/#946 draft, with its experiment assumptions:
//!
//! - D2: an ore's need is its authored market target.
//! - D3: the most undersupplied ore first, by fraction of target, compared by
//!   integer cross-multiply; a tie goes to the lower item id.
//! - C3: [`SupplyExperiment::reserve_g`] of the station's free room stays
//!   free both when a trip issues and when it is handed in.
//!
//! A trip is a reservation, not cargo: it counts as inbound for its whole
//! count until its hand-in closes it, live or frozen. The hand-in rechecks
//! actual stock and room, moves what the station needs and has room for, and
//! closes the trip in the same call. What stays aboard is surplus. The worker
//! leaves anyway and never waits docked for room. Undocked with surplus and
//! no trip, every [`WORKER_RETRY`] of play, it takes the first of:
//!
//! 1. home, when home would take one unit;
//! 2. a market in trade reach that buys one unit, by the traders' own
//!    `market_for_cargo` and `sell`; then home, where it hands in the price;
//! 3. a new trip, only when the trip's whole load and [`pulse_allowance_g`]
//!    fit in the hold's actual free grams. With no provable allowance it
//!    takes none ([`SupplyLogType::Refused`]). An empty worker takes a trip
//!    by the same rule.
//!
//! It never dumps cargo, and an owned station's worker, the only one with a
//! Nearest or explicit ore, flies no Supply trip.
//!
//! Attribution: a trip snapshots the worker's hold at issue
//! ([`SupplyTrip::aboard`]). It counts what the mining owner reports its
//! beams cut into the hold ([`MinedIntoHold`], [`SupplyTrip::cut`]) apart
//! from what its cargo intakes take in ([`CargoCanisterTaken`],
//! [`SupplyTrip::picked_up`]). Only the cut of the trip's ore is progress
//! ([`SupplyTrip::progress`]). No count comes from a hold delta: a pickup
//! and a cut add to the same hold. Ore the hold had no room for is owed to
//! the rock and is neither cut nor aboard; a later pickup of it is a pickup.
//! The hand-in logs what was aboard at issue, cut, picked up, accepted and
//! kept ([`SupplyLogType::Ended`]). The driver never issues a trip for an
//! ore the worker carries: home would take that ore first (rule 1 above),
//! by the same shortfall and headroom.
//!
//! Stop rule ([`stop_supply_cuts`]): before every frame's beams can pulse,
//! a worker cutting for a trip stops its helm when the trip's ore is cut to
//! its count, or when its hold's free grams no longer cover
//! [`pulse_allowance_g`] ([`SupplyLogType::Halted`]). A halted trip flies
//! home and hands in what it has: a partial hand-in. So a pickup can take
//! the room the beams need only up to that line, and then no beam pulses.
//!
//! Release: a trip is voided exactly once, by stable id, on evidence only.
//!
//! - Loss ([`release_supply_trips_on_loss`]): an `ondestroyed` or
//!   `onneutralized` naming a worker voids its trip; naming a station, every
//!   trip of it. The subject is the body's generated id, so it matches the
//!   book while the body is live, frozen or already gone.
//! - Live ineligibility ([`release_ineligible_supply_trips`]): a live
//!   station that is no longer living or that the player owns voids
//!   every trip of it. A live worker that the player flies, holds in
//!   the fleet or owns, that is no longer living or AI-flown, or that no
//!   longer mines for the trip's station voids its trip.
//! - A body that is absent is no evidence: a freeze despawns it, and a
//!   component removal or a despawn never voids a trip.
//!
//! Not covered: a site with no rock of the trip's ore left (the trip is
//! voided), Save/Load, owned stations, and a hold write other than a cut or
//! a pickup between the stop rule and the pulse in one frame: the stop rule
//! keeps a second pulse of room as margin, but no order covers such a
//! writer, so the allowance is not proven against it.
//!
//! [`drive_worker_runs`]: crate::station_fleet::drive_worker_runs
//! [`WORKER_RETRY`]: crate::station_fleet::WORKER_RETRY

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use nova_events::prelude::{
    EventKind, GameEvent, GeneratedBodyId, OnDestroyedEvent, OnNeutralizedEvent,
};
use nova_gameplay::prelude::{
    ActiveEngineRules, DerelictShipMarker, GameItems, ItemDesignId, NeutralizedMarker,
    OwnedShipMarker, OwnedStationMarker, PlayerFleetMarker, PlayerSpaceshipMarker, ShipInventory,
    SpaceshipRootMarker, StationAssignment, StationDelivered, StationMarker, WorkerRunType,
};
use nova_scenario::prelude::{AsteroidDesignId, AsteroidMarker, MinedIntoHold};
use nova_ship::prelude::{
    cancel_ship_order, AISpaceshipMarker, CargoCanisterTaken, MiningSectionSystems, SectionKind,
    ShipDesignSections, ShipHelmOrder,
};

use crate::{
    jobs::event_subject,
    station_fleet::{mine_key, StationFleetSystems},
};

/// The harness switch of the experiment: a debug build run with it set to a
/// gram count arms [`SupplyExperiment`] with that headroom. A value that is
/// no `u32` panics at boot. A build without the `debug` feature never reads
/// it.
pub const SUPPLY_EXPERIMENT_ENV: &str = "NOVA_EXPERIMENT_SUPPLY_RESERVE_G";

/// Arm the experiment from [`SUPPLY_EXPERIMENT_ENV`], if it is set.
#[cfg(feature = "debug")]
pub(crate) fn build(app: &mut App) {
    let Ok(value) = std::env::var(SUPPLY_EXPERIMENT_ENV) else {
        return;
    };
    let reserve_g: u32 = value.parse().unwrap_or_else(|_| {
        panic!("{SUPPLY_EXPERIMENT_ENV}='{value}' is no gram count: the experiment refuses to boot")
    });
    warn!("supply experiment: armed by {SUPPLY_EXPERIMENT_ENV} with {reserve_g} g of headroom");
    app.insert_resource(SupplyExperiment { reserve_g })
        .init_resource::<StationSupplyBook>()
        .add_systems(
            Update,
            clear_supply_book.in_set(nova_world::prelude::NovaWorldSystems::Cleanup),
        );
    install(app);
}

/// The counters, the releases and the stop rule of an armed experiment.
///
/// [`stop_supply_cuts`] runs before [`MiningSectionSystems`], whose
/// emitter drive turns a released beam off before `MiningSystems` pulses in
/// the same frame, and before [`StationFleetSystems`], so the driver reads a
/// halt in the frame it lands. The order makes the queued cancel land at the
/// sync point between them. [`release_ineligible_supply_trips`] runs before
/// both, so neither reads a trip it voids.
#[cfg_attr(
    not(any(feature = "debug", test)),
    expect(dead_code, reason = "only an armed experiment installs it")
)]
pub(crate) fn install(app: &mut App) {
    app.add_observer(count_supply_cut)
        .add_observer(count_supply_pickup)
        .add_observer(release_supply_trips_on_loss)
        .add_systems(
            Update,
            (release_ineligible_supply_trips, stop_supply_cuts)
                .chain()
                .before(MiningSectionSystems)
                .before(StationFleetSystems),
        );
}

/// Drop every open trip when the world clears, as the station ledgers are.
#[cfg(feature = "debug")]
fn clear_supply_book(mut book: ResMut<StationSupplyBook>) {
    if !book.trips.is_empty() {
        info!("supply experiment: the world clears; its open trips go with it");
        book.trips.clear();
    }
}

/// The experiment switch and its fixture headroom. A fixture inserts it with
/// [`StationSupplyBook`]; nothing in the shipped game does.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SupplyExperiment {
    /// Grams of station room a trip leaves free at issue and at hand-in (C3).
    pub reserve_g: u32,
}

/// One open trip: the station's serial and what it asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SupplyTrip {
    /// Per station, from 1, never reused.
    pub serial: u64,
    /// The ore the station asked for.
    pub ore: ItemDesignId,
    /// The units reserved as inbound.
    pub count: u32,
    /// The worker's hold when the trip issued: carried stock, not gained on
    /// this trip.
    pub aboard: BTreeMap<ItemDesignId, u32>,
    /// Per item, the units the worker's beams cut into its hold on this
    /// trip, as [`MinedIntoHold`] reports them.
    pub cut: BTreeMap<ItemDesignId, u32>,
    /// Per item, the units the worker's cargo intakes took in on this trip,
    /// as [`CargoCanisterTaken`] reports them. Never progress.
    pub picked_up: BTreeMap<ItemDesignId, u32>,
    /// Whether [`stop_supply_cuts`] stopped the helm short of the count for
    /// room: the trip cuts no more and flies home.
    pub halted: bool,
}

impl SupplyTrip {
    /// The units of the trip's ore cut on this trip. The helm stops when it
    /// reaches [`Self::count`].
    pub fn progress(&self) -> u32 {
        self.cut.get(&self.ore).copied().unwrap_or(0)
    }
}

/// Per item counts, in id order, zero counts left out.
pub type SupplyStacks = Vec<(ItemDesignId, u32)>;

/// A book entry, kept for a fixture to assert.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SupplyLogType {
    /// A trip opened. `reserved_g` is the station's open total after it.
    Issued {
        station: GeneratedBodyId,
        worker: GeneratedBodyId,
        trip: SupplyTrip,
        reserved_g: u64,
    },
    /// A trip's hand-in closed it. `reserved_g` is the station's open total
    /// just before the close. Per item, `trip.aboard` plus `trip.cut` plus
    /// `trip.picked_up` is what the worker docked with, as long as nothing
    /// else wrote its hold, and `accepted` plus `kept` is the same stock
    /// after the hand-in. `kept` is retained stock of any source; `trip.cut`
    /// alone is what was mined.
    Ended {
        station: GeneratedBodyId,
        worker: GeneratedBodyId,
        trip: SupplyTrip,
        reserved_g: u64,
        accepted: SupplyStacks,
        kept: SupplyStacks,
    },
    /// [`stop_supply_cuts`] stopped a trip's helm short of its count:
    /// `free_g` no longer covered `allowance_g`, or no allowance is known.
    Halted {
        station: GeneratedBodyId,
        worker: GeneratedBodyId,
        serial: u64,
        free_g: u32,
        allowance_g: Result<u64, &'static str>,
    },
    /// A worker with no open trip handed surplus in.
    Surplus {
        station: GeneratedBodyId,
        worker: GeneratedBodyId,
        accepted: SupplyStacks,
        kept: SupplyStacks,
    },
    /// A worker handed home the price of surplus it sold at a market.
    Paid {
        station: GeneratedBodyId,
        worker: GeneratedBodyId,
        credits_cr: u32,
    },
    /// A worker takes no trip: the station would issue `wanted` against its
    /// `free_g`, but `allowance_g` is unknown or leaves no room for one
    /// unit.
    Refused {
        station: GeneratedBodyId,
        worker: GeneratedBodyId,
        wanted: (ItemDesignId, u32),
        free_g: u32,
        allowance_g: Result<u64, &'static str>,
    },
    /// A trip closed with no hand-in: its station stopped living, or no rock
    /// of its ore is left in reach.
    Voided {
        station: GeneratedBodyId,
        worker: GeneratedBodyId,
        serial: u64,
    },
}

/// Every open trip, keyed by station, then by worker. Not saved.
#[derive(Resource, Default, Debug)]
pub struct StationSupplyBook {
    trips: BTreeMap<GeneratedBodyId, BTreeMap<GeneratedBodyId, SupplyTrip>>,
    serials: BTreeMap<GeneratedBodyId, u64>,
    /// Every issue, end, surplus hand-in, payment, refusal and void, in
    /// order.
    pub log: Vec<SupplyLogType>,
}

impl StationSupplyBook {
    /// The open trip of `worker` for `station`.
    pub fn trip(&self, station: &GeneratedBodyId, worker: &GeneratedBodyId) -> Option<&SupplyTrip> {
        self.trips.get(station)?.get(worker)
    }

    /// Every open trip of `station`, by worker.
    pub fn open(
        &self,
        station: &GeneratedBodyId,
    ) -> impl Iterator<Item = (&GeneratedBodyId, &SupplyTrip)> {
        self.trips.get(station).into_iter().flatten()
    }

    /// The grams `station`'s open trips reserve, leaving out `except`'s.
    pub fn reserved_g(
        &self,
        items: &GameItems,
        station: &GeneratedBodyId,
        except: Option<&GeneratedBodyId>,
    ) -> u64 {
        self.open(station)
            .filter(|(worker, _)| Some(*worker) != except)
            .map(|(_, trip)| items.design(&trip.ore).stack_mass_g(trip.count))
            .sum()
    }

    fn inbound(
        &self,
        station: &GeneratedBodyId,
        ore: &ItemDesignId,
        except: Option<&GeneratedBodyId>,
    ) -> u32 {
        self.open(station)
            .filter(|(worker, trip)| Some(*worker) != except && &trip.ore == ore)
            .map(|(_, trip)| trip.count)
            .sum()
    }

    /// Open a trip for `worker`, which carries `aboard` now.
    ///
    /// # Panics
    ///
    /// When `worker` already holds an open trip of `station`, or carries
    /// the trip's ore: home takes a carried ore it is short of before any
    /// trip issues, so such a trip would count carried stock twice.
    pub(crate) fn issue(
        &mut self,
        items: &GameItems,
        station: &GeneratedBodyId,
        worker: &GeneratedBodyId,
        (ore, count): (ItemDesignId, u32),
        aboard: &ShipInventory,
    ) -> SupplyTrip {
        assert!(
            self.trip(station, worker).is_none(),
            "supply experiment: '{worker}' already holds a trip of '{station}'"
        );
        assert_eq!(
            aboard.count(&ore),
            0,
            "supply experiment: '{station}' would issue '{worker}' a trip of '{ore}' it carries"
        );
        let serial = self.serials.entry(station.clone()).or_default();
        *serial += 1;
        let trip = SupplyTrip {
            serial: *serial,
            ore,
            count,
            aboard: stacks(aboard).into_iter().collect(),
            cut: BTreeMap::new(),
            picked_up: BTreeMap::new(),
            halted: false,
        };
        self.trips
            .entry(station.clone())
            .or_default()
            .insert(worker.clone(), trip.clone());
        let reserved_g = self.reserved_g(items, station, None);
        info!(
            "supply experiment: '{station}' issues trip {} to '{worker}': {} x {}, {reserved_g} g \
             reserved; aboard {:?}",
            trip.serial, trip.ore, trip.count, trip.aboard
        );
        self.log.push(SupplyLogType::Issued {
            station: station.clone(),
            worker: worker.clone(),
            trip: trip.clone(),
            reserved_g,
        });
        trip
    }

    fn trip_mut(
        &mut self,
        station: &GeneratedBodyId,
        worker: &GeneratedBodyId,
    ) -> Option<&mut SupplyTrip> {
        self.trips.get_mut(station)?.get_mut(worker)
    }

    /// Record that [`stop_supply_cuts`] stopped `worker`'s trip of
    /// `station` with `free_g` free against `allowance_g`.
    fn halt(
        &mut self,
        station: &GeneratedBodyId,
        worker: &GeneratedBodyId,
        free_g: u32,
        allowance_g: Result<u64, &'static str>,
    ) {
        let trip = self
            .trip_mut(station, worker)
            .expect("only an open trip halts");
        trip.halted = true;
        let serial = trip.serial;
        info!(
            "supply experiment: '{worker}' halts trip {serial} of '{station}' at {} of {} cut: \
             {free_g} g free, stop allowance {allowance_g:?}",
            trip.progress(),
            trip.count
        );
        self.log.push(SupplyLogType::Halted {
            station: station.clone(),
            worker: worker.clone(),
            serial,
            free_g,
            allowance_g,
        });
    }

    fn close(&mut self, station: &GeneratedBodyId, worker: &GeneratedBodyId) -> Option<SupplyTrip> {
        let trips = self.trips.get_mut(station)?;
        let trip = trips.remove(worker);
        if trips.is_empty() {
            self.trips.remove(station);
        }
        trip
    }

    /// Record `worker`'s payment of `credits_cr` to `station`.
    pub(crate) fn paid(
        &mut self,
        station: &GeneratedBodyId,
        worker: &GeneratedBodyId,
        credits_cr: u32,
    ) {
        info!(
            "supply experiment: '{worker}' hands {credits_cr} cr of surplus sales to '{station}'"
        );
        self.log.push(SupplyLogType::Paid {
            station: station.clone(),
            worker: worker.clone(),
            credits_cr,
        });
    }

    /// Record that `worker` takes no trip though `station` would issue
    /// `wanted`.
    pub(crate) fn refuse(
        &mut self,
        station: &GeneratedBodyId,
        worker: &GeneratedBodyId,
        wanted: (ItemDesignId, u32),
        free_g: u32,
        allowance_g: Result<u64, &'static str>,
        quiet: bool,
    ) {
        if !quiet {
            info!(
                "supply experiment: '{worker}' refuses trip {} x {} of '{station}': {free_g} g \
                 free, stop allowance {allowance_g:?}",
                wanted.0, wanted.1
            );
        }
        self.log.push(SupplyLogType::Refused {
            station: station.clone(),
            worker: worker.clone(),
            wanted,
            free_g,
            allowance_g,
        });
    }

    /// Close every open trip of `station` with no hand-in.
    fn void_station(&mut self, station: &GeneratedBodyId, why: &str) {
        let workers: Vec<GeneratedBodyId> = self.open(station).map(|(id, _)| id.clone()).collect();
        for worker in workers {
            self.void(station, &worker, why);
        }
    }

    /// Close `worker`'s trip of `station` with no hand-in. A trip already
    /// closed logs nothing: each trip is voided at most once.
    pub(crate) fn void(&mut self, station: &GeneratedBodyId, worker: &GeneratedBodyId, why: &str) {
        if let Some(trip) = self.close(station, worker) {
            warn!(
                "supply experiment: '{station}' voids trip {} of '{worker}': {why}",
                trip.serial
            );
            self.log.push(SupplyLogType::Voided {
                station: station.clone(),
                worker: worker.clone(),
                serial: trip.serial,
            });
        }
    }
}

/// The station's side of a plan or a recheck: what it keeps, what it holds
/// and who asks.
pub(crate) struct SupplyStation<'a> {
    pub(crate) id: &'a GeneratedBodyId,
    pub(crate) target: &'a BTreeMap<ItemDesignId, u32>,
    pub(crate) hold: &'a ShipInventory,
}

fn short(
    station: &SupplyStation,
    book: &StationSupplyBook,
    ore: &ItemDesignId,
    except: Option<&GeneratedBodyId>,
) -> u32 {
    station
        .target
        .get(ore)
        .copied()
        .unwrap_or(0)
        .saturating_sub(station.hold.count(ore))
        .saturating_sub(book.inbound(station.id, ore, except))
}

fn headroom_g(
    items: &GameItems,
    station: &SupplyStation,
    book: &StationSupplyBook,
    except: Option<&GeneratedBodyId>,
    reserve_g: u32,
) -> u64 {
    u64::from(station.hold.free_g(items))
        .saturating_sub(book.reserved_g(items, station.id, except))
        .saturating_sub(u64::from(reserve_g))
}

fn stacks(hold: &ShipInventory) -> SupplyStacks {
    hold.stacks()
        .filter(|(_, count)| *count > 0)
        .map(|(item, count)| (item.clone(), count))
        .collect()
}

/// The trip a Ready worker with `capacity_g` of hold takes: the most
/// undersupplied ore of `candidates` (D3) with a count above zero, capped by
/// its shortfall, the worker's hold and the station's headroom (C3). `None`
/// when no ore is short or nothing fits.
pub(crate) fn plan_supply_trip(
    items: &GameItems,
    station: &SupplyStation,
    book: &StationSupplyBook,
    candidates: &BTreeSet<ItemDesignId>,
    capacity_g: u32,
    reserve_g: u32,
) -> Option<(ItemDesignId, u32)> {
    let room_g = headroom_g(items, station, book, None, reserve_g);
    let mut best: Option<(&ItemDesignId, u32, u32)> = None;
    for ore in candidates {
        let need = station.target.get(ore).copied().unwrap_or(0);
        let short = short(station, book, ore, None);
        let mass_g = u64::from(items.design(ore).mass_g.max(1));
        let fits = (u64::from(capacity_g) / mass_g).min(room_g / mass_g);
        let count = u64::from(short).min(fits) as u32;
        if count == 0 {
            continue;
        }
        // Candidates come in id order, so a tie keeps the lower id.
        let better = best.is_none_or(|(_, best_short, best_need)| {
            u64::from(short) * u64::from(best_need) > u64::from(best_short) * u64::from(need)
        });
        if better {
            best = Some((ore, short, need));
        }
    }
    let (ore, _, _) = best?;
    let mass_g = u64::from(items.design(ore).mass_g.max(1));
    let fits = (u64::from(capacity_g) / mass_g).min(room_g / mass_g);
    Some((
        ore.clone(),
        (u64::from(short(station, book, ore, None)).min(fits)) as u32,
    ))
}

/// Pulses of each mining section the stop rule keeps room for.
///
/// [`stop_supply_cuts`] reads the hold before every frame's pulse, after
/// that frame's intake pickups (`FixedUpdate` runs before `Update`) and
/// after every earlier frame's cuts and their [`MinedIntoHold`] counts
/// (applied by the end of the frame that cut). Its cancel lands before the
/// emitter drive, so a pulse lands only in a frame whose check passed, and
/// `pulse_mining_beams` pulses a deployed section at most once a frame: one
/// pulse needs room after the check. The second is margin for a hold write
/// in `Update` between the check and the pulse that no order covers.
pub const STOP_PULSES: u64 = 2;

/// The room a worker with `sections` keeps free while it cuts for a trip,
/// at any rock of `designs`: per mining section,
/// [`STOP_PULSES`] pulses, each flipping at most `(floor(2r) + 1)^3` field
/// corners for a carve radius of `r` cells (the lattice points one sphere
/// can hold), each corner rolling every table of the rock once at the most
/// each entry can give.
///
/// # Errors
///
/// With no provable bound, the reason: no design sections, no mining
/// section, an invalid mining config, no rock in reach, a rock no engine
/// handler names, or a sum past `u64`. The caller then issues no trip, and
/// [`stop_supply_cuts`] halts an open one.
pub fn pulse_allowance_g<'a>(
    items: &GameItems,
    nova: Option<&ActiveEngineRules>,
    sections: Option<&ShipDesignSections>,
    designs: impl IntoIterator<Item = &'a AsteroidDesignId>,
) -> Result<u64, &'static str> {
    let sections = sections.ok_or("the worker has no design sections")?;
    let nova = nova.ok_or("the world has no .nova tables")?;
    let mut corners: u64 = 0;
    for section in &sections.0 {
        let SectionKind::Mining(config) = &section.config.kind else {
            continue;
        };
        config
            .validate()
            .map_err(|_| "a mining section has an invalid config")?;
        let span = (2.0 * f64::from(config.carve_radius_cells)).floor() as u64 + 1;
        corners = span
            .checked_pow(3)
            .and_then(|each| each.checked_mul(STOP_PULSES))
            .and_then(|each| corners.checked_add(each))
            .ok_or("the corner bound passes u64")?;
    }
    if corners == 0 {
        return Err("the worker has no mining section");
    }
    let mut corner_g: Option<u64> = None;
    for design in designs {
        let tables = nova
            .asteroid_mined_tables(design.as_str())
            .ok_or("a rock in reach has no engine handler")?;
        let mut grams: u64 = 0;
        for table in tables {
            let mass = |item: &str| u64::from(items.design(&ItemDesignId::from(item)).mass_g);
            let mut fixed: u64 = 0;
            let mut drawn: u64 = 0;
            let mut weight: u64 = 0;
            for entry in &table.body.items {
                let entry_g = entry
                    .qty
                    .max
                    .checked_mul(mass(entry.item.as_str()))
                    .ok_or("a table entry passes u64")?;
                match entry.weight {
                    None => fixed = fixed.checked_add(entry_g).ok_or("a table passes u64")?,
                    Some(each) => {
                        weight += u64::from(each);
                        drawn = drawn.max(entry_g);
                    }
                }
            }
            let rolled = if weight > 0 {
                drawn
                    .checked_mul(u64::from(table.body.rolls))
                    .ok_or("a table passes u64")?
            } else {
                0
            };
            grams = fixed
                .checked_add(rolled)
                .and_then(|table_g| grams.checked_add(table_g))
                .ok_or("a table passes u64")?;
        }
        corner_g = Some(corner_g.unwrap_or(0).max(grams));
    }
    corner_g
        .ok_or("no rock is in reach")?
        .checked_mul(corners)
        .ok_or("the allowance passes u64")
}

/// The designs of `rocks` that can pay a mining reward.
pub(crate) fn yielding_designs<'a>(
    nova: Option<&ActiveEngineRules>,
    rocks: impl IntoIterator<Item = &'a AsteroidDesignId>,
) -> BTreeSet<&'a AsteroidDesignId> {
    rocks
        .into_iter()
        .filter(|design| {
            nova.is_some_and(|nova| nova.asteroid_mined_tables(design.as_str()).is_some())
        })
        .collect()
}

/// Void the trips a body's real loss ends: an `ondestroyed` or
/// `onneutralized` whose subject is a station voids every trip of it, and
/// one whose subject is a worker voids that worker's trip. The subject is
/// the generated id string, so a body that already despawned still matches.
/// A repeat or a second kind of loss for the same body finds no open trip.
#[cfg_attr(
    not(any(feature = "debug", test)),
    expect(dead_code, reason = "only an armed experiment installs it")
)]
fn release_supply_trips_on_loss(event: On<GameEvent>, book: Option<ResMut<StationSupplyBook>>) {
    let Some(mut book) = book else {
        return;
    };
    let why = match event.name() {
        name if name == OnDestroyedEvent::name() => "it was destroyed",
        name if name == OnNeutralizedEvent::name() => "it was neutralized",
        _ => return,
    };
    let Some(subject) = event_subject(&event) else {
        return;
    };
    let mut stations = Vec::new();
    let mut workers = Vec::new();
    for (station, trips) in &book.trips {
        if station.to_string() == subject {
            stations.push(station.clone());
        }
        for worker in trips.keys() {
            if worker.to_string() == subject {
                workers.push((station.clone(), worker.clone()));
            }
        }
    }
    for station in stations {
        book.void_station(&station, &format!("its station {why}"));
    }
    for (station, worker) in workers {
        book.void(&station, &worker, why);
    }
}

/// Void the trips that live state proves can no longer be handed in. Only a
/// live root is judged; an absent one is frozen or gone and proves nothing.
/// A thawed root is whole when a system first sees it: `thaw_ship` inserts
/// the assignment, the run and the root marker in one batch, and the
/// root marker's add observer inserts the controller in the same flush.
#[expect(
    clippy::type_complexity,
    reason = "each live root with its id, assignment and the markers that end a trip"
)]
#[cfg_attr(
    not(any(feature = "debug", test)),
    expect(dead_code, reason = "only an armed experiment installs it")
)]
pub(crate) fn release_ineligible_supply_trips(
    book: Option<ResMut<StationSupplyBook>>,
    stations: Query<
        (
            &GeneratedBodyId,
            Has<DerelictShipMarker>,
            Has<NeutralizedMarker>,
            Has<OwnedStationMarker>,
        ),
        With<StationMarker>,
    >,
    workers: Query<
        (
            &GeneratedBodyId,
            Option<&StationAssignment>,
            (
                Has<AISpaceshipMarker>,
                Has<PlayerSpaceshipMarker>,
                Has<PlayerFleetMarker>,
                Has<OwnedShipMarker>,
                Has<NeutralizedMarker>,
                Has<DerelictShipMarker>,
            ),
        ),
        (With<SpaceshipRootMarker>, Without<StationMarker>),
    >,
) {
    let Some(mut book) = book else {
        return;
    };
    if book.trips.is_empty() {
        return;
    }
    for (id, derelict, neutralized, owned) in &stations {
        if book.open(id).next().is_none() {
            continue;
        }
        if derelict || neutralized {
            book.void_station(id, "its station is no longer living");
        } else if owned {
            book.void_station(id, "the player owns its station");
        }
    }
    for (id, assignment, (ai, player, fleet, owned, neutralized, derelict)) in &workers {
        let open: Vec<GeneratedBodyId> = book
            .trips
            .iter()
            .filter(|(_, trips)| trips.contains_key(id))
            .map(|(station, _)| station.clone())
            .collect();
        for station in open {
            let why = if player {
                "the player flies it"
            } else if fleet {
                "it is in the player's fleet"
            } else if owned {
                "the player owns it"
            } else if neutralized || derelict {
                "it is no longer living"
            } else if !ai {
                "it is no longer AI-flown"
            } else {
                match assignment {
                    None => "it has no assignment",
                    Some(job) if job.station != station => "it works for another station",
                    Some(job) if !matches!(job.run, WorkerRunType::Mine { .. }) => {
                        "it no longer mines"
                    }
                    Some(_) => continue,
                }
            };
            book.void(&station, id, why);
        }
    }
}

/// Count a cut into a Supply worker's hold against its open trip.
#[cfg_attr(
    not(any(feature = "debug", test)),
    expect(dead_code, reason = "only an armed experiment installs it")
)]
fn count_supply_cut(
    cut: On<MinedIntoHold>,
    workers: Query<(&GeneratedBodyId, &StationAssignment)>,
    book: Option<ResMut<StationSupplyBook>>,
) {
    let (Some(mut book), Ok((id, assignment))) = (book, workers.get(cut.entity)) else {
        return;
    };
    let Some(trip) = book.trip_mut(&assignment.station, id) else {
        return;
    };
    for (item, count) in &cut.stacks {
        *trip.cut.entry(item.clone()).or_default() += count;
    }
}

/// Count an intake pickup into a Supply worker's hold against its open
/// trip, apart from its cuts.
#[cfg_attr(
    not(any(feature = "debug", test)),
    expect(dead_code, reason = "only an armed experiment installs it")
)]
fn count_supply_pickup(
    taken: On<CargoCanisterTaken>,
    parents: Query<&ChildOf>,
    workers: Query<(&GeneratedBodyId, &StationAssignment)>,
    book: Option<ResMut<StationSupplyBook>>,
) {
    let Some(mut book) = book else {
        return;
    };
    let Some((id, assignment)) = parents
        .iter_ancestors(taken.entity)
        .find_map(|root| workers.get(root).ok())
    else {
        return;
    };
    let Some(trip) = book.trip_mut(&assignment.station, id) else {
        return;
    };
    for stack in &taken.stacks {
        info!(
            "supply experiment: '{id}' picks up {} x {} on trip {}",
            stack.item, stack.count, trip.serial
        );
        *trip.picked_up.entry(stack.item.clone()).or_default() += stack.count;
    }
}

/// The stop rule: a worker that cuts for an open trip under its Mine order
/// gives the order up when the trip's ore is cut to its count, or, short of
/// it, when its hold's free grams no longer cover [`pulse_allowance_g`] at
/// every live rock a beam can cut. The worker's station need not be live.
/// See [`install`] for its order against the beams.
#[cfg_attr(
    not(any(feature = "debug", test)),
    expect(dead_code, reason = "only an armed experiment installs it")
)]
#[expect(
    clippy::type_complexity,
    reason = "each worker with its id, assignment, order, hold and design"
)]
pub(crate) fn stop_supply_cuts(
    mut commands: Commands,
    items: Res<GameItems>,
    nova: Option<Res<ActiveEngineRules>>,
    book: Option<ResMut<StationSupplyBook>>,
    workers: Query<(
        Entity,
        &GeneratedBodyId,
        &StationAssignment,
        &ShipHelmOrder,
        &ShipInventory,
        Option<&ShipDesignSections>,
    )>,
    rocks: Query<&AsteroidDesignId, With<AsteroidMarker>>,
) {
    let Some(mut book) = book else {
        return;
    };
    let nova = nova.as_deref();
    let designs = yielding_designs(nova, rocks);
    for (worker, id, assignment, order, hold, sections) in &workers {
        if order.key != mine_key(id) {
            continue;
        }
        let Some(trip) = book.trip(&assignment.station, id) else {
            continue;
        };
        if trip.progress() < trip.count && !trip.halted {
            let free_g = hold.free_g(&items);
            let allowance_g = pulse_allowance_g(&items, nova, sections, designs.iter().copied());
            if allowance_g
                .as_ref()
                .is_ok_and(|allowance_g| u64::from(free_g) >= *allowance_g)
            {
                continue;
            }
            book.halt(&assignment.station, id, free_g, allowance_g);
        } else {
            info!(
                "supply experiment: '{id}' cut trip {} to {} of {}: it stops",
                trip.serial,
                trip.progress(),
                trip.count
            );
        }
        commands.queue(move |world: &mut World| cancel_ship_order(world, worker));
    }
}

/// What `worker` docked home may hand in of `carried` now: per item, the
/// trip's ore first and then id order, the least of what it carries, what
/// the station still wants past every other open trip and what fits the
/// headroom those trips and `reserve_g` leave.
pub(crate) fn supply_accept(
    items: &GameItems,
    station: &SupplyStation,
    book: &StationSupplyBook,
    worker: &GeneratedBodyId,
    carried: &ShipInventory,
    reserve_g: u32,
) -> Vec<(ItemDesignId, u32)> {
    let trip_ore = book.trip(station.id, worker).map(|trip| trip.ore.clone());
    let mut order: Vec<(ItemDesignId, u32)> = carried
        .stacks()
        .map(|(item, count)| (item.clone(), count))
        .collect();
    order.sort_by_key(|(item, _)| (Some(item) != trip_ore.as_ref(), item.clone()));
    let mut room_g = headroom_g(items, station, book, Some(worker), reserve_g);
    let mut accepted = Vec::new();
    for (item, count) in order {
        let mass_g = u64::from(items.design(&item).mass_g.max(1));
        let want = short(station, book, &item, Some(worker));
        let take = u64::from(count.min(want)).min(room_g / mass_g) as u32;
        if take > 0 {
            room_g -= u64::from(take) * mass_g;
            accepted.push((item, take));
        }
    }
    accepted
}

/// Hand in what `worker_id` carries to the station by [`supply_accept`],
/// and close its open trip, in one call: the holds and the book change here,
/// before any plan reads them again. Triggers [`StationDelivered`] per item.
///
/// # Panics
///
/// When either root has no hold: a settled worker and a settled station
/// carry one.
#[expect(
    clippy::too_many_arguments,
    reason = "one hand-in reads the book, both holds and the station's target"
)]
pub(crate) fn deliver_supply(
    commands: &mut Commands,
    items: &GameItems,
    book: &mut StationSupplyBook,
    holds: &mut Query<&mut ShipInventory>,
    (worker, worker_id): (Entity, &GeneratedBodyId),
    (station, station_id): (Entity, &GeneratedBodyId),
    target: &BTreeMap<ItemDesignId, u32>,
    reserve_g: u32,
) {
    let Ok([mut from, mut into]) = holds.get_many_mut([worker, station]) else {
        panic!("deliver_supply: worker '{worker_id}' or station '{station_id}' has no hold");
    };
    let accepted = supply_accept(
        items,
        &SupplyStation {
            id: station_id,
            target,
            hold: &into,
        },
        book,
        worker_id,
        &from,
        reserve_g,
    );
    let mut moved = 0;
    for (item, count) in &accepted {
        from.remove(item, *count);
        into.add(items, item, *count);
        moved += count;
        commands.trigger(StationDelivered {
            station,
            worker,
            item: item.clone(),
            count: *count,
        });
    }
    let mut accepted = accepted;
    accepted.sort();
    let kept = stacks(&from);
    let kept_units: u32 = kept.iter().map(|(_, count)| count).sum();
    let reserved_g = book.reserved_g(items, station_id, None);
    match book.close(station_id, worker_id) {
        Some(trip) => {
            info!(
                "supply experiment: '{worker_id}' ends trip {} ({} x {}, {reserved_g} g reserved) \
                 at '{station_id}': {moved} accepted, {kept_units} kept; aboard at issue {:?}, \
                 cut {:?}, picked up {:?}, halted {}, accepted {accepted:?}, kept {kept:?}",
                trip.serial,
                trip.ore,
                trip.count,
                trip.aboard,
                trip.cut,
                trip.picked_up,
                trip.halted
            );
            book.log.push(SupplyLogType::Ended {
                station: station_id.clone(),
                worker: worker_id.clone(),
                trip,
                reserved_g,
                accepted,
                kept,
            });
        }
        // A docked worker with no trip and an empty hold hands nothing in.
        None if moved == 0 && kept_units == 0 => {}
        None => {
            info!(
                "supply experiment: '{worker_id}' hands surplus in at '{station_id}': {moved} \
                 accepted, {kept_units} kept; accepted {accepted:?}, kept {kept:?}"
            );
            book.log.push(SupplyLogType::Surplus {
                station: station_id.clone(),
                worker: worker_id.clone(),
                accepted,
                kept,
            });
        }
    }
}
