//! The Section panel's Rebuild block for a lost section.
//!
//! A lost section is a section of the player ship's design with no live
//! section of that id. The Hull view draws it as a dark, see-through block, and its
//! badge's click picks it: the Section panel shows its head and, only while
//! the ship is docked with a living station, the Rebuild block.
//! Away from one, nothing rebuilds the section and no part of it is planned.
//!
//! The block reads ASSEMBLY: the recipe with the parts from the free hold
//! and station stock, Total time and Total cost, the
//! full-width Rebuild, and a read-only CRAFTING PLAN of what a Rebuild press
//! will queue. While the section's Rebuild job is pending, a part
//! counts only what the job claims, its held units and the queued output it
//! relies on, never the station's stock; a part they leave short reads red
//! with its missing count, and no Craft block shows. Rebuild is ready when
//! the station can rebuild now,
//! and when only parts are short and the craft of the shortage plans, as the
//! press then starts a job that waits for the parts and the price. Any other
//! refusal of [`RebuildSite`]'s plan disables it and names the cause in its
//! tooltip ([`rebuild_refusal`]): a short balance, its price red, as
//! `Not enough credits` with what the ship has and needs, a section with
//! nothing to mount on as `No mount`, a craft that cannot plan as its own
//! cause. A part the station
//! does not build, or a section with a job, hides it. A click raises a
//! Rebuild [`SectionRecoveryCommand`], which `super::recovery` applies.
//!
//! Touch this module when changing what the Rebuild block shows or what
//! Rebuild takes.

use std::{
    borrow::Cow,
    cell::RefCell,
    collections::{BTreeMap, HashSet},
    sync::{Arc, LazyLock},
};

use bevy::{
    ecs::{change_detection::Tick, relationship::RelationshipTarget, system::SystemParam},
    prelude::*,
    ui_widgets::Activate,
};
use nova_events::prelude::EntityId;
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;
use nova_ui::prelude::*;

use super::{
    catalogue::{assembly_payments, section_card, section_recipe},
    panel::CardPlanner,
    recovery::{RecoveryAskType, SectionRecoveryCommand},
    scene::{HullRuntime, HullViewType},
    sections::{HullSubjectType, HullViewSubject},
};
use crate::{
    craft::{
        recipe_ingredient, refusal_text, spawn_parts_plan, spawn_plan_totals, PartsPlanView,
        PartsRefusalType, PlanTotals,
    },
    icons::{InterfaceIcons, SectionIconType},
    inventory::catalog_item_card,
    observe::VerbView,
    pane::{full_width, gated_verb},
    price::ItemPriceType,
};

/// The Rebuild block's card and verb, with what they last drew.
#[derive(Component, Default)]
pub(crate) struct HullRebuildCard(Option<RebuildCardView>);

/// The name of the Rebuild block's Total cost figure, for driven runs.
pub const HULL_REBUILD_COST: &str = "HullRebuildCost";

/// What the Rebuild block shows for the picked lost section.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RebuildCardView {
    section: String,
    code: String,
    family: SectionIconType,
    /// Each recipe part, its count and the real availability at the site.
    needs: Vec<(ItemDesignId, u32, RecipeTallyType)>,
    price_multiplier: StationPriceMultiplier,
    /// The CRAFTING PLAN under Rebuild, while a part is missing.
    craft: Option<PartsPlanView>,
    /// Total time and Total cost, or why Rebuild cannot run; `None` while
    /// the section's Rebuild is pending.
    totals: Option<Result<PlanTotals, String>>,
    /// The balance is short of the price.
    short: bool,
    gate: VerbGate,
    /// Rebuild's tooltip: the cause of a disabled gate, else empty.
    reason: String,
    /// The section's hover, for the Assembly output.
    card: TooltipCard,
}

/// The name of the Rebuild of lost section `code`.
pub(super) fn rebuild_name(code: &str) -> String {
    format!("HullRebuild-{code}")
}

impl HullRebuildCard {
    /// Rebuild as drawn: its gate and hover; `None` while it hides.
    pub(super) fn observe(&self) -> Option<VerbView> {
        let view = self.0.as_ref()?;
        VerbView::gated(
            "Rebuild",
            rebuild_name(&view.code),
            &view.gate,
            view.reason.clone(),
        )
    }
}

