//! The docked refurbishment transaction. Only the last valid play tick
//! touches the hold or the target. Job identity is not part of the payment.

use bevy::prelude::*;
use nova_events::prelude::*;
use nova_gameplay::prelude::*;
use nova_scenario::prelude::*;
use nova_ship::prelude::*;

/// The pending work of the player at a specific physical pair of ports.
/// The save keeps this record beside the normal player dock record.
#[derive(Component, Clone, Debug, PartialEq)]
#[cfg_attr(
    not(target_arch = "wasm32"),
    derive(serde::Serialize, serde::Deserialize)
)]
#[cfg_attr(not(target_arch = "wasm32"), serde(deny_unknown_fields))]
pub struct RefurbishmentJob {
    /// Stable identities of the two hulls and their ports.
    pub dock: RefurbishmentDock,
    /// The work and parts as quoted, not a mutable order for a different fit.
    pub fit: RefurbishmentFit,
    /// Remaining game seconds, with no elapsed time while unloaded.
    pub remaining: f64,
}

/// A refurbishment dock by hull and section identity, never by display name.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(
    not(target_arch = "wasm32"),
    derive(serde::Serialize, serde::Deserialize)
)]
#[cfg_attr(not(target_arch = "wasm32"), serde(deny_unknown_fields))]
pub struct RefurbishmentDock {
    /// Paying hull.
    pub payer: String,
    /// Hull that will receive title.
    pub target: String,
    /// Section ID of the payer's live dock port.
    pub payer_port: String,
    /// Section ID of the target's live dock port.
    pub target_port: String,
}

/// The quote and the available (uncommitted) paying hold for Inventory.
pub struct RefurbishmentQuote {
    /// Full hold debit and section work.
    pub fit: RefurbishmentFit,
    /// Available material, after existing repair and rebuild claims.
    pub hold: ShipInventory,
    /// A strip owns this dock's work lane already.
    pub stripping: bool,
    /// The target is a ship and every fleet slot is taken: the claimed ship
    /// would have no place in the fleet, so work cannot start or finish.
    pub fleet_full: bool,
    /// Remaining time of the player's valid pending work, if running.
    pub remaining: Option<f64>,
}

impl RefurbishmentQuote {
    /// Whether the paying hold has the complete quote.
    pub fn affordable(&self) -> bool {
        self.fit
            .parts
            .iter()
            .all(|(item, &count)| self.hold.count(item) >= count)
    }
}

struct Site {
    target: Entity,
    dock: RefurbishmentDock,
    quote: RefurbishmentQuote,
}

fn site(world: &World, payer: Entity) -> Option<Site> {
    let paying = world.get_entity(payer).ok()?;
    if !paying.contains::<PlayerSpaceshipMarker>()
        || paying.contains::<HealthZeroMarker>()
        || unsettled_structure(world, payer).is_some()
    {
        return None;
    }
    let link = paying.get::<DockedShip>()?.connection;
    let dock = world.get::<DockingConnection>(link)?;
    let (target, own_port, other_port) = if dock.first_ship == payer {
        (dock.second_ship, dock.first_section, dock.second_section)
    } else if dock.second_ship == payer {
        (dock.first_ship, dock.second_section, dock.first_section)
    } else {
        return None;
    };
    for (port, hull) in [(own_port, payer), (other_port, target)] {
        let port = world.get_entity(port).ok()?;
        if !port.contains::<DockingSectionMarker>()
            || port.contains::<SectionInactiveMarker>()
            || port.contains::<HealthZeroMarker>()
            || port.get::<ChildOf>()?.parent() != hull
            || port.get::<DockedPort>()?.0 != link
        {
            return None;
        }
    }
    let wreck = world.get_entity(target).ok()?;
    if !wreck.contains::<SpaceshipRootMarker>()
        || wreck.contains::<ShipWreckFragmentMarker>()
        || !(wreck.contains::<DerelictShipMarker>() || wreck.contains::<NeutralizedMarker>())
        || wreck.contains::<OwnedShipMarker>()
        || wreck.contains::<OwnedStationMarker>()
        || wreck.contains::<PlayerSpaceshipMarker>()
        || wreck.contains::<PlayerFleetMarker>()
        || wreck.contains::<FlownTerms>()
        || wreck.contains::<ParkedHull>()
    {
        return None;
    }
    // Station owner services, the board and the sector save use this ID.
    if wreck.contains::<StationMarker>()
        && (wreck.get::<GeneratedBodyId>().is_none()
            || (wreck.get::<TraderMarket>().is_none() && wreck.get::<HullIdentity>().is_none()))
    {
        return None;
    }
    let dock = RefurbishmentDock {
        payer: paying.get::<EntityId>()?.0.clone(),
        target: wreck.get::<EntityId>()?.0.clone(),
        payer_port: world.get::<EntityId>(own_port)?.0.clone(),
        target_port: world.get::<EntityId>(other_port)?.0.clone(),
    };
    let fit = plan_refurbishment_fit(world, target, other_port)?;
    let own = paying.get::<ShipInventory>()?;
    let hold = paying
        .get::<ShipRepairJobs>()
        .map_or_else(|| own.clone(), |jobs| jobs.free_hold(own));
    Some(Site {
        target,
        quote: RefurbishmentQuote {
            remaining: paying
                .get::<RefurbishmentJob>()
                .filter(|job| job.dock == dock && job.fit == fit)
                .map(|job| job.remaining),
            fit,
            hold,
            stripping: paying.contains::<HullStripJob>(),
            fleet_full: !wreck.contains::<StationMarker>()
                && free_fleet_side(world, target).is_none(),
        },
        dock,
    })
}

