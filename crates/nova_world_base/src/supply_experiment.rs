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

#[cfg(test)]
mod tests {
    use nova_events::prelude::SectorCoord;
    use nova_gameplay::prelude::{
        CivilizationId, ClusterType, ShipCredits, SpaceshipRootMarker, StationAssignment,
        StationMarker, TraderMarket, WorkerRunProgress, WorkerRunType, WorldClock,
    };
    use nova_scenario::prelude::{AsteroidDesignId, AsteroidMarker};
    use nova_ship::prelude::{
        AISpaceshipMarker, DesignSection, DockedHelmType, DockedShip, DockingConnection,
        DockingSectionMarker, ShipOrderDirective, TakenStack,
    };

    use super::*;
    use crate::{
        station_fleet::{drive_worker_runs, home_key, WORKER_DWELL, WORKER_RETRY},
        station_ledger::StationLedgers,
    };

    fn ore(name: &str) -> ItemDesignId {
        ItemDesignId::from(format!("base/{name}").as_str())
    }

    /// Ten kilograms a unit, as `test_asteroid_rules` authors every ore.
    const UNIT_G: u32 = 10_000;

    #[derive(Resource, Default)]
    struct Delivered(Vec<(ItemDesignId, u32)>);

    /// Per frame, at the beams' set: whether the worker still held its Mine
    /// order, so its beams could pulse, and its hold's free grams.
    #[derive(Resource, Default)]
    struct BeamFrames(Vec<(bool, u32)>);

    /// The stop allowance of one 0.4-cell beam, the fixture default: 2
    /// pulses x 1 corner x one 10 kg unit.
    const SMALL_BEAM_ALLOWANCE_G: u32 = 2 * UNIT_G;

    /// One public station with a market, one miner and its rocks, in an app
    /// that runs only the run driver. The test plays the flight: it cuts ore
    /// into the hold, docks and undocks by hand, and freezes and thaws a
    /// root by despawning it and spawning it again with the same id, hold,
    /// market and assignment, as the sector window does.
    struct Fixture {
        app: App,
        items: GameItems,
        station_id: GeneratedBodyId,
        worker_id: GeneratedBodyId,
        station: Entity,
        worker: Entity,
        market: TraderMarket,
        rocks: BTreeMap<&'static str, (GeneratedBodyId, Entity)>,
        sections: ShipDesignSections,
        intake: Option<Entity>,
    }