/// A live section of the player ship, placed in ship-root space.
pub(crate) struct LiveSection {
    pub(crate) entity: Entity,
    pub(crate) id: String,
    pub(crate) position: Vec3,
    pub(crate) rotation: Quat,
    pub(crate) link_points: Vec<LinkPoint>,
    /// Whether the section works: a collapse-disabled section stays live
    /// with `SectionInactiveMarker` and does nothing.
    pub(crate) working: bool,
}

/// What a [`SectionFitting`] is built from: the site and the change ticks of
/// the research tree, of the player's research and of the recipe catalog.
pub(crate) type FittingKey = (Entity, Tick, Tick, Tick);

/// Which site a station service reads. Every living station offers every
/// service; the site rule differs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StationSiteType {
    /// The root the controlled hull is docked with: Rebuild and Jobs. Never
    /// the hull itself, so an undocked station rebuilds nothing.
    Docked,
    /// The docked root, else the controlled hull itself while it is an
    /// owned, living station. Only in a run that shows Refit; it also builds
    /// the [`SectionFitting`].
    Refit,
    /// The same site as [`Self::Refit`], for the workers it offers for hire.
    /// Only in a run that shows Ships, the page that lists them.
    Hire,
}

/// The read-only facts a station service (a rebuild or a refit) is planned
/// from: the player ship's design and live sections, and the station it is
/// docked with.
///
/// A run that hides Refit has no station that offers it: the layout stays
/// as the scenario spawned it, so no catalogue, add or delete runs. A run
/// that hides Ships has none that hires out a worker.
#[derive(SystemParam)]
pub(crate) struct StationSite<'w, 's> {
    features: Option<Res<'w, InterfaceFeatures>>,
    player: Query<
        'w,
        's,
        (
            Entity,
            Option<&'static ShipDesignSections>,
            Option<&'static DockedShip>,
            Option<&'static Children>,
            Option<&'static ShipSectionCodes>,
        ),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    connections: Query<'w, 's, &'static DockingConnection>,
    station_docks: Query<'w, 's, &'static StationDocks>,
    stations: Query<
        'w,
        's,
        (
            Option<&'static StationBuilds>,
            Option<&'static StationAdvancement>,
            Option<&'static StationPriceMultiplier>,
            Has<DerelictShipMarker>,
            Has<OwnedStationMarker>,
        ),
        With<StationMarker>,
    >,
    sections: Query<
        'w,
        's,
        (
            &'static EntityId,
            &'static Transform,
            &'static SectionLinkPoints,
            Has<SectionInactiveMarker>,
        ),
        With<SectionMarker>,
    >,
    /// Every section's root, world pose and collider, read for the docked
    /// partner's sections ([`StationSite::partner_colliders`]).
    outside: Query<
        'w,
        's,
        (
            &'static ChildOf,
            &'static GlobalTransform,
            Option<&'static SectionCollider>,
        ),
        With<SectionMarker>,
    >,
    roots: Query<'w, 's, &'static GlobalTransform, With<SpaceshipRootMarker>>,
    /// Every docked ship root, read for the ships docked to the partner,
    /// such as the player's hulls a station parks.
    docked: Query<'w, 's, (Entity, &'static DockedShip), With<SpaceshipRootMarker>>,
    tree: Option<Res<'w, GameResearchTree>>,
    recipes: Option<Res<'w, GameRecipes>>,
    research: Option<Res<'w, PlayerResearch>>,
    /// The fitting this system last built, so it is built again only when
    /// its [`FittingKey`] changes, not on every resolve.
    pub(super) fitting: Local<'s, RefCell<Option<(FittingKey, Arc<SectionFitting>)>>>,
}

/// How far past the player ship's farthest live section origin, in engine
/// units (cells), a docked partner's section still counts as near: it is
/// drawn in the Hull view and checked by the add fit. Four cells is 40 m,
/// past the largest catalogue part.
pub(crate) const PARTNER_REACH_MARGIN: f32 = 4.0;

/// What [`StationSite::resolve`] found: the controlled hull, its design,
/// its live sections, and its site: the root it is docked with, or for a
/// refit or a hire the hull itself while it is an owned, living station, with whether
/// that site is a living station that offers the service asked about, the
/// section prototypes it builds and, at a Refit site that offers it, what
/// the player may fit there.
pub(crate) struct ResolvedSite<'a> {
    pub(crate) player: Entity,
    pub(crate) design: &'a ShipDesignSections,
    /// The codes the hull holds, read through [`ResolvedSite::codes`].
    held_codes: Option<&'a ShipSectionCodes>,
    pub(crate) live: Vec<LiveSection>,
    pub(crate) partner: Option<(Entity, bool, &'a [String])>,
    /// Whether Place may take the site's stock without buying it.
    pub(crate) owned: bool,
    pub(crate) price_multiplier: StationPriceMultiplier,
    /// `Some` only for a [`StationSiteType::Refit`] site that offers it.
    pub(crate) fitting: Option<Arc<SectionFitting>>,
    /// The controlled ship's dock anchor, if it is docked.
    pub(crate) port: Option<Entity>,
    /// A controlled station's ports that hold visitors.
    pub(crate) visitor_ports: Vec<Entity>,
}

/// The stock a station refitting at itself buys from: none. Its parts come
/// from its own hold.
static NO_STOCK: LazyLock<ShipInventory> = LazyLock::new(ShipInventory::default);

impl ResolvedSite<'_> {
    /// The code of every section of the design, live and lost.
    pub(crate) fn codes(&self) -> Cow<'_, ShipSectionCodes> {
        ShipSectionCodes::of(self.held_codes, self.design)
    }

    /// Whether the controlled hull is its own site: an owned, living station.
    pub(crate) fn own_site(&self) -> bool {
        self.partner.is_some_and(|(site, ..)| site == self.player)
    }

    /// The site's stock and balance a plan reads: the docked station's, or
    /// at the hull's own site none, as it pays from its own books.
    /// `hold` reads a hull's hold and balance.
    pub(crate) fn site_stock<'h>(
        &self,
        hold: impl FnOnce(Entity) -> Option<(&'h ShipInventory, u32)>,
    ) -> Option<(&'h ShipInventory, u32)> {
        let (site, ..) = self.partner?;
        if site == self.player {
            return Some((&NO_STOCK, 0));
        }
        hold(site)
    }

    /// The [`StationPartner`] a plan reads from the site and its `stock`.
    pub(crate) fn station_partner<'a>(
        &'a self,
        stock: Option<(&'a ShipInventory, u32)>,
    ) -> Option<StationPartner<'a>> {
        let station_hull = self.own_site();
        self.partner.zip(stock).map(
            |((_, living, builds), (stock, credits_cr))| StationPartner {
                living,
                builds,
                stock,
                credits_cr,
                station_hull,
                price_multiplier: self.price_multiplier,
            },
        )
    }
}

