//! The Hull panel's Missing table and the Section panel's Rebuild block.
//!
//! A lost section is a section of the player ship's design with no live
//! section of that id. The Missing table lists each lost section by its
//! design code and part name, and hides while nothing is lost. A row's
//! click picks it: the Section panel shows its head and the Rebuild block,
//! a recipe card of what a rebuild takes (the recipe parts in, counted from
//! the hold and, docked, the station's stock; the price docked or the
//! seconds in the field over the arrow; the section out) over Rebuild. A
//! short part or balance disables Rebuild; a section with nothing to mount
//! on tags it `NO MOUNT`; a part the station does not build, a dock that
//! offers no rebuild and a running field rebuild hide it. A click raises a
//! [`SectionRebuildCommand`]; [`apply_hull_rebuild_commands`] plans it with
//! [`plan_section_rebuild`] at the site the ship is at:
//!
//! - Docked: the station rebuilds at once. The handler takes the parts and
//!   the credits and raises the [`SectionRebuildRequest`] the scenario crate
//!   spawns the section from.
//! - Undocked: a field rebuild. The handler starts a [`RepairJob`] that takes
//!   the recipe's parts from the hold when its time is up and raises the same
//!   request. The parts other jobs hold back are not free for it.
//!
//! Touch this module when changing what the Missing table or the Rebuild
//! block shows or what Rebuild takes.

use std::{
    collections::{BTreeMap, HashSet},
    sync::LazyLock,
};

use bevy::{ecs::system::SystemParam, prelude::*, ui_widgets::Activate};
use nova_events::prelude::{CreditChangeCauseType, EntityId};
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;
use nova_sound::prelude::*;
use nova_ui::prelude::*;

use super::{
    scene::HullRuntime,
    sections::{design_section_code, HullSubjectType, HullViewSubject},
};
use crate::{
    icons::{InterfaceIcons, SectionIconType},
    inventory::category_color,
    pane::gated_verb,
};

/// A request to rebuild one lost section of the player ship, raised by a
/// lost-list Rebuild button.
#[derive(Message, Clone, Debug)]
pub struct SectionRebuildCommand {
    /// The design section id.
    pub section: String,
}

/// The name of the Missing block, for driven runs.
pub const HULL_MISSING: &str = "HullMissing";

/// The Missing block: its head and table, with the rows they were built
/// from, so they respawn only when one changes.
#[derive(Component, Default)]
pub(crate) struct HullMissingRows(Option<Vec<MissingRow>>);

/// One lost section as the Missing table shows it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MissingRow {
    section: String,
    code: String,
    name: String,
    family: SectionIconType,
    picked: bool,
}

/// The Missing table's columns: the design code and the part.
const MISSING_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Section", ColumnWidthType::Px(80.0)),
    TableColumn::new("Part", ColumnWidthType::Share(1.0)),
];

/// The Rebuild block's card and verb, with what they last drew.
#[derive(Component, Default)]
pub(crate) struct HullRebuildCard(Option<RebuildCardView>);

/// What the Rebuild block shows for the picked lost section.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RebuildCardView {
    section: String,
    code: String,
    family: SectionIconType,
    /// Each recipe part: its name, category, count and what the hold (and,
    /// docked, the station) has.
    needs: Vec<(String, ItemCategoryType, u32, u32)>,
    /// The price docked, the seconds in the field.
    over: String,
    gate: VerbGate,
}

/// A live section of the player ship, placed in ship-root space.
pub(crate) struct LiveSection {
    pub(crate) entity: Entity,
    pub(crate) id: String,
    pub(crate) position: Vec3,
    pub(crate) rotation: Quat,
    link_points: Vec<LinkPoint>,
    /// Whether the section works: a collapse-disabled section stays live
    /// with `SectionInactiveMarker` and does nothing.
    pub(crate) working: bool,
}