/// Quote work on the player's actual dock partner, or hide it for any other target.
pub fn refurbishment_quote(world: &World, payer: Entity) -> Option<RefurbishmentQuote> {
    site(world, payer).map(|site| site.quote)
}

/// Toggle the Inventory verb. A press never debits stock or changes title.
pub fn press_refurbishment(world: &mut World, payer: Entity) {
    if let Ok(mut payer) = world.get_entity_mut(payer) {
        if payer.take::<RefurbishmentJob>().is_some() {
            return;
        }
    }
    let Some(site) = site(world, payer) else {
        return;
    };
    if site.quote.stripping || site.quote.fleet_full || !site.quote.affordable() {
        return;
    }
    world.entity_mut(payer).insert(RefurbishmentJob {
        dock: site.dock,
        remaining: site.quote.fit.seconds(),
        fit: site.quote.fit,
    });
}

fn valid(site: &Site, job: &RefurbishmentJob) -> bool {
    site.dock == job.dock
        && site.quote.fit == job.fit
        && !site.quote.stripping
        && !site.quote.fleet_full
        && site.quote.affordable()
}

/// Restore only after the normal joint and both hulls were restored. If stock
/// or physical readiness changed, the unfinished work ends without payment.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn restore_job(world: &mut World, payer: Entity, job: &RefurbishmentJob) {
    if site(world, payer).is_some_and(|s| valid(&s, job)) {
        world.entity_mut(payer).insert(job.clone());
    }
}

pub(crate) fn advance_refurbishment(world: &mut World) {
    // The Load apply frame rebuilds the joint in Update and releases the
    // resume hold in Last. Do not spend that frame's delta on restored work.
    if ClockFreeze::is_resuming(world.get_resource::<ClockFreeze>()) {
        return;
    }
    let Ok((payer, job)) = world.query::<(Entity, &RefurbishmentJob)>().single(world) else {
        return;
    };
    let job = job.clone();
    let Some(site) = site(world, payer).filter(|site| valid(site, &job)) else {
        world.entity_mut(payer).remove::<RefurbishmentJob>();
        info!(
            "refurbishment: cancelled '{}' without payment",
            job.dock.target
        );
        return;
    };
    let remaining = job.remaining - world.resource::<Time>().delta_secs_f64();
    if remaining > 0.0 {
        if remaining != job.remaining {
            world
                .get_mut::<RefurbishmentJob>(payer)
                .expect("pending work")
                .remaining = remaining;
        }
        return;
    }
    let target = site.target;
    let station = world.get::<StationMarker>(target).is_some();
    if station {
        let Some(post) = refurbishment_post(world, target) else {
            world.entity_mut(payer).remove::<RefurbishmentJob>();
            info!(
                "refurbishment: cancelled '{}'; no viable station post",
                job.dock.target
            );
            return;
        };
        world.entity_mut(target).insert(post);
        // Clear all former assignments before an owned ledger can read them.
        if let Some(id) = world.get::<GeneratedBodyId>(target).cloned() {
            crate::station_fleet::release_refurbished_station_workers(world, &id);
            let clock = world.resource::<WorldClock>().play_seconds;
            // A checkpoint can run before the next owner-ledger tick.
            world
                .resource_mut::<crate::StationLedgers>()
                .open(id, crate::StationLedger::open(clock));
        }
        let poster = world
            .get::<TraderMarket>(target)
            .map(|market| market.civilization)
            .or_else(|| {
                world
                    .get::<HullIdentity>(target)
                    .map(|identity| identity.civilization)
            });
        if let Some(poster) = poster {
            world
                .entity_mut(target)
                .insert(StationPosterCivilization(poster));
        }
    }
    // The target may have priced trade as a faction hull. Stop trading; do not
    // replace its hold, balance or the owner's station storage.
    world
        .entity_mut(target)
        .remove::<(TraderMarket, CivilizationHostility)>();
    let mut paying = world.entity_mut(payer);
    paying.remove::<RefurbishmentJob>();
    let mut hold = paying.get_mut::<ShipInventory>().expect("preflighted hold");
    for (item, count) in &job.fit.parts {
        hold.remove(item, *count);
    }
    restore_refurbished_hull(world, target, &job.fit, payer);
    // The jobs keep their objectives on the hull; its job marks come off.
    if let Some(id) = world.get::<GeneratedBodyId>(target).cloned() {
        let mut jobs = world.resource_mut::<Jobs>();
        if jobs
            .held()
            .iter()
            .any(|job| job.located_body() == Some(&id))
        {
            jobs.claim_body(id);
        }
    }
    info!(
        "refurbishment: claimed '{}' for {:?}",
        job.dock.target, job.fit.parts
    );
}