impl StationSite<'_, '_> {
    /// Whether this run's interface shows Refit. A run that hides it keeps
    /// each ship's layout as the scenario spawned it.
    pub(crate) fn refit_shown(&self) -> bool {
        InterfaceFeatures::shown(self.features.as_deref(), InterfaceFeatureType::Refit)
    }

    /// Whether `site` is a living station ([`site_offers`]) that offers the
    /// `kind` service in this run, and the section prototypes it builds;
    /// none for a site that is no station.
    fn offers(&self, site: Entity, kind: StationSiteType) -> (bool, &[String]) {
        match self.stations.get(site) {
            Ok((builds, _, _, derelict, _)) => {
                let (living, builds) = site_offers(site, builds, derelict);
                let shown = match kind {
                    StationSiteType::Docked => true,
                    StationSiteType::Refit => self.refit_shown(),
                    StationSiteType::Hire => InterfaceFeatures::shown(
                        self.features.as_deref(),
                        InterfaceFeatureType::Ships,
                    ),
                };
                (shown && living, builds)
            }
            Err(_) => (false, &[][..]),
        }
    }

    /// The `kind` site of the controlled hull `player`: the root it is
    /// docked with through `docked`, else, for a refit or a hire, the hull
    /// itself while it is an owned, living station.
    fn site(
        &self,
        player: Entity,
        docked: Option<&DockedShip>,
        kind: StationSiteType,
    ) -> Option<(Entity, bool, &[String])> {
        let site = match docked {
            Some(docked) => docked_site(&self.connections, player, docked),
            None => {
                let own = kind != StationSiteType::Docked
                    && self
                        .stations
                        .get(player)
                        .is_ok_and(|(.., derelict, owned)| owned && !derelict);
                if !own {
                    return None;
                }
                player
            }
        };
        let (offers, builds) = self.offers(site, kind);
        Some((site, offers, builds))
    }

