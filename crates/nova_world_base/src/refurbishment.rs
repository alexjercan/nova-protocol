//! The docked refurbishment transaction. Only the last valid play tick
//! touches the hold or the target. Job identity is not part of the payment.

use bevy::prelude::*;
use nova_events::prelude::*;
use nova_gameplay::prelude::*;
use nova_scenario::prelude::*;
use nova_ship::prelude::*;

/// The shown work and the available (uncommitted) paying hold for Inventory.
pub struct RefurbishmentQuote {
    /// Full hold debit and section work: the running job's accepted fit,
    /// else the current quote for new work.
    pub fit: RefurbishmentFit,
    /// Game seconds of the shown work: the running job's accepted total,
    /// else [`RefurbishmentFit::seconds`] of the current quote.
    pub seconds: f64,
    /// Available material, after existing repair and rebuild claims.
    pub hold: ShipInventory,
    /// A strip owns this dock's work lane already.
    pub stripping: bool,
    /// The target is a ship and every fleet slot is taken: the claimed ship
    /// would have no place in the fleet, so work cannot start or finish.
    pub fleet_full: bool,
    /// Remaining time of the player's pending work on this dock, if running.
    pub remaining: Option<f64>,
}

impl RefurbishmentQuote {
    /// Whether the paying hold has the complete shown debit.
    pub fn affordable(&self) -> bool {
        holds(&self.hold, &self.fit)
    }
}

fn holds(hold: &ShipInventory, fit: &RefurbishmentFit) -> bool {
    fit.parts
        .iter()
        .all(|(item, &count)| hold.count(item) >= count)
}

/// The player's live dock with an eligible wreck. It reads no fit.
struct Site {
    target: Entity,
    berth: Entity,
    dock: RefurbishmentDock,
    hold: ShipInventory,
    stripping: bool,
    fleet_full: bool,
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
    let own = paying.get::<ShipInventory>()?;
    Some(Site {
        target,
        berth: other_port,
        dock: RefurbishmentDock {
            payer: paying.get::<EntityId>()?.0.clone(),
            target: wreck.get::<EntityId>()?.0.clone(),
            payer_port: world.get::<EntityId>(own_port)?.0.clone(),
            target_port: world.get::<EntityId>(other_port)?.0.clone(),
        },
        hold: paying
            .get::<ShipRepairJobs>()
            .map_or_else(|| own.clone(), |jobs| jobs.free_hold(own)),
        stripping: paying.contains::<HullStripJob>(),
        fleet_full: !wreck.contains::<StationMarker>() && free_fleet_side(world, target).is_none(),
    })
}

/// Show the player's running work on its own dock by its accepted terms;
/// otherwise quote new work on the actual dock partner at current terms.
/// Hide it for any other target.
pub fn refurbishment_quote(world: &World, payer: Entity) -> Option<RefurbishmentQuote> {
    let site = site(world, payer)?;
    let running = world
        .get::<RefurbishmentJob>(payer)
        .filter(|job| job.dock == site.dock);
    let (fit, seconds, remaining) = match running {
        Some(job) => (job.fit.clone(), job.total, Some(job.remaining)),
        None => {
            let fit = plan_refurbishment_fit(world, site.target, site.berth)?;
            (fit.clone(), fit.seconds(), None)
        }
    };
    Some(RefurbishmentQuote {
        fit,
        seconds,
        hold: site.hold,
        stripping: site.stripping,
        fleet_full: site.fleet_full,
        remaining,
    })
}

/// Toggle the Inventory verb. A press never debits stock or changes title.
/// New work accepts the current quote and its time.
pub fn press_refurbishment(world: &mut World, payer: Entity) {
    if let Ok(mut payer) = world.get_entity_mut(payer) {
        if payer.take::<RefurbishmentJob>().is_some() {
            return;
        }
    }
    let Some(site) = site(world, payer) else {
        return;
    };
    let Some(fit) = plan_refurbishment_fit(world, site.target, site.berth) else {
        return;
    };
    if site.stripping || site.fleet_full || !holds(&site.hold, &fit) {
        return;
    }
    let total = fit.seconds();
    world.entity_mut(payer).insert(RefurbishmentJob {
        dock: site.dock,
        fit,
        total,
        remaining: total,
    });
}