    impl Fixture {
        /// `reserve_g` switches the experiment on with that headroom.
        fn new(
            reserve_g: Option<u32>,
            (station_g, stock, target): (u32, &[(&str, u32)], &[(&str, u32)]),
            kinds: &[&'static str],
            first_site: &str,
        ) -> Self {
            let items = nova_gameplay::test_support::test_items();
            let coord = SectorCoord::new(0, 0, 0);
            let mut app = App::new();
            app.insert_resource(WorldClock::default())
                .insert_resource(nova_gameplay::test_support::test_asteroid_rules())
                .insert_resource(items.clone())
                .init_resource::<nova_gameplay::prelude::GamePricingConsts>()
                .init_resource::<nova_gameplay::prelude::GameRecipes>()
                .init_resource::<StationLedgers>()
                .init_resource::<Delivered>()
                .init_resource::<BeamFrames>()
                .add_systems(Update, drive_worker_runs.in_set(StationFleetSystems))
                .add_systems(Update, record_beam_frame.in_set(MiningSectionSystems))
                .add_observer(|event: On<StationDelivered>, mut log: ResMut<Delivered>| {
                    log.0
                        .push((event.event().item.clone(), event.event().count));
                });
            if let Some(reserve_g) = reserve_g {
                app.insert_resource(SupplyExperiment { reserve_g })
                    .init_resource::<StationSupplyBook>();
                install(&mut app);
            }
            let rocks = kinds
                .iter()
                .enumerate()
                .map(|(index, kind)| {
                    let id = GeneratedBodyId::new(coord, *kind, index as u32);
                    let rock = app
                        .world_mut()
                        .spawn((
                            AsteroidMarker,
                            id.clone(),
                            AsteroidDesignId::from(format!("base/{kind}").as_str()),
                            GlobalTransform::default(),
                        ))
                        .id();
                    (*kind, (id, rock))
                })
                .collect::<BTreeMap<_, _>>();
            let market = TraderMarket {
                cluster: ClusterType::RockOnly,
                civilization: CivilizationId {
                    world_seed: 1,
                    node: [0, 0, 0],
                },
                role_preference: [1.0, 0.0, 0.0, 0.0],
                target: target
                    .iter()
                    .map(|(name, count)| (ore(name), *count))
                    .collect(),
            };
            let mut fixture = Self {
                app,
                items,
                station_id: GeneratedBodyId::new(coord, "station", 0),
                worker_id: GeneratedBodyId::new(coord, "miner", 0),
                station: Entity::PLACEHOLDER,
                worker: Entity::PLACEHOLDER,
                market,
                rocks,
                sections: beam(0.4),
                intake: None,
            };
            let hold = ShipInventory::new(
                &fixture.items,
                station_g,
                stock.iter().map(|(name, count)| (ore(name), *count)),
            );
            fixture.spawn_station(hold);
            let site = fixture.rocks[first_site].0.clone();
            let hold = ShipInventory::new(&fixture.items, 4 * UNIT_G, []);
            fixture.spawn_worker(WorkerRunType::Mine { site }, hold);
            fixture
        }

        fn spawn_station(&mut self, hold: ShipInventory) {
            self.station = self
                .app
                .world_mut()
                .spawn((
                    SpaceshipRootMarker,
                    StationMarker,
                    self.station_id.clone(),
                    GlobalTransform::default(),
                    hold,
                    self.market.clone(),
                ))
                .id();
            self.app
                .world_mut()
                .spawn((DockingSectionMarker, ChildOf(self.station)));
        }

        fn spawn_worker(&mut self, run: WorkerRunType, hold: ShipInventory) {
            self.worker = self
                .app
                .world_mut()
                .spawn((
                    SpaceshipRootMarker,
                    AISpaceshipMarker,
                    self.worker_id.clone(),
                    StationAssignment {
                        station: self.station_id.clone(),
                        run,
                    },
                    hold,
                    self.sections.clone(),
                ))
                .id();
            self.intake = None;
        }

        fn at(&mut self, play_seconds: f64) {
            self.app
                .world_mut()
                .resource_mut::<WorldClock>()
                .play_seconds = play_seconds;
            self.app.update();
        }

        fn order(&self) -> Option<(String, ShipOrderDirective)> {
            self.app
                .world()
                .get::<ShipHelmOrder>(self.worker)
                .map(|order| (order.key.clone(), order.directive.clone()))
        }

        fn home_order(&self) -> Option<(String, ShipOrderDirective)> {
            Some((
                home_key(&self.worker_id),
                ShipOrderDirective::Dock {
                    station: self.station,
                },
            ))
        }

        fn mine_order(&self, kind: &str) -> Option<(String, ShipOrderDirective)> {
            Some((
                mine_key(&self.worker_id),
                ShipOrderDirective::Mine {
                    rock: self.rocks[kind].1,
                },
            ))
        }

        fn hold(&self, root: Entity) -> ShipInventory {
            self.app.world().get::<ShipInventory>(root).unwrap().clone()
        }

        fn stacks(&self, root: Entity) -> Vec<(ItemDesignId, u32)> {
            self.hold(root)
                .stacks()
                .map(|(item, count)| (item.clone(), count))
                .collect()
        }

        fn progress(&self) -> WorkerRunProgress {
            *self
                .app
                .world()
                .get::<WorkerRunProgress>(self.worker)
                .unwrap()
        }

        fn run(&self) -> WorkerRunType {
            self.app
                .world()
                .get::<StationAssignment>(self.worker)
                .unwrap()
                .run
                .clone()
        }

        fn book(&self) -> &StationSupplyBook {
            self.app.world().resource::<StationSupplyBook>()
        }

        /// The open trip and the station's reserved grams.
        fn reservation(&self) -> (Option<SupplyTrip>, u64) {
            let book = self.book();
            (
                book.trip(&self.station_id, &self.worker_id).cloned(),
                book.reserved_g(&self.items, &self.station_id, None),
            )
        }

        /// Add `count` of `name` to `root`'s hold with no report: a plain
        /// miner's cut, or a sale by someone else.
        fn give(&mut self, root: Entity, name: &str, count: u32) {
            let items = self.items.clone();
            self.app
                .world_mut()
                .get_mut::<ShipInventory>(root)
                .unwrap()
                .add(&items, &ore(name), count);
        }

        /// The worker's beams cut `count` of `name` into its hold, reported
        /// as the mining owner reports it.
        fn cut(&mut self, name: &str, count: u32) {
            let worker = self.worker;
            self.give(worker, name, count);
            self.app.world_mut().trigger(MinedIntoHold {
                entity: worker,
                stacks: vec![(ore(name), count)],
            });
        }

        /// The worker's cargo intake takes `count` of `name` from a
        /// canister, reported as the intake reports it.
        fn pick_up(&mut self, name: &str, count: u32) {
            let worker = self.worker;
            let intake = *self
                .intake
                .get_or_insert_with(|| self.app.world_mut().spawn(ChildOf(worker)).id());
            self.give(worker, name, count);
            let hold_total = self.hold(worker).count(&ore(name));
            self.app.world_mut().trigger(CargoCanisterTaken {
                entity: intake,
                stacks: vec![TakenStack {
                    item: ore(name),
                    count,
                    hold_total,
                }],
            });
        }

        fn beam_frames(&self) -> &[(bool, u32)] {
            &self.app.world().resource::<BeamFrames>().0
        }

        fn take(&mut self, root: Entity, name: &str, count: u32) {
            self.app
                .world_mut()
                .get_mut::<ShipInventory>(root)
                .unwrap()
                .remove(&ore(name), count);
        }

        /// Join the worker and its station in a connection, as a capture
        /// does.
        fn capture(&mut self) {
            self.capture_at(self.station);
        }

        /// Join the worker and `station` in a connection.
        fn capture_at(&mut self, station: Entity) {
            let worker = self.worker;
            let world = self.app.world_mut();
            let port = world
                .query_filtered::<(Entity, &ChildOf), With<DockingSectionMarker>>()
                .iter(world)
                .find(|(_, mount)| mount.0 == station)
                .map(|(port, _)| port)
                .unwrap();
            let connection = world
                .spawn(DockingConnection {
                    first_ship: worker,
                    first_section: port,
                    second_ship: station,
                    second_section: port,
                    helm: DockedHelmType::Station(station),
                    measurement_fault: false,
                })
                .id();
            world.entity_mut(worker).insert(DockedShip {
                connection,
                helm: Quat::IDENTITY,
                drives: false,
            });
        }

        /// The undock a release asks for.
        fn undock(&mut self) {
            let connection = self
                .app
                .world()
                .get::<DockedShip>(self.worker)
                .unwrap()
                .connection;
            self.app.world_mut().despawn(connection);
            self.app
                .world_mut()
                .entity_mut(self.worker)
                .remove::<DockedShip>();
        }
    }

    impl Fixture {
        /// Give the worker one mining beam of `radius_cells` in its design
        /// in place of the default one.
        fn arm_beam(&mut self, radius_cells: f32) {
            self.sections = beam(radius_cells);
            let sections = self.sections.clone();
            self.app
                .world_mut()
                .entity_mut(self.worker)
                .insert(sections);
        }

        /// Swap the worker's empty hold for one of `units` ore units.
        fn resize_worker_hold(&mut self, units: u32) {
            let hold = ShipInventory::new(&self.items, units * UNIT_G, []);
            self.app.world_mut().entity_mut(self.worker).insert(hold);
        }

        /// Fly the worker home, dock, hand in, dwell, let go and undock;
        /// `t` is the play second it docks. Returns the play second after
        /// the undock.
        fn home_and_back(&mut self, t: f64) -> f64 {
            self.at(t);
            assert_eq!(self.order(), self.home_order(), "it flies home");
            self.capture();
            self.at(t + 1.0);
            self.at(t + 1.0 + WORKER_DWELL);
            assert_eq!(self.order(), None, "the dwell over, it lets go");
            self.undock();
            t + 2.0 + WORKER_DWELL
        }
    }

    /// One mining beam of `radius_cells`, as an authored miner carries.
    fn beam(radius_cells: f32) -> ShipDesignSections {
        ShipDesignSections(vec![DesignSection {
            id: "beam".into(),
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            config: crate::ship_layout::fixture::mining("beam", radius_cells, &[], 0.0),
        }])
    }

    /// Record, at the beams' set, whether the fixture worker holds a Mine
    /// order and its free grams.
    fn record_beam_frame(
        items: Res<GameItems>,
        workers: Query<(&GeneratedBodyId, Option<&ShipHelmOrder>, &ShipInventory)>,
        mut frames: ResMut<BeamFrames>,
    ) {
        for (id, order, hold) in &workers {
            let mining = order.is_some_and(|order| order.key == mine_key(id));
            frames.0.push((mining, hold.free_g(&items)));
        }
    }