    /// Whether the controlled hull's `kind` site is a station the player
    /// owns. Reads no sections, so a view can ask every frame.
    pub(crate) fn owned(&self, kind: StationSiteType) -> bool {
        self.player
            .single()
            .ok()
            .and_then(|(player, _, docked, ..)| self.site(player, docked, kind))
            .is_some_and(|(site, ..)| {
                self.stations
                    .get(site)
                    .is_ok_and(|(_, _, _, _, owned)| owned)
            })
    }

    /// Whether the `kind` gate holds: the controlled hull has a design and
    /// its `kind` site is a living station that offers the service. Reads
    /// no sections, so a list can ask every frame.
    pub(crate) fn gate(&self, kind: StationSiteType) -> bool {
        self.player
            .single()
            .ok()
            .filter(|(_, design, ..)| design.is_some())
            .and_then(|(player, _, docked, ..)| self.site(player, docked, kind))
            .is_some_and(|(_, offers, _)| offers)
    }

    /// The controlled hull and its facts at its `kind` site, or `None` when
    /// there is no controlled hull or it has no design to plan from.
    ///
    /// # Panics
    ///
    /// At a Refit site that offers it, on a station with no
    /// [`StationAdvancement`], which every station root spawns and thaws
    /// with, or with no [`GameResearchTree`] or [`PlayerResearch`]: a
    /// missing one would read as an empty catalogue. Also panics if a held
    /// connection is missing or does not join the controlled hull.
    pub(crate) fn resolve(&self, kind: StationSiteType) -> Option<ResolvedSite<'_>> {
        let (player, design, docked, children, held_codes) = self.player.single().ok()?;
        let design = design?;
        let live = children
            .into_iter()
            .flatten()
            .filter_map(|child| self.sections.get(*child).ok().map(|found| (*child, found)))
            .map(|(entity, (id, transform, points, inactive))| LiveSection {
                entity,
                id: id.0.clone(),
                position: transform.translation,
                rotation: transform.rotation,
                link_points: points.0.clone(),
                working: !inactive,
            })
            .collect();
        let partner = self.site(player, docked, kind);
        let fitting = partner
            .filter(|&(_, offers, _)| offers && kind == StationSiteType::Refit)
            .map(|(site, ..)| {
                let Some(tree) = self.tree.as_ref() else {
                    panic!("Refit station {site:?} has no GameResearchTree");
                };
                let Some(research) = self.research.as_ref() else {
                    panic!("Refit station {site:?} has no PlayerResearch");
                };
                let recipes = self.recipes.as_ref().expect("Refit needs GameRecipes");
                let key = (
                    site,
                    tree.last_changed(),
                    research.last_changed(),
                    recipes.last_changed(),
                );
                let mut cache = self.fitting.borrow_mut();
                match &*cache {
                    Some((built, fitting)) if *built == key => fitting.clone(),
                    _ => {
                        let fitting = Arc::new(SectionFitting::at(tree, recipes, research));
                        *cache = Some((key, fitting.clone()));
                        fitting
                    }
                }
            });
        let port_on_hull = |dock| {
            let connection = self.connections.get(dock).unwrap_or_else(|_| {
                panic!("refit: hull {player:?} holds {dock:?} with no DockingConnection")
            });
            if connection.first_ship == player {
                connection.first_section
            } else {
                assert_eq!(
                    connection.second_ship, player,
                    "{dock:?} joins the wrong hull"
                );
                connection.second_section
            }
        };
        let port = docked.map(|docked| port_on_hull(docked.connection));
        let visitor_ports = self
            .station_docks
            .get(player)
            .ok()
            .filter(|_| kind == StationSiteType::Refit)
            .into_iter()
            .flat_map(StationDocks::iter)
            .map(port_on_hull)
            .collect();
        Some(ResolvedSite {
            player,
            design,
            held_codes,
            live,
            partner,
            owned: partner.is_some_and(|(at, ..)| {
                self.stations.get(at).is_ok_and(|(_, _, _, _, owned)| owned)
            }),
            price_multiplier: partner
                .and_then(|(at, ..)| self.stations.get(at).ok())
                .and_then(|(_, _, multiplier, _, _)| multiplier.copied())
                .unwrap_or_default(),
            fitting,
            port,
            visitor_ports,
        })
    }
}

