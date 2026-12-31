//! A station rebuild of a lost section of the player ship, and the rebuild
//! jobs that wait for one.
//!
//! [`RebuildSite`] resolves where the player ship rebuilds: the station it
//! is docked with, whether that station is living, and the section
//! prototypes it builds. [`ResolvedRebuildSite::plan`] plans a lost
//! section's rebuild there and [`ResolvedRebuildSite::rebuild`] pays it and
//! raises the [`SectionRebuildRequest`]. The Hull pane's Rebuild press and
//! Rebuild card and [`rebuild_pending_sections`] read these, so a press, the
//! card and a waiting job apply one rule. [`docked_site`], [`site_offers`]
//! and [`pay_at_site`] are the dock, offer and payment rules every station
//! service shares.
//!
//! [`rebuild_pending_sections`] checks the rebuild jobs every frame, in
//! press order: the dock, the living station, the lost section, its mount and the
//! payment from the job's held claim and the live station stock. The first
//! job that passes rebuilds at once and ends; its crafts left in the queue
//! lose their label. A job that fails a check waits. Nothing at the station
//! is reserved.
//!
//! Touch this module when changing where a station rebuilds, what a rebuild
//! takes, or when a pending rebuild runs.

use std::collections::BTreeMap;

use bevy::{ecs::system::SystemParam, prelude::*};
use nova_events::prelude::{CreditChangeCauseType, EntityId};
use nova_gameplay::prelude::{
    plan_section_rebuild, DerelictShipMarker, GameItems, GameRecipes, ItemDesignId,
    PlayerSpaceshipMarker, RecipePayment, SectionMarker, SectionRebuildRefusalType, ShipCredits,
    ShipInventory, ShipInventoryReport, ShipInventoryReports, SpaceshipRootMarker, StationBuilds,
    StationMarker, StationPartner, StationPriceMultiplier,
};

use super::prelude::{
    lost_section_facts, DesignSection, DockedShip, DockingConnection, LinkPoint,
    PlacedSectionLinkPoints, RepairWorkType, SectionLinkPoints, SectionRebuildRequest,
    ShipCraftQueue, ShipDesignSections, ShipRepairJobs,
};

/// The station rebuild site, its plan and payment, and the pending rebuild run.
pub mod prelude {
    pub use super::{
        claimed_hold, docked_site, pay_at_site, rebuild_pending_sections, site_offers, RebuildSite,
        ResolvedRebuildSite, SiteHolds,
    };
}

/// The holds a site payment reads and moves: every hull's hold, balance and
/// reports.
pub type SiteHolds<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut ShipInventory,
        &'static mut ShipCredits,
        &'static mut ShipInventoryReports,
    ),
>;

/// The root that hull `ship` is docked with through `docked`.
///
/// # Panics
///
/// When `docked` names a connection with no [`DockingConnection`]: a dock
/// and its connection spawn and despawn together.
pub fn docked_site(
    connections: &Query<&DockingConnection>,
    ship: Entity,
    docked: &DockedShip,
) -> Entity {
    let connection = connections.get(docked.connection).unwrap_or_else(|_| {
        panic!(
            "hull {ship:?} is docked through {:?}, which has no DockingConnection",
            docked.connection
        )
    });
    if connection.first_ship == ship {
        connection.second_ship
    } else {
        connection.first_ship
    }
}

/// Whether the station root `site`, with `builds` and whether it is
/// `derelict`, offers its services, and the section prototypes it builds.
/// Every living station offers every station service; a dead one offers
/// none, as a docked ship only loots it.
///
/// # Panics
///
/// On a station without [`StationBuilds`]: every station root spawns and
/// thaws with it.
pub fn site_offers(
    site: Entity,
    builds: Option<&StationBuilds>,
    derelict: bool,
) -> (bool, &[String]) {
    let Some(builds) = builds else {
        panic!("station {site:?} carries no StationBuilds");
    };
    (!derelict, builds.0.as_slice())
}

/// Pay a planned `payment` for hull `ship` at `site`: the parts from the
/// hull's hold, the bought parts from the site's, and the price from the
/// hull to the site. A station refitting at itself (`site` is `ship`) buys
/// nothing and spends the price from its balance.
///
/// # Panics
///
/// When the hull or the site carries no hold: a planned payment read both.
pub fn pay_at_site(
    holds: &mut SiteHolds<'_, '_>,
    ship: Entity,
    site: Entity,
    payment: &RecipePayment,
    cause: CreditChangeCauseType,
) {
    if site == ship {
        let (mut own, mut own_cr, mut reports) =
            holds.get_mut(ship).expect("the paying hull carries a hold");
        assert!(
            payment.bought.is_empty() && payment.from_station.is_empty(),
            "a station refitting at itself uses its own cargo directly"
        );
        for (item, &count) in &payment.from_hold {
            own.remove(item, count);
        }
        let spent_cr = own_cr.0 - payment.price_cr;
        reports.change_credits(&mut own_cr, spent_cr, cause);
        return;
    }
    let Ok([(mut own, mut own_cr, mut own_reports), (mut stock, mut site_cr, mut site_reports)]) =
        holds.get_many_mut([ship, site])
    else {
        panic!("hull {ship:?} and site {site:?} each carry a hold");
    };
    for (item, &count) in &payment.from_hold {
        own.remove(item, count);
    }
    for (item, &count) in payment.from_station.iter().chain(&payment.bought) {
        stock.remove(item, count);
    }
    let paid_cr = own_cr.0 - payment.price_cr;
    let earned_cr = site_cr.0 + payment.price_cr;
    own_reports.change_credits(&mut own_cr, paid_cr, cause);
    site_reports.change_credits(&mut site_cr, earned_cr, cause);
}