    /// Garsol with no buyer for Carbon, and a worker of `hold_units` ore
    /// units with one 1.5-cell beam, past trip 1: the beam over-cut 3
    /// Carbon for a count of 2, home took 2, and the worker undocked with 1
    /// aboard. Returns the play second after the undock.
    fn garsol_past_trip_1(hold_units: u32) -> (Fixture, f64) {
        let mut fixture = garsol(Some(100_000));
        fixture.resize_worker_hold(hold_units);
        fixture.arm_beam(1.5);
        let worker = fixture.worker;
        fixture.at(0.0);
        assert_eq!(fixture.order(), fixture.mine_order("carbon"));
        fixture.cut("CarbonOre", 3);
        fixture.at(1.0);
        let left = fixture.home_and_back(2.0);
        assert_eq!(fixture.stacks(worker), [(ore("CarbonOre"), 1)]);
        (fixture, left)
    }

    /// The stop allowance of one 1.5-cell beam at the fixture's rocks:
    /// 2 pulses x 4^3 corners x one 10 kg unit a corner.
    const ONE_BEAM_ALLOWANCE_G: u64 = 2 * 64 * UNIT_G as u64;

    #[test]
    fn the_stop_allowance_is_two_full_pulses_of_every_beam_and_unknown_without_one() {
        let fixture = garsol(Some(100_000));
        let world = nova_gameplay::test_support::test_asteroid_rules();
        let carbon = AsteroidDesignId::from("base/carbon");
        let allowance = |sections: Option<&ShipDesignSections>, designs: &[&AsteroidDesignId]| {
            pulse_allowance_g(
                &fixture.items,
                Some(&world),
                sections,
                designs.iter().copied(),
            )
        };
        assert_eq!(
            allowance(Some(&beam(1.5)), &[&carbon]),
            Ok(ONE_BEAM_ALLOWANCE_G)
        );
        let two = ShipDesignSections([beam(1.5).0, beam(1.0).0].concat());
        assert_eq!(
            allowance(Some(&two), &[&carbon]),
            Ok(ONE_BEAM_ALLOWANCE_G + 2 * 27 * u64::from(UNIT_G)),
            "a second beam of 1 cell adds 2 pulses x 3^3 corners"
        );
        assert_eq!(
            allowance(Some(&beam(0.4)), &[&carbon]),
            Ok(u64::from(SMALL_BEAM_ALLOWANCE_G)),
            "the fixture default beam: 2 pulses x 1 corner"
        );
        assert_eq!(
            allowance(None, &[&carbon]),
            Err("the worker has no design sections")
        );
        assert_eq!(
            allowance(Some(&ShipDesignSections(Vec::new())), &[&carbon]),
            Err("the worker has no mining section")
        );
        assert_eq!(
            allowance(Some(&beam(0.0)), &[&carbon]),
            Err("a mining section has an invalid config")
        );
        assert_eq!(allowance(Some(&beam(1.5)), &[]), Err("no rock is in reach"));
        assert_eq!(
            allowance(
                Some(&beam(1.5)),
                &[&AsteroidDesignId::from("base/no_reward")]
            ),
            Err("a rock in reach has no engine handler")
        );
    }

    /// Garsol with no buyer for Carbon: trip 1 leaves 1 Carbon aboard that
    /// home does not take. The surplus and one beam's stop allowance leave
    /// room, so the miner takes trip 2 for Iron with the Carbon aboard,
    /// stops its helm at 3 Iron cut, and hands in. Every unit cut is at
    /// the station or aboard, and the Carbon is never logged as gained on
    /// trip 2.
    #[test]
    fn a_garsol_miner_with_retained_surplus_takes_and_hands_in_a_second_trip() {
        let (mut fixture, left) = garsol_past_trip_1(140);
        let worker = fixture.worker;
        let (carbon, iron) = (ore("CarbonOre"), ore("IronOre"));
        fixture.at(left);
        assert_eq!(
            fixture.order(),
            fixture.mine_order("metal"),
            "with its surplus kept it takes trip 2 for the next short ore"
        );
        let trip = SupplyTrip {
            serial: 2,
            ore: iron.clone(),
            count: 3,
            aboard: BTreeMap::from([(carbon.clone(), 1)]),
            cut: BTreeMap::new(),
            picked_up: BTreeMap::new(),
            halted: false,
        };
        assert_eq!(fixture.reservation(), (Some(trip.clone()), 30_000));
        fixture.cut("IronOre", 2);
        fixture.at(left + 1.0);
        assert_eq!(
            fixture.order(),
            fixture.mine_order("metal"),
            "2 of 3 cut: it cuts on"
        );
        // The last pulse over-cuts one unit past the count.
        fixture.cut("IronOre", 2);
        fixture.at(left + 2.0);
        assert_eq!(
            fixture.order(),
            fixture.home_order(),
            "4 Iron cut: the Mine order ends and it flies home in the same frame"
        );
        let back = fixture.home_and_back(left + 3.0);
        fixture.at(back);
        let (station_id, worker_id) = (fixture.station_id.clone(), fixture.worker_id.clone());
        let log = &fixture.book().log;
        assert_eq!(
            log.iter()
                .filter(|entry| matches!(entry, SupplyLogType::Issued { .. }))
                .count(),
            2
        );
        assert!(
            log.contains(&SupplyLogType::Ended {
                station: station_id,
                worker: worker_id,
                trip: SupplyTrip {
                    cut: BTreeMap::from([(iron.clone(), 4)]),
                    ..trip
                },
                reserved_g: 30_000,
                accepted: vec![(iron.clone(), 3)],
                kept: vec![(carbon.clone(), 1), (iron.clone(), 1)],
            }),
            "trip 2 logs only Iron as cut; the Carbon is kept, not credited: {log:?}"
        );
        assert_eq!(
            fixture.app.world().resource::<Delivered>().0,
            [(carbon.clone(), 2), (iron.clone(), 3)],
            "two hand-ins, one per trip"
        );
        let (station, aboard) = (fixture.stacks(fixture.station), fixture.stacks(worker));
        assert_eq!(
            station,
            [
                (carbon.clone(), 7),
                (iron.clone(), 13),
                (ore("StoneOre"), 9),
                (ore("WaterIce"), 11)
            ],
            "Garsol reaches its Carbon and Iron targets"
        );
        assert_eq!(aboard, [(carbon.clone(), 1), (iron.clone(), 1)]);
        // Conservation: 5 Carbon and 10 Iron at the start, 3 Carbon and 4
        // Iron cut; nothing dumped or made.
        let total = |item: &ItemDesignId| -> u32 {
            [&station, &aboard]
                .into_iter()
                .flatten()
                .filter(|(each, _)| each == item)
                .map(|(_, count)| count)
                .sum()
        };
        assert_eq!((total(&carbon), total(&iron)), (5 + 3, 10 + 4));
        assert_eq!(fixture.book().open(&fixture.station_id).count(), 0);
    }