impl StationSite<'_, '_> {
    /// The colliders of the docked partner's sections, and of the sections of
    /// every other ship docked to it (a station's parked hulls), near the
    /// player ship, in its ship-root space: those whose box comes within
    /// [`PARTNER_REACH_MARGIN`] of the ship's farthest live section origin.
    /// Empty while the ship is not docked. The add fit refuses a part that
    /// overlaps one, and the Hull view draws them.
    pub(crate) fn partner_colliders(
        &self,
        resolved: &ResolvedSite<'_>,
    ) -> Vec<PlacedSectionCollider> {
        let Some((partner, ..)) = resolved.partner else {
            return Vec::new();
        };
        let Ok(ship) = self.roots.get(resolved.player) else {
            return Vec::new();
        };
        let reach = resolved
            .live
            .iter()
            .map(|section| section.position.length())
            .fold(0.0_f32, f32::max)
            + PARTNER_REACH_MARGIN;
        let berthed: Vec<Entity> = self
            .docked
            .iter()
            .filter(|&(ship, docked)| {
                ship != resolved.player
                    && self
                        .connections
                        .get(docked.connection)
                        .is_ok_and(|connection| connection.joins(partner))
            })
            .map(|(ship, _)| ship)
            .collect();
        self.outside
            .iter()
            .filter(|(root, ..)| {
                (root.parent() == partner && partner != resolved.player)
                    || berthed.contains(&root.parent())
            })
            .map(|(_, pose, collider)| {
                let local = pose.reparented_to(ship);
                PlacedSectionCollider {
                    position: local.translation,
                    rotation: local.rotation,
                    collider: collider.copied().unwrap_or_default(),
                }
            })
            .filter(|placed| placed.position.length() - placed.half_extents().length() <= reach)
            .collect()
    }
}

impl ResolvedSite<'_> {
    /// The design sections with no live section of that id, in design order.
    pub(crate) fn lost(&self) -> impl Iterator<Item = &DesignSection> {
        let live: HashSet<&str> = self
            .live
            .iter()
            .map(|section| section.id.as_str())
            .collect();
        self.design
            .0
            .iter()
            .filter(move |section| !live.contains(section.id.as_str()))
    }
}

/// Rebuild's gate and tooltip for `refusal`: hidden where the station does
/// not rebuild the section, else disabled with its cause. Parts short that
/// the craft here covers are not a refusal of the press: the card asks the
/// craft plan first.
pub(crate) fn rebuild_refusal(
    refusal: &SectionRebuildRefusalType,
    items: &GameItems,
) -> (VerbGate, String) {
    let reason = match refusal {
        SectionRebuildRefusalType::NoRebuildSite
        | SectionRebuildRefusalType::NotBuilt
        | SectionRebuildRefusalType::SectionNotLost => return (VerbGate::Hidden, String::new()),
        SectionRebuildRefusalType::Unanchored => "No mount".to_string(),
        SectionRebuildRefusalType::Payment(RecipePaymentRefusalType::MissingParts {
            item, ..
        }) => format!("Short: {}", items.design(item).name),
        SectionRebuildRefusalType::Payment(RecipePaymentRefusalType::InsufficientCredits {
            need,
            have,
        }) => credits_reason(u64::from(*have), *need),
        SectionRebuildRefusalType::Payment(RecipePaymentRefusalType::CreditOverflow) => {
            STATION_CREDITS_FULL.to_string()
        }
    };
    (VerbGate::Disabled, reason)
}

