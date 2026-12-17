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
    )
    .map_err(SectionAddRefusalType::Payment)?;
    Ok(SectionAddPlan {
        position,
        rotation,
        bindings,
        payment,
    })
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::input::bindings::MINING_KEYS;

    fn part(id: &str, kind: SectionKind, size: Vec3, link_points: Vec<LinkPoint>) -> SectionConfig {
        SectionConfig {
            base: BaseSectionConfig {
                id: id.to_string(),
                collider: Some(SectionCollider::Cuboid { size }),
                link_points,
                ..default()
            },
            kind,
        }
    }

    fn hull() -> SectionConfig {
        part(
            "hull",
            SectionKind::Hull(HullSectionConfig::default()),
            Vec3::ONE,
            unit_cube_link_points(),
        )
    }

    fn at(x: f32, y: f32, config: &SectionConfig) -> RefitPlacedSection<'_> {
        RefitPlacedSection {
            position: Vec3::new(x, y, 0.0),
            rotation: Quat::IDENTITY,
            config,
            working: true,
        }
    }

    fn socket(config: &SectionConfig, id: &str) -> usize {
        config
            .base
            .link_points
            .iter()
            .position(|point| point.id == id)
            .unwrap_or_else(|| panic!("no socket '{id}'"))
    }

    /// A free point is a socket no design section mates, and a lost section
    /// still counts: its socket stays reserved for the rebuild.
    #[test]
    fn a_free_point_is_a_socket_no_design_section_mates() {
        let hull = hull();
        let design = [
            at(0.0, 0.0, &hull),
            at(1.0, 0.0, &hull),
            at(-1.0, 0.0, &hull),
        ];
        let free: Vec<&str> = free_link_points(&design, 0)
            .into_iter()
            .map(|point| hull.base.link_points[point].id.as_str())
            .collect();
        assert_eq!(
            free,
            ["positive_y", "negative_y", "positive_z", "negative_z"]
        );
    }

    /// A cube added at a free face lands one cell out and mates it; the
    /// same add at a mated face is refused as occupied.
    #[test]
    fn a_part_fits_at_a_free_point_and_is_refused_at_an_occupied_one() {
        let hull = hull();
        let drive = part(
            "drive",
            SectionKind::Thruster(ThrusterSectionConfig {
                magnitude: 10.0,
                ..default()
            }),
            Vec3::ONE,
            unit_cube_link_points(),
        );
        let design = [at(0.0, 0.0, &hull), at(-1.0, 0.0, &drive)];
        let live = [0, 1];

        let (position, rotation) = section_add_fit(
            &design,
            &live,
            0,
            socket(&hull, "positive_y"),
            &hull,
            MountPose::default(),
            &[],
            &visitor(),
        )
        .expect("a cube fits on the free top face");
        assert!(position.abs_diff_eq(Vec3::Y, 1e-5), "{position:?}");
        assert!(rotation.abs_diff_eq(Quat::IDENTITY, 1e-5), "{rotation:?}");

        assert_eq!(
            section_add_fit(
                &design,
                &live,
                0,
                socket(&hull, "negative_x"),
                &hull,
                MountPose::default(),
                &[],
                &visitor()
            ),
            Err(SectionAddFaultType::Occupied)
        );
    }

    /// The largest hull that may dock at any hull, as `nova_world_base`'s
    /// `largest_visitor` measures it.
    fn visitor() -> PortExtent {
        PortExtent {
            radius: 56.11,
            front: 0.0,
            back: 17.01,
            reach: 56.83,
        }
    }

    /// A docking port as the base part has it: a socket on every face but
    /// the one it docks by.
    fn docking_port() -> SectionConfig {
        part(
            "port",
            SectionKind::Docking(DockingSectionConfig::default()),
            Vec3::ONE,
            unit_cube_link_points()
                .into_iter()
                .filter(|point| point.id != "negative_z")
                .collect(),
        )
    }

    /// `config` at `position`, a docking port turned to face -X.
    fn cell(position: IVec3, config: &SectionConfig) -> RefitPlacedSection<'_> {
        let rotation = if matches!(config.kind, SectionKind::Docking(_)) {
            Quat::from_rotation_y(core::f32::consts::FRAC_PI_2)
        } else {
            Quat::IDENTITY
        };
        RefitPlacedSection {
            position: position.as_vec3(),
            rotation,
            config,
            working: true,
        }
    }

    /// One rule judges every hull's refit, a station's and a ship's: each
    /// docking port the add leaves must hold the largest visitor. On a block
    /// station a port added at a flank fits only facing out of the hull; as
    /// drawn it faces along the hull, where its berth stands in the corridor
    /// of the port the station already has, and an AI ship sent there waited
    /// off the station for good (`station_research_refit`). On a ship a part
    /// added in front of its port, or a port added facing along the hull
    /// into its own sections, is refused the same way, and the same port
    /// facing out fits.
    #[test]
    fn every_docking_port_a_refit_leaves_on_a_station_or_a_ship_holds_a_visitor() {
        let hull = hull();
        let port = docking_port();
        let fit = |design: &[RefitPlacedSection<'_>],
                   at: IVec3,
                   face: &str,
                   offered: &SectionConfig,
                   mount: MountPose| {
            let section = design
                .iter()
                .position(|section| section.position == at.as_vec3())
                .expect("the design has the section");
            let live: Vec<usize> = (0..design.len()).collect();
            let point = socket(design[section].config, face);
            let pose = section_add_clear(design, section, point, offered, mount)
                .map(|(_, rotation)| rotation * Vec3::NEG_Z);
            let fit = section_add_fit(
                design,
                &live,
                section,
                point,
                offered,
                mount,
                &[],
                &visitor(),
            );
            (pose, fit.map(|_| ()))
        };

        // A 3x1x3 block with a collar on its -X flank, as the waystation.
        let mut station: Vec<RefitPlacedSection<'_>> = (-1..=1)
            .flat_map(|x| (-1..=1).map(move |z| IVec3::new(x, 0, z)))
            .map(|position| cell(position, &hull))
            .collect();
        station.push(cell(IVec3::new(-2, 0, 0), &port));
        let corner = IVec3::new(1, 0, -1);
        let mut outward = 0;
        for source in 0..port.base.link_points.len() {
            for roll in 0..4 {
                let (Ok(axis), fit) = fit(
                    &station,
                    corner,
                    "positive_x",
                    &port,
                    MountPose { source, roll },
                ) else {
                    continue;
                };
                if axis.dot(Vec3::X) > 0.99 {
                    outward += 1;
                    assert_eq!(fit, Ok(()), "the station port facing out fits");
                } else {
                    assert!(fit.is_err(), "the station port facing {axis:?} is refused");
                }
            }
        }
        assert!(outward > 0, "some mount faces the station port out");
        let (axis, as_drawn) = fit(&station, corner, "positive_x", &port, MountPose::default());
        assert!(
            axis.as_ref()
                .is_ok_and(|axis| axis.dot(Vec3::X).abs() < 0.01),
            "as drawn, the port faces along the hull: {axis:?}"
        );
        assert_eq!(as_drawn, Err(SectionAddFaultType::Berth));

        // Ships: a keel from x 0 to 4 with a drive astern. One carries a
        // collar facing -X at its bow under a two-cell overhang; the other
        // has no port yet and a two-cell strake off its -Z flank.
        let drive = part(
            "drive",
            SectionKind::Thruster(ThrusterSectionConfig {
                magnitude: 1.0e6,
                ..default()
            }),
            Vec3::ONE,
            unit_cube_link_points(),
        );
        let ship = |extra: &[IVec3]| -> Vec<RefitPlacedSection<'_>> {
            (0..=4)
                .map(|x| IVec3::new(x, 0, 0))
                .chain(extra.iter().copied())
                .map(|at| cell(at, &hull))
                .chain([cell(IVec3::new(5, 0, 0), &drive)])
                .collect()
        };
        let mut collared = ship(&[
            IVec3::new(0, 1, 0),
            IVec3::new(-1, 1, 0),
            IVec3::new(-1, 2, 0),
        ]);
        collared.push(cell(IVec3::new(-1, 0, 0), &port));
        assert_eq!(
            fit(
                &collared,
                IVec3::new(-1, 2, 0),
                "negative_x",
                &hull,
                MountPose::default()
            )
            .1,
            Err(SectionAddFaultType::Berth),
            "a cell in front of the ship's collar is refused"
        );
        assert_eq!(
            fit(
                &collared,
                IVec3::new(2, 0, 0),
                "positive_y",
                &hull,
                MountPose::default()
            )
            .1,
            Ok(()),
            "the same cell clear of the collar fits"
        );
        let straked = ship(&[IVec3::new(3, 0, -1), IVec3::new(3, 0, -2)]);
        let facing = |towards: Vec3| {
            (0..port.base.link_points.len())
                .flat_map(|source| (0..4).map(move |roll| MountPose { source, roll }))
                .find(|&mount| {
                    fit(&straked, IVec3::new(1, 0, 0), "positive_y", &port, mount)
                        .0
                        .is_ok_and(|axis| axis.dot(towards) > 0.99)
                })
                .map(|mount| fit(&straked, IVec3::new(1, 0, 0), "positive_y", &port, mount).1)
        };
        assert_eq!(
            facing(Vec3::NEG_Z),
            Some(Err(SectionAddFaultType::Berth)),
            "a ship port facing along the hull into its own strake is refused"
        );
        assert_eq!(
            facing(Vec3::Y),
            Some(Ok(())),
            "the same port facing out of the hull fits"
        );
    }

    /// A part whose box would sink into a section it does not mate is
    /// refused, and a socketless part has nothing to mate with.
    #[test]
    fn an_add_is_refused_for_an_overlap_or_a_part_with_no_socket() {
        let hull = hull();
        // Half a cell off the target's +X face, with no socket to mate.
        let block = part(
            "block",
            SectionKind::Hull(HullSectionConfig::default()),
            Vec3::ONE,
            Vec::new(),
        );
        let design = [at(0.0, 0.0, &hull), at(1.5, 0.0, &block)];
        let live = [0, 1];
        assert_eq!(
            section_add_fit(
                &design,
                &live,
                0,
                socket(&hull, "positive_x"),
                &hull,
                MountPose::default(),
                &[],
                &visitor()
            ),
            Err(SectionAddFaultType::Overlap)
        );
        assert_eq!(
            section_add_fit(
                &design,
                &live,
                0,
                socket(&hull, "positive_y"),
                &block,
                MountPose::default(),
                &[],
                &visitor()
            ),
            Err(SectionAddFaultType::NoSockets)
        );
    }

    /// A part that would sink into a section outside the ship, such as the
    /// docked station's, is refused; one that only touches it fits.
    #[test]
    fn an_add_into_a_station_section_is_refused_as_obstructed() {
        let hull = hull();
        let design = [at(0.0, 0.0, &hull)];
        let station = |y: f32| PlacedSectionCollider {
            position: Vec3::new(0.0, y, 0.0),
            rotation: Quat::IDENTITY,
            collider: SectionCollider::Cuboid { size: Vec3::ONE },
        };
        let top = socket(&hull, "positive_y");
        let fit = |outside: &[PlacedSectionCollider]| {
            section_add_fit(
                &design,
                &[0],
                0,
                top,
                &hull,
                MountPose::default(),
                outside,
                &visitor(),
            )
        };
        assert_eq!(fit(&[station(1.5)]), Err(SectionAddFaultType::Obstructed));
        assert!(
            fit(&[station(2.0)]).is_ok(),
            "a face against the station fits"
        );
    }

    /// The player's mount pose moves the part: a roll turns a long part about
    /// the mating axis in place, and a socket step stands it on its end.
    /// Both cycles wrap back to the part as drawn.
    #[test]
    fn a_roll_or_socket_step_moves_the_added_part_and_both_wrap() {
        let hull = hull();
        let long = part(
            "long",
            SectionKind::Hull(HullSectionConfig::default()),
            Vec3::new(1.0, 1.0, 2.0),
            box_link_points(Vec3::new(1.0, 1.0, 2.0)),
        );
        let design = [at(0.0, 0.0, &hull)];
        let top = socket(&hull, "positive_y");
        let add = |mount| section_add_clear(&design, 0, top, &long, mount);

        let (drawn_at, drawn) = add(MountPose::default()).expect("the part fits as drawn");
        assert!(drawn_at.abs_diff_eq(Vec3::Y, 1e-5), "{drawn_at:?}");
        assert!((drawn * Vec3::Z).abs_diff_eq(Vec3::Z, 1e-5));

        let mut mount = MountPose::default();
        mount.step_roll(false);
        let (rolled_at, rolled) = add(mount).expect("the rolled part fits");
        assert!(rolled_at.abs_diff_eq(Vec3::Y, 1e-5), "{rolled_at:?}");
        assert!(
            (rolled * Vec3::Z).abs().abs_diff_eq(Vec3::X, 1e-5),
            "a quarter roll turns the long axis across"
        );

        let mut mount = MountPose::default();
        mount.step_source(long.base.link_points.len(), false);
        let (stood_at, stood) = add(mount).expect("the stood part fits");
        assert!(
            stood_at.abs_diff_eq(Vec3::new(0.0, 1.5, 0.0), 1e-5),
            "{stood_at:?}"
        );
        assert!((stood * Vec3::Z).abs().abs_diff_eq(Vec3::Y, 1e-5));

        let mut mount = MountPose::default();
        for _ in 0..4 {
            mount.step_roll(false);
        }
        for _ in 0..long.base.link_points.len() {
            mount.step_source(long.base.link_points.len(), false);
        }
        assert_eq!(mount, MountPose::default());
        mount.step_roll(true);
        mount.step_source(long.base.link_points.len(), true);
        assert_eq!(mount, MountPose { source: 5, roll: 3 });
    }

    /// A click on a valid ghost is the quick buy: the add takes the hold's
    /// parts, buys exactly the rest from the station at ask in the same
    /// plan, and refuses whole when the ship cannot pay or the station
    /// lacks a part.
    #[test]
    fn an_add_buys_exactly_the_missing_parts_or_refuses_when_short() {
        use nova_gameplay::{
            prelude::{ItemDesignId, RecipeDesign, RecipeOutput},
            test_support::test_items,
        };

        let items = test_items();
        let gun = hull();
        let recipes = GameRecipes::new([RecipeDesign {
            id: "assembly".into(),
            inputs: vec![("base/Panel".into(), 2), ("base/Composite".into(), 1)],
            output: RecipeOutput::Section(gun.base.id.clone()),
            duration_secs: None,
        }]);
        let hold = |stacks: &[(&str, u32)]| {
            ShipInventory::new(
                &items,
                10_000_000,
                stacks
                    .iter()
                    .map(|&(item, count)| (ItemDesignId::from(item), count)),
            )
        };
        let own = hold(&[("base/Panel", 1)]);
        let stock = hold(&[("base/Panel", 5), ("base/Composite", 5)]);
        let bare = hold(&[("base/Panel", 5)]);
        let built = vec![gun.base.id.clone()];
        let fitting = SectionFitting {
            blueprints: vec![gun.base.id.clone()],
        };
        let price = u32::try_from(
            items
                .design(&"base/Panel".into())
                .reference_price()
                .buy_cr(1)
                + items
                    .design(&"base/Composite".into())
                    .reference_price()
                    .buy_cr(1),
        )
        .expect("the test recipe's price fits");
        let plan = |stock: &ShipInventory, own_cr: u32| {
            plan_section_add(
                &items,
                &recipes,
                &gun,
                Ok((Vec3::Y, Quat::IDENTITY)),
                [],
                Some(StationPartner {
                    station_hull: false,
                    living: true,
                    builds: &built,
                    stock,
                    credits_cr: 0,
                }),
                &fitting,
                &own,
                own_cr,
                (false, None),
            )
        };

        let payment = plan(&stock, price)
            .expect("the ship pays the exact price")
            .payment;
        assert_eq!(payment.from_hold, [("base/Panel".into(), 1)].into());
        assert_eq!(
            payment.bought,
            [("base/Panel".into(), 1), ("base/Composite".into(), 1)].into()
        );
        assert_eq!(payment.price_cr, price);

        assert_eq!(
            plan(&stock, price - 1),
            Err(SectionAddRefusalType::Payment(
                RecipePaymentRefusalType::InsufficientCredits {
                    need: u64::from(price),
                    have: price - 1,
                }
            ))
        );
        assert_eq!(
            plan(&bare, price),
            Err(SectionAddRefusalType::Payment(
                RecipePaymentRefusalType::MissingParts {
                    item: "base/Composite".into(),
                    short: 1,
                }
            ))
        );
    }

    /// Knowledge before materials: a part the player holds no blueprint of
    /// is refused before the fit and the payment, though the station builds
    /// it and the holds could pay for it.
    #[test]
    fn an_add_is_refused_before_payment_for_a_part_the_player_has_not_researched() {
        use nova_gameplay::{prelude::ItemDesignId, test_support::test_items};

        let items = test_items();
        let gun = hull();
        let stocked =
            ShipInventory::new(&items, 10_000_000, [(ItemDesignId::from("base/Panel"), 50)]);
        let built = vec![gun.base.id.clone()];
        let fitting = SectionFitting {
            blueprints: vec!["drive".to_string()],
        };
        let refused = plan_section_add(
            &items,
            &GameRecipes::default(),
            &gun,
            Err(SectionAddFaultType::Occupied),
            [],
            Some(StationPartner {
                station_hull: false,
                living: true,
                builds: &built,
                stock: &stocked,
                credits_cr: 0,
            }),
            &fitting,
            &stocked,
            u32::MAX,
            (false, None),
        );
        assert_eq!(
            refused.err(),
            Some(SectionAddRefusalType::Blueprint(
                SectionFitRefusalType::NotResearched
            ))
        );
    }

    /// A station carries no drive: a Thruster added to a station refitting
    /// at itself is refused before the fit, and the same part on a ship
    /// passes that check.
    #[test]
    fn a_thruster_added_to_a_station_is_refused() {
        use nova_gameplay::{prelude::ItemDesignId, test_support::test_items};

        let items = test_items();
        let drive = part(
            "drive",
            SectionKind::Thruster(ThrusterSectionConfig {
                magnitude: 10.0,
                ..default()
            }),
            Vec3::ONE,
            unit_cube_link_points(),
        );
        let stocked =
            ShipInventory::new(&items, 10_000_000, [(ItemDesignId::from("base/Panel"), 50)]);
        let builds = vec![drive.base.id.clone()];
        let fitting = SectionFitting {
            blueprints: vec![drive.base.id.clone()],
        };
        let plan = |station_hull| {
            plan_section_add(
                &items,
                &GameRecipes::default(),
                &drive,
                Err(SectionAddFaultType::Occupied),
                [],
                Some(StationPartner {
                    living: true,
                    builds: &builds,
                    stock: &stocked,
                    credits_cr: 0,
                    station_hull,
                }),
                &fitting,
                &stocked,
                u32::MAX,
                (station_hull, None),
            )
            .err()
        };
        assert_eq!(plan(true), Some(SectionAddRefusalType::NoDrive));
        assert_eq!(
            plan(false),
            Some(SectionAddRefusalType::Fit(SectionAddFaultType::Occupied))
        );
    }

    /// The generator's floors judge the ship the add leaves: one more tonne
    /// drops a ship under its thrust floor and is refused.
    #[test]
    fn an_add_that_drops_the_ship_under_its_thrust_floor_is_refused() {
        let hull = hull();
        // Two tonnes need 0.12; three need 0.18.
        let drive = part(
            "drive",
            SectionKind::Thruster(ThrusterSectionConfig {
                magnitude: 0.13,
                ..default()
            }),
            Vec3::ONE,
            unit_cube_link_points(),
        );
        let design = [at(0.0, 0.0, &hull), at(-1.0, 0.0, &drive)];
        assert!(matches!(
            section_add_fit(
                &design,
                &[0, 1],
                0,
                socket(&hull, "positive_y"),
                &hull,
                MountPose::default(),
                &[],
                &visitor()
            ),
            Err(SectionAddFaultType::Build(
                RefitBuildFaultType::Underpowered { .. }
            ))
        ));
    }

    /// A new section joins its kind's binding; with no bound sibling a gun
    /// takes an empty binding and a drive none; an emitter takes the first
    /// free mining key, the ship's first emitter the pad trigger too, and an
    /// emitter is refused when all keys are held.
    #[test]
    fn a_new_section_takes_its_kinds_binding_or_the_next_free_mining_key() {
        let lmb = [InputSource::Mouse(MouseButton::Left)];
        let space = [InputSource::Keyboard(KeyCode::Space)];
        let bound = [
            ("pdc_b", SectionClass::Turret, &lmb[..]),
            ("pdc_a", SectionClass::Turret, &space[..]),
        ];
        assert_eq!(
            added_section_binds(SectionClass::Turret, bound),
            Ok(Some(space.to_vec()))
        );
        assert_eq!(
            added_section_binds(SectionClass::Torpedo, bound),
            Ok(Some(vec![]))
        );
        assert_eq!(added_section_binds(SectionClass::Thruster, bound), Ok(None));
        assert_eq!(added_section_binds(SectionClass::Hull, bound), Ok(None));

        assert_eq!(
            added_section_binds(SectionClass::Mining, bound),
            Ok(Some(vec![
                InputSource::Keyboard(KeyCode::KeyV),
                InputSource::Gamepad(GamepadButton::RightTrigger2),
            ]))
        );
        let v = [InputSource::Keyboard(KeyCode::KeyV)];
        assert_eq!(
            added_section_binds(
                SectionClass::Mining,
                [("beam", SectionClass::Mining, &v[..])]
            ),
            Ok(Some(vec![InputSource::Keyboard(KeyCode::KeyB)]))
        );
        let all: Vec<[InputSource; 1]> = MINING_KEYS
            .into_iter()
            .map(|key| [InputSource::from(key)])
            .collect();
        let held = all
            .iter()
            .map(|sources| ("beam", SectionClass::Mining, &sources[..]));
        assert_eq!(
            added_section_binds(SectionClass::Mining, held),
            Err(SectionAddRefusalType::NoFreeKey)
        );
    }

    /// The new id sorts after every id of its class, so it takes the next
    /// code and no other section's code moves.
    #[test]
    fn an_added_section_takes_the_next_code_of_its_class() {
        let section = |id: &str, kind: SectionKind| DesignSection {
            id: id.to_string(),
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            config: SectionConfig {
                base: BaseSectionConfig::default(),
                kind,
            },
        };
        let turret = || SectionKind::Turret(TurretSectionConfig::default());
        let mut design = ShipDesignSections(vec![
            section("pdc_starboard", turret()),
            section(
                "added_turret",
                SectionKind::Hull(HullSectionConfig::default()),
            ),
            section("pdc_port", turret()),
        ]);

        let id = added_section_id(&design, SectionClass::Turret);
        assert_eq!(id, "pdc_starboard+");
        design.0.push(section(&id, turret()));
        assert_eq!(design.class_index(&id), Some((SectionClass::Turret, 3)));
        assert_eq!(
            design.class_index("pdc_starboard"),
            Some((SectionClass::Turret, 2))
        );

        assert_eq!(
            added_section_id(&design, SectionClass::Railgun),
            "added_railgun"
        );
        assert_eq!(
            added_section_id(
                &ShipDesignSections(vec![section("added_turret", SectionKind::Hull(default()))]),
                SectionClass::Turret
            ),
            "added_turret+"
        );
    }
}