    /// Trip 2 for Iron x 3 with one 1.5-cell beam (128 units of stop
    /// allowance) and 139 units free. Cuts and intake pickups mix: a pickup
    /// of the trip's own ore is never progress, and pickups may take room
    /// only down to the allowance. One unit past it, the stop rule halts
    /// the trip in that frame, before the beams' set, so no frame whose
    /// beams could pulse had less than the allowance free. The worker flies
    /// home short of its count. Someone sold the station 1 Iron meanwhile:
    /// the hand-in rechecks the station and takes the 2 it still needs of
    /// the Iron aboard, cut or picked up.
    #[test]
    fn intake_pickups_on_a_trip_never_count_as_cut_nor_leave_the_beams_short_of_room() {
        let (mut fixture, left) = garsol_past_trip_1(140);
        let worker = fixture.worker;
        let (carbon, iron, stone) = (ore("CarbonOre"), ore("IronOre"), ore("StoneOre"));
        let allowance_g = u32::try_from(ONE_BEAM_ALLOWANCE_G).unwrap();
        fixture.at(left);
        assert_eq!(fixture.order(), fixture.mine_order("metal"));
        let mut t = left;
        let mut step = |fixture: &mut Fixture| {
            t += 0.1;
            fixture.at(t);
            t
        };

        fixture.cut("IronOre", 1);
        fixture.pick_up("IronOre", 2);
        step(&mut fixture);
        assert_eq!(
            fixture.order(),
            fixture.mine_order("metal"),
            "3 Iron aboard, 2 of them picked up: 1 of 3 cut, it cuts on"
        );
        let station = fixture.station;
        fixture.give(station, "IronOre", 1);
        fixture.pick_up("StoneOre", 8);
        step(&mut fixture);
        assert_eq!(fixture.hold(worker).free_g(&fixture.items), allowance_g);
        assert_eq!(
            fixture.order(),
            fixture.mine_order("metal"),
            "free room equals the allowance: it cuts on"
        );
        fixture.pick_up("StoneOre", 1);
        let halted_at = step(&mut fixture);
        assert_eq!(
            fixture.order(),
            fixture.home_order(),
            "one unit short: the Mine order ends and it flies home"
        );
        assert_eq!(
            fixture.book().log.last(),
            Some(&SupplyLogType::Halted {
                station: fixture.station_id.clone(),
                worker: fixture.worker_id.clone(),
                serial: 2,
                free_g: allowance_g - UNIT_G,
                allowance_g: Ok(ONE_BEAM_ALLOWANCE_G),
            })
        );
        assert_eq!(
            fixture.beam_frames().last(),
            Some(&(false, allowance_g - UNIT_G)),
            "the cancel lands before the beams' set in the frame of the halt"
        );
        assert!(
            fixture
                .beam_frames()
                .iter()
                .filter(|(mining, _)| *mining)
                .all(|(_, free_g)| *free_g >= allowance_g),
            "every frame whose beams could pulse had the allowance free: {:?}",
            fixture.beam_frames()
        );

        let back = fixture.home_and_back(halted_at + 0.1);
        let (station_id, worker_id) = (fixture.station_id.clone(), fixture.worker_id.clone());
        assert!(
            fixture.book().log.contains(&SupplyLogType::Ended {
                station: station_id,
                worker: worker_id,
                trip: SupplyTrip {
                    serial: 2,
                    ore: iron.clone(),
                    count: 3,
                    aboard: BTreeMap::from([(carbon.clone(), 1)]),
                    cut: BTreeMap::from([(iron.clone(), 1)]),
                    picked_up: BTreeMap::from([(iron.clone(), 2), (stone.clone(), 9)]),
                    halted: true,
                },
                reserved_g: 30_000,
                accepted: vec![(iron.clone(), 2)],
                kept: vec![(carbon.clone(), 1), (iron.clone(), 1), (stone.clone(), 9)],
            }),
            "a partial hand-in of 2 Iron for a count of 3: {:?}",
            fixture.book().log
        );
        assert_eq!(
            fixture.stacks(station),
            [
                (carbon.clone(), 7),
                (iron.clone(), 13),
                (stone.clone(), 9),
                (ore("WaterIce"), 11)
            ]
        );
        assert_eq!(
            fixture.stacks(worker),
            [(carbon, 1), (iron, 1), (stone, 9)],
            "aboard 1 + cut 1 + picked up 11 = accepted 2 + kept 11"
        );
        fixture.at(back);
        assert_ne!(fixture.reservation().0.map(|trip| trip.serial), Some(2));
    }

    /// With retained surplus, trip 2 issues only when its load and the stop
    /// allowance fit in the hold's actual free grams. One unit of room
    /// short, the miner refuses the trip and waits; with that unit it takes
    /// a 1-unit trip.
    #[test]
    fn a_miner_with_surplus_refuses_a_trip_its_free_room_cannot_take_with_the_stop_allowance() {
        let (mut short, left) = garsol_past_trip_1(129);
        short.at(left);
        assert_eq!(short.order(), None, "no trip: it waits beside the station");
        assert_eq!(short.progress().retry_at, Some(left + WORKER_RETRY));
        assert_eq!(short.reservation(), (None, 0));
        assert_eq!(
            short.book().log.last(),
            Some(&SupplyLogType::Refused {
                station: short.station_id.clone(),
                worker: short.worker_id.clone(),
                wanted: (ore("IronOre"), 3),
                free_g: 128 * UNIT_G,
                allowance_g: Ok(ONE_BEAM_ALLOWANCE_G),
            })
        );
        short.at(left + WORKER_RETRY);
        assert_eq!(short.order(), None, "it still refuses at its retry");
        assert_eq!(
            short.stacks(short.worker),
            [(ore("CarbonOre"), 1)],
            "nothing dumped"
        );

        let (mut fits, left) = garsol_past_trip_1(130);
        fits.at(left);
        assert_eq!(fits.order(), fits.mine_order("metal"));
        assert_eq!(
            fits.reservation().0.map(|trip| (trip.ore, trip.count)),
            Some((ore("IronOre"), 1)),
            "129 units free less 128 of allowance carry 1"
        );
    }