/// The actual refusal of a Hull parts plan.
pub(super) fn parts_refusal_reason(refusal: &PartsRefusalType, items: &GameItems) -> String {
    match refusal {
        PartsRefusalType::Uncraftable { item, count } => {
            format!("No craft here for {count} x {}", items.design(item).name)
        }
        PartsRefusalType::Planner(CraftRefusalType::ShortInput { item, need, have }) => {
            format!("Short: {have}/{need} x {}", items.design(item).name)
        }
        PartsRefusalType::Planner(CraftRefusalType::ShortCredits { need, have }) => {
            credits_reason(u64::from(*have), *need)
        }
        PartsRefusalType::Planner(CraftRefusalType::NotAtCraftStation) => NO_CRAFT_HERE.to_string(),
        PartsRefusalType::Planner(CraftRefusalType::CreditOverflow) => {
            STATION_CREDITS_FULL.to_string()
        }
        PartsRefusalType::Planner(CraftRefusalType::BadBatches) => "Craft batch limit".to_string(),
        PartsRefusalType::HoldFull { need_g, capacity_g } => {
            format!("Cargo: {} / {}", kg_text(*capacity_g), kg_text(*need_g))
        }
    }
}

/// The tooltip of a craft that runs nowhere the ship is.
const NO_CRAFT_HERE: &str = "No craft here";

/// The tooltip of a payment the station's balance cannot hold.
const STATION_CREDITS_FULL: &str = "Station credits full";

/// The tooltip of a balance of `have` credits short of `need`.
fn credits_reason(have: u64, need: u64) -> String {
    format!(
        "Not enough credits: have {}, need {}",
        cr_text(have),
        cr_text(need)
    )
}

/// Respawn the Rebuild block's card and verb when the picked lost section,
/// what its rebuild takes, what is queued or craftable of it, or its gate
/// change. A picked lost section that is
/// lost no more, or a hull shown read-only, is unpicked.
#[expect(
    clippy::too_many_arguments,
    reason = "the pick, the site, the holds and the card it draws"
)]
pub(crate) fn update_hull_rebuild_card(
    mut commands: Commands,
    mut runtime: ResMut<HullRuntime>,
    subject: Res<HullViewSubject>,
    (items, recipes): (Option<Res<GameItems>>, Option<Res<GameRecipes>>),
    icons: Res<InterfaceIcons>,
    site: StationSite,
    rebuild: RebuildSite,
    mut holds: ParamSet<(
        Query<(&ShipInventory, &ShipCredits, Option<&ShipRepairJobs>)>,
        Option<CardPlanner>,
    )>,
    mut q_card: Query<(Entity, &mut HullRebuildCard)>,
) {
    if !runtime.active {
        return;
    }
    let resolved = site
        .resolve(StationSiteType::Docked)
        .filter(|_| subject.0 == HullSubjectType::Player);
    if let Some(picked) = runtime.selected_lost.as_deref() {
        let lost = resolved
            .as_ref()
            .is_some_and(|resolved| resolved.lost().any(|section| section.id == picked));
        if !lost {
            runtime.selected_lost = None;
        }
    }
    let rebuilds = rebuild
        .resolve()
        .filter(|rebuilds| rebuilds.station.is_some_and(|(_, offers, _)| offers));
    let code = runtime
        .selected_lost
        .as_deref()
        .zip(resolved.as_ref())
        .and_then(|(lost, resolved)| Some(resolved.codes().get(lost)?.to_string()));
    let view = match (
        runtime.selected_lost.as_deref(),
        code,
        rebuilds,
        items.as_deref(),
        recipes.as_deref(),
    ) {
        (Some(lost), Some(code), Some(rebuilds), Some(items), Some(recipes)) => {
            // The Catalogue view hides the card.
            let shown = runtime.view != HullViewType::Catalogue;
            rebuild_card_view(
                &rebuilds, items, recipes, lost, code, &mut holds, shown, &icons,
            )
        }
        _ => None,
    };
    for (entity, mut shown) in &mut q_card {
        if shown.0 == view {
            continue;
        }
        commands.entity(entity).despawn_children();
        if let Some(view) = &view {
            commands.entity(entity).with_children(|block| {
                spawn_rebuild_card(
                    block,
                    view,
                    (
                        items.as_deref().expect("a drawn Rebuild has items"),
                        recipes.as_deref(),
                    ),
                    &icons,
                )
            });
        }
        shown.0.clone_from(&view);
    }
}

