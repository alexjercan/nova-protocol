//! A section added at a free attachment point of a ship, at a station.
//!
//! A free attachment point is a socket of a live section that no section of
//! the ship's design mates, live or lost ([`free_link_points`]). Every hull
//! has them, base, generated or modded, with nothing authored for the
//! purpose, and a lost section's socket stays reserved for its rebuild. The
//! offered part mates the point by the player's [`MountPose`]; the default
//! mates it with its [`natural_link_point`] at roll 0, so it keeps the
//! orientation it was drawn in.
//!
//! [`section_add_clear`] refuses an occupied point, a part with no socket and
//! an overlap; [`section_add_fit`] adds a collision with a section outside
//! the ship, such as the docked station's, and a post-build fault the add
//! makes ([`RefitBuildFaultType`]).
//! [`plan_section_add`] checks the station, the player's blueprint and its
//! tier ([`SectionFitting`]), the binding the new section takes
//! ([`added_section_binds`]) and the payment, and a [`SectionAddRequest`] asks
//! the scenario crate to put the part in the ship's design under
//! [`added_section_id`] and spawn it.

use std::collections::BTreeSet;

use bevy::prelude::*;
use nova_gameplay::prelude::{
    plan_place_payment, GameItems, GameRecipes, RecipePayment, RecipePaymentRefusalType,
    SectionClass, SectionFitRefusalType, SectionFitting, ShipInventory, StationPartner,
    StationStorage,
};
use nova_input::prelude::InputSource;

use super::{design_sections::refit_build_fault, prelude::*};
use crate::input::bindings::section_default_bindings;

/// The free-point and fit rules, the bind rule, the id rule, the plan and the
/// add request.
pub mod prelude {
    pub use super::{
        add_blocks_a_berth, add_build_fault, added_section_binds, added_section_id,
        free_link_points, plan_section_add, section_add_clear, section_add_fit, section_add_pose,
        SectionAddFaultType, SectionAddPlan, SectionAddRefusalType, SectionAddRequest,
    };
}

/// Asks to add the catalog part `prototype` to ship `entity` as design
/// section `section`, posed at `position` and `rotation` in ship-root space,
/// at full health with `bindings`. Raised by a Hull pane add after the add
/// rule took the recipe; the scenario crate observes it, saves the ship's
/// design inline with the new section and spawns it.
#[derive(EntityEvent, Clone, Debug)]
pub struct SectionAddRequest {
    /// The ship root.
    pub entity: Entity,
    /// The new design section id, see [`added_section_id`].
    pub section: String,
    /// The section prototype id, in [`GameSections`], to add.
    pub prototype: String,
    /// The mount position in ship-root space.
    pub position: Vec3,
    /// The mount rotation in ship-root space.
    pub rotation: Quat,
    /// The player binding the section takes, see [`added_section_binds`];
    /// `None` writes no binding.
    pub bindings: Option<Vec<InputSource>>,
}

/// How far from its origin a section reaches: its farthest socket or the
/// corner of its collider box, whichever is farther.
fn reach(section: &RefitPlacedSection<'_>) -> f32 {
    let sockets = section
        .config
        .base
        .link_points
        .iter()
        .map(|point| point.position.length())
        .fold(0.0_f32, f32::max);
    sockets.max(collider(section).half_extents().length())
}

fn collider(section: &RefitPlacedSection<'_>) -> PlacedSectionCollider {
    PlacedSectionCollider {
        position: section.position,
        rotation: section.rotation,
        collider: section.config.base.collider.unwrap_or_default(),
    }
}