/// What a station rebuild of the player ship reads: its design and live
/// sections, and the station it is docked with.
#[derive(SystemParam)]
pub struct RebuildSite<'w, 's> {
    player: Query<
        'w,
        's,
        (
            Entity,
            Option<&'static ShipDesignSections>,
            Option<&'static DockedShip>,
            Option<&'static Children>,
        ),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    connections: Query<'w, 's, &'static DockingConnection>,
    stations: Query<
        'w,
        's,
        (
            Option<&'static StationBuilds>,
            Has<DerelictShipMarker>,
            Option<&'static StationPriceMultiplier>,
        ),
        With<StationMarker>,
    >,
    /// Every section, a collapse-disabled one included: it stays live, so
    /// its design section is not lost.
    sections: Query<
        'w,
        's,
        (
            &'static EntityId,
            &'static Transform,
            &'static SectionLinkPoints,
        ),
        With<SectionMarker>,
    >,
}

/// What [`RebuildSite::resolve`] found for the player ship.
pub struct ResolvedRebuildSite<'a> {
    /// The player ship root.
    pub player: Entity,
    /// Its design.
    pub design: &'a ShipDesignSections,
    /// The root it is docked with, whether that is a living station, and
    /// the section prototypes it builds. `None` while
    /// the ship is not docked.
    pub station: Option<(Entity, bool, &'a [String])>,
    /// The docked station's prices for bought parts.
    pub price_multiplier: StationPriceMultiplier,
    /// Each live section's id, ship-root position, rotation and link points.
    live: Vec<(String, Vec3, Quat, Vec<LinkPoint>)>,
}

impl RebuildSite<'_, '_> {
    /// The player ship's Rebuild site, or `None` with no player ship or no
    /// design to rebuild from.
    pub fn resolve(&self) -> Option<ResolvedRebuildSite<'_>> {
        let (player, design, docked, children) = self.player.single().ok()?;
        let design = design?;
        let live = children
            .into_iter()
            .flatten()
            .filter_map(|child| self.sections.get(*child).ok())
            .map(|(id, transform, points)| {
                (
                    id.0.clone(),
                    transform.translation,
                    transform.rotation,
                    points.0.clone(),
                )
            })
            .collect();
        let mut price_multiplier = StationPriceMultiplier::NORMAL;
        let station = docked.map(|docked| {
            let site = docked_site(&self.connections, player, docked);
            let (living, builds) = match self.stations.get(site) {
                Ok((builds, derelict, multiplier)) => {
                    price_multiplier = multiplier.copied().unwrap_or_default();
                    site_offers(site, builds, derelict)
                }
                Err(_) => (false, &[][..]),
            };
            (site, living, builds)
        });
        Some(ResolvedRebuildSite {
            player,
            design,
            station,
            price_multiplier,
            live,
        })
    }
}