/// What the Rebuild block shows for lost section `lost`, coded `code`, at
/// `resolved`.
fn rebuild_card_view(
    resolved: &ResolvedRebuildSite<'_>,
    items: &GameItems,
    recipes: &GameRecipes,
    lost: &str,
    code: String,
    holds: &mut ParamSet<(
        Query<(&ShipInventory, &ShipCredits, Option<&ShipRepairJobs>)>,
        Option<CardPlanner>,
    )>,
    shown: bool,
    icons: &InterfaceIcons,
) -> Option<RebuildCardView> {
    let section = resolved.design.get(lost)?;
    let parts: BTreeMap<_, _> = recipes
        .section_recipe(&section.config.base.id)
        .into_iter()
        .flat_map(|recipe| recipe.inputs.iter().cloned())
        .collect();
    let q_holds = holds.p0();
    let (own, own_cr, jobs) = q_holds.get(resolved.player).ok()?;
    let jobs = jobs.cloned().unwrap_or_default();
    let free = jobs.free_hold(own);
    // The docked station's stock, as Rebuild's apply reads it.
    let partner = resolved.site_stock(|site| {
        q_holds
            .get(site)
            .ok()
            .map(|(stock, credits, _)| (stock, credits.0))
    });
    let held: BTreeMap<&ItemDesignId, u32> = parts
        .keys()
        .map(|item| {
            let stocked = partner.map_or(0, |(stock, _)| stock.count(item));
            (item, free.count(item) + stocked)
        })
        .collect();
    let planned = resolved.plan(items, recipes, section, &free, own_cr.0, partner);
    // While this section's Rebuild is pending, the hold units its job claims
    // in press order, as the executor pays from them. The station's stock is
    // not counted: the job reserves none of it.
    let job_held = jobs
        .0
        .iter()
        .position(|job| job.section == lost)
        .map(|index| jobs.held_claims(own).swap_remove(index));
    let busy = job_held.is_some();
    let partner_stock = partner.map(|(stock, _)| stock.clone());
    let short = parts.iter().any(|(item, &count)| held[item] < count);
    let plan_parts = shown && short && !busy;
    let short_cr = matches!(
        planned,
        Err(SectionRebuildRefusalType::Payment(
            RecipePaymentRefusalType::InsufficientCredits { .. }
        ))
    );
    let mut craft_rows = None;
    let mut made = BTreeMap::new();
    let (gate, reason) = match &planned {
        _ if busy => (VerbGate::Hidden, String::new()),
        Ok(_) => (VerbGate::Ready, String::new()),
        // Parts come first in the payment check, so a short balance can hide
        // behind them. Rebuild still starts a job when the craft of the
        // shortage plans, as the press plans it, and the job waits for the
        // parts and the price.
        Err(SectionRebuildRefusalType::Payment(RecipePaymentRefusalType::MissingParts {
            ..
        })) => {
            let job = RepairJob::rebuild(section.id.clone(), code.clone(), parts.clone());
            let stock = partner_stock.clone().unwrap_or_default();
            let planner = holds.p1();
            match planner
                .as_ref()
                .map(|planner| planner.rebuild_parts_plan(&job, &stock))
            {
                Some(Ok(Some((site, plan)))) => {
                    if shown {
                        let (rows, units) = planner
                            .as_ref()
                            .unwrap()
                            .rebuild_plan_view(&site, &plan, icons);
                        craft_rows = Some(rows);
                        made = units;
                    }
                    (VerbGate::Ready, String::new())
                }
                Some(Ok(None)) => (VerbGate::Ready, String::new()),
                Some(Err(refusal)) => {
                    let reason = parts_refusal_reason(&refusal, items);
                    if shown {
                        craft_rows = Some(PartsPlanView::Refused(reason.clone()));
                    }
                    (VerbGate::Disabled, reason)
                }
                None => (VerbGate::Disabled, NO_CRAFT_HERE.to_string()),
            }
        }
        Err(refusal) => rebuild_refusal(refusal, items),
    };
    let name = &section.config.base.name;
    let lead = |bought, price_cr| {
        PlanTotals::lead(
            name,
            0.0,
            assembly_payments(items, bought, price_cr, resolved.price_multiplier),
        )
    };
    let totals = match &planned {
        _ if busy => None,
        Ok(payment) => Some(Ok(lead(Some(&payment.bought), u64::from(payment.price_cr)))),
        Err(SectionRebuildRefusalType::Payment(
            RecipePaymentRefusalType::InsufficientCredits { need, .. },
        )) => Some(Ok(lead(None, *need))),
        _ => Some(match &craft_rows {
            Some(plan) => plan.totals(lead(None, 0)).map_err(str::to_string),
            None if gate == VerbGate::Ready => Ok(lead(None, 0)),
            None => Err(refusal_text(&reason).to_string()),
        }),
    };
    let stock = partner_stock.filter(|_| plan_parts);
    let cover = holds
        .p1()
        .as_ref()
        .filter(|_| plan_parts)
        .map_or_else(BTreeMap::new, |planner| {
            planner.queued_parts(&parts, stock.as_ref())
        });
    // The queued output the pending job claims; nothing more is crafted for
    // it from the card.
    let job_queued = job_held.as_ref().map(|_| {
        holds
            .p1()
            .as_ref()
            .map(|planner| planner.job_queued(resolved.player, lost))
            .unwrap_or_default()
    });
    let needs = parts
        .iter()
        .map(|(item, &count)| {
            let tally = match (&job_held, &job_queued) {
                (Some(job_held), Some(job_queued)) => RecipeTallyType::CountPending {
                    have: job_held.get(item).copied().unwrap_or(0),
                    queued: job_queued.get(item).copied().unwrap_or(0),
                    craft: 0,
                },
                _ => match &planned {
                    Ok(payment) => RecipeTallyType::Availability {
                        total: count,
                        have: free.count(item),
                        buy: payment.bought.get(item).copied().unwrap_or(0),
                        craft: 0,
                    },
                    Err(_) => RecipeTallyType::CountPending {
                        have: held[item],
                        queued: cover.get(item).copied().unwrap_or(0),
                        craft: made.get(item).copied().unwrap_or(0),
                    },
                },
            };
            (item.clone(), count, tally)
        })
        .collect();
    Some(RebuildCardView {
        section: section.id.clone(),
        code,
        family: SectionIconType::of(section.config.kind.class()),
        needs,
        price_multiplier: resolved.price_multiplier,
        craft: craft_rows,
        totals,
        short: short_cr,
        gate,
        reason,
        card: section_card(&section.config, items, recipes, icons),
    })
}