/// The indices of the `design` sections that can touch `section`, leaving
/// out `skip`. Only these are read, so a two-thousand-section hull costs a
/// handful of comparisons per point.
fn neighbours(
    design: &[RefitPlacedSection<'_>],
    section: &RefitPlacedSection<'_>,
    skip: Option<usize>,
) -> Vec<usize> {
    let own = reach(section);
    design
        .iter()
        .enumerate()
        .filter(|(index, other)| {
            Some(*index) != skip
                && other.position.distance(section.position) <= own + reach(other) + 0.01
        })
        .map(|(index, _)| index)
        .collect()
}

/// The sections `subject` mates among `design[near]`, as indices into `near`
/// shifted by one, and the subject's sockets that mate, by index.
fn subject_mates(
    design: &[RefitPlacedSection<'_>],
    subject: &RefitPlacedSection<'_>,
    near: &[usize],
) -> (BTreeSet<usize>, BTreeSet<usize>) {
    let mut placed = vec![subject.link_points()];
    placed.extend(near.iter().map(|&index| design[index].link_points()));
    let mut sections = BTreeSet::new();
    let mut sockets = BTreeSet::new();
    for mate in candidate_link_point_mates(&placed) {
        for (own, other) in [(mate.a, mate.b), (mate.b, mate.a)] {
            if own.section_index == 0 && other.section_index != 0 {
                sections.insert(other.section_index);
                sockets.insert(own.link_point_index);
            }
        }
    }
    (sections, sockets)
}

/// The sockets of design section `section` that no other section of
/// `design` mates, by index, in authored order: its free attachment points.
///
/// `design` is every section of the ship's design, live or lost, so a socket
/// a lost section mates stays reserved for that section's rebuild.
///
/// # Panics
///
/// When `section` is not in `design`.
pub fn free_link_points(design: &[RefitPlacedSection<'_>], section: usize) -> Vec<usize> {
    let subject = &design[section];
    let near = neighbours(design, subject, Some(section));
    let (_, taken) = subject_mates(design, subject, &near);
    (0..subject.config.base.link_points.len())
        .filter(|point| !taken.contains(point))
        .collect()
}

/// Why a part does not fit at an attachment point, in check order.
#[derive(Clone, Debug, PartialEq)]
pub enum SectionAddFaultType {
    /// Another section of the design already mates the point.
    Occupied,
    /// The offered part has no socket to mate the point with.
    NoSockets,
    /// The part's collider box would interpenetrate a section of the design
    /// it does not mate.
    Overlap,
    /// The part's collider box would interpenetrate a section outside the
    /// ship, such as one of the station it is docked with.
    Obstructed,
    /// The ship the add leaves fails a post-build check it passed.
    Build(RefitBuildFaultType),
    /// The add leaves a docking port that cannot hold the visitor
    /// ([`add_blocks_a_berth`]).
    Berth,
}

/// Where `offered` stands when added at socket `point` of design section
/// `section`, as `(position, rotation)` in ship-root space, before the
/// overlap check of [`section_add_clear`] and the post-build checks of
/// [`section_add_fit`]: the point must be free ([`free_link_points`]) and the
/// part mates it by `mount` ([`MountPose::snap`]).
///
/// The Hull pane's ghost stands here, so a refused add still shows where it
/// would go.
///
/// # Panics
///
/// When `section` is not in `design` or `point` is not one of its sockets.
pub fn section_add_pose(
    design: &[RefitPlacedSection<'_>],
    section: usize,
    point: usize,
    offered: &SectionConfig,
    mount: MountPose,
) -> Result<(Vec3, Quat), SectionAddFaultType> {
    if !free_link_points(design, section).contains(&point) {
        return Err(SectionAddFaultType::Occupied);
    }
    let target = &design[section];
    let (target_position, target_normal) = link_point_pose(
        target.position,
        target.rotation,
        &target.config.base.link_points[point],
    );
    let (_, position, rotation) = mount
        .snap(target_position, target_normal, &offered.base.link_points)
        .ok_or(SectionAddFaultType::NoSockets)?;
    Ok((position, rotation))
}

/// Where `offered` stands when added at socket `point` of design section
/// `section`, as `(position, rotation)` in ship-root space, when it stands
/// clear: [`section_add_pose`], and a collider that overlaps only a section
/// it mates ([`section_colliders_overlap`], the rule the ship lint and the
/// editor share). It is checked against the whole design, so a lost section
/// can still be rebuilt.
///
/// The Hull pane's ghost targets only a point where this holds; a point it
/// refuses is inside the hull or covered by a part.
///
/// # Panics
///
/// When `section` is not in `design` or `point` is not one of its sockets.
pub fn section_add_clear(
    design: &[RefitPlacedSection<'_>],
    section: usize,
    point: usize,
    offered: &SectionConfig,
    mount: MountPose,
) -> Result<(Vec3, Quat), SectionAddFaultType> {
    let (position, rotation) = section_add_pose(design, section, point, offered, mount)?;
    let added = RefitPlacedSection {
        position,
        rotation,
        config: offered,
        working: true,
    };
    let near = neighbours(design, &added, None);
    let (mated, _) = subject_mates(design, &added, &near);
    let overlaps = near.iter().enumerate().any(|(slot, &index)| {
        !mated.contains(&(slot + 1))
            && section_colliders_overlap(collider(&design[index]), collider(&added))
    });
    if overlaps {
        return Err(SectionAddFaultType::Overlap);
    }
    Ok((position, rotation))
}

/// Where `offered` stands when added at socket `point` of design section
/// `section`, as `(position, rotation)` in ship-root space, or why it does
/// not fit.
///
/// `design` is every section of the ship's design, live or lost; `live`
/// holds the indices of the live ones. The part must stand clear
/// ([`section_add_clear`]) and overlap none of `outside`, the colliders of
/// sections that are not the ship's, such as the docked station's, in
/// ship-root space ([`section_colliders_overlap`]). Then the generator's post-build checks run on
/// the live ship with the part and without it, and only a new fault refuses:
/// one socket graph, which also refuses a socket with two suitors, clear exit
/// lanes ([`placement_blocks_an_exit`]) and the thrust floor. Last, every
/// docking port must still hold `visitor`, the largest hull that may dock at
/// any hull, ship or station alike ([`add_blocks_a_berth`]).
///
/// # Panics
///
/// When `section` is not in `design` or `point` is not one of its sockets.
pub fn section_add_fit(
    design: &[RefitPlacedSection<'_>],
    live: &[usize],
    section: usize,
    point: usize,
    offered: &SectionConfig,
    mount: MountPose,
    outside: &[PlacedSectionCollider],
    visitor: &PortExtent,
) -> Result<(Vec3, Quat), SectionAddFaultType> {
    let (position, rotation) = section_add_clear(design, section, point, offered, mount)?;
    let added = RefitPlacedSection {
        position,
        rotation,
        config: offered,
        working: true,
    };
    if outside
        .iter()
        .any(|&other| section_colliders_overlap(other, collider(&added)))
    {
        return Err(SectionAddFaultType::Obstructed);
    }
    let before: Vec<RefitPlacedSection<'_>> = live.iter().map(|&index| design[index]).collect();
    if let Some(fault) = add_build_fault(&before, added) {
        return Err(SectionAddFaultType::Build(fault));
    }
    if add_blocks_a_berth(design, added, visitor) {
        return Err(SectionAddFaultType::Berth);
    }
    Ok((position, rotation))
}

/// Whether `added`, joining `design`, leaves a docking port that cannot hold
/// a hull of `visitor`'s extent, by the station layout's port rules
/// ([`DesignPort`]): the part stands in a port's DOCK corridor, or, as a
/// port, its own corridor meets the design, or its berth and another port's
/// corridor meet. Only faults the part makes are read: a port the design
/// already blocks stays as it is.
///
/// `design` is every section of the ship's design, live or lost, so a lost
/// section's rebuild keeps its room. Without this rule a port added on a
/// flank, facing along the hull as drawn, took a berth that stood in the
/// kept port's corridor and a corridor through the hull, and an AI ship sent
/// to dock there waited off the station for good (`station_research_refit`).
pub fn add_blocks_a_berth(
    design: &[RefitPlacedSection<'_>],
    added: RefitPlacedSection<'_>,
    visitor: &PortExtent,
) -> bool {
    let added_box = collider(&added);
    let envelope: Vec<PlacedSectionCollider> =
        design.iter().map(collider).chain([added_box]).collect();
    let ports: Vec<DesignPort> = design
        .iter()
        .enumerate()
        .filter_map(|(index, section)| {
            DesignPort::of(index, section.position, section.rotation, section.config)
        })
        .collect();
    let shape = added_box.collider.to_collider();
    let stands_in_a_corridor = ports.iter().any(|port| {
        port.own_corridor(visitor, &envelope)
            .is_none_or(|sweep| sweep.meets(&shape, added_box.position, added_box.rotation))
    });
    stands_in_a_corridor
        || DesignPort::of(design.len(), added.position, added.rotation, added.config).is_some_and(
            |port| {
                port.meets_own_hull(visitor, &envelope)
                    || ports.iter().any(|other| {
                        other.blocked_by(&port, visitor) || port.blocked_by(other, visitor)
                    })
            },
        )
}

/// The first post-build check the live ship `before` passed and fails once
/// `added` joins it, or `None` when the add makes no fault: one socket graph,
/// clear exit lanes ([`placement_blocks_an_exit`]) and the thrust floor, as
/// [`section_add_fit`] reads them.
pub fn add_build_fault(
    before: &[RefitPlacedSection<'_>],
    added: RefitPlacedSection<'_>,
) -> Option<RefitBuildFaultType> {
    let mut after = before.to_vec();
    after.push(added);
    let blocks = || {
        let ship: Vec<PlacedPart<'_>> = before.iter().map(|s| s.placed_part()).collect();
        placement_blocks_an_exit(&ship, &added.placed_part())
    };
    refit_build_fault(before, &after, blocks)
}

/// The player binding a new section of `class` takes, from the bindings the
/// ship's live sections carry: `bound` lists `(section id, class, sources)`
/// for every live section with a binding component.
///
/// The section joins its kind: it takes the binding of the first live
/// section of its class, by id, that has one. With none, a weapon takes an
/// empty binding the Hull pane's Rebind sets, and a thruster takes none, so
/// the flight computer keeps driving it. A mining emitter takes its
/// [`section_default_bindings`] against the sources the other emitters hold,
/// since one press must deploy one emitter. A section that takes no input
/// takes none.
///
/// # Errors
///
/// [`SectionAddRefusalType::NoFreeKey`] for a mining emitter when every
/// mining key is held.
pub fn added_section_binds<'a>(
    class: SectionClass,
    bound: impl IntoIterator<Item = (&'a str, SectionClass, &'a [InputSource])>,
) -> Result<Option<Vec<InputSource>>, SectionAddRefusalType> {
    let siblings: Vec<(&str, &[InputSource])> = bound
        .into_iter()
        .filter(|(_, other, _)| *other == class)
        .map(|(id, _, sources)| (id, sources))
        .collect();
    match class {
        SectionClass::Hull
        | SectionClass::Controller
        | SectionClass::Docking
        | SectionClass::CargoIntake => Ok(None),
        SectionClass::Mining => {
            let taken: Vec<InputSource> = siblings
                .iter()
                .flat_map(|(_, sources)| sources.iter().copied())
                .collect();
            section_default_bindings(class, &taken)
                .map(Some)
                .ok_or(SectionAddRefusalType::NoFreeKey)
        }
        SectionClass::Thruster
        | SectionClass::Turret
        | SectionClass::Torpedo
        | SectionClass::Railgun => {
            let first = siblings.iter().min_by_key(|(id, _)| *id);
            Ok(match (first, class) {
                (Some((_, sources)), _) => Some(sources.to_vec()),
                (None, SectionClass::Thruster) => None,
                (None, _) => Some(Vec::new()),
            })
        }
    }
}

/// The design id a new section of `class` takes on `design`: the greatest id
/// of its class followed by `+`, or `added_<class>` when the design has no
/// section of that class, with more `+` until no design section holds it.
///
/// A loaded ship codes a class in id order
/// ([`ShipDesignSections::class_index`]), so an id that sorts after every id
/// of its class gives the new section the last index of that order and moves
/// no other section's.
pub fn added_section_id(design: &ShipDesignSections, class: SectionClass) -> String {
    let last = design
        .0
        .iter()
        .filter(|section| section.config.kind.class() == class)
        .map(|section| section.id.as_str())
        .max();
    let mut id = match last {
        Some(last) => format!("{last}+"),
        None => format!("added_{}", format!("{class:?}").to_lowercase()),
    };
    while design.get(&id).is_some() {
        id.push('+');
    }
    id
}

/// Why an add changes nothing, in check order.
#[derive(Clone, Debug, PartialEq)]
pub enum SectionAddRefusalType {
    /// The ship has no docked partner.
    NotDocked,
    /// The partner is not a living station, or this run hides Refit.
    NoRefitSite,
    /// The player may not fit the part here, see [`SectionFitting::allows`],
    /// whatever parts the holds carry.
    Blueprint(SectionFitRefusalType),
    /// The part is a Thruster and the hull is a station, which carries no
    /// drive.
    NoDrive,
    /// The part does not fit at the point, see [`section_add_fit`].
    Fit(SectionAddFaultType),
    /// The part is a mining emitter and every mining key is held, see
    /// [`added_section_binds`].
    NoFreeKey,
    /// The part has no assembly recipe.
    NoRecipe,
    /// The part's recipe cannot be paid, see [`plan_place_payment`].
    Payment(RecipePaymentRefusalType),
}

/// What an allowed add does: the pose, the binding and the payment.
#[derive(Clone, Debug, PartialEq)]
pub struct SectionAddPlan {
    /// The mount position in ship-root space.
    pub position: Vec3,
    /// The mount rotation in ship-root space.
    pub rotation: Quat,
    /// The binding the new section takes, see [`added_section_binds`].
    pub bindings: Option<Vec<InputSource>>,
    /// The recipe payment.
    pub payment: RecipePayment,
}

/// Plan adding the catalog part `offered` while docked with `partner`, paid
/// by its full recipe.
///
/// `fit` is [`section_add_fit`] for the chosen point, computed by the caller
/// so a list can keep it while only the holds change. `bound` is the ship's
/// live bindings, as [`added_section_binds`] reads them. `partner` is `None`
/// while the ship is not docked; its `living` is whether it is a living
/// station. `fitting` is what the player may fit there;
/// the partner's `builds` are not read. The recipe is paid by
/// [`plan_place_payment`]: cargo first, then owned Storage or station stock. Checks
/// run in [`SectionAddRefusalType`] order. A refusal changes nothing.
#[expect(
    clippy::too_many_arguments,
    reason = "the part, its fit, the bindings, the site, its fitting and the ship's books"
)]
pub fn plan_section_add<'a>(
    items: &GameItems,
    recipes: &GameRecipes,
    offered: &SectionConfig,
    fit: Result<(Vec3, Quat), SectionAddFaultType>,
    bound: impl IntoIterator<Item = (&'a str, SectionClass, &'a [InputSource])>,
    partner: Option<StationPartner<'_>>,
    fitting: &SectionFitting,
    own: &ShipInventory,
    own_cr: u32,
    (owned, storage): (bool, Option<&StationStorage>),
) -> Result<SectionAddPlan, SectionAddRefusalType> {
    let partner = partner.ok_or(SectionAddRefusalType::NotDocked)?;
    if !partner.living {
        return Err(SectionAddRefusalType::NoRefitSite);
    }
    fitting
        .allows(&offered.base.id)
        .map_err(SectionAddRefusalType::Blueprint)?;
    if partner.station_hull && offered.kind.class() == SectionClass::Thruster {
        return Err(SectionAddRefusalType::NoDrive);
    }
    let (position, rotation) = fit.map_err(SectionAddRefusalType::Fit)?;
    let bindings = added_section_binds(offered.kind.class(), bound)?;
    let recipe = recipes
        .section_recipe(&offered.base.id)
        .ok_or(SectionAddRefusalType::NoRecipe)?;
    let payment = plan_place_payment(
        items,
        &recipe.inputs,
        (partner.stock, partner.credits_cr),
        (own, own_cr),
        owned,
        storage,
        partner.price_multiplier,
    )
    .map_err(SectionAddRefusalType::Payment)?;
    Ok(SectionAddPlan {
        position,
        rotation,
        bindings,
        payment,
    })
}