impl ResolvedRebuildSite<'_> {
    /// The docked station's stock and balance, read by `hold`; `None` while
    /// undocked or when the station carries no hold.
    pub fn site_stock<'h>(
        &self,
        hold: impl FnOnce(Entity) -> Option<(&'h ShipInventory, u32)>,
    ) -> Option<(&'h ShipInventory, u32)> {
        let (site, ..) = self.station?;
        hold(site)
    }

    /// Plan rebuilding design section `section` at the docked station, with
    /// the hold `own`, the balance `own_cr` and the station's `stock` and
    /// balance. Refused with no station.
    ///
    /// # Panics
    ///
    /// With a station but no `stock`: every root carries a hold and a
    /// balance.
    pub fn plan(
        &self,
        items: &GameItems,
        recipes: &GameRecipes,
        section: &DesignSection,
        own: &ShipInventory,
        own_cr: u32,
        stock: Option<(&ShipInventory, u32)>,
    ) -> Result<RecipePayment, SectionRebuildRefusalType> {
        let live: Vec<(&str, PlacedSectionLinkPoints<'_>)> = self
            .live
            .iter()
            .map(|(id, position, rotation, link_points)| {
                (
                    id.as_str(),
                    PlacedSectionLinkPoints {
                        position: *position,
                        rotation: *rotation,
                        link_points,
                    },
                )
            })
            .collect();
        let facts = lost_section_facts(section, &live);
        let Some(partner) =
            self.station
                .zip(stock)
                .map(
                    |((_, living, builds), (stock, credits_cr))| StationPartner {
                        living,
                        builds,
                        stock,
                        credits_cr,
                        station_hull: false,
                        price_multiplier: self.price_multiplier,
                    },
                )
        else {
            assert!(
                self.station.is_none(),
                "a site carries a ShipInventory and ShipCredits"
            );
            return Err(SectionRebuildRefusalType::NoRebuildSite);
        };
        let recipe = recipes
            .section_recipe(&section.config.base.id)
            .ok_or(SectionRebuildRefusalType::NotBuilt)?;
        plan_section_rebuild(
            items,
            &section.config.base.id,
            &recipe.inputs,
            partner,
            own_cr,
            facts.lost,
            facts.anchored,
            own,
        )
    }

    /// Pay `payment` at the docked station, queue the `Rebuilt` report and
    /// raise the [`SectionRebuildRequest`] that spawns `section`, coded
    /// `code`, at full health.
    ///
    /// # Panics
    ///
    /// With no station, or a hold missing: a planned payment read both.
    pub fn rebuild(
        &self,
        holds: &mut SiteHolds<'_, '_>,
        commands: &mut Commands,
        section: &DesignSection,
        code: String,
        payment: &RecipePayment,
    ) {
        let (site, ..) = self.station.expect("a planned rebuild has a station");
        pay_at_site(
            holds,
            self.player,
            site,
            payment,
            CreditChangeCauseType::Rebuild,
        );
        let (.., mut own_reports) = holds
            .get_mut(self.player)
            .expect("the player ship carries a hold");
        let mut parts = payment.from_hold.clone();
        for (item, count) in &payment.bought {
            *parts.entry(item.clone()).or_default() += count;
        }
        own_reports.0.push(ShipInventoryReport::Rebuilt {
            section: code,
            parts,
            price_cr: payment.price_cr,
        });
        commands.trigger(SectionRebuildRequest {
            entity: self.player,
            section: section.id.clone(),
        });
    }
}

/// `hold` cut down to the units of `claim`.
pub fn claimed_hold(hold: &ShipInventory, claim: &BTreeMap<ItemDesignId, u32>) -> ShipInventory {
    let mut own = hold.clone();
    for (item, count) in hold.stacks() {
        let keep = claim.get(item).copied().unwrap_or(0).min(count);
        if keep < count {
            own.remove(item, count - keep);
        }
    }
    own
}

/// Rebuild the first pending rebuild job, in press order, whose checks pass
/// now: a dock at a living station that builds the part,
/// a lost section with a mount, and a payment from the job's held claim and
/// the live station stock. The job ends, and its crafts left in the queue
/// lose their label. Every other job waits. One rebuild a frame: a rebuilt
/// section's mount points join the live sections only after its spawn.
pub fn rebuild_pending_sections(
    mut commands: Commands,
    catalogs: (Option<Res<GameItems>>, Option<Res<GameRecipes>>),
    site: RebuildSite,
    mut holds: SiteHolds,
    mut q_jobs: Query<
        (&mut ShipRepairJobs, Option<&mut ShipCraftQueue>),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
) {
    let Ok((mut jobs, queue)) = q_jobs.single_mut() else {
        return;
    };
    if !jobs
        .0
        .iter()
        .any(|job| matches!(job.work, RepairWorkType::Rebuild { .. }))
    {
        return;
    }
    let (Some(items), Some(recipes)) = (catalogs.0.as_deref(), catalogs.1.as_deref()) else {
        return;
    };
    let Some(resolved) = site.resolve() else {
        return;
    };
    let ready = {
        let (own, own_cr, _) = holds
            .get(resolved.player)
            .expect("the player ship carries a ShipInventory and ShipCredits");
        let stock = resolved.site_stock(|site| {
            holds
                .get(site)
                .ok()
                .map(|(stock, credits, _)| (stock, credits.0))
        });
        let claims = jobs.held_claims(own);
        jobs.0
            .iter()
            .zip(&claims)
            .enumerate()
            .find_map(|(index, (job, claim))| {
                if !matches!(job.work, RepairWorkType::Rebuild { .. }) {
                    return None;
                }
                // A section the design no longer names has nothing to rebuild.
                let section = resolved.design.get(&job.section)?;
                let mine = claimed_hold(own, claim);
                resolved
                    .plan(items, recipes, section, &mine, own_cr.0, stock)
                    .ok()
                    .map(|payment| (index, payment))
            })
    };
    let Some((index, payment)) = ready else {
        return;
    };
    let job = jobs.0.remove(index);
    if let Some(mut queue) = queue {
        queue.clear_job(&job.section);
    }
    let section = resolved
        .design
        .get(&job.section)
        .expect("the check above found the section");
    resolved.rebuild(&mut holds, &mut commands, section, job.code, &payment);
}