    #[test]
    #[should_panic(expected = "would issue")]
    fn a_trip_never_issues_for_an_ore_the_worker_carries() {
        let fixture = garsol(Some(100_000));
        let carried = ShipInventory::new(&fixture.items, 4 * UNIT_G, [(ore("CarbonOre"), 1)]);
        StationSupplyBook::default().issue(
            &fixture.items,
            &fixture.station_id,
            &fixture.worker_id,
            (ore("CarbonOre"), 2),
            &carried,
        );
    }

    /// A market in trade reach that buys Carbon: the miner sells its
    /// surplus there by the traders' sale, flies home, hands the price in,
    /// and with an empty hold takes trip 2. Credits and ore are conserved.
    #[test]
    fn a_miner_sells_surplus_at_a_market_that_buys_it_and_hands_the_price_home() {
        let (mut fixture, left) = garsol_past_trip_1(140);
        let worker = fixture.worker;
        let carbon = ore("CarbonOre");
        let market = fixture
            .app
            .world_mut()
            .spawn((
                SpaceshipRootMarker,
                StationMarker,
                GeneratedBodyId::new(SectorCoord::new(0, 0, 0), "market", 0),
                GlobalTransform::default(),
                ShipInventory::new(&fixture.items, 1_000_000, []),
                TraderMarket {
                    target: BTreeMap::from([(carbon.clone(), 10)]),
                    ..fixture.market.clone()
                },
                ShipCredits(10_000),
            ))
            .id();
        fixture
            .app
            .world_mut()
            .spawn((DockingSectionMarker, ChildOf(market)));
        let station = fixture.station;
        fixture
            .app
            .world_mut()
            .entity_mut(worker)
            .insert(ShipCredits(0));
        fixture
            .app
            .world_mut()
            .entity_mut(station)
            .insert(ShipCredits(1_000));
        let credits = |fixture: &Fixture, root: Entity| {
            fixture.app.world().get::<ShipCredits>(root).unwrap().0
        };
        fixture.at(left);
        assert_eq!(
            fixture.order().map(|(_, directive)| directive),
            Some(ShipOrderDirective::Dock { station: market }),
            "home takes no Carbon: it flies the surplus to the market"
        );
        fixture.capture_at(market);
        fixture.at(left + 1.0);
        assert_eq!(fixture.stacks(worker), [], "the market buys the unit");
        let price = credits(&fixture, worker);
        assert!(price > 0);
        assert_eq!(credits(&fixture, market), 10_000 - price);
        fixture.at(left + 1.0 + WORKER_DWELL);
        fixture.undock();
        let back = fixture.home_and_back(left + 2.0 + WORKER_DWELL);
        assert_eq!(
            (credits(&fixture, worker), credits(&fixture, station)),
            (0, 1_000 + price),
            "the price goes home"
        );
        assert_eq!(
            fixture.book().log.last(),
            Some(&SupplyLogType::Paid {
                station: fixture.station_id.clone(),
                worker: fixture.worker_id.clone(),
                credits_cr: price,
            })
        );
        fixture.at(back);
        assert_eq!(
            fixture.order(),
            fixture.mine_order("metal"),
            "with an empty hold it takes trip 2"
        );
        assert_eq!(
            fixture
                .reservation()
                .0
                .map(|trip| (trip.ore, trip.count, trip.aboard)),
            Some((ore("IronOre"), 3, BTreeMap::new()))
        );
        assert_eq!(
            fixture.stacks(market),
            [(carbon, 1)],
            "the sold unit is at the market, not lost"
        );
    }

    /// The raw state one Supply trip leaves, for a matched compare.
    #[derive(Debug, PartialEq)]
    struct TripOutcome {
        /// The open trip and the reserved grams after the issue, after the
        /// station's freeze, after the worker's freeze and after the thaw.
        reservations: Vec<(Option<SupplyTrip>, u64)>,
        log: Vec<SupplyLogType>,
        delivered: Vec<(ItemDesignId, u32)>,
        station: Vec<(ItemDesignId, u32)>,
        worker: Vec<(ItemDesignId, u32)>,
        open_after: usize,
    }

    /// The Garsol opening of the #947 study: Stone 9/7, Iron 10/13, Water
    /// 11/8, Carbon 5/7. Carbon is the most undersupplied (2/7 > 3/13).
    fn garsol(reserve_g: Option<u32>) -> Fixture {
        Fixture::new(
            reserve_g,
            (
                1_000_000,
                &[
                    ("StoneOre", 9),
                    ("IronOre", 10),
                    ("WaterIce", 11),
                    ("CarbonOre", 5),
                ],
                &[
                    ("StoneOre", 7),
                    ("IronOre", 13),
                    ("WaterIce", 8),
                    ("CarbonOre", 7),
                ],
            ),
            &["rock", "metal", "ice", "carbon"],
            "rock",
        )
    }

    /// One Supply trip of the real run driver, with or without a freeze of
    /// the station and then the worker while the worker carries the cut.
    fn garsol_trip(freeze: bool) -> TripOutcome {
        let mut fixture = garsol(Some(100_000));
        let mut reservations = Vec::new();
        fixture.at(0.0);
        assert_eq!(
            fixture.order(),
            fixture.mine_order("carbon"),
            "the trip sends the miner to the nearest rock of its ore"
        );
        assert_eq!(
            fixture.run(),
            WorkerRunType::Mine {
                site: fixture.rocks["carbon"].0.clone()
            }
        );
        reservations.push(fixture.reservation());
        // The beam cuts one unit past the count before the stop rule sees it.
        let worker = fixture.worker;
        fixture.cut("CarbonOre", 3);
        let (station_hold, worker_hold) = (fixture.hold(fixture.station), fixture.hold(worker));
        let run = fixture.run();
        if freeze {
            fixture.app.world_mut().despawn(fixture.station);
            fixture.at(1.0);
            assert_eq!(
                fixture.order(),
                None,
                "with its station frozen the miner stops at the count"
            );
            reservations.push(fixture.reservation());
            fixture.app.world_mut().despawn(worker);
            fixture.at(2.0);
            reservations.push(fixture.reservation());
            fixture.spawn_station(station_hold);
            fixture.spawn_worker(run, worker_hold);
            fixture.at(3.0);
        } else {
            fixture.at(1.0);
            assert_eq!(
                fixture.order(),
                fixture.home_order(),
                "the count cut, its Mine order ends and it flies home"
            );
            reservations.push(fixture.reservation());
            fixture.at(2.0);
            reservations.push(fixture.reservation());
            fixture.at(3.0);
        }
        reservations.push(fixture.reservation());
        assert_eq!(fixture.order(), fixture.home_order(), "it flies home");
        fixture.capture();
        fixture.at(4.0);
        fixture.at(4.0 + WORKER_DWELL);
        assert_eq!(
            fixture.order(),
            None,
            "the dwell over, it lets go with surplus aboard"
        );
        assert!(fixture.progress().leaving);
        fixture.undock();
        fixture.at(5.0 + WORKER_DWELL);
        assert_eq!(
            fixture.order(),
            fixture.mine_order("metal"),
            "home takes none of its surplus: it takes trip 2 with the Carbon aboard"
        );
        let open_after = fixture.book().open(&fixture.station_id).count();
        TripOutcome {
            reservations,
            log: fixture.book().log.clone(),
            delivered: fixture.app.world().resource::<Delivered>().0.clone(),
            station: fixture.stacks(fixture.station),
            worker: fixture.stacks(fixture.worker),
            open_after,
        }
    }