/// The read-only facts a station service (a rebuild or a swap) is planned
/// from: the player ship's design and live sections, and the station it is
/// docked with.
///
/// A run that hides Refit has no station that offers it: the layout stays
/// as the scenario spawned it, so no catalogue, add, swap or delete runs.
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
        ),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    connections: Query<'w, 's, &'static DockingConnection>,
    stations: Query<
        'w,
        's,
        (
            Option<&'static StationServices>,
            Option<&'static StationBuilds>,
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
    /// Each station's research set and the tree, read for the site's
    /// [`ResearchStatType::RefitCost`] bonus.
    research: Query<'w, 's, &'static StationResearch, With<StationMarker>>,
    tree: Option<Res<'w, GameResearchTree>>,
    /// Every docked ship root, read for the ships docked to the partner,
    /// such as the player's hulls a station parks.
    docked: Query<'w, 's, (Entity, &'static DockedShip), With<SpaceshipRootMarker>>,
}

/// How far past the player ship's farthest live section origin, in engine
/// units (cells), a docked partner's section still counts as near: it is
/// drawn in the Hull view and checked by the add fit. Four cells is 40 m,
/// past the largest catalogue part.
pub(crate) const PARTNER_REACH_MARGIN: f32 = 4.0;

/// What [`StationSite::resolve`] found: the controlled hull, its design,
/// its live sections, and its site: the root it is docked with, or the hull
/// itself while it is an owned, living station, with whether that site is a
/// living station offering the service asked about, and the section
/// prototypes it builds.
pub(crate) struct ResolvedSite<'a> {
    pub(crate) player: Entity,
    pub(crate) design: &'a ShipDesignSections,
    pub(crate) live: Vec<LiveSection>,
    pub(crate) partner: Option<(Entity, bool, &'a [String])>,
    /// The site's research bonus to a section's credits, in percent: 0 with
    /// no site.
    pub(crate) refit_percent: i32,
    /// The controlled hull's port the dock holds by, while it is docked.
    pub(crate) port: Option<Entity>,
}

/// The holds a site payment reads and moves: every hull's hold, balance and
/// reports.
pub(crate) type SiteHolds<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut ShipInventory,
        &'static mut ShipCredits,
        &'static mut ShipInventoryReports,
    ),
>;

/// The stock a station refitting at itself buys from: none. Its parts come
/// from its own hold.
static NO_STOCK: LazyLock<ShipInventory> = LazyLock::new(ShipInventory::default);

impl ResolvedSite<'_> {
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
            |((_, offers, builds), (stock, credits_cr))| StationPartner {
                offers,
                builds,
                stock,
                credits_cr,
                station_hull,
                refit_percent: self.refit_percent,
            },
        )
    }

    /// Pay a planned `payment` at the site: the parts from the controlled
    /// hull's hold, the bought parts from the station's, and the price from
    /// the hull to the station. At its own site a station spends the price
    /// from its balance.
    ///
    /// # Panics
    ///
    /// With no site, or a hold missing: a planned payment has both.
    pub(crate) fn pay(
        &self,
        holds: &mut SiteHolds<'_, '_>,
        payment: &RecipePayment,
        cause: CreditChangeCauseType,
    ) {
        let (station, ..) = self.partner.expect("a planned payment has a site");
        if station == self.player {
            let (mut own, mut own_cr, mut reports) = holds
                .get_mut(self.player)
                .expect("the controlled hull carries a hold");
            assert!(
                payment.bought.is_empty(),
                "a station refitting at itself buys nothing"
            );
            for (item, &count) in &payment.from_hold {
                own.remove(item, count);
            }
            let spent_cr = own_cr.0 - payment.price_cr;
            reports.change_credits(&mut own_cr, spent_cr, cause);
            return;
        }
        let Ok(
            [(mut own, mut own_cr, mut own_reports), (mut stock, mut station_cr, mut station_reports)],
        ) = holds.get_many_mut([self.player, station])
        else {
            panic!("the controlled hull and station {station:?} each carry a hold");
        };
        for (item, &count) in &payment.from_hold {
            own.remove(item, count);
        }
        for (item, &count) in &payment.bought {
            stock.remove(item, count);
        }
        let paid_cr = own_cr.0 - payment.price_cr;
        let earned_cr = station_cr.0 + payment.price_cr;
        own_reports.change_credits(&mut own_cr, paid_cr, cause);
        station_reports.change_credits(&mut station_cr, earned_cr, cause);
    }
}