/// The live site of `job` while its accepted terms still hold: the same
/// valid dock, a hull that still takes the accepted fit, no strip, a fleet
/// slot for a ship and the accepted debit in the free hold. A changed
/// current quote does not matter.
///
/// # Panics
///
/// On a fit reference the current content cannot resolve. Load refuses such
/// a record before restoring it, and content does not change in play.
fn ready(world: &World, payer: Entity, job: &RefurbishmentJob) -> Option<Site> {
    let site = site(world, payer).filter(|site| site.dock == job.dock)?;
    let applies = check_refurbishment_fit(world, site.target, &job.fit).unwrap_or_else(|fault| {
        panic!(
            "refurbishment of '{}' passed Load with {fault}",
            job.dock.target
        )
    });
    (applies && !site.stripping && !site.fleet_full && holds(&site.hold, &job.fit)).then_some(site)
}

/// Refuse a Load whose saved work names a section or part the restored
/// target or the current content cannot resolve. Lost readiness is not a
/// refusal: [`restore_job`] cancels that work without payment.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn resolve_job(
    world: &World,
    target: Entity,
    job: &RefurbishmentJob,
) -> Result<(), String> {
    check_refurbishment_fit(world, target, &job.fit)
        .map(|_| ())
        .map_err(|fault| format!("the refurbishment of '{}': {fault}", job.dock.target))
}