fn spawn_rebuild_verb(slot: &mut ChildSpawnerCommands, view: &RebuildCardView) {
    let section = view.section.clone();
    gated_verb(
        slot,
        rebuild_name(&view.code),
        ButtonSpec::control("Rebuild").primary(),
        view.gate.clone(),
    )
    .insert(Tooltip(view.reason.clone()))
    .observe(
        move |_activate: On<Activate>, mut presses: MessageWriter<SectionRecoveryCommand>| {
            presses.write(SectionRecoveryCommand {
                section: section.clone(),
                ask: RecoveryAskType::Rebuild,
            });
        },
    )
    .entry::<Node>()
    .and_modify(full_width);
}

/// The selected section's ASSEMBLY, its totals, Rebuild and the parts
/// Rebuild will queue.
fn spawn_rebuild_card(
    block: &mut ChildSpawnerCommands,
    view: &RebuildCardView,
    (items, recipes): (&GameItems, Option<&GameRecipes>),
    icons: &InterfaceIcons,
) {
    block.spawn(section_heading("Assembly"));
    let price = ItemPriceType::ReferenceTrade(ItemTradeType::Buy, view.price_multiplier);
    let needs = view
        .needs
        .iter()
        .map(|(item, need, tally)| {
            let card = catalog_item_card(items.design(item), items, recipes, icons, &price);
            recipe_ingredient(card, *need, *tally, true)
        })
        .collect();
    let conversion = section_recipe(
        &view.code,
        view.family,
        needs,
        (icons, Some(view.card.clone())),
    );
    block.spawn(recipe_plan(vec![conversion], RecipePlanColumns::PANEL));
    if let Some(totals) = &view.totals {
        spawn_plan_totals(
            block,
            totals.as_ref().map_err(String::as_str),
            (Name::new(HULL_REBUILD_COST), Short(view.short)),
        );
    }
    if view.gate != VerbGate::Hidden {
        spawn_rebuild_verb(block, view);
    }
    if let Some(plan) = &view.craft {
        spawn_parts_plan(block, plan);
    }
}