impl StationSite<'_, '_> {
    /// Whether `site` is a living station that offers `service`, and the
    /// section prototypes it builds: its [`StationBuilds`], none for a site
    /// that is no station.
    ///
    /// # Panics
    ///
    /// On a station that carries [`StationServices`] without
    /// [`StationBuilds`]: every station root spawns and thaws with both.
    fn offers(&self, site: Entity, service: StationServiceType) -> (bool, &[String]) {
        match self.stations.get(site) {
            Ok((services, builds, derelict, _)) => {
                let builds = match (services, builds) {
                    (Some(_), None) => {
                        panic!("station {site:?} carries StationServices but no StationBuilds")
                    }
                    (_, Some(builds)) => builds.0.as_slice(),
                    (None, None) => &[],
                };
                let shown = service != StationServiceType::Refit
                    || InterfaceFeatures::shown(
                        self.features.as_deref(),
                        InterfaceFeatureType::Refit,
                    );
                (shown && station_offers(services, derelict, service), builds)
            }
            Err(_) => (false, &[][..]),
        }
    }

    /// The site of the controlled hull `player` for `service`: the root it
    /// is docked with through `docked`, else, for a refit or a rebuild, the
    /// hull itself while it is an owned, living station.
    fn site(
        &self,
        player: Entity,
        docked: Option<&DockedShip>,
        service: StationServiceType,
    ) -> Option<(Entity, bool, &[String])> {
        let site = match docked {
            Some(docked) => {
                let connection = self.connections.get(docked.connection).unwrap_or_else(|_| {
                    panic!(
                        "hull {player:?} is docked through {:?}, which has no DockingConnection",
                        docked.connection
                    )
                });
                if connection.first_ship == player {
                    connection.second_ship
                } else {
                    connection.first_ship
                }
            }
            None => {
                let own = matches!(
                    service,
                    StationServiceType::Refit | StationServiceType::Rebuild
                ) && self
                    .stations
                    .get(player)
                    .is_ok_and(|(.., derelict, owned)| owned && !derelict);
                if !own {
                    return None;
                }
                player
            }
        };
        let (offers, builds) = self.offers(site, service);
        Some((site, offers, builds))
    }

    /// Whether the `service` gate holds: the controlled hull has a design
    /// and its site is a living station that offers `service`. Reads no
    /// sections, so a list can ask every frame.
    pub(crate) fn gate(&self, service: StationServiceType) -> bool {
        self.player
            .single()
            .ok()
            .filter(|(_, design, ..)| design.is_some())
            .and_then(|(player, _, docked, _)| self.site(player, docked, service))
            .is_some_and(|(_, offers, _)| offers)
    }