    /// The real run driver issues one Supply trip for the most undersupplied
    /// ore and keeps its single reservation, byte for byte, while the
    /// station and then the worker freeze and thaw. The stop rule stops the
    /// helm at the count with the station frozen. The hand-in moves what the
    /// station still wants and closes the trip once; the over-cut unit stays
    /// aboard as surplus, and trip 2 issues with it aboard. A matched run
    /// with no freeze ends the same.
    #[test]
    fn a_supply_trip_keeps_one_reservation_across_freeze_and_thaw_and_closes_once() {
        let frozen = garsol_trip(true);
        let carbon = ore("CarbonOre");
        let fixture = garsol(None);
        let (station, worker) = (fixture.station_id.clone(), fixture.worker_id.clone());
        let trip = SupplyTrip {
            serial: 1,
            ore: carbon.clone(),
            count: 2,
            aboard: BTreeMap::new(),
            cut: BTreeMap::new(),
            picked_up: BTreeMap::new(),
            halted: false,
        };
        let cut = SupplyTrip {
            cut: BTreeMap::from([(carbon.clone(), 3)]),
            ..trip.clone()
        };
        assert_eq!(
            frozen.reservations,
            [
                (Some(trip.clone()), 20_000),
                (Some(cut.clone()), 20_000),
                (Some(cut.clone()), 20_000),
                (Some(cut.clone()), 20_000),
            ],
            "one trip reserves 2 x 10 kg through both freezes and the thaw, and keeps its cut"
        );
        assert_eq!(
            frozen.log,
            [
                SupplyLogType::Issued {
                    station: station.clone(),
                    worker: worker.clone(),
                    trip: trip.clone(),
                    reserved_g: 20_000,
                },
                SupplyLogType::Ended {
                    station: station.clone(),
                    worker: worker.clone(),
                    trip: cut,
                    reserved_g: 20_000,
                    accepted: vec![(carbon.clone(), 2)],
                    kept: vec![(carbon.clone(), 1)],
                },
                SupplyLogType::Issued {
                    station,
                    worker,
                    trip: SupplyTrip {
                        serial: 2,
                        ore: ore("IronOre"),
                        count: 1,
                        aboard: BTreeMap::from([(carbon.clone(), 1)]),
                        ..trip
                    },
                    reserved_g: u64::from(UNIT_G),
                },
            ],
            "one issue, one close; 3 units free less 2 of allowance carry trip 2 of 1 Iron"
        );
        assert_eq!(frozen.delivered, [(carbon.clone(), 2)], "one transfer");
        assert_eq!(
            frozen.station,
            [
                (carbon.clone(), 7),
                (ore("IronOre"), 10),
                (ore("StoneOre"), 9),
                (ore("WaterIce"), 11),
            ],
            "the station reaches its Carbon target and nothing else moves"
        );
        assert_eq!(
            frozen.worker,
            [(carbon, 1)],
            "the surplus unit stays aboard"
        );
        assert_eq!(frozen.open_after, 1, "only trip 2 is open");
        assert_eq!(garsol_trip(false), frozen, "the matched no-freeze control");
    }