/// Restore only after the normal joint and both hulls were restored and
/// [`resolve_job`] passed. If the accepted terms no longer hold, the
/// unfinished work ends without payment.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn restore_job(world: &mut World, payer: Entity, job: &RefurbishmentJob) {
    if ready(world, payer, job).is_some() {
        world.entity_mut(payer).insert(job.clone());
    } else {
        info!(
            "refurbishment: cancelled '{}' on Load without payment",
            job.dock.target
        );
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
    let Some(site) = ready(world, payer, &job) else {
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
    world.trigger(HullRefurbished {
        hull: target,
        payer,
    });
    info!(
        "refurbishment: claimed '{}' for {:?}",
        job.dock.target, job.fit.parts
    );
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use nova_ship::prelude::{BaseSectionConfig, DesignSection, SectionConfig, SectionKind};

    use super::*;

    const PLATE: &str = "base/HullPlate";

    /// The player docked to a derelict ship whose `core` section takes two
    /// plates. The world declares no `consts refurbishment`, so no current
    /// quote exists: only accepted terms can keep work running.
    struct Rig {
        world: World,
        payer: Entity,
        wreck: Entity,
        core: Entity,
        job: RefurbishmentJob,
    }

    fn design(ids: &[&str]) -> ShipDesignSections {
        ShipDesignSections(
            ids.iter()
                .map(|id| DesignSection {
                    id: (*id).to_string(),
                    position: Vec3::ZERO,
                    rotation: Quat::IDENTITY,
                    config: SectionConfig {
                        base: BaseSectionConfig {
                            id: (*id).to_string(),
                            ..default()
                        },
                        kind: SectionKind::Hull(default()),
                    },
                })
                .collect(),
        )
    }

    fn rig(plates: u32) -> Rig {
        let items = nova_gameplay::test_support::test_items();
        let mut world = World::new();
        world.insert_resource(Time::<()>::default());
        let payer = world
            .spawn((
                PlayerSpaceshipMarker,
                EntityId("player".into()),
                ShipInventory::new(&items, 100_000, [(PLATE.into(), plates)]),
            ))
            .id();
        let wreck = world
            .spawn((
                SpaceshipRootMarker,
                DerelictShipMarker,
                EntityId("wreck".into()),
                design(&["wreck_port", "core"]),
            ))
            .id();
        world.insert_resource(items);
        let link = world.spawn_empty().id();
        let port = |world: &mut World, hull, id: &str| {
            world
                .spawn((
                    SectionMarker,
                    DockingSectionMarker,
                    EntityId(id.into()),
                    Health::new(100.0),
                    DockedPort(link),
                    ChildOf(hull),
                ))
                .id()
        };
        let payer_port = port(&mut world, payer, "player_port");
        let wreck_port = port(&mut world, wreck, "wreck_port");
        let mut health = Health::new(100.0);
        health.current = 40.0;
        let core = world
            .spawn((
                SectionMarker,
                EntityId("core".into()),
                health,
                ChildOf(wreck),
            ))
            .id();
        world.entity_mut(link).insert(DockingConnection {
            first_ship: payer,
            first_section: payer_port,
            second_ship: wreck,
            second_section: wreck_port,
            helm: DockedHelmType::Held(payer),
            measurement_fault: false,
        });
        for hull in [payer, wreck] {
            world.entity_mut(hull).insert(DockedShip {
                connection: link,
                helm: Quat::IDENTITY,
                drives: false,
            });
        }
        let fit = RefurbishmentFit {
            work: [("core".into(), RefurbishmentSectionType::Patch(2))].into(),
            systems: ["core".into()].into(),
            parts: [(PLATE.into(), 2)].into(),
        };
        // Accepted at a slower rate than the current 6 s for two units.
        assert_eq!(fit.seconds(), 6.0);
        let job = RefurbishmentJob {
            dock: RefurbishmentDock {
                payer: "player".into(),
                target: "wreck".into(),
                payer_port: "player_port".into(),
                target_port: "wreck_port".into(),
            },
            fit,
            total: 9.0,
            remaining: 5.0,
        };
        Rig {
            world,
            payer,
            wreck,
            core,
            job,
        }
    }

    fn tick(world: &mut World, secs: f64) {
        world
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f64(secs));
        advance_refurbishment(world);
    }

    fn plates(world: &World, payer: Entity) -> u32 {
        world
            .get::<ShipInventory>(payer)
            .unwrap()
            .count(&PLATE.into())
    }

    /// Work restored from a save keeps its accepted fit, bill, total and
    /// remainder although no current quote exists. Inventory shows those
    /// terms, the play clock advances them, and completion debits the
    /// accepted bill exactly once and repairs the accepted section.
    #[test]
    fn restored_refurbishment_runs_and_pays_on_its_accepted_terms_without_a_current_quote() {
        let Rig {
            mut world,
            payer,
            wreck,
            core,
            job,
        } = rig(5);
        assert!(plan_refurbishment_fit(&world, wreck, wreck).is_none());
        resolve_job(&world, wreck, &job).expect("every reference resolves");
        restore_job(&mut world, payer, &job);
        assert_eq!(world.get::<RefurbishmentJob>(payer), Some(&job));
        assert_eq!(plates(&world, payer), 5, "Load spends no parts");

        let quote = refurbishment_quote(&world, payer).expect("the running work is shown");
        assert_eq!(
            (&quote.fit, quote.seconds, quote.remaining),
            (&job.fit, 9.0, Some(5.0))
        );
        assert!(quote.affordable());

        tick(&mut world, 3.0);
        let running = world.get::<RefurbishmentJob>(payer).unwrap();
        assert_eq!((running.total, running.remaining), (9.0, 2.0));
        assert_eq!(running.progress(), (7.0_f64 / 9.0) as f32);
        assert_eq!(plates(&world, payer), 5);

        tick(&mut world, 2.0);
        assert!(world.get::<RefurbishmentJob>(payer).is_none());
        assert_eq!(plates(&world, payer), 3, "the accepted two plates, once");
        assert_eq!(world.get::<Health>(core).unwrap().current, 100.0);
        assert!(world.get::<RefurbishedHullMarker>(wreck).is_some());
        tick(&mut world, 1.0);
        assert_eq!(plates(&world, payer), 3, "no second debit");
    }

    /// Lost readiness with valid references ends the work without payment:
    /// too few accepted parts on Load, or the patched section lost in play.
    #[test]
    fn lost_refurbishment_readiness_cancels_without_payment() {
        let Rig {
            mut world,
            payer,
            wreck,
            job,
            ..
        } = rig(1);
        resolve_job(&world, wreck, &job).expect("a short hold is not a bad reference");
        restore_job(&mut world, payer, &job);
        assert!(world.get::<RefurbishmentJob>(payer).is_none());
        assert_eq!(plates(&world, payer), 1);
        assert!(world.get::<DerelictShipMarker>(wreck).is_some());

        let Rig {
            mut world,
            payer,
            wreck,
            core,
            job,
        } = rig(5);
        restore_job(&mut world, payer, &job);
        world.entity_mut(core).despawn();
        tick(&mut world, 1.0);
        assert!(world.get::<RefurbishmentJob>(payer).is_none());
        assert_eq!(plates(&world, payer), 5);
        assert!(world.get::<DerelictShipMarker>(wreck).is_some());
    }

    /// A fit section the target's current design lacks, or a part the item
    /// catalog lacks, is a broken reference: Load refuses it rather than
    /// cancel the work.
    #[test]
    fn a_refurbishment_reference_the_current_content_lacks_refuses_the_load() {
        let Rig {
            mut world,
            wreck,
            mut job,
            ..
        } = rig(5);
        world.entity_mut(wreck).insert(design(&["wreck_port"]));
        let fault = resolve_job(&world, wreck, &job).unwrap_err();
        assert!(fault.contains("no section 'core'"), "{fault}");

        world
            .entity_mut(wreck)
            .insert(design(&["wreck_port", "core"]));
        job.fit.parts = [("base/Unobtainium".into(), 2)].into();
        let fault = resolve_job(&world, wreck, &job).unwrap_err();
        assert!(fault.contains("'base/Unobtainium'"), "{fault}");
    }
}