    /// The controlled hull and its facts for `service`, or `None` when there
    /// is no controlled hull or it has no design to plan from.
    pub(crate) fn resolve(&self, service: StationServiceType) -> Option<ResolvedSite<'_>> {
        let (player, design, docked, children) = self.player.single().ok()?;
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
        let partner = self.site(player, docked, service);
        let port = docked
            .and_then(|docked| self.connections.get(docked.connection).ok())
            .map(|connection| {
                if connection.first_ship == player {
                    connection.first_section
                } else {
                    connection.second_section
                }
            });
        let refit_percent = partner
            .and_then(|(site, ..)| self.research.get(site).ok())
            .zip(self.tree.as_deref())
            .map_or(0, |(held, tree)| {
                tree.bonus(&held.0, ResearchStatType::RefitCost)
            });
        Some(ResolvedSite {
            player,
            design,
            live,
            partner,
            refit_percent,
            port,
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

    /// Plan rebuilding design section `section` against the hold `own`: at
    /// the docked partner with the balance `own_cr` and the partner's
    /// `stock` and balance, or in the field while the ship is not docked.
    pub(crate) fn plan(
        &self,
        items: &GameItems,
        section: &DesignSection,
        own: &ShipInventory,
        own_cr: u32,
        partner: Option<(&ShipInventory, u32)>,
    ) -> Result<RecipePayment, SectionRebuildRefusalType> {
        let live: Vec<(&str, PlacedSectionLinkPoints<'_>)> = self
            .live
            .iter()
            .map(|live| {
                (
                    live.id.as_str(),
                    PlacedSectionLinkPoints {
                        position: live.position,
                        rotation: live.rotation,
                        link_points: &live.link_points,
                    },
                )
            })
            .collect();
        let facts = lost_section_facts(section, &live);
        let site = match self.station_partner(partner) {
            None => {
                assert!(
                    self.partner.is_none(),
                    "a site carries a ShipInventory and ShipCredits"
                );
                RebuildSiteType::Field
            }
            Some(partner) => RebuildSiteType::Station { partner, own_cr },
        };
        plan_section_rebuild(
            items,
            &section.config.base.id,
            &section.config.base.build,
            site,
            facts.lost,
            facts.anchored,
            own,
        )
    }

    /// Whether the ship is in the field: not docked, so a rebuild is a
    /// field rebuild job.
    pub(crate) fn in_field(&self) -> bool {
        self.partner.is_none()
    }
}

/// Rebuild's gate for a refused rebuild: disabled while a part or the
/// balance is short, tagged `NO MOUNT` with nothing to mount on, hidden
/// where the station does not rebuild it.
pub(crate) fn rebuild_refusal_gate(refusal: &SectionRebuildRefusalType) -> VerbGate {
    match refusal {
        SectionRebuildRefusalType::Payment(_) => VerbGate::Disabled,
        SectionRebuildRefusalType::Unanchored => VerbGate::Tagged("NO MOUNT"),
        SectionRebuildRefusalType::NoRebuildService
        | SectionRebuildRefusalType::NotBuilt
        | SectionRebuildRefusalType::SectionNotLost => VerbGate::Hidden,
    }
}

/// Build the Missing block, hidden while nothing is lost:
/// [`update_hull_missing`] fills it.
pub(crate) fn spawn_hull_missing(panel: &mut ChildSpawnerCommands) {
    panel
        .spawn((HullMissingRows::default(), Name::new(HULL_MISSING), block()))
        .entry::<Node>()
        .and_modify(|mut node| node.display = Display::None);
}

/// Respawn the Missing table when a lost section or the pick changes, and
/// hide it while nothing is lost or the view shows a hull read-only. A
/// picked lost section that is lost no more is unpicked.
pub(crate) fn update_hull_missing(
    mut commands: Commands,
    mut runtime: ResMut<HullRuntime>,
    subject: Res<HullViewSubject>,
    icons: Res<InterfaceIcons>,
    site: StationSite,
    mut q_rows: Query<(Entity, &mut HullMissingRows, &mut Node)>,
) {
    if !runtime.active {
        return;
    }
    let lost: Vec<(String, String, String, SectionIconType)> = site
        .resolve(StationServiceType::Rebuild)
        .filter(|_| subject.0 == HullSubjectType::Player)
        .map(|resolved| {
            resolved
                .lost()
                .map(|section| {
                    let code = design_section_code(resolved.design, &section.id)
                        .expect("a lost section is a design section");
                    (
                        section.id.clone(),
                        code,
                        section.config.base.name.clone(),
                        SectionIconType::of(section.config.kind.class()),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    if let Some(picked) = &runtime.selected_lost {
        if !lost.iter().any(|(section, ..)| section == picked) {
            runtime.selected_lost = None;
        }
    }
    let rows: Vec<MissingRow> = lost
        .into_iter()
        .map(|(section, code, name, family)| MissingRow {
            picked: runtime.selected_lost.as_ref() == Some(&section),
            section,
            code,
            name,
            family,
        })
        .collect();
    let Ok((entity, mut shown, mut node)) = q_rows.single_mut() else {
        return;
    };
    let display = if rows.is_empty() {
        Display::None
    } else {
        Display::Flex
    };
    if node.display != display {
        node.display = display;
    }
    if shown.0.as_ref() == Some(&rows) {
        return;
    }
    commands.entity(entity).despawn_children();
    let drawn = rows.clone();
    commands.entity(entity).with_children(|block| {
        spawn_block_header(block, "Missing", drawn.len().to_string(), |_| {});
        let cols = MISSING_COLUMNS;
        block.spawn(data_table(cols, None)).with_children(|table| {
            for row in &drawn {
                let mut line = table.spawn((
                    Name::new(format!("HullMissing-{}", row.code)),
                    table_row(),
                    ButtonCueType::Owned,
                ));
                if row.picked {
                    line.insert(Selected);
                }
                let section = row.section.clone();
                line.observe(
                    move |_activate: On<Activate>,
                          mut runtime: ResMut<HullRuntime>,
                          bank: Option<Res<SoundBank<UiSfx>>>,
                          mut commands: Commands| {
                        runtime.selected = None;
                        runtime.selected_lost = Some(section.clone());
                        play_menu_select(&mut commands, bank.as_deref());
                    },
                );
                line.with_children(|cells| {
                    cells
                        .spawn(table_cell(&cols[0]))
                        .with_child(cell_text(row.code.clone(), CellInkType::Bright));
                    cells.spawn(table_cell(&cols[1])).with_children(|cell| {
                        cell.spawn(cell_icon(icons.section(row.family), row.family.color()));
                        cell.spawn(cell_text(row.name.clone(), CellInkType::Body));
                    });
                });
            }
        });
    });
    shown.0 = Some(rows);
}

/// Respawn the Rebuild block's card and verb when the picked lost section,
/// what its rebuild takes or its gate change.
pub(crate) fn update_hull_rebuild_card(
    mut commands: Commands,
    runtime: Res<HullRuntime>,
    items: Option<Res<GameItems>>,
    icons: Res<InterfaceIcons>,
    site: StationSite,
    q_holds: Query<(&ShipInventory, &ShipCredits, Option<&ShipRepairJobs>)>,
    mut q_card: Query<(Entity, &mut HullRebuildCard)>,
) {
    if !runtime.active {
        return;
    }
    let view = match (
        runtime.selected_lost.as_deref(),
        site.resolve(StationServiceType::Rebuild),
        items.as_deref(),
    ) {
        (Some(lost), Some(resolved), Some(items)) => {
            rebuild_card_view(&resolved, items, lost, &q_holds)
        }
        _ => None,
    };
    for (entity, mut shown) in &mut q_card {
        if shown.0 == view {
            continue;
        }
        commands.entity(entity).despawn_children();
        if let Some(view) = &view {
            commands
                .entity(entity)
                .with_children(|block| spawn_rebuild_card(block, view, &icons));
        }
        shown.0.clone_from(&view);
    }
}

/// What the Rebuild block shows for lost section `lost` at `resolved`.
fn rebuild_card_view(
    resolved: &ResolvedSite<'_>,
    items: &GameItems,
    lost: &str,
    q_holds: &Query<(&ShipInventory, &ShipCredits, Option<&ShipRepairJobs>)>,
) -> Option<RebuildCardView> {
    let section = resolved.design.get(lost)?;
    let code = design_section_code(resolved.design, lost)?;
    let (own, own_cr, jobs) = q_holds.get(resolved.player).ok()?;
    let jobs = jobs.cloned().unwrap_or_default();
    let free = jobs.free_hold(own);
    let partner = resolved
        .partner
        .and_then(|(partner, ..)| q_holds.get(partner).ok())
        .map(|(stock, credits, _)| (stock, credits.0));
    let field = resolved.in_field();
    let build = &section.config.base.build;
    let needs = build
        .parts
        .iter()
        .map(|(item, &count)| {
            let design = items.design(item);
            let have = free.count(item)
                + partner
                    .filter(|_| !field)
                    .map_or(0, |(stock, _)| stock.count(item));
            (design.name.clone(), design.category, count, have)
        })
        .collect();
    let planned = resolved.plan(items, section, &free, own_cr.0, partner);
    let over = if field {
        format!("{:.0} s", field_rebuild_duration_secs(build))
    } else {
        match &planned {
            Ok(rebuild) => cr_text(rebuild.price_cr),
            Err(SectionRebuildRefusalType::Payment(
                RecipePaymentRefusalType::InsufficientCredits { need, .. },
            )) => cr_text(*need),
            Err(_) => "-".to_string(),
        }
    };
    let gate = if jobs.get(&RepairJobKey::Lost(section.id.clone())).is_some() {
        // The In progress row has the running field rebuild.
        VerbGate::Hidden
    } else {
        match &planned {
            Ok(_) => VerbGate::Ready,
            Err(refusal) => rebuild_refusal_gate(refusal),
        }
    };
    Some(RebuildCardView {
        section: section.id.clone(),
        code,
        family: SectionIconType::of(section.config.kind.class()),
        needs,
        over,
        gate,
    })
}

/// Spawn the Rebuild block's card and verb from `view`.
fn spawn_rebuild_card(
    block: &mut ChildSpawnerCommands,
    view: &RebuildCardView,
    icons: &InterfaceIcons,
) {
    block.spawn(recipe_card(RecipeSpec {
        needs: view
            .needs
            .iter()
            .map(|(name, category, need, have)| RecipeNeed {
                name: name.clone(),
                icon: icons.category(*category),
                tone: category_color(*category),
                need: *need,
                tally: RecipeTallyType::Have(*have),
                bought: None,
            })
            .collect(),
        over: view.over.clone(),
        under: String::new(),
        progress: None,
        out_label: Some("Gives"),
        outs: vec![RecipeOut::count(
            &view.code,
            icons.section(view.family),
            view.family.color(),
            1,
        )],
    }));
    block.spawn(verb_row(RowAlign::End)).with_children(|row| {
        // The rebuild's apply plays the cue.
        let section = view.section.clone();
        gated_verb(
            row,
            format!("HullRebuild-{}", view.code),
            ButtonSpec::control("Rebuild").primary(),
            view.gate.clone(),
        )
        .observe(
            move |_activate: On<Activate>, mut rebuilds: MessageWriter<SectionRebuildCommand>| {
                rebuilds.write(SectionRebuildCommand {
                    section: section.clone(),
                });
            },
        );
    });
}

/// Apply [`SectionRebuildCommand`]s by the [`plan_section_rebuild`] rule.
/// Docked: take the hold's parts, buy the rest from the station at ask, pay
/// the price to the station, queue one `Rebuilt` report, and raise the
/// [`SectionRebuildRequest`] that spawns the section at full health.
/// Undocked: start a field rebuild [`RepairJob`] on the parts free in the
/// hold. A refusal changes nothing and buzzes: the row already shows why.
pub(crate) fn apply_hull_rebuild_commands(
    mut messages: MessageReader<SectionRebuildCommand>,
    mut commands: Commands,
    items: Option<Res<GameItems>>,
    site: StationSite,
    mut q_holds: SiteHolds,
    mut q_jobs: Query<&mut ShipRepairJobs>,
    bank: Option<Res<SoundBank<UiSfx>>>,
) {
    if messages.is_empty() {
        return;
    }
    let (Some(resolved), Some(items)) = (site.resolve(StationServiceType::Rebuild), items) else {
        messages.clear();
        return;
    };
    // One rebuild a frame: the site was read before it, and the section it
    // restores stays lost until the commands run.
    let mut rebuilt = false;
    for command in messages.read() {
        if rebuilt {
            continue;
        }
        let section = resolved.design.get(&command.section).unwrap_or_else(|| {
            panic!(
                "rebuild: the player ship's design has no section '{}'",
                command.section
            )
        });
        let code =
            design_section_code(resolved.design, &section.id).expect("a design section has a code");
        let jobs = q_jobs.get(resolved.player).ok();
        if resolved.in_field()
            && jobs.is_some_and(|jobs| jobs.get(&RepairJobKey::Lost(section.id.clone())).is_some())
        {
            play_menu_deny(&mut commands, bank.as_deref());
            continue;
        }
        let planned = {
            let (own, own_cr, _) = q_holds
                .get(resolved.player)
                .expect("the player ship carries a ShipInventory and ShipCredits");
            let free = jobs.cloned().unwrap_or_default().free_hold(own);
            let partner = resolved.site_stock(|site| {
                q_holds
                    .get(site)
                    .ok()
                    .map(|(stock, credits, _)| (stock, credits.0))
            });
            resolved.plan(&items, section, &free, own_cr.0, partner)
        };
        let rebuild = match planned {
            Ok(rebuild) => rebuild,
            Err(_) => {
                play_menu_deny(&mut commands, bank.as_deref());
                continue;
            }
        };
        rebuilt = true;
        play_menu_select(&mut commands, bank.as_deref());
        if resolved.partner.is_none() {
            let job = RepairJob::field_rebuild(
                section.id.clone(),
                code.clone(),
                &section.config.base.build,
            );
            // The In progress row shows the job.
            match q_jobs.get_mut(resolved.player) {
                Ok(mut jobs) => jobs.push(job),
                Err(_) => {
                    commands
                        .entity(resolved.player)
                        .insert(ShipRepairJobs(vec![job]));
                }
            }
            continue;
        }
        resolved.pay(&mut q_holds, &rebuild, CreditChangeCauseType::Rebuild);
        let (.., mut own_reports) = q_holds
            .get_mut(resolved.player)
            .expect("the controlled hull carries a hold");
        let parts: BTreeMap<ItemDesignId, u32> = section.config.base.build.parts.clone();
        own_reports.0.push(ShipInventoryReport::Rebuilt {
            section: code.clone(),
            parts,
            price_cr: rebuild.price_cr,
        });
        commands.trigger(SectionRebuildRequest {
            entity: resolved.player,
            section: section.id.clone(),
        });
    }
}