    /// A Supply hand-in short of room moves what fits past the fixture
    /// headroom and lets go at once with the rest. The miner waits beside
    /// the station, comes home with its surplus when room returns after its
    /// retry, and then takes a new trip sized to the headroom left. The
    /// matched miner with the switch off unloads what fits and waits docked.
    #[test]
    fn a_partial_supply_hand_in_undocks_and_retries_while_a_plain_miner_waits_docked() {
        let stone = ore("StoneOre");
        let iron = ore("IronOre");
        // 8 units of room, Stone target 10, one unit of headroom kept.
        let fixture = |reserve_g| {
            Fixture::new(
                reserve_g,
                (8 * UNIT_G, &[], &[("StoneOre", 10)]),
                &["rock"],
                "rock",
            )
        };

        let mut plain = fixture(None);
        plain.at(0.0);
        assert_eq!(plain.order(), plain.mine_order("rock"));
        let (worker, station) = (plain.worker, plain.station);
        plain.give(worker, "StoneOre", 4);
        // Someone sells the station 5 iron: 3 units of room are left.
        plain.give(station, "IronOre", 5);
        plain.at(1.0);
        plain.at(2.0);
        assert_eq!(plain.order(), plain.home_order());
        plain.capture();
        plain.at(3.0);
        plain.at(3.0 + WORKER_DWELL);
        assert_eq!(
            (plain.stacks(station), plain.stacks(worker)),
            (
                vec![(iron.clone(), 5), (stone.clone(), 3)],
                vec![(stone.clone(), 1)]
            )
        );
        assert_eq!(
            plain.order(),
            plain.home_order(),
            "the plain miner waits docked for room"
        );
        assert!(!plain.progress().leaving);

        // 6 units of hold less 2 of stop allowance carry the same 4.
        let mut supply = fixture(Some(UNIT_G));
        supply.resize_worker_hold(6);
        let (worker, station) = (supply.worker, supply.station);
        supply.at(0.0);
        assert_eq!(supply.order(), supply.mine_order("rock"));
        assert_eq!(
            supply.reservation(),
            (
                Some(SupplyTrip {
                    serial: 1,
                    ore: stone.clone(),
                    count: 4,
                    aboard: BTreeMap::new(),
                    cut: BTreeMap::new(),
                    picked_up: BTreeMap::new(),
                    halted: false,
                }),
                4 * u64::from(UNIT_G)
            ),
            "the worker's hold caps the trip"
        );
        supply.cut("StoneOre", 4);
        supply.give(station, "IronOre", 5);
        supply.at(1.0);
        supply.at(2.0);
        assert_eq!(supply.order(), supply.home_order());
        supply.capture();
        supply.at(3.0);
        assert_eq!(
            (supply.stacks(station), supply.stacks(worker)),
            (
                vec![(iron.clone(), 5), (stone.clone(), 2)],
                vec![(stone.clone(), 2)]
            ),
            "3 units of room less 1 of headroom take 2"
        );
        supply.at(3.0 + WORKER_DWELL);
        assert_eq!(supply.order(), None, "it lets go with 2 aboard");
        assert!(supply.progress().leaving);
        supply.undock();
        let left = 4.0 + WORKER_DWELL;
        supply.at(left);
        assert_eq!(supply.order(), None, "no room past the headroom: it waits");
        assert_eq!(supply.progress().retry_at, Some(left + WORKER_RETRY));
        // The iron is bought back out: room returns.
        supply.take(station, "IronOre", 5);
        supply.at(left + 1.0);
        assert_eq!(supply.order(), None, "it waits out its retry");
        supply.at(left + WORKER_RETRY);
        assert_eq!(
            supply.order(),
            supply.home_order(),
            "home takes a unit: it flies its surplus home"
        );
        supply.capture();
        supply.at(left + WORKER_RETRY + 1.0);
        assert_eq!(
            (supply.stacks(station), supply.stacks(worker)),
            (vec![(stone.clone(), 4)], vec![])
        );
        supply.at(left + WORKER_RETRY + 1.0 + WORKER_DWELL);
        supply.undock();
        supply.at(left + WORKER_RETRY + 2.0 + WORKER_DWELL);
        assert_eq!(supply.order(), supply.mine_order("rock"));
        let (station_id, worker_id) = (supply.station_id.clone(), supply.worker_id.clone());
        let trip = SupplyTrip {
            serial: 1,
            ore: stone.clone(),
            count: 4,
            aboard: BTreeMap::new(),
            cut: BTreeMap::new(),
            picked_up: BTreeMap::new(),
            halted: false,
        };
        assert_eq!(
            supply.book().log,
            [
                SupplyLogType::Issued {
                    station: station_id.clone(),
                    worker: worker_id.clone(),
                    trip: trip.clone(),
                    reserved_g: 40_000,
                },
                SupplyLogType::Ended {
                    station: station_id.clone(),
                    worker: worker_id.clone(),
                    trip: SupplyTrip {
                        cut: BTreeMap::from([(stone.clone(), 4)]),
                        ..trip.clone()
                    },
                    reserved_g: 40_000,
                    accepted: vec![(stone.clone(), 2)],
                    kept: vec![(stone.clone(), 2)],
                },
                SupplyLogType::Surplus {
                    station: station_id.clone(),
                    worker: worker_id.clone(),
                    accepted: vec![(stone.clone(), 2)],
                    kept: vec![],
                },
                SupplyLogType::Issued {
                    station: station_id,
                    worker: worker_id,
                    trip: SupplyTrip {
                        serial: 2,
                        count: 3,
                        ..trip
                    },
                    reserved_g: 30_000,
                },
            ],
            "the next trip leaves 4 units of free room less 1 of headroom"
        );
        assert_eq!(
            supply.app.world().resource::<Delivered>().0.len(),
            2,
            "two transfers, one per hand-in"
        );
    }

    /// The serials of every [`SupplyLogType::Voided`] entry, in order.
    fn voided(fixture: &Fixture) -> Vec<(GeneratedBodyId, u64)> {
        fixture
            .book()
            .log
            .iter()
            .filter_map(|entry| match entry {
                SupplyLogType::Voided { worker, serial, .. } => Some((worker.clone(), *serial)),
                _ => None,
            })
            .collect()
    }

    impl Fixture {
        /// A second Supply miner of the station, `units` of hold, at the
        /// fixture's first site.
        fn spawn_second_worker(&mut self, units: u32) -> (GeneratedBodyId, Entity) {
            let id = GeneratedBodyId::new(SectorCoord::new(0, 0, 0), "miner", 1);
            let run = self.run();
            let hold = ShipInventory::new(&self.items, units * UNIT_G, []);
            let entity = self
                .app
                .world_mut()
                .spawn((
                    SpaceshipRootMarker,
                    AISpaceshipMarker,
                    id.clone(),
                    StationAssignment {
                        station: self.station_id.clone(),
                        run,
                    },
                    hold,
                    self.sections.clone(),
                ))
                .id();
            (id, entity)
        }

        /// Fire the game event the integrity owner fires for `body`, as it
        /// fires it: `onneutralized` or `ondestroyed` naming the body's
        /// scenario id, which is its generated id.
        fn lose(&mut self, body: &GeneratedBodyId, destroyed: bool) {
            use nova_events::prelude::CommandsGameEventExt;
            let world = self.app.world_mut();
            let (id, type_name) = (body.to_string(), "spaceship".to_string());
            if destroyed {
                world.commands().fire::<OnDestroyedEvent>(
                    nova_events::prelude::OnDestroyedEventInfo {
                        id,
                        type_name,
                        controlled: false,
                    },
                );
            } else {
                world.commands().fire::<OnNeutralizedEvent>(
                    nova_events::prelude::OnNeutralizedEventInfo { id, type_name },
                );
            }
            world.flush();
        }
    }

    /// Garsol with two Supply miners on open trips: the fixture's (Carbon
    /// x 2) and a second one (Iron x 3).
    fn garsol_two_trips() -> (Fixture, GeneratedBodyId, Entity) {
        let mut fixture = garsol(Some(100_000));
        fixture.at(0.0);
        let (second, entity) = fixture.spawn_second_worker(6);
        fixture.at(0.1);
        let station = fixture.station_id.clone();
        let trips: Vec<_> = fixture
            .book()
            .open(&station)
            .map(|(worker, trip)| (worker.clone(), trip.serial, trip.ore.clone(), trip.count))
            .collect();
        assert_eq!(
            trips,
            [
                (fixture.worker_id.clone(), 1, ore("CarbonOre"), 2),
                (second.clone(), 2, ore("IronOre"), 3)
            ]
        );
        (fixture, second, entity)
    }

    /// A worker's loss voids its own trip once, however many loss events
    /// name it and whether its root is gone yet; the other worker's trip
    /// and reservation stay as they were.
    #[test]
    fn a_lost_worker_releases_only_its_own_reservation_and_only_once() {
        let (mut fixture, second, _) = garsol_two_trips();
        let station = fixture.station_id.clone();
        let other = fixture.book().trip(&station, &second).cloned();
        assert_eq!(fixture.reservation().1, 50_000);
        let lost = fixture.worker_id.clone();
        fixture.lose(&lost, false);
        assert_eq!(
            voided(&fixture),
            [(lost.clone(), 1)],
            "neutralized is a loss"
        );
        fixture.lose(&lost, true);
        fixture.lose(&lost, true);
        assert_eq!(voided(&fixture), [(lost.clone(), 1)]);
        let root = fixture.worker;
        fixture.app.world_mut().despawn(root);
        fixture.at(0.2);
        fixture.lose(&lost, true);
        fixture.at(0.3);
        assert_eq!(
            voided(&fixture),
            [(lost, 1)],
            "one void for three loss events"
        );
        assert_eq!(fixture.book().trip(&station, &second).cloned(), other);
        assert_eq!(
            fixture.reservation(),
            (None, 30_000),
            "only the Iron trip reserves"
        );
    }

    /// A station's loss voids every trip of it once, on the event itself,
    /// whether its workers are live (beside the fleet's own unassign on the
    /// same event) or frozen, with repeats and both loss kinds.
    #[test]
    fn a_lost_station_releases_every_reservation_of_it_once() {
        for frozen in [false, true] {
            let (mut fixture, second, entity) = garsol_two_trips();
            fixture
                .app
                .add_observer(crate::station_fleet::unassign_workers_on_loss);
            if frozen {
                let first = fixture.worker;
                fixture.app.world_mut().despawn(first);
                fixture.app.world_mut().despawn(entity);
                fixture.at(0.2);
                assert_eq!(voided(&fixture), [], "frozen workers are no evidence");
            }
            let station = fixture.station_id.clone();
            let expected = [(fixture.worker_id.clone(), 1), (second, 2)];
            fixture.lose(&station, true);
            assert_eq!(voided(&fixture), expected, "frozen {frozen}: on the event");
            fixture.lose(&station, false);
            fixture.lose(&station, true);
            let root = fixture.station;
            fixture.app.world_mut().despawn(root);
            fixture.at(0.3);
            fixture.at(0.4);
            assert_eq!(
                voided(&fixture),
                expected,
                "frozen {frozen}: each trip once"
            );
            assert_eq!(fixture.book().open(&station).count(), 0);
            assert_eq!(fixture.book().reserved_g(&fixture.items, &station, None), 0);
        }
    }

    /// Each live change that ends a worker's or a station's part in Supply
    /// voids the trip once in the next update, and only the trips it ends.
    #[test]
    fn a_live_worker_or_station_that_turns_ineligible_releases_its_reservations_once() {
        type Change = fn(&mut World, Entity, Entity);
        let cases: [(&str, Change, usize); 10] = [
            (
                "switch",
                |w, worker, _| {
                    w.entity_mut(worker).insert(PlayerSpaceshipMarker);
                },
                1,
            ),
            (
                "hire",
                |w, worker, _| {
                    w.entity_mut(worker).insert(PlayerFleetMarker);
                },
                1,
            ),
            (
                "buy",
                |w, worker, _| {
                    w.entity_mut(worker).insert(OwnedShipMarker);
                },
                1,
            ),
            (
                "neutralized",
                |w, worker, _| {
                    w.entity_mut(worker).insert(NeutralizedMarker);
                },
                1,
            ),
            (
                "not AI",
                |w, worker, _| {
                    w.entity_mut(worker).remove::<AISpaceshipMarker>();
                },
                1,
            ),
            (
                "unassigned",
                |w, worker, _| {
                    w.entity_mut(worker).remove::<StationAssignment>();
                },
                1,
            ),
            (
                "idle",
                |w, worker, _| {
                    w.get_mut::<StationAssignment>(worker).unwrap().run = WorkerRunType::Idle;
                },
                1,
            ),
            (
                "moved",
                |w, worker, _| {
                    w.get_mut::<StationAssignment>(worker).unwrap().station =
                        GeneratedBodyId::new(SectorCoord::new(0, 0, 0), "station", 9);
                },
                1,
            ),
            (
                "station owned",
                |w, _, station| {
                    w.entity_mut(station).insert(OwnedStationMarker);
                },
                2,
            ),
            (
                "station neutralized",
                |w, _, station| {
                    w.entity_mut(station).insert(NeutralizedMarker);
                },
                2,
            ),
        ];
        for (name, change, voids) in cases {
            let (mut fixture, second, _) = garsol_two_trips();
            let (worker, station) = (fixture.worker, fixture.station);
            change(fixture.app.world_mut(), worker, station);
            fixture.at(0.2);
            fixture.at(0.3);
            fixture.at(0.4);
            let expected: Vec<_> = [(fixture.worker_id.clone(), 1), (second.clone(), 2)]
                .into_iter()
                .take(voids)
                .collect();
            assert_eq!(voided(&fixture), expected, "{name}");
            assert_eq!(
                fixture.book().trip(&fixture.station_id, &second).is_some(),
                voids == 1,
                "{name}: the other worker's trip"
            );
        }
    }

    /// Absence proves nothing: a worker that loses its assignment and
    /// despawns in one step and a despawned station void no trip, and the
    /// pair back whole, as a thaw brings them, finds the same trip by id.
    #[test]
    fn component_removal_and_despawn_void_no_trip_and_a_return_keeps_it() {
        let mut fixture = garsol(Some(100_000));
        fixture.at(0.0);
        let station_id = fixture.station_id.clone();
        let open = fixture
            .book()
            .trip(&station_id, &fixture.worker_id)
            .cloned();
        assert!(open.is_some());
        let (worker, station) = (fixture.worker, fixture.station);
        let world = fixture.app.world_mut();
        let run = world.get::<StationAssignment>(worker).unwrap().run.clone();
        let worker_hold = world.get::<ShipInventory>(worker).unwrap().clone();
        let station_hold = world.get::<ShipInventory>(station).unwrap().clone();
        let mut root = world.entity_mut(worker);
        root.remove::<StationAssignment>();
        root.despawn();
        world.despawn(station);
        fixture.at(0.1);
        fixture.at(0.2);
        assert_eq!(voided(&fixture), [], "{:?}", fixture.book().log);
        fixture.spawn_station(station_hold);
        fixture.spawn_worker(run, worker_hold);
        fixture.at(0.3);
        fixture.at(0.4);
        assert_eq!(voided(&fixture), [], "{:?}", fixture.book().log);
        assert_eq!(
            fixture
                .book()
                .trip(&station_id, &fixture.worker_id)
                .cloned(),
            open
        );
    }
}
