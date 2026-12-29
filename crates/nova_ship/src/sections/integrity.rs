//! Ship-specific adapter for the generic integrity graph and lifecycle.
//!
//! Change this module when ship structure publication or aggregate health semantics change.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use avian3d::prelude::{mass_properties::MassPropertySystems, *};
use bevy::prelude::*;
use nova_events::{
    prelude::{CommandsGameEventExt, EntityId, SPACESHIP_TYPE_NAME},
    units::prelude::*,
    OnHullDamageEvent, OnHullDamageEventInfo,
};
use nova_gameplay::prelude::*;

use super::link_points::prelude::*;
use crate::prelude::{
    freeze_section, section_body, thaw_section, FrozenSection, SectionBuildConfig, SectionCollider,
    SectionConfig, ShipStyle,
};

/// Ship graph publication, disabled-section behavior, and aggregate health.
pub mod prelude {
    pub use super::{
        clear_pending_severs, freeze_wreck_fragment, thaw_wreck_fragment, unsettled_structure,
        FrozenWreckFragment, SandboxShipTopology, ShipCollapseSound, ShipIntegrityPlugin,
        ShipWreckFragmentMarker, StructuralCollapseMarker, StructuralCollapseThreshold,
        DEFAULT_STRUCTURAL_COLLAPSE_THRESHOLD,
    };
}

/// A transient Editor Play hull. All sections start on one rigid body, but
/// only mutually unique sockets carry structural connections for damage.
#[derive(Component)]
pub struct SandboxShipTopology;

/// The structural-collapse fraction a ship gets when nothing is authored.
///
/// Ten percent of the built hull is the final wreckage floor, the v5 modding
/// API default (a blueprint authors no integrity; a scenario that wants
/// another break point reacts to `on OnDamage` with `hp_fraction`). Physical
/// severing handles major hull loss without executing a still-capable half
/// ship; this threshold only prevents a small command shard from lingering.
pub const DEFAULT_STRUCTURAL_COLLAPSE_THRESHOLD: f32 = 0.10;

/// The separation speed a severed fragment gets when its own size does not ask
/// for a faster one, before momentum balancing.
///
/// A floor and not the speed: a fragment the size of a cockpit is clear of what
/// it left the moment it moves, and 10 m/s is a shove that reads as one on any
/// hull. What sets the speed on a big fragment is
/// [`SEVER_CLEARANCE_SECS`].
const SEVER_MIN_SEPARATION_SPEED: MetersPerSecond = MetersPerSecond(10.0);

/// How long a sever is given to open a gap as wide as the two halves it made.
///
/// The rule the separation speed comes from: a fragment leaves at its own
/// containment radius divided by this, so two halves are clear of each other in
/// about this many seconds WHATEVER they are - and a carrier's halves, which
/// used to grind against each other for eighteen seconds at a flat 10 m/s, take
/// as long to part as a gunship's.
const SEVER_CLEARANCE_SECS: f32 = 2.0;

/// The speed one severed fragment leaves at, from its own containment radius.
///
/// The kick a sever hands out is balanced against the fragments' masses
/// afterwards, so this is the RAW figure, not what any one body ends up with.
fn sever_separation_speed(envelope: f32) -> f32 {
    // Engine boundary: an envelope is measured off avian colliders and the
    // velocity is written to one, so both sides of this are world units.
    (envelope / SEVER_CLEARANCE_SECS).max(SEVER_MIN_SEPARATION_SPEED.to_engine())
}

/// The fraction of a ship's PINNED maximum health below which the hull comes
/// apart and the whole ship is destroyed - see [`aggregate_ship_health`].
///
/// `0.0` means "only a ship with no living sections at all dies", which is the
/// degenerate case the rule grew out of. Values are clamped to `0..=1` by
/// [`StructuralCollapseThreshold::new`]; a ship with no threshold component
/// collapses at [`DEFAULT_STRUCTURAL_COLLAPSE_THRESHOLD`].
#[derive(Component, Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Component)]
pub struct StructuralCollapseThreshold(pub f32);

impl Default for StructuralCollapseThreshold {
    fn default() -> Self {
        Self(DEFAULT_STRUCTURAL_COLLAPSE_THRESHOLD)
    }
}

impl StructuralCollapseThreshold {
    /// The threshold for `fraction` of the pinned hull, clamped to `0..=1`.
    /// The floor is load-bearing: a negative threshold is unreachable even at
    /// zero health, which would bring back the 0-HP ghost the rule exists to
    /// kill. `0.0` is how an author says "dismantle it completely".
    pub fn new(fraction: f32) -> Self {
        Self(fraction.clamp(0.0, 1.0))
    }
}

/// Marks a ship root that has fallen below its [`StructuralCollapseThreshold`]
/// and is now tearing itself apart - see [`cascade_structural_collapse`].
///
/// Latched: a wreck does not recover, and latching is also what keeps the
/// per-frame collapse test from re-marking the same root forever.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(Component)]
pub struct StructuralCollapseMarker {
    /// Sections still standing at the previous cascade tick, `None` before the
    /// first one. The cascade's progress signal - see the no-progress override.
    standing: Option<usize>,
}

/// The hull's authored collapse sound, snapshotted UNRESOLVED onto the ship
/// root at spawn from `ShipDesign::collapse_sound`.
///
/// On the ROOT and not on any section, because the thing it voices is the whole
/// ship: the audio layer answers [`StructuralCollapseMarker`] landing, which is
/// the one frame a hull stops being a ship. AUTHORED-OR-SILENT - a hull naming
/// none comes apart to the sound of its own sections.
#[derive(Component, Clone, Debug, Default, Reflect)]
pub struct ShipCollapseSound(#[reflect(ignore)] pub Option<AssetRef<AudioSource>>);

/// An inert, persistent compound body made from structure severed from a ship.
/// It is not a spaceship and owns no control, allegiance, or scenario identity.
/// Older saves can carry a salvage pool on the fragment. Breaking it pays no salvage.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(Component)]
#[require(ShipSalvage)]
pub struct ShipWreckFragmentMarker;

/// Why a ship root's or a wreck fragment's structure cannot freeze on this
/// frame, if it cannot.
///
/// A sever is queued in `Update` and its motion lands in `FixedPostUpdate`,
/// and a collapse or a destruction runs over several ticks. A body frozen
/// between those steps would thaw with a cut half applied, or with a collapse
/// that never finishes.
pub fn unsettled_structure(world: &World, body: Entity) -> Option<UnsettledBody> {
    let entity = world.entity(body);
    if entity.contains::<StructuralCollapseMarker>() {
        return Some(UnsettledBody {
            reason: "its structure is collapsing",
        });
    }
    if entity.contains::<IntegrityDestroyMarker>() {
        return Some(UnsettledBody {
            reason: "it is being destroyed",
        });
    }
    if world
        .get_resource::<PendingSeverRoots>()
        .is_some_and(|pending| pending.0.contains_key(&body))
    {
        return Some(UnsettledBody {
            reason: "a sever is queued on it",
        });
    }
    if world
        .get_resource::<PendingSeverMotion>()
        .is_some_and(|pending| pending.0.iter().any(|batch| batch.bodies.contains(&body)))
    {
        return Some(UnsettledBody {
            reason: "a sever's motion has not landed on it",
        });
    }
    None
}

/// A severed wreck fragment's sections while the sector that held it is
/// frozen.
///
/// A fragment has no design to spawn again: its sections were a ship's, cut
/// loose. Each one is rebuilt from the [`SectionBuildConfig`] it was spawned
/// from, inactive as every fragment section is, at the pose it held on the
/// fragment, with its frozen state and its structural neighbours on the same
/// fragment.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct FrozenWreckFragment {
    /// The style the ship it was cut from wore, which its plates dress in.
    /// Absent when that ship wore none.
    style: Option<ShipStyle>,
    /// The parts its lost sections left, waiting for its last section.
    salvage: ShipSalvage,
    sections: Vec<FrozenWreckSection>,
}

impl FrozenWreckFragment {
    /// The style its plates dress in, if the ship it was cut from wore one.
    pub fn style(&self) -> Option<&ShipStyle> {
        self.style.as_ref()
    }

    /// Each canister waiting on one of the fragment's intakes.
    pub fn ejection_canisters(&self) -> impl Iterator<Item = &CargoCanister> {
        self.sections
            .iter()
            .flat_map(|section| section.state.ejection_canisters())
    }

    /// Every item id its salvage pool and its sections hold, see
    /// [`FrozenSection::item_ids`].
    pub fn item_ids(&self) -> impl Iterator<Item = &ItemDesignId> {
        self.salvage.stacks().map(|(item, _)| item).chain(
            self.sections
                .iter()
                .flat_map(|section| section.state.item_ids()),
        )
    }
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
struct FrozenWreckSection {
    id: Option<EntityId>,
    name: Option<Name>,
    transform: Transform,
    config: SectionConfig,
    /// Indices into the fragment's section list. A neighbour on another body
    /// cannot outlive the despawn, and the graph is walked per body.
    neighbours: Vec<usize>,
    state: FrozenSection,
}

/// Freeze a severed wreck fragment.
///
/// # Errors
///
/// [`UnsettledBody`] through [`unsettled_structure`], or while a section or
/// plate is mid-destruction.
///
/// # Panics
///
/// On an entity that is not a wreck fragment, on a fragment child that is not
/// a section, and on a section with no [`SectionBuildConfig`]: none of those
/// could be built again.
pub fn freeze_wreck_fragment(
    world: &World,
    fragment: Entity,
) -> Result<FrozenWreckFragment, UnsettledBody> {
    let root = world.entity(fragment);
    assert!(
        root.contains::<ShipWreckFragmentMarker>(),
        "freeze_wreck_fragment: {fragment} is not a wreck fragment"
    );
    if let Some(unsettled) = unsettled_structure(world, fragment) {
        return Err(unsettled);
    }
    let children: Vec<Entity> = root
        .get::<Children>()
        .into_iter()
        .flatten()
        .copied()
        .collect();
    let mut sections = Vec::with_capacity(children.len());
    for &child in &children {
        let section = world.entity(child);
        assert!(
            section.contains::<SectionMarker>(),
            "freeze_wreck_fragment: fragment {fragment} holds {child}, which is not a section"
        );
        let Some(config) = section.get::<SectionBuildConfig>() else {
            panic!(
                "freeze_wreck_fragment: section {child} on fragment {fragment} carries no build \
                 config"
            );
        };
        let neighbours = section
            .get::<ConnectedTo>()
            .map(|connected| {
                connected
                    .0
                    .iter()
                    .filter_map(|neighbour| children.iter().position(|other| other == neighbour))
                    .collect()
            })
            .unwrap_or_default();
        sections.push(FrozenWreckSection {
            id: section.get::<EntityId>().cloned(),
            name: section.get::<Name>().cloned(),
            transform: section.get::<Transform>().copied().unwrap_or_default(),
            config: config.0.clone(),
            neighbours,
            state: freeze_section(world, child)?,
        });
    }
    Ok(FrozenWreckFragment {
        style: root.get::<ShipStyle>().cloned(),
        salvage: root
            .get::<ShipSalvage>()
            .cloned()
            .expect("freeze_wreck_fragment: ShipWreckFragmentMarker requires ShipSalvage"),
        sections,
    })
}

/// Rebuild a frozen wreck fragment on `entity`, which the caller spawned with
/// its pose and parent. The caller inserts the velocity after this.
pub fn thaw_wreck_fragment(entity: &mut EntityCommands, frozen: FrozenWreckFragment) {
    let fragment = entity.id();
    entity.insert((
        ShipWreckFragmentMarker,
        frozen.salvage,
        IntegrityRoot,
        RigidBody::Dynamic,
        TransformInterpolation,
    ));
    // Before the sections: a plate dresses from the style its ancestors
    // wear the moment it is added.
    if let Some(style) = frozen.style {
        entity.insert(style);
    }
    let mut commands = entity.commands();
    let mut spawned = Vec::with_capacity(frozen.sections.len());
    let mut neighbours = Vec::with_capacity(frozen.sections.len());
    for mut section in frozen.sections {
        section
            .state
            .cap_wreckage_health(section.config.base.health);
        let mut section_entity =
            commands.spawn((section.transform, ChildOf(fragment), WreckageSectionMarker));
        if let Some(id) = section.id {
            section_entity.insert(id);
        }
        section_body(&mut section_entity, &section.config, true);
        if let Some(name) = section.name {
            section_entity.insert(name);
        }
        thaw_section(&mut section_entity, section.state);
        spawned.push(section_entity.id());
        neighbours.push(section.neighbours);
    }
    // The ship graph is built only under a ship root, so a fragment's edges
    // are restored as they froze.
    for (section, neighbours) in spawned.iter().zip(neighbours) {
        commands.entity(*section).insert(ConnectedTo(
            neighbours.into_iter().map(|index| spawned[index]).collect(),
        ));
    }
}

#[derive(Clone, Debug)]
struct PendingSeverCut {
    cut_offsets_from_com: Vec<Vec3>,
    old_origin_world: Vec3,
    old_rotation: Quat,
    old_com_local: Vec3,
    old_linear_velocity: Vec3,
    old_angular_velocity: Vec3,
}

#[derive(Resource, Clone, Debug, Default, Reflect)]
#[reflect(opaque, Debug)]
struct PendingSeverRoots(BTreeMap<Entity, PendingSeverCut>);

#[derive(Clone, Debug)]
struct PendingSeverBatch {
    bodies: Vec<Entity>,
    origin_world: Vec3,
    rotation: Quat,
    cut_origin_world: Vec3,
    old_com_world: Vec3,
    old_linear_velocity: Vec3,
    old_angular_velocity: Vec3,
    /// Fixed steps this batch has already waited for mass data it needs.
    /// Bounded by [`SEVER_MASS_RETRIES`]; see [`apply_pending_sever_motion`].
    waits: u8,
}

#[derive(Resource, Clone, Debug, Default, Reflect)]
#[reflect(opaque, Debug)]
struct PendingSeverMotion(Vec<PendingSeverBatch>);

/// How many extra fixed steps a sever waits for mass properties that have not
/// arrived before it is dropped.
///
/// One, because the wait has exactly one legitimate cause: the batch was queued
/// in `Update` and the bodies it names are new, so avian's recomputation can
/// land a step behind the first read. Anything still missing after that step is
/// a body that will never report mass, and a batch kept for it is kept forever -
/// with [`recompute_pending_sever_mass`] rewriting mass properties for every
/// live body in it on every tick for the rest of the process.
const SEVER_MASS_RETRIES: u8 = 1;

/// Drop every sever still in flight, in both of its stages.
///
/// For scenario teardown. The sever pipeline spans two schedules - `Update`
/// queues a cut, `FixedPostUpdate` applies the motion - so a scenario that
/// ends between them leaves a batch naming entities the teardown has just
/// despawned. Expiry ([`apply_pending_sever_motion`]) would drop it on the
/// next fixed step anyway; clearing here means the next scenario never starts
/// with the last one's cuts queued against it.
pub fn clear_pending_severs(world: &mut World) {
    if let Some(mut roots) = world.get_resource_mut::<PendingSeverRoots>() {
        roots.0.clear();
    }
    if let Some(mut motion) = world.get_resource_mut::<PendingSeverMotion>() {
        motion.0.clear();
    }
}

/// Adapts section-based ships to the generic gameplay integrity pipeline.
pub struct ShipIntegrityPlugin;

impl Plugin for ShipIntegrityPlugin {
    fn build(&self, app: &mut App) {
        trace!("ShipIntegrityPlugin: build");

        app.register_type::<LinkPoint>();
        app.register_type::<SectionLinkPoints>();
        app.register_type::<StructuralCollapseThreshold>();
        app.register_type::<StructuralCollapseMarker>();
        app.register_type::<ShipWreckFragmentMarker>();
        app.init_resource::<PendingSeverRoots>();
        app.init_resource::<PendingNovaHullDamage>();
        app.add_observer(note_nova_hull_damage);
        app.init_resource::<PendingSeverMotion>();
        app.register_type::<PendingSeverRoots>();
        app.register_type::<PendingSeverMotion>();
        app.add_observer(on_section_disable);
        app.add_observer(queue_depleted_section_sever);
        app.add_systems(Update, build_ship_integrity_graph.before(IntegritySystems));
        // Chained: the cascade reads the collapse marker the aggregate writes,
        // and the ordering edge is what gets the marker applied in between.
        app.add_systems(
            Update,
            (aggregate_ship_health, cascade_structural_collapse)
                .chain()
                .in_set(IntegritySystems),
        );
        app.add_systems(
            Update,
            (sever_disconnected_structures, cleanup_empty_wreck_fragments)
                .chain()
                .after(IntegritySystems),
        );
        app.add_systems(
            FixedPostUpdate,
            (recompute_pending_sever_mass, apply_pending_sever_motion)
                .chain()
                .after(MassPropertySystems::UpdateComputedMassProperties)
                .before(PhysicsSystems::StepSimulation),
        );
    }
}

/// Directly depleted sections die regardless of graph degree. Healthy sections
/// disabled by structural collapse retain the leaf-first peel.
fn on_section_disable(
    add: On<Add<IntegrityDisabledMarker>>,
    mut commands: Commands,
    q_section: Query<
        (Has<HealthZeroMarker>, Has<IntegrityLeafMarker>),
        (With<SectionMarker>, With<IntegrityDisabledMarker>),
    >,
) {
    let entity = add.entity;
    let Ok((depleted, leaf)) = q_section.get(entity) else {
        return;
    };

    if depleted && !leaf {
        trace!("on_section_disable: depleted interior section {entity:?} destroyed");
        commands.entity(entity).try_insert(IntegrityDestroyMarker);
    } else if !depleted && !leaf {
        trace!("on_section_disable: collapse disabled interior section {entity:?}");
        commands.entity(entity).try_insert(SectionInactiveMarker);
    }
}

/// Remember the owning structure and cut point before destruction despawns the
/// section. One later partition handles every section destroyed in the frame.
///
/// The centre of mass is snapshotted ONCE per root, on the first section of it
/// to deplete, and every later cut on that root measures its offset against
/// that same snapshot. Both halves of that matter:
///
/// - it is the only self-consistent arithmetic. `apply_pending_sever_motion`
///   places the cut at `old_com_world + rotation * mean(cut_offsets)`, and
///   `old_com_world` is derived from the FIRST section's snapshot - so an
///   offset measured against a centre of mass that had already moved is being
///   added to a different origin than the one it was taken from.
/// - the walk is over every section and every fixture in the WORLD, filtered
///   down to this root. A railgun slug through a capital hull depletes hundreds
///   of sections in one command flush, and recomputing the same centre of mass
///   once per section made that walk quadratic: on the First Shift siege salvo
///   this observer alone cost 92.5 ms over a 33 s run, 36.4 ms of it inside one
///   203 ms collapse frame. One snapshot per root leaves 3.1 ms for the same
///   3800 depletions.
fn queue_depleted_section_sever(
    add: On<Add<HealthZeroMarker>>,
    mut pending: ResMut<PendingSeverRoots>,
    q_section: Query<(&ChildOf, &ColliderTransform, &ColliderMassProperties), With<SectionMarker>>,
    q_root: Query<(&Position, &Rotation, &LinearVelocity, &AngularVelocity)>,
    q_fixtures: Query<
        (&ColliderOf, &ColliderTransform, &ColliderMassProperties),
        Without<SectionMarker>,
    >,
) {
    let Ok((&ChildOf(root), collider_transform, mass_properties)) = q_section.get(add.entity)
    else {
        return;
    };
    let cut_local = collider_transform.transform_point(mass_properties.center_of_mass);
    if let Some(cut) = pending.0.get_mut(&root) {
        let cut_offset = cut_local - cut.old_com_local;
        cut.cut_offsets_from_com.push(cut_offset);
        return;
    }
    let Ok((position, rotation, linear, angular)) = q_root.get(root) else {
        return;
    };
    let mut total_mass = 0.0;
    let mut weighted_center = Vec3::ZERO;
    for (ChildOf(parent), transform, properties) in &q_section {
        if *parent != root || properties.mass <= f32::EPSILON {
            continue;
        }
        total_mass += properties.mass;
        weighted_center += transform.transform_point(properties.center_of_mass) * properties.mass;
    }
    for (collider_of, transform, properties) in &q_fixtures {
        if collider_of.body != root || properties.mass <= f32::EPSILON {
            continue;
        }
        total_mass += properties.mass;
        weighted_center += transform.transform_point(properties.center_of_mass) * properties.mass;
    }
    let old_com_local = if total_mass > f32::EPSILON {
        weighted_center / total_mass
    } else {
        Vec3::ZERO
    };
    pending.0.insert(
        root,
        PendingSeverCut {
            cut_offsets_from_com: vec![cut_local - old_com_local],
            old_origin_world: position.0,
            old_rotation: rotation.0,
            old_com_local,
            old_linear_velocity: **linear,
            old_angular_velocity: **angular,
        },
    );
}

/// Mint the `EntityId` a severed fragment is born with: the sever source's
/// own id, joined to the fragment's least section id by its inner `String`.
///
/// `None` when `sections` is empty: a fragment with no section ids has
/// nothing of its own to derive one from.
fn wreck_id(source: &EntityId, sections: &[&EntityId]) -> Option<EntityId> {
    let least = sections.iter().min_by_key(|id| id.0.as_str())?;
    Some(EntityId::new(format!("{}/wreck/{}", source.0, least.0)))
}

/// Split a structure whose destroyed section disconnected its graph.
#[expect(
    clippy::type_complexity,
    reason = "one filtered query over the integrity tree"
)]
fn sever_disconnected_structures(
    mut commands: Commands,
    mut pending: ResMut<PendingSeverRoots>,
    mut pending_motion: ResMut<PendingSeverMotion>,
    q_roots: Query<
        (
            Entity,
            Option<&EntityId>,
            &Children,
            &Position,
            &Rotation,
            &LinearVelocity,
            &AngularVelocity,
            Option<&ShipStyle>,
            Has<SpaceshipRootMarker>,
            Has<StructuralCollapseMarker>,
        ),
        (
            With<IntegrityRoot>,
            Or<(With<SpaceshipRootMarker>, With<ShipWreckFragmentMarker>)>,
        ),
    >,
    q_sections: Query<
        (
            &ConnectedTo,
            &Transform,
            &Health,
            Has<ControllerSectionMarker>,
            Has<SectionInactiveMarker>,
            Has<IntegrityDestroyMarker>,
            Option<&EntityId>,
        ),
        With<SectionMarker>,
    >,
    q_live_ids: Query<&EntityId>,
) {
    let pending_roots = std::mem::take(&mut pending.0);
    for (root, cut) in pending_roots {
        let Ok((
            _,
            source_id,
            children,
            position,
            rotation,
            linear_velocity,
            angular_velocity,
            style,
            is_spaceship,
            collapsing,
        )) = q_roots.get(root)
        else {
            continue;
        };
        if collapsing {
            continue;
        }

        let mut sections: Vec<_> = children
            .iter()
            .filter(|child| {
                q_sections
                    .get(*child)
                    .is_ok_and(|(_, _, _, _, _, destroying, _)| !destroying)
            })
            .collect();
        sections.sort_by_key(|section| section.to_bits());
        if sections.len() < 2 {
            continue;
        }
        let section_set: BTreeSet<_> = sections.iter().copied().collect();

        let mut unseen = section_set.clone();
        let mut components = Vec::new();
        while let Some(start) = unseen.pop_first() {
            let mut component = vec![start];
            let mut queue = VecDeque::from([start]);
            while let Some(section) = queue.pop_front() {
                let Ok((connected, ..)) = q_sections.get(section) else {
                    continue;
                };
                for neighbor in connected.iter().copied() {
                    if section_set.contains(&neighbor) && unseen.remove(&neighbor) {
                        component.push(neighbor);
                        queue.push_back(neighbor);
                    }
                }
            }
            component.sort_by_key(|section| section.to_bits());
            components.push(component);
        }
        if components.len() <= 1 {
            continue;
        }

        let rank = |component: &[Entity]| {
            let mut live_controllers = 0usize;
            let mut maximum_health = 0.0f32;
            for section in component {
                if let Ok((_, _, health, controller, inactive, _, _)) = q_sections.get(*section) {
                    maximum_health += health.max;
                    live_controllers +=
                        usize::from(controller && !inactive && health.current > 0.0);
                }
            }
            (live_controllers, maximum_health)
        };
        let retained = components
            .iter()
            .enumerate()
            .max_by(|(_, a), (_, b)| {
                let (a_controllers, a_health) = rank(a);
                let (b_controllers, b_health) = rank(b);
                let controller_order = if is_spaceship {
                    a_controllers.cmp(&b_controllers)
                } else {
                    std::cmp::Ordering::Equal
                };
                controller_order
                    .then_with(|| a_health.total_cmp(&b_health))
                    // `max_by` keeps the later equal item; reverse the stable
                    // entity key so the lowest entity wins a complete tie.
                    .then_with(|| b[0].to_bits().cmp(&a[0].to_bits()))
            })
            .map(|(index, _)| index)
            .expect("a split has components");

        let mut bodies = vec![root];
        for (index, component) in components.iter().enumerate() {
            if index == retained {
                continue;
            }
            let mut fragment = commands.spawn((
                Name::new("Severed Ship Wreck"),
                ShipWreckFragmentMarker,
                IntegrityRoot,
                // A root gets this from a section spawned under it, and these
                // sections only move here.
                ExplodableEntity,
                RigidBody::Dynamic,
                Position(position.0),
                Rotation(rotation.0),
                Transform::from_translation(position.0).with_rotation(rotation.0),
                Visibility::default(),
                LinearVelocity(**linear_velocity),
                AngularVelocity(**angular_velocity),
                TransformInterpolation,
            ));
            // A fragment's plates keep the style the ship wore: a freeze
            // carries it, and a thaw dresses the rebuilt plates from it.
            if let Some(style) = style {
                fragment.insert(style.clone());
            }
            let fragment = fragment.id();
            bodies.push(fragment);

            let section_ids: Vec<&EntityId> = component
                .iter()
                .filter_map(|section| q_sections.get(*section).ok().and_then(|(.., id)| id))
                .collect();
            match source_id.and_then(|source| wreck_id(source, &section_ids)) {
                None => error!(
                    "sever_disconnected_structures: wreck fragment {fragment:?} off of {root:?} \
                     has no source id or no section id to derive one from; it stays id-less"
                ),
                Some(id) if q_live_ids.iter().any(|live| live.0 == id.0) => error!(
                    "sever_disconnected_structures: minted id '{}' for wreck fragment {fragment:?} \
                     off of source '{}' is already live; it stays id-less",
                    id.0,
                    source_id
                        .expect("wreck_id only returns Some with a source id")
                        .0
                ),
                Some(id) => {
                    commands.entity(fragment).insert(id);
                }
            }

            for section in component {
                let Ok((_, transform, health, ..)) = q_sections.get(*section) else {
                    continue;
                };
                // try_insert, like the disable observer above: this loop reads
                // sections the destruction pipeline may already have queued a
                // despawn for in the same flush, and re-parenting one that went
                // down with the cut is a panic rather than a problem.
                let mut section = commands.entity(*section);
                section.try_insert((
                    ChildOf(fragment),
                    *transform,
                    SectionInactiveMarker,
                    WreckageSectionMarker,
                ));
                if is_spaceship {
                    section.try_insert(Health {
                        current: health.current * WRECKAGE_INTEGRITY_SHARE,
                        max: health.max * WRECKAGE_INTEGRITY_SHARE,
                    });
                }
            }
        }

        let cut_offset = cut.cut_offsets_from_com.iter().copied().sum::<Vec3>()
            / cut.cut_offsets_from_com.len() as f32;
        let old_com_world = cut.old_origin_world + cut.old_rotation * cut.old_com_local;
        pending_motion.0.push(PendingSeverBatch {
            bodies,
            origin_world: cut.old_origin_world,
            rotation: cut.old_rotation,
            cut_origin_world: old_com_world + cut.old_rotation * cut_offset,
            old_com_world,
            old_linear_velocity: cut.old_linear_velocity,
            old_angular_velocity: cut.old_angular_velocity,
            waits: 0,
        });
        debug!(
            "sever_disconnected_structures: {root:?} split into {} bodies",
            components.len()
        );
    }
}

/// Recompute immediately because hierarchy changes can miss Avian's current
/// prepare pass when they land after its recomputation queue.
fn recompute_pending_sever_mass(
    pending: Res<PendingSeverMotion>,
    mut mass_properties: MassPropertyHelper,
) {
    for batch in &pending.0 {
        for body in &batch.bodies {
            mass_properties.update_mass_properties(*body);
        }
    }
}

/// Restore each new body's rigid point velocity after Avian computes its new
/// centre of mass, then add a momentum-neutral fracture kick.
///
/// A station in the set is an anchor: it takes the sever as if its mass were
/// infinite, so it keeps its point velocity and every other piece leaves at
/// its own kick less the station's. A station is parked and holds its orbit,
/// and a recoil would put it on a new orbit that its severed pieces cross
/// again every revolution.
///
/// # When a batch does not land
///
/// A batch is DROPPED the moment any body it names is gone. That is not a
/// wait: the motion is one balanced kick across the whole set, and a set with
/// a hole in it has no momentum-neutral answer left to apply. The common case
/// is the one the wreck-fragment cleanup makes - a hull whose root dies in the
/// same frame its cut was queued.
///
/// A batch whose bodies all exist but whose mass data has not arrived waits
/// [`SEVER_MASS_RETRIES`] further steps and is then dropped with one line. The
/// old code re-queued such a batch unconditionally, with no counter and no
/// expiry, so one dead root left [`recompute_pending_sever_mass`] rewriting
/// mass properties for every live body in every stuck batch on every tick for
/// the rest of the process.
#[expect(
    clippy::type_complexity,
    reason = "one filtered query over the integrity tree"
)]
fn apply_pending_sever_motion(
    mut pending: ResMut<PendingSeverMotion>,
    mut bodies: ParamSet<(
        Query<(&ComputedCenterOfMass, &ComputedMass)>,
        Query<(
            &mut Position,
            &mut Rotation,
            &mut LinearVelocity,
            &mut AngularVelocity,
        )>,
    )>,
    // Every entity, so "this body is gone" can be told apart from "this body
    // has no mass yet" - the two have different answers and the old single
    // `Option` collapsed them into an unbounded wait.
    q_alive: Query<()>,
    q_section: Query<(&Transform, Option<&SectionCollider>, &ChildOf), With<SectionMarker>>,
    q_station: Query<(), With<StationMarker>>,
) {
    let mut waiting = Vec::new();
    for batch in pending.0.drain(..) {
        if let Some(dead) = batch.bodies.iter().find(|body| !q_alive.contains(**body)) {
            debug!(
                "apply_pending_sever_motion: body {dead:?} died before its sever landed - \
                 dropping the batch of {}",
                batch.bodies.len()
            );
            continue;
        }
        let samples: Option<Vec<_>> = {
            let q_body = bodies.p0();
            batch
                .bodies
                .iter()
                .map(|body| {
                    let (center, mass) = q_body.get(*body).ok()?;
                    let com_world = batch.origin_world + batch.rotation * center.0;
                    let direction = (com_world - batch.cut_origin_world)
                        .try_normalize()
                        .unwrap_or(Vec3::X);
                    let speed =
                        sever_separation_speed(fragment_envelope(&q_section, *body, center.0));
                    Some((*body, com_world, mass.value(), direction, speed))
                })
                .collect()
        };
        let Some(samples) = samples else {
            wait_for_mass(batch, &mut waiting, "no mass properties");
            continue;
        };
        let total_mass: f32 = samples.iter().map(|(_, _, mass, _, _)| *mass).sum();
        if total_mass <= f32::EPSILON {
            wait_for_mass(batch, &mut waiting, "zero total mass");
            continue;
        }
        // Momentum-neutral: each fragment leaves at the speed its OWN size asks
        // for, and the mass-weighted mean of those kicks comes back off all of
        // them, so a sever moves the halves apart without moving the wreck.
        let anchor = samples
            .iter()
            .find(|(body, ..)| q_station.contains(*body))
            .map(|(_, _, _, direction, speed)| *direction * *speed);
        let mean_kick = anchor.unwrap_or_else(|| {
            samples
                .iter()
                .map(|(_, _, mass, direction, speed)| *direction * (*mass * *speed))
                .sum::<Vec3>()
                / total_mass
        });

        let mut q_motion = bodies.p1();
        for (body, com_world, _, direction, speed) in samples {
            let Ok((mut position, mut rotation, mut linear, mut angular)) = q_motion.get_mut(body)
            else {
                continue;
            };
            **position = batch.origin_world;
            **rotation = batch.rotation;
            let point_velocity = batch.old_linear_velocity
                + batch
                    .old_angular_velocity
                    .cross(com_world - batch.old_com_world);
            **linear = point_velocity + direction * speed - mean_kick;
            **angular = batch.old_angular_velocity;
        }
    }
    pending.0 = waiting;
}

/// Hold `batch` for one more step, or expire it and say so once.
fn wait_for_mass(mut batch: PendingSeverBatch, waiting: &mut Vec<PendingSeverBatch>, why: &str) {
    if batch.waits < SEVER_MASS_RETRIES {
        batch.waits += 1;
        waiting.push(batch);
        return;
    }
    warn!(
        "apply_pending_sever_motion: sever of {} bodies has {why} after {} step(s) - \
         dropping it; the fragments keep the velocity they were born with",
        batch.bodies.len(),
        SEVER_MASS_RETRIES + 1,
    );
}

/// One fragment's containment radius: the distance from its own centre of mass
/// to the furthest point of its furthest section.
///
/// The same measurement [`HullEnvelopeRadius`](crate::prelude::HullEnvelopeRadius)
/// publishes for a live hull, taken here because a fragment is not a hull and
/// never gets one: the sections are already re-parented and inert by the time
/// the motion lands, and what the separation rule needs is how far this piece
/// reaches, not how far the ship it came off did.
fn fragment_envelope(
    q_section: &Query<(&Transform, Option<&SectionCollider>, &ChildOf), With<SectionMarker>>,
    fragment: Entity,
    center_of_mass: Vec3,
) -> f32 {
    q_section
        .iter()
        .filter(|(_, _, ChildOf(parent))| *parent == fragment)
        .map(|(transform, collider, _)| {
            collider.copied().unwrap_or_default().furthest_distance(
                transform.translation,
                transform.rotation,
                center_of_mass,
            )
        })
        .fold(0.0_f32, f32::max)
}

/// A fragment root has no aggregate health component, so remove it explicitly
/// after its last section has gone.
fn cleanup_empty_wreck_fragments(
    mut commands: Commands,
    q_fragments: Query<(Entity, Option<&Children>), With<ShipWreckFragmentMarker>>,
    q_sections: Query<(), With<SectionMarker>>,
) {
    for (fragment, children) in &q_fragments {
        let has_section = children
            .is_some_and(|children| children.iter().any(|child| q_sections.contains(child)));
        if !has_section {
            commands.entity(fragment).try_despawn();
        }
    }
}

/// Build each ship's authoritative section graph after its section spawn batch is complete.
///
/// An observer on Avian's `Add<ColliderOf>` sees colliders one at a time. A valid ship can be
/// disconnected halfway through that sequence, which would briefly part it and
/// log false warnings. `Added<SectionLinkPoints>` is evaluated once per update, after all
/// section commands from the spawn observer have landed, so each affected root is derived once
/// from its complete authored batch.
///
/// `pub(crate)` because the derived skin hangs off the same edge and orders
/// itself after this: structure settles, then it is dressed.
pub(crate) fn build_ship_integrity_graph(
    mut commands: Commands,
    q_added_sections: Query<&ChildOf, (With<SectionMarker>, Added<SectionLinkPoints>)>,
    q_root: Query<Has<SandboxShipTopology>, With<SpaceshipRootMarker>>,
    q_sections: Query<
        (
            Entity,
            &Transform,
            &SectionLinkPoints,
            &ChildOf,
            Option<&EntityId>,
        ),
        With<SectionMarker>,
    >,
) {
    let roots: BTreeSet<_> = q_added_sections
        .iter()
        .map(|ChildOf(root)| *root)
        .filter(|root| q_root.contains(*root))
        .collect();

    for root in roots {
        let mut sections: Vec<_> = q_sections
            .iter()
            .filter(|(_, _, _, ChildOf(parent), _)| *parent == root)
            .collect();
        sections.sort_by_key(|(entity, ..)| entity.to_bits());
        if sections.is_empty() {
            continue;
        }

        let placed: Vec<_> = sections
            .iter()
            .map(
                |(_, transform, link_points, _, _)| PlacedSectionLinkPoints {
                    position: transform.translation,
                    rotation: transform.rotation,
                    link_points,
                },
            )
            .collect();

        let mut neighbors = vec![BTreeSet::new(); sections.len()];
        // A ship can lose a section on the frame it spawns, so a gap keeps the
        // mates that hold: the sever then parts the hull where the section was.
        let (mates, faults) =
            derive_link_point_topology(&placed).unwrap_or_else(|errors| (Vec::new(), errors));
        for mate in mates {
            let a = mate.a.section_index;
            let b = mate.b.section_index;
            neighbors[a].insert(b);
            neighbors[b].insert(a);
        }
        let sandbox = q_root.get(root).expect("affected ship root");
        if !sandbox && !faults.is_empty() {
            let section_order: Vec<_> = sections
                .iter()
                .map(|(entity, _, _, _, id)| {
                    id.map(|id| id.0.clone())
                        .unwrap_or_else(|| format!("{entity:?}"))
                })
                .collect();
            for fault in faults {
                if let LinkPointGraphError::Disconnected { components } = fault {
                    warn!(
                        "ship {root:?} spawned in {} parts: it lost a section on the same \
                         frame, or its design has a gap; section order {section_order:?}: \
                         {components:?}",
                        components.len()
                    );
                } else {
                    error!(
                        "ship {root:?} has an invalid link-point graph; section order \
                         {section_order:?}: {fault:?}"
                    );
                }
            }
        }

        for (section_index, (section, ..)) in sections.iter().enumerate() {
            let connected = neighbors[section_index]
                .iter()
                .map(|neighbor| sections[*neighbor].0)
                .collect();
            // `try_insert`: the section list was read this frame, and a
            // section destroyed in the same frame (a hit landing as a rebuilt
            // section joins the ship) can be despawned by a command applied
            // before this one. A despawned section needs no `ConnectedTo`;
            // a plain insert there is a command error that ends the app.
            commands.entity(*section).try_insert(ConnectedTo(connected));
        }
    }
}

#[derive(Resource, Default)]
struct PendingNovaHullDamage(BTreeSet<Entity>);

fn note_nova_hull_damage(
    hit: On<HealthApplyDamage>,
    nova: Option<Res<GameNovaWorld>>,
    roots: Query<(), (With<SpaceshipRootMarker>, Without<StationMarker>)>,
    mut pending: ResMut<PendingNovaHullDamage>,
) {
    if nova.is_some() && hit.amount > 0.0 && roots.contains(hit.entity) {
        pending.0.insert(hit.entity);
    }
}

#[derive(Component)]
struct AggregateHullHp(f32);

/// Keep each ship's aggregate health equal to the sum of its living section children over a
/// PINNED maximum, so the health HUD tracks real damage, and destroy a ship that has fallen
/// below its [`StructuralCollapseThreshold`].
///
/// Scoped to spaceship roots ([`SpaceshipRootMarker`]) on purpose: other [`IntegrityRoot`]s,
/// such as a lone asteroid, hold their [`Health`] on the collider body itself and have no
/// [`SectionMarker`] children to sum. Running this on them would just staple a meaningless
/// `Health { current: 0, max: 0 }` onto the root every frame. "Sum a ship's sections" only
/// makes sense for ships, so only ships are matched.
///
/// Sections are direct children of the ship root (which carries [`IntegrityRoot`]). This
/// recomputes the root's `current` every frame as the sum of its living sections. `max` is a
/// RUNNING MAXIMUM instead, because a destroyed section despawns and takes its share of the
/// sum with it: a live denominator makes the HP bar FILL UP as a ship is shot apart (150/1100
/// becomes 100/100 when a 1000-hp section dies) and makes any fraction of it rebound, so a
/// percentage threshold could never trip. A running maximum is also why this is not a
/// set-once pin: a ship's sections can land across several frames, and a first reading would
/// pin a half-assembled hull; taking the maximum every frame instead cannot rebound, and still
/// grows if a ship is ever repaired or extended.
///
/// Damage on a section also bubbles up to the root (`HealthApplyDamage` auto-propagates
/// through `ChildOf`) and the health layer clamps the bubbled amount to what actually landed,
/// `min(amount, section.current)` rather than the raw hit. That is why overkill on one section
/// cannot kill a ship (a 1000-damage hit on a 100 hp section costs the root 100, not 1000).
/// The recompute overwrites whatever that bubble left on the root, so the collapse rule below
/// - not the bubble - is what actually kills ships.
///
/// Roots carry no `ConnectedTo` and are never leaves, so root destruction is a separate
/// integrity-core hop; the meshless root is then despawned and the ship dies (its
/// `PlayerSpaceshipMarker` is removed, reverting the camera and clearing the HUDs).
fn aggregate_ship_health(
    mut commands: Commands,
    q_root: Query<
        (
            Entity,
            Option<&Health>,
            Option<&Children>,
            Has<HealthZeroMarker>,
            Has<StructuralCollapseMarker>,
            Option<&StructuralCollapseThreshold>,
            Option<&EntityId>,
            Option<&AggregateHullHp>,
            Has<StationMarker>,
        ),
        (With<IntegrityRoot>, With<SpaceshipRootMarker>),
    >,
    q_section_health: Query<&Health, (With<SectionMarker>, Without<IntegrityRoot>)>,
    nova: Option<Res<GameNovaWorld>>,
    pending: Option<ResMut<PendingNovaHullDamage>>,
) {
    let damaged = pending.map(|mut pending| std::mem::take(&mut pending.0));
    for (
        root,
        root_health,
        children,
        already_zero,
        already_collapsing,
        threshold,
        id,
        previous,
        station,
    ) in &q_root
    {
        let mut current = 0.0;
        let mut living_max = 0.0;
        let mut standing = 0usize;
        if let Some(children) = children {
            for child in children.iter() {
                if let Ok(health) = q_section_health.get(child) {
                    current += health.current;
                    living_max += health.max;
                    standing += 1;
                }
            }
        }

        let pinned_max = root_health.map_or(0.0, |health| health.max);
        let max = pinned_max.max(living_max);

        // Structural collapse. Below its threshold of the hull it was built
        // with, a ship is wreckage - but the ROOT is not what dies of it.
        // Collapse hands the ship to `cascade_structural_collapse`, which
        // disables what is still standing so the ordinary disable -> destroy
        // chain peels it apart section by section; every one of them bursts
        // its debris on the way out instead of being despawned silently with
        // the root. Sections leaving the sum is what then walks `current` down
        // to zero, and zero is where the root dies - one frame at a time, but
        // still through exactly one destruction path.
        //
        // With nothing structural left the root is marked directly, which is
        // both the last hop of a collapse and the old structural-death backstop
        // (the 0-HP ghost) in its own right: `HealthZeroMarker` otherwise only
        // ever comes from the damage path (nova's `on_damage`), so a ship that
        // loses its last section WITHOUT a final bubble reaching the root (a
        // direct destroy, a detach, any future scripted removal) would sit here
        // forever as an unmarked 0-HP hull. The recompute is the one place that
        // always sees how much structure is left, so it owns the rule.
        //
        // The `pinned_max > 0` guard means "this root has HAD sections", and it
        // reads the PREVIOUS frame's write on purpose - a mid-spawn root whose
        // sections have not landed yet is not executed at birth.
        let damage_pulse = !station
            && !already_zero
            && !already_collapsing
            && max > 0.0
            && damaged
                .as_ref()
                .is_some_and(|damaged| damaged.contains(&root))
            && previous.is_some_and(|hp| current < hp.0);
        if let Some(id) = id.filter(|_| damage_pulse) {
            commands.fire::<OnHullDamageEvent>(OnHullDamageEventInfo {
                id: id.0.clone(),
                type_name: SPACESHIP_TYPE_NAME.to_owned(),
                hp_fraction: current / max,
            });
        }
        if nova.is_some() && previous.is_none_or(|hp| hp.0 != current) {
            commands.entity(root).try_insert(AggregateHullHp(current));
        }
        let fraction = threshold.copied().unwrap_or_default().0;
        if pinned_max > 0.0 && current <= max * fraction {
            if standing == 0 {
                if !already_zero {
                    debug!(
                        "aggregate_ship_health: root {root:?} has no structure left \
                         ({current} of {max}, threshold {fraction}); marking it destroyed"
                    );
                    commands.entity(root).try_insert(HealthZeroMarker);
                }
            } else if !already_collapsing {
                debug!(
                    "aggregate_ship_health: root {root:?} collapsed structurally \
                     ({current} of {max}, threshold {fraction}); peeling {standing} sections"
                );
                commands
                    .entity(root)
                    .try_insert(StructuralCollapseMarker::default());
            }
        }

        let changed = match root_health {
            Some(health) => health.current != current || health.max != max,
            None => true,
        };
        if changed {
            // `try_insert`: a root can be despawned the same frame this runs (e.g. a
            // short-lived torpedo warhead, which is itself an IntegrityRoot), and a plain
            // insert on a despawned entity panics at command-apply time.
            commands.entity(root).try_insert(Health { current, max });
        }
    }
}

/// Peel a collapsing ship apart from its extremities inward.
///
/// Every section still standing is disabled, and the generic core's existing
/// chain does the rest: a disabled LEAF is destroyed (which bursts its debris),
/// the prune turns its neighbours into leaves, and they follow on the next
/// frames. The ship comes apart over several frames instead of vanishing, and
/// each section dies through [`IntegrityDestroyMarker`] rather than being
/// despawned silently along with its root.
///
/// THE NO-PROGRESS OVERRIDE, which is not optional. Disabling a section does
/// not zero its health - only DESTRUCTION takes a section out of the root's
/// sum - so a shape with no leaves never drains. Four hulls mated in a ring
/// each keep two neighbours, none ever becomes a leaf, nothing is destroyed,
/// `current` never falls and the root never dies: an immortal disabled hulk,
/// the 0-HP ghost in a new costume. So the leaf rule is treated as what it is,
/// a preference for the ORDER a wreck comes apart in and not a correctness
/// requirement. A tick that disables nothing new AND does not see the standing
/// count fall is a stall, and the most leaf-like survivor is then destroyed
/// whatever its neighbours. Breaking one node out of a ring leaves a chain, so
/// the ordinary cascade takes over again and the peel is kept everywhere it is
/// possible. Do not simplify this into "destroy the leaves".
///
/// Progress is measured as the standing count FALLING rather than against a
/// frame budget, because the cascade's own gaps are irregular (a prune lands
/// one frame, the leaf derivation reads it the next) while a count that fell is
/// direct evidence that a section died. Sections already carrying
/// [`IntegrityDestroyMarker`] are left out of the count, so a destruction whose
/// despawn has not landed yet still reads as progress.
fn cascade_structural_collapse(
    mut commands: Commands,
    mut q_collapsing: Query<(&Children, &mut StructuralCollapseMarker)>,
    q_standing: Query<
        (Entity, Option<&ConnectedTo>, Has<IntegrityDisabledMarker>),
        (With<SectionMarker>, Without<IntegrityDestroyMarker>),
    >,
) {
    for (children, mut collapse) in &mut q_collapsing {
        let mut standing: Vec<_> = children
            .iter()
            .filter_map(|child| q_standing.get(child).ok())
            .collect();
        if standing.is_empty() {
            // Nothing left to peel; `aggregate_ship_health` takes the root.
            continue;
        }

        // The collapse test stays true for every frame of the cascade, so only
        // sections that are not disabled yet are touched.
        let mut disabled_any = false;
        for &(section, _, disabled) in &standing {
            if !disabled {
                commands.entity(section).try_insert(IntegrityDisabledMarker);
                disabled_any = true;
            }
        }

        let stalled = !disabled_any
            && collapse
                .standing
                .is_some_and(|previous| standing.len() >= previous);
        if collapse.standing != Some(standing.len()) {
            collapse.standing = Some(standing.len());
        }
        if !stalled {
            continue;
        }

        // Fewest neighbours first, so the forced kill still starts at the
        // closest thing this shape has to an extremity. Entity order only
        // breaks ties, and only so the peel is reproducible.
        standing.sort_by_key(|(section, connected, _)| {
            (
                connected.map_or(0, |connected| connected.len()),
                section.to_bits(),
            )
        });
        let (section, ..) = standing[0];
        trace!("cascade_structural_collapse: no leaf to peel, forcing {section:?} apart");
        commands.entity(section).try_insert(IntegrityDestroyMarker);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An aggregate-only app: the recompute and the cascade with no
    /// destruction chain behind them, so markers land and stay put instead of
    /// despawning anything. The end-to-end shape is in `ghost_ship_tests`.
    fn aggregate_app() -> App {
        let mut app = App::new();
        app.add_systems(
            Update,
            (aggregate_ship_health, cascade_structural_collapse).chain(),
        );
        app
    }

    /// A ship root carrying `threshold` (`None` = no component at all, so the
    /// engine default applies) with one section per `(current, max)` pair.
    fn spawn_ship(
        app: &mut App,
        threshold: Option<f32>,
        sections: &[(f32, f32)],
    ) -> (Entity, Vec<Entity>) {
        let children: Vec<_> = sections
            .iter()
            .map(|(current, max)| {
                app.world_mut()
                    .spawn((
                        SectionMarker,
                        Health {
                            current: *current,
                            max: *max,
                        },
                    ))
                    .id()
            })
            .collect();
        let mut root = app.world_mut().spawn((IntegrityRoot, SpaceshipRootMarker));
        if let Some(fraction) = threshold {
            root.insert(StructuralCollapseThreshold::new(fraction));
        }
        let root = root.id();
        app.world_mut().entity_mut(root).add_children(&children);
        (root, children)
    }

    /// The ship has begun to come apart (its sections are being peeled).
    fn collapsing(app: &App, root: Entity) -> bool {
        app.world().get::<StructuralCollapseMarker>(root).is_some()
    }

    /// The ROOT itself is marked for death - the last hop, once nothing
    /// structural is left.
    fn root_marked_dead(app: &App, root: Entity) -> bool {
        app.world().get::<HealthZeroMarker>(root).is_some()
    }

    fn disabled(app: &App, section: Entity) -> bool {
        app.world()
            .get::<IntegrityDisabledMarker>(section)
            .is_some()
    }

    fn destroying(app: &App, section: Entity) -> bool {
        app.world().get::<IntegrityDestroyMarker>(section).is_some()
    }

    fn root_health(app: &App, root: Entity) -> (f32, f32) {
        let health = app.world().get::<Health>(root).unwrap();
        (health.current, health.max)
    }

    /// The reported bug: a destroyed section took its `max` out of the
    /// DENOMINATOR as well as the numerator, so a ship at 150/1100 read
    /// 100/100 and the HP bar appeared to FILL UP as it was shot apart.
    #[test]
    fn destroying_a_section_does_not_refill_the_hp_bar() {
        let mut app = aggregate_app();
        let (root, sections) = spawn_ship(&mut app, None, &[(50.0, 1000.0), (100.0, 100.0)]);

        app.update();
        assert_eq!(root_health(&app, root), (150.0, 1100.0));

        app.world_mut().entity_mut(sections[0]).despawn();
        app.update();

        assert_eq!(
            root_health(&app, root),
            (100.0, 1100.0),
            "the denominator is the hull the ship was BUILT with; only the numerator falls"
        );
    }

    /// The maximum is a RUNNING one, not a set-once pin: a ship whose sections
    /// land across several frames must end up with its whole hull in the
    /// denominator, not the part that happened to land first.
    #[test]
    fn a_section_landing_a_frame_late_raises_the_pinned_maximum() {
        let mut app = aggregate_app();
        let (root, _) = spawn_ship(&mut app, None, &[(100.0, 100.0)]);
        app.update();
        assert_eq!(root_health(&app, root), (100.0, 100.0));

        let late = app
            .world_mut()
            .spawn((SectionMarker, Health::new(1000.0)))
            .id();
        app.world_mut().entity_mut(root).add_children(&[late]);
        app.update();

        assert_eq!(root_health(&app, root), (1100.0, 1100.0));
    }

    /// Structural collapse: 100 hp of a pinned 1000 is under the authored
    /// quarter, so the ship starts coming apart - the surviving section is
    /// disabled and handed to the ordinary disable -> destroy chain. The ROOT
    /// outlives it and dies only once nothing structural is left.
    #[test]
    fn a_ship_below_its_collapse_threshold_starts_coming_apart() {
        let mut app = aggregate_app();
        let (root, sections) = spawn_ship(&mut app, Some(0.25), &[(100.0, 100.0), (900.0, 900.0)]);
        app.update();
        assert!(!collapsing(&app, root), "a fresh ship is not a wreck");

        app.world_mut().entity_mut(sections[1]).despawn();
        app.update();

        assert!(collapsing(&app, root));
        assert!(
            disabled(&app, sections[0]),
            "the survivor is disabled, not despawned with the root"
        );
        assert!(
            !root_marked_dead(&app, root),
            "the root waits for its sections to go first"
        );
        assert_eq!(root_health(&app, root), (100.0, 1000.0));
    }

    /// ...and a ship still carrying 30 percent of its hull keeps fighting.
    #[test]
    fn a_ship_just_above_its_collapse_threshold_survives() {
        let mut app = aggregate_app();
        let (root, sections) = spawn_ship(&mut app, Some(0.25), &[(300.0, 300.0), (700.0, 700.0)]);
        app.update();

        app.world_mut().entity_mut(sections[1]).despawn();
        app.update();

        assert!(!collapsing(&app, root), "300 of 1000 is above a quarter");
        assert!(!disabled(&app, sections[0]));
    }

    /// A root with no threshold component collapses at the engine default of
    /// ten percent, so a ship spawned outside the scenario layer is not
    /// immortal: 80 hp of a pinned 1000 is under it.
    #[test]
    fn a_ship_with_no_authored_threshold_collapses_below_ten_percent() {
        let mut app = aggregate_app();
        let (root, sections) = spawn_ship(&mut app, None, &[(80.0, 80.0), (920.0, 920.0)]);
        app.update();

        app.world_mut().entity_mut(sections[1]).despawn();
        app.update();

        assert_eq!(DEFAULT_STRUCTURAL_COLLAPSE_THRESHOLD, 0.10);
        assert!(collapsing(&app, root), "80 of 1000 is under ten percent");
    }

    /// ...and with no threshold component, 120 hp of a pinned 1000 keeps
    /// fighting.
    #[test]
    fn a_ship_with_no_authored_threshold_survives_above_ten_percent() {
        let mut app = aggregate_app();
        let (root, sections) = spawn_ship(&mut app, None, &[(120.0, 120.0), (880.0, 880.0)]);
        app.update();

        app.world_mut().entity_mut(sections[1]).despawn();
        app.update();

        assert!(!collapsing(&app, root), "120 of 1000 is above ten percent");
        assert!(!disabled(&app, sections[0]));
    }

    /// Threshold 0 is the old structural-death backstop, unchanged: a ship
    /// whose last section is REMOVED without a damage bubble (a direct destroy,
    /// a detach, a scripted removal) dies instead of lingering as an unmarked
    /// 0-HP hull.
    #[test]
    fn a_ship_that_loses_its_last_section_dies_even_at_a_zero_threshold() {
        let mut app = aggregate_app();
        let (root, sections) = spawn_ship(&mut app, Some(0.0), &[(40.0, 40.0)]);
        app.update();
        assert!(!root_marked_dead(&app, root));

        app.world_mut().entity_mut(sections[0]).despawn();
        app.update();

        assert!(root_marked_dead(&app, root));
    }

    /// The collapse test is true on every frame of the cascade, so a section
    /// that is already disabled must not be marked again - and the root must
    /// not be re-marked either.
    #[test]
    fn a_collapsing_ship_is_not_re_marked_every_frame() {
        let mut app = aggregate_app();
        let (root, sections) = spawn_ship(&mut app, Some(0.25), &[(100.0, 100.0), (900.0, 900.0)]);
        app.update();
        app.world_mut().entity_mut(sections[1]).despawn();
        app.update();
        assert!(collapsing(&app, root));

        // A detector for genuinely new inserts: `On<Add<T>>` fires only for a
        // component that was not there, so any count above zero from here is a
        // re-mark.
        #[derive(Resource, Default)]
        struct Remarks(usize);
        app.init_resource::<Remarks>();
        app.add_observer(
            |_: On<Add<IntegrityDisabledMarker>>, mut remarks: ResMut<Remarks>| remarks.0 += 1,
        );
        app.add_observer(
            |_: On<Add<StructuralCollapseMarker>>, mut remarks: ResMut<Remarks>| remarks.0 += 1,
        );

        for _ in 0..5 {
            app.update();
        }

        assert_eq!(app.world().resource::<Remarks>().0, 0);
    }

    /// THE HAZARD. A remnant with no leaves (a ring, or - as here - sections
    /// whose graph never made any of them a leaf) would disable itself and
    /// stop: disabling costs no health, so `current` never falls and the root
    /// never dies. The no-progress override destroys anyway.
    #[test]
    fn a_collapse_with_no_leaf_to_peel_forces_a_section_apart() {
        let mut app = aggregate_app();
        let (root, sections) = spawn_ship(
            &mut app,
            Some(0.25),
            &[(100.0, 100.0), (100.0, 100.0), (800.0, 800.0)],
        );
        // A triangle: every section keeps two neighbours, so nothing in it is
        // ever a leaf and the ordinary chain has nothing to start on.
        for (section, neighbors) in [
            (sections[0], [sections[1], sections[2]]),
            (sections[1], [sections[0], sections[2]]),
            (sections[2], [sections[0], sections[1]]),
        ] {
            app.world_mut()
                .entity_mut(section)
                .insert(ConnectedTo(neighbors.to_vec()));
        }
        app.update();

        // Under the threshold without losing a section: 200 of a pinned 1000,
        // all three still standing and still mated to each other.
        app.world_mut()
            .entity_mut(sections[2])
            .insert(Health::new(0.0));
        app.update();
        assert!(collapsing(&app, root));
        assert!(
            sections.iter().all(|section| !destroying(&app, *section)),
            "the first tick only disables - the leaf rule gets its chance"
        );

        app.update();
        assert_eq!(
            sections
                .iter()
                .filter(|section| destroying(&app, **section))
                .count(),
            1,
            "a stalled cascade forces ONE section apart, not the whole ring"
        );

        // ...and it keeps going until the ring is gone.
        for _ in 0..6 {
            app.update();
        }
        assert!(
            sections.iter().all(|section| destroying(&app, *section)),
            "the override drains a leafless shape completely"
        );
    }

    /// The birth guard: a root whose sections have not landed yet has no
    /// pinned maximum, so an empty hull is not executed for being empty.
    #[test]
    fn a_mid_spawn_root_with_no_sections_is_not_collapsed_at_birth() {
        let mut app = aggregate_app();
        let root = app
            .world_mut()
            .spawn((IntegrityRoot, SpaceshipRootMarker))
            .id();

        app.update();
        app.update();
        assert!(
            !collapsing(&app, root) && !root_marked_dead(&app, root),
            "an unbuilt ship is not a wreck"
        );

        let section = app
            .world_mut()
            .spawn((SectionMarker, Health::new(100.0)))
            .id();
        app.world_mut().entity_mut(root).add_children(&[section]);
        app.update();

        assert!(
            !collapsing(&app, root) && !root_marked_dead(&app, root),
            "its sections landed late, not never"
        );
        assert_eq!(root_health(&app, root), (100.0, 100.0));
    }

    #[test]
    fn ship_health_is_the_sum_of_its_sections() {
        let mut app = App::new();
        app.add_systems(Update, aggregate_ship_health);

        let s1 = app
            .world_mut()
            .spawn((
                SectionMarker,
                Health {
                    current: 50.0,
                    max: 100.0,
                },
            ))
            .id();
        let s2 = app
            .world_mut()
            .spawn((
                SectionMarker,
                Health {
                    current: 30.0,
                    max: 100.0,
                },
            ))
            .id();
        let root = app
            .world_mut()
            .spawn((IntegrityRoot, SpaceshipRootMarker))
            .id();
        app.world_mut().entity_mut(root).add_children(&[s1, s2]);

        app.update();

        let health = app.world().get::<Health>(root).unwrap();
        assert_eq!(health.current, 80.0);
        assert_eq!(health.max, 200.0);
    }

    #[test]
    fn ship_health_reaches_zero_when_its_sections_are_gone() {
        let mut app = App::new();
        app.add_systems(Update, aggregate_ship_health);

        let section = app
            .world_mut()
            .spawn((
                SectionMarker,
                Health {
                    current: 40.0,
                    max: 40.0,
                },
            ))
            .id();
        let root = app
            .world_mut()
            .spawn((IntegrityRoot, SpaceshipRootMarker))
            .id();
        app.world_mut().entity_mut(root).add_children(&[section]);

        app.update();
        assert_eq!(app.world().get::<Health>(root).unwrap().current, 40.0);

        // The section is destroyed and despawned; the ship's health drops to zero.
        app.world_mut().entity_mut(section).despawn();
        app.update();
        assert_eq!(app.world().get::<Health>(root).unwrap().current, 0.0);
    }

    #[test]
    fn a_disabled_non_leaf_section_is_deactivated() {
        let mut app = App::new();
        app.add_observer(on_section_disable);

        let section = app.world_mut().spawn(SectionMarker).id();
        app.world_mut()
            .entity_mut(section)
            .insert(IntegrityDisabledMarker);
        app.update();

        assert!(app.world().get::<SectionInactiveMarker>(section).is_some());
    }

    #[test]
    fn a_depleted_non_leaf_section_is_destroyed() {
        let mut app = App::new();
        app.add_observer(on_section_disable);

        let section = app
            .world_mut()
            .spawn((SectionMarker, HealthZeroMarker))
            .id();
        app.world_mut()
            .entity_mut(section)
            .insert(IntegrityDisabledMarker);
        app.update();

        assert!(
            app.world().get::<IntegrityDestroyMarker>(section).is_some(),
            "graph degree cannot keep a depleted ship section alive"
        );
        assert!(app.world().get::<SectionInactiveMarker>(section).is_none());
    }

    #[test]
    fn the_ship_adapter_leaves_a_depleted_leaf_to_the_generic_core() {
        let mut app = App::new();
        app.add_observer(on_section_disable);

        let section = app
            .world_mut()
            .spawn((SectionMarker, IntegrityLeafMarker, HealthZeroMarker))
            .id();
        app.world_mut()
            .entity_mut(section)
            .insert(IntegrityDisabledMarker);
        app.update();

        assert!(app.world().get::<SectionInactiveMarker>(section).is_none());
        assert!(
            app.world().get::<IntegrityDestroyMarker>(section).is_none(),
            "only the generic leaf observer may queue destruction"
        );
    }
}

/// Physics-level tests for link-point graph publication at Avian's real `ColliderOf` seam.
#[cfg(test)]
mod physics_tests {
    use bevy::ecs::system::RunSystemOnce;
    use bevy_rand::prelude::*;
    use nova_gameplay::{
        test_log::CapturedLog,
        test_support::{settle, unfinished_integrity_physics_app},
    };

    use super::*;
    use crate::{
        physics::prelude::{PDControllerPlugin, PDControllerTarget},
        prelude::{
            freeze_detached_piece, thaw_detached_piece, BaseSectionConfig, HullSectionConfig,
            SectionFixture, SectionKind, ShellEdgeType, ShellShape, HALF,
        },
        sections::{
            controller_section::prelude::{
                controller_section, ControllerSectionConfig, ControllerSectionPlugin,
            },
            frozen_piece::stamp_detached_piece_source,
            section_animation::prelude::SectionAnimations,
            shell_skin::ShipSkinMarker,
        },
    };

    fn integrity_physics_app() -> App {
        let mut app = unfinished_integrity_physics_app();
        app.add_plugins(ShipIntegrityPlugin);
        app.finish();
        app
    }

    /// Spawn a ship section entity (as `base_section` does: `SectionMarker` + cuboid collider
    /// + health/density) at a grid position, parented to `root`.
    fn spawn_section_with_points(
        app: &mut App,
        root: Entity,
        at: Vec3,
        link_points: Vec<LinkPoint>,
    ) -> Entity {
        app.world_mut()
            .spawn((
                ChildOf(root),
                SectionMarker,
                Transform::from_translation(at),
                SectionLinkPoints(link_points),
                ConnectedTo::default(),
                Collider::cuboid(1.0, 1.0, 1.0),
                ColliderDensity(1.0),
                Health::new(100.0),
            ))
            .id()
    }

    fn spawn_section(app: &mut App, root: Entity, at: Vec3) -> Entity {
        spawn_section_with_points(app, root, at, unit_cube_link_points())
    }

    fn neighbors(app: &App, entity: Entity) -> Vec<Entity> {
        app.world().get::<ConnectedTo>(entity).unwrap().0.clone()
    }

    /// The same app with the helm stack behind it, for the one contract that
    /// spans both: a sever moves a controller section, and its PD target has to
    /// come with it.
    fn integrity_helm_app() -> App {
        let mut app = unfinished_integrity_physics_app();
        app.add_plugins(ShipIntegrityPlugin);
        app.add_plugins(PDControllerPlugin);
        app.add_plugins(ControllerSectionPlugin::default());
        app.finish();
        app
    }

    /// A hull that SPLITS is the only thing that moves a controller section
    /// between roots, and it is where the PD pass's dangling target came from:
    /// the target observer runs at spawn, so a severed helm went on aiming at
    /// the hull it left, and once that hull was despawned the PD pass logged an
    /// error every fixed tick for the rest of the scene.
    ///
    /// Two live helms against one: the pair keeps the ship (the ranking counts
    /// live controllers first), so the lone helm is the one that leaves.
    #[test]
    fn a_split_ship_re_points_the_helm_that_left() {
        let mut app = integrity_helm_app();
        let root = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Transform::default(),
                SpaceshipRootMarker,
            ))
            .id();
        let kept_helm = spawn_section(&mut app, root, Vec3::ZERO);
        let kept_pair = spawn_section(&mut app, root, Vec3::X);
        let bridge = spawn_section(&mut app, root, Vec3::X * 2.0);
        let severed_helm = spawn_section(&mut app, root, Vec3::X * 3.0);
        for helm in [kept_helm, kept_pair, severed_helm] {
            app.world_mut()
                .entity_mut(helm)
                .insert(controller_section(ControllerSectionConfig::default()));
        }
        settle(&mut app);

        assert_eq!(
            app.world()
                .get::<PDControllerTarget>(severed_helm)
                .map(|target| **target),
            Some(root),
            "the fixture must start with every helm on the ship it was built into"
        );

        app.world_mut().trigger(HealthApplyDamage {
            entity: bridge,
            source: None,
            amount: 100.0,
        });
        settle(&mut app);

        let wreck = app.world().get::<ChildOf>(severed_helm).unwrap().0;
        assert_ne!(
            wreck, root,
            "the lone helm must have left with the severed component"
        );
        assert_eq!(
            app.world()
                .get::<PDControllerTarget>(severed_helm)
                .map(|target| **target),
            Some(wreck),
            "a severed helm must target the wreck it came across with, not the hull it left"
        );
        assert_eq!(
            app.world()
                .get::<PDControllerTarget>(kept_helm)
                .map(|target| **target),
            Some(root),
            "the retained helms must be left alone"
        );
    }

    #[test]
    fn a_ship_builds_adjacency_from_link_point_mates() {
        // Explicit cube sockets reproduce the existing three-cell line graph.
        let mut app = integrity_physics_app();
        let root = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Transform::default(),
                SpaceshipRootMarker,
            ))
            .id();
        let left = spawn_section(&mut app, root, Vec3::new(0.0, 0.0, 0.0));
        let mid = spawn_section(&mut app, root, Vec3::new(1.0, 0.0, 0.0));
        let right = spawn_section(&mut app, root, Vec3::new(2.0, 0.0, 0.0));

        settle(&mut app);

        // The body is the integrity root.
        assert!(app.world().get::<IntegrityRoot>(root).is_some());

        // Middle neighbors both ends; ends neighbor only the middle.
        let mid_neighbors = neighbors(&app, mid);
        assert_eq!(mid_neighbors.len(), 2);
        assert!(mid_neighbors.contains(&left) && mid_neighbors.contains(&right));
        assert_eq!(neighbors(&app, left), vec![mid]);
        assert_eq!(neighbors(&app, right), vec![mid]);
    }

    #[test]
    fn a_capital_scale_redundant_ring_stays_one_body_after_a_cut() {
        const SECTION_COUNT: usize = 128;
        let mut app = unfinished_integrity_physics_app();
        app.add_plugins(ShipIntegrityPlugin);
        app.init_asset::<StandardMaterial>();
        app.add_plugins(EntropyPlugin::<WyRand>::default());
        app.finish();
        let root = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Transform::default(),
                SpaceshipRootMarker,
            ))
            .id();
        let sections: Vec<_> = (0..SECTION_COUNT)
            .map(|index| {
                let angle = index as f32 * std::f32::consts::TAU / SECTION_COUNT as f32;
                spawn_section(
                    &mut app,
                    root,
                    Vec3::new(angle.cos(), angle.sin(), 0.0) * 25.0,
                )
            })
            .collect();
        settle(&mut app);
        for (index, section) in sections.iter().copied().enumerate() {
            app.world_mut().entity_mut(section).insert(ConnectedTo(vec![
                sections[(index + SECTION_COUNT - 1) % SECTION_COUNT],
                sections[(index + 1) % SECTION_COUNT],
            ]));
        }

        app.world_mut().trigger(HealthApplyDamage {
            entity: sections[0],
            source: None,
            amount: 100.0,
        });
        for _ in 0..3 {
            app.update();
        }

        assert!(!app.world().entities().contains(sections[0]));
        assert_eq!(
            app.world_mut()
                .query_filtered::<Entity, With<ShipWreckFragmentMarker>>()
                .iter(app.world())
                .count(),
            0,
            "a redundant cut must not invent a wreck body"
        );
        for section in sections.into_iter().skip(1) {
            assert_eq!(app.world().get::<ColliderOf>(section).unwrap().body, root);
        }
    }

    /// A section of a two-section ship, with a plate on it that has a collider
    /// and health of its own, destroyed and flown until its piece is solid.
    /// Returns the app and the piece.
    fn a_loose_plated_piece() -> (App, Entity) {
        let mut app = unfinished_integrity_physics_app();
        app.add_plugins(ShipIntegrityPlugin);
        app.add_plugins(EntropyPlugin::<WyRand>::default());
        app.add_observer(stamp_detached_piece_source);
        app.finish();
        let root = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Transform::default(),
                SpaceshipRootMarker,
            ))
            .id();
        spawn_section(&mut app, root, Vec3::ZERO);
        let section = spawn_section(&mut app, root, Vec3::X);
        app.world_mut().entity_mut(section).insert((
            ExplodableEntity,
            SectionCollider::Cuboid { size: Vec3::ONE },
        ));
        let plate = ShellShape::new(HALF, [HALF; 4], [ShellEdgeType::Plain; 4], [HALF; 4])
            .expect("a flat half-cell plate is legal");
        app.world_mut().spawn((
            ChildOf(section),
            SectionFixture,
            ShipSkinMarker(plate),
            Transform::from_translation(Vec3::Y * 0.5),
            Visibility::default(),
            Collider::cuboid(1.0, 0.1, 1.0),
            ColliderDensity(5.0),
            Health::new(10.0),
        ));
        settle(&mut app);
        app.world_mut().trigger(HealthApplyDamage {
            entity: section,
            source: None,
            amount: 100.0,
        });
        app.update();
        let piece = app
            .world_mut()
            .query_filtered::<Entity, With<DetachedPieceMarker>>()
            .single(app.world())
            .expect("the destroyed section leaves one piece");
        for _ in 0..600 {
            if app.world().get::<Collider>(piece).is_some() {
                break;
            }
            app.update();
        }
        assert!(
            app.world().get::<Collider>(piece).is_some(),
            "the piece never became solid"
        );
        settle(&mut app);
        (app, piece)
    }

    /// The plates under `piece`.
    fn plates(app: &App, piece: Entity) -> usize {
        let mut stack = vec![piece];
        let mut plates = 0;
        while let Some(node) = stack.pop() {
            plates += usize::from(app.world().get::<ShipSkinMarker>(node).is_some());
            if let Some(children) = app.world().get::<Children>(node) {
                stack.extend(children.iter());
            }
        }
        plates
    }

    #[test]
    fn a_detached_piece_weighs_only_its_own_collider() {
        let (app, piece) = a_loose_plated_piece();
        assert_eq!(plates(&app, piece), 1, "the plate left with its section");
        let mass = app.world().get::<ComputedMass>(piece).unwrap().value();
        assert!(
            (mass - 1.0).abs() < 1e-3,
            "a unit cube at density 1 weighs 1, not {mass}: its plate still counts"
        );
    }

    /// Twice, because a piece rebuilt without its plate markers looks right
    /// until the next save drops the plates.
    #[test]
    fn a_detached_piece_keeps_its_plates_mass_and_impacts_through_two_saves() {
        let (mut app, mut piece) = a_loose_plated_piece();
        app.world_mut().get_mut::<Health>(piece).unwrap().current = 7.0;
        for save in 1..=2 {
            let record = freeze_detached_piece(app.world(), piece).expect("a settled piece");
            app.world_mut().entity_mut(piece).despawn();
            piece = app
                .world_mut()
                .run_system_once(
                    move |mut commands: Commands, asset_server: Res<AssetServer>| {
                        thaw_detached_piece(&mut commands, &asset_server, None, &record)
                    },
                )
                .unwrap();
            settle(&mut app);
            let world = app.world();
            assert_eq!(plates(&app, piece), 1, "plates after load {save}");
            assert_eq!(world.get::<Health>(piece).unwrap().current, 7.0);
            assert!(
                world.get::<CollisionEventsEnabled>(piece).is_some(),
                "a loaded piece takes no impact damage after load {save}"
            );
            let mass = world.get::<ComputedMass>(piece).unwrap().value();
            assert!((mass - 1.0).abs() < 1e-3, "mass {mass} after load {save}");
        }
    }

    /// A station anchors a sever: the station keeps the velocity it had and
    /// the severed piece takes the whole separation, so a cut never puts a
    /// station on a new orbit.
    #[test]
    fn a_station_keeps_its_velocity_when_a_piece_is_severed_off_it() {
        let mut app = unfinished_integrity_physics_app();
        app.add_plugins(ShipIntegrityPlugin);
        app.init_asset::<StandardMaterial>();
        app.add_plugins(EntropyPlugin::<WyRand>::default());
        app.finish();

        let old_linear = Vec3::new(5.0, 0.0, 0.0);
        let root = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Transform::default(),
                SpaceshipRootMarker,
                StationMarker,
                LinearVelocity(old_linear),
                AngularVelocity(Vec3::ZERO),
            ))
            .id();
        let left = spawn_section(&mut app, root, Vec3::ZERO);
        app.world_mut()
            .entity_mut(left)
            .insert(ControllerSectionMarker);
        let bridge = spawn_section(&mut app, root, Vec3::X);
        spawn_section(&mut app, root, Vec3::X * 2.0);
        spawn_section(&mut app, root, Vec3::X * 3.0);
        settle(&mut app);

        app.world_mut().trigger(HealthApplyDamage {
            entity: bridge,
            source: None,
            amount: 100.0,
        });
        app.update();
        let debris: Vec<_> = app
            .world_mut()
            .query_filtered::<Entity, With<DetachedPieceMarker>>()
            .iter(app.world())
            .collect();
        for entity in debris {
            app.world_mut().entity_mut(entity).despawn();
        }
        app.update();

        let fragment = app
            .world_mut()
            .query_filtered::<Entity, With<ShipWreckFragmentMarker>>()
            .single(app.world())
            .expect("the cut makes one wreck");
        let station_velocity = **app.world().get::<LinearVelocity>(root).unwrap();
        let fragment_velocity = **app.world().get::<LinearVelocity>(fragment).unwrap();
        assert!(
            (station_velocity - old_linear).length() < 1e-3,
            "the station recoiled from the sever: {station_velocity:?}, was {old_linear:?}"
        );
        let floor = SEVER_MIN_SEPARATION_SPEED.to_engine();
        assert!(
            ((fragment_velocity - old_linear).length() - 2.0 * floor).abs() < 0.2,
            "the piece takes both floor kicks: {fragment_velocity:?}"
        );
    }

    /// Every root that reached [`StructuralCollapseMarker`], recorded at the
    /// insert: a collapse can peel and destroy a small hull inside one
    /// `settle`, leaving no root to inspect afterwards.
    #[derive(Resource, Default)]
    struct CollapsedRoots(Vec<Entity>);

    /// A line hull severed at its bridge: a helm and `kept` more sections on
    /// one side, `severed` sections on the other, 100 hp each, and a 0.5
    /// collapse threshold - the share every station design authors. The helm
    /// side stays on the root (the ranking counts live controllers first).
    /// `markers` go on the root: none for a ship, the station marker for a
    /// station. Returns the app after the cut, the root, one kept non-helm
    /// section and one severed section.
    fn sever_line_hull(
        markers: impl Bundle,
        kept: usize,
        severed: usize,
    ) -> (App, Entity, Entity, Entity) {
        let mut app = unfinished_integrity_physics_app();
        app.add_plugins(ShipIntegrityPlugin);
        app.init_asset::<StandardMaterial>();
        app.add_plugins(EntropyPlugin::<WyRand>::default());
        app.init_resource::<CollapsedRoots>();
        app.add_observer(
            |add: On<Add<StructuralCollapseMarker>>, mut collapsed: ResMut<CollapsedRoots>| {
                collapsed.0.push(add.entity);
            },
        );
        app.finish();

        let root = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Transform::default(),
                SpaceshipRootMarker,
                StructuralCollapseThreshold::new(0.5),
                LinearVelocity(Vec3::ZERO),
                AngularVelocity(Vec3::ZERO),
            ))
            .id();
        app.world_mut().entity_mut(root).insert(markers);
        let helm = spawn_section(&mut app, root, Vec3::ZERO);
        app.world_mut()
            .entity_mut(helm)
            .insert(ControllerSectionMarker);
        let kept_sections: Vec<_> = (1..=kept)
            .map(|i| spawn_section(&mut app, root, Vec3::X * i as f32))
            .collect();
        let bridge = spawn_section(&mut app, root, Vec3::X * (kept + 1) as f32);
        let severed_sections: Vec<_> = (0..severed)
            .map(|i| spawn_section(&mut app, root, Vec3::X * (kept + 2 + i) as f32))
            .collect();
        settle(&mut app);

        app.world_mut().trigger(HealthApplyDamage {
            entity: bridge,
            source: None,
            amount: 100.0,
        });
        settle(&mut app);

        let wreck = app
            .world()
            .get::<ChildOf>(severed_sections[0])
            .map(|parent| parent.0);
        assert!(
            wreck.is_some_and(|wreck| wreck != root
                && app.world().get::<ShipWreckFragmentMarker>(wreck).is_some()),
            "the far side leaves as a wreck"
        );
        (app, root, kept_sections[0], severed_sections[0])
    }

    /// A hull whose kept half still holds more than its threshold keeps
    /// fighting after a sever: a hit on the kept half and a hit on the wreck
    /// each spend health, and nothing collapses.
    fn a_hull_severed_above_its_threshold_takes_damage_on_both_halves(markers: impl Bundle) {
        // Six sections: the bridge and one more leave, 400 of 600 stays.
        let (mut app, root, kept, severed) = sever_line_hull(markers, 3, 1);
        assert_eq!(
            app.world().get::<ChildOf>(kept).map(|parent| parent.0),
            Some(root)
        );
        assert!(
            app.world().get::<StructuralCollapseMarker>(root).is_none(),
            "400 of 600 is above half; the kept hull must not collapse"
        );

        let current = |world: &World| {
            [kept, severed].map(|target| world.get::<Health>(target).unwrap().current)
        };
        let before = current(app.world());
        let damage = 10.0;
        for target in [kept, severed] {
            app.world_mut().trigger(HealthApplyDamage {
                entity: target,
                source: None,
                amount: damage,
            });
        }
        app.world_mut().flush();

        assert_eq!(
            current(app.world()),
            before.map(|integrity| integrity - damage),
            "each half must take the full hit"
        );
    }

    /// A hull whose kept half falls to its threshold or under it in a sever
    /// collapses: the sections it kept are peeled and the root is destroyed.
    fn a_hull_severed_below_its_threshold_collapses_and_is_destroyed(markers: impl Bundle) {
        // Six sections: the bridge and three more leave, 200 of 600 stays.
        let (mut app, root, kept, _) = sever_line_hull(markers, 1, 3);
        for _ in 0..30 {
            if !app.world().entities().contains(root) {
                break;
            }
            app.update();
        }
        assert!(
            app.world().resource::<CollapsedRoots>().0.contains(&root),
            "200 of 600 is under half; the kept hull must collapse"
        );
        assert!(
            !app.world().entities().contains(kept),
            "the collapse peels the sections the hull kept"
        );
        assert!(
            !app.world().entities().contains(root),
            "the collapsed hull's root is destroyed"
        );
    }

    #[test]
    fn a_ship_severed_above_its_threshold_takes_damage_on_both_halves() {
        a_hull_severed_above_its_threshold_takes_damage_on_both_halves(());
    }

    /// The owner's report: a severed station stopped taking damage, because
    /// it floored hits at half the hull it was built with. A station follows
    /// the ship rule now.
    #[test]
    fn a_station_severed_above_its_threshold_takes_damage_on_both_halves() {
        a_hull_severed_above_its_threshold_takes_damage_on_both_halves(StationMarker);
    }

    #[test]
    fn a_ship_severed_below_its_threshold_collapses_and_is_destroyed() {
        a_hull_severed_below_its_threshold_collapses_and_is_destroyed(());
    }

    #[test]
    fn a_station_severed_below_its_threshold_collapses_and_is_destroyed() {
        a_hull_severed_below_its_threshold_collapses_and_is_destroyed(StationMarker);
    }

    /// A dead station is still shot apart: neither the dead marker nor the
    /// neutralized one keeps it from collapsing.
    #[test]
    fn a_dead_station_severed_below_its_threshold_collapses_and_is_destroyed() {
        a_hull_severed_below_its_threshold_collapses_and_is_destroyed((
            StationMarker,
            DerelictShipMarker,
            NeutralizedMarker,
        ));
    }

    #[test]
    fn destroying_an_interior_bridge_severs_a_physical_wreck() {
        let mut app = unfinished_integrity_physics_app();
        app.add_plugins(ShipIntegrityPlugin);
        app.init_asset::<StandardMaterial>();
        app.add_plugins(EntropyPlugin::<WyRand>::default());
        app.finish();

        let old_linear = Vec3::new(5.0, 0.0, 0.0);
        let old_angular = Vec3::new(0.0, 0.0, 2.0);
        let root = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Transform::default(),
                SpaceshipRootMarker,
                LinearVelocity(old_linear),
                AngularVelocity(old_angular),
            ))
            .id();
        let left = spawn_section(&mut app, root, Vec3::ZERO);
        app.world_mut()
            .entity_mut(left)
            .insert(ControllerSectionMarker);
        let bridge = spawn_section(&mut app, root, Vec3::X);
        let right = spawn_section(&mut app, root, Vec3::X * 2.0);
        let second_bridge = spawn_section(&mut app, root, Vec3::X * 3.0);
        let rear = spawn_section(&mut app, root, Vec3::X * 4.0);
        settle(&mut app);
        let old_com = app.world().get::<Position>(root).unwrap().0
            + app.world().get::<Rotation>(root).unwrap().0
                * app.world().get::<ComputedCenterOfMass>(root).unwrap().0;

        app.world_mut().trigger(HealthApplyDamage {
            entity: bridge,
            source: None,
            amount: 100.0,
        });
        app.update();
        // A dead section detaches as a physical body of its own. Remove that
        // separate wreckage before the next fixed pass so this test isolates
        // the sever motion contract itself.
        let debris: Vec<_> = app
            .world_mut()
            .query_filtered::<Entity, With<DetachedPieceMarker>>()
            .iter(app.world())
            .collect();
        for entity in debris {
            app.world_mut().entity_mut(entity).despawn();
        }
        app.update();

        assert!(
            !app.world().entities().contains(bridge),
            "the depleted non-leaf bridge must disappear"
        );
        let fragments: Vec<_> = app
            .world_mut()
            .query_filtered::<Entity, With<ShipWreckFragmentMarker>>()
            .iter(app.world())
            .collect();
        assert_eq!(fragments.len(), 1, "one detached component makes one wreck");
        let fragment = fragments[0];
        assert_eq!(
            app.world().get::<ColliderOf>(left).unwrap().body,
            root,
            "the controller component keeps ship identity"
        );
        assert_eq!(
            app.world().get::<ColliderOf>(right).unwrap().body,
            fragment,
            "Avian must assign the detached collider to its new body"
        );
        assert!(
            app.world().get::<SectionInactiveMarker>(right).is_some(),
            "a wreck section is inert"
        );
        assert!(
            app.world()
                .get::<Health>(right)
                .is_some_and(|health| health.current > 0.0),
            "an inert wreck section remains healthy and damageable"
        );

        let left_velocity = **app.world().get::<LinearVelocity>(root).unwrap();
        let right_velocity = **app.world().get::<LinearVelocity>(fragment).unwrap();
        let left_com = app.world().get::<Position>(root).unwrap().0
            + app.world().get::<Rotation>(root).unwrap().0
                * app.world().get::<ComputedCenterOfMass>(root).unwrap().0;
        let right_com = app.world().get::<Position>(fragment).unwrap().0
            + app.world().get::<Rotation>(fragment).unwrap().0
                * app.world().get::<ComputedCenterOfMass>(fragment).unwrap().0;
        let expected_relative_rotation = old_angular.cross(right_com - left_com);
        let fracture_relative = right_velocity - left_velocity - expected_relative_rotation;
        // Both halves of this rig are a section or three of unit cube, so both
        // sit on the floor rather than on their own size: the scaling itself is
        // proved in `a_fragment_leaves_at_the_speed_its_own_size_asks_for`.
        let floor = SEVER_MIN_SEPARATION_SPEED.to_engine();
        assert!(
            (fracture_relative.length() - 2.0 * floor).abs() < 0.2,
            "each side of a small sever receives the floor kick: {fracture_relative:?}"
        );
        let left_mass = app.world().get::<ComputedMass>(root).unwrap().value();
        let right_mass = app.world().get::<ComputedMass>(fragment).unwrap().value();
        let balanced =
            (left_velocity * left_mass + right_velocity * right_mass) / (left_mass + right_mass);
        let surviving_com =
            (left_com * left_mass + right_com * right_mass) / (left_mass + right_mass);
        let pre_kick_survivor_velocity = old_linear + old_angular.cross(surviving_com - old_com);
        assert!(
            (balanced - pre_kick_survivor_velocity).length() < 0.2,
            "the kick must preserve survivor momentum: balanced={balanced:?}, expected={pre_kick_survivor_velocity:?}, masses=({left_mass}, {right_mass}), velocities=({left_velocity:?}, {right_velocity:?})"
        );

        // A persistent wreck uses the same partition path on a later hit.
        app.world_mut().trigger(HealthApplyDamage {
            entity: second_bridge,
            source: None,
            amount: 100.0,
        });
        app.update();
        let debris: Vec<_> = app
            .world_mut()
            .query_filtered::<Entity, With<DetachedPieceMarker>>()
            .iter(app.world())
            .collect();
        for entity in debris {
            app.world_mut().entity_mut(entity).despawn();
        }
        for _ in 0..3 {
            app.update();
        }

        let fragment_roots: Vec<_> = app
            .world_mut()
            .query_filtered::<Entity, With<ShipWreckFragmentMarker>>()
            .iter(app.world())
            .collect();
        assert_eq!(fragment_roots.len(), 2, "a wreck can sever again");
        let right_body = app.world().get::<ColliderOf>(right).unwrap().body;
        let rear_body = app.world().get::<ColliderOf>(rear).unwrap().body;
        assert_ne!(right_body, rear_body, "the cut made two wreck bodies");

        // Removing the only section from the new wreck also removes its
        // otherwise-healthless root. Stable tie resolution decides which side
        // retained the first wreck identity.
        let (single_section, empty_root) = if right_body == fragment {
            (rear, rear_body)
        } else {
            (right, right_body)
        };
        app.world_mut().trigger(HealthApplyDamage {
            entity: single_section,
            source: None,
            amount: 100.0,
        });
        for _ in 0..3 {
            app.update();
        }
        assert!(
            !app.world().entities().contains(empty_root),
            "an empty wreck root must not persist"
        );
    }

    /// A severed root with its own id mints a distinct wreck id for every
    /// fragment the one sever produces, derived from its least section, and
    /// the ship keeps its own id.
    #[test]
    fn a_severed_ship_mints_a_distinct_id_for_each_wreck() {
        let mut app = unfinished_integrity_physics_app();
        app.add_plugins(ShipIntegrityPlugin);
        app.init_asset::<StandardMaterial>();
        app.add_plugins(EntropyPlugin::<WyRand>::default());
        app.finish();

        let root = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Transform::default(),
                SpaceshipRootMarker,
                EntityId::new("ship_a"),
            ))
            .id();
        let left = spawn_section(&mut app, root, Vec3::ZERO);
        app.world_mut()
            .entity_mut(left)
            .insert((ControllerSectionMarker, EntityId::new("left")));
        let bridge_one = spawn_section(&mut app, root, Vec3::X);
        let mid = spawn_section(&mut app, root, Vec3::X * 2.0);
        app.world_mut().entity_mut(mid).insert(EntityId::new("mid"));
        let bridge_two = spawn_section(&mut app, root, Vec3::X * 3.0);
        let right = spawn_section(&mut app, root, Vec3::X * 4.0);
        app.world_mut()
            .entity_mut(right)
            .insert(EntityId::new("right"));
        settle(&mut app);

        app.world_mut().trigger(HealthApplyDamage {
            entity: bridge_one,
            source: None,
            amount: 100.0,
        });
        app.world_mut().trigger(HealthApplyDamage {
            entity: bridge_two,
            source: None,
            amount: 100.0,
        });
        app.update();
        let debris: Vec<_> = app
            .world_mut()
            .query_filtered::<Entity, With<DetachedPieceMarker>>()
            .iter(app.world())
            .collect();
        for entity in debris {
            app.world_mut().entity_mut(entity).despawn();
        }
        app.update();

        let fragments: Vec<_> = app
            .world_mut()
            .query_filtered::<Entity, With<ShipWreckFragmentMarker>>()
            .iter(app.world())
            .collect();
        assert_eq!(
            fragments.len(),
            2,
            "two destroyed bridges split one ship into two wrecks"
        );
        let ids: Vec<String> = fragments
            .iter()
            .map(|&fragment| {
                app.world()
                    .get::<EntityId>(fragment)
                    .unwrap_or_else(|| panic!("wreck {fragment:?} must have minted an id"))
                    .0
                    .clone()
            })
            .collect();
        assert_ne!(ids[0], ids[1], "each wreck mints a distinct id");
        for id in &ids {
            assert!(
                id.starts_with("ship_a/wreck/"),
                "a wreck's id derives from its source: {id}"
            );
        }
        assert_eq!(
            app.world().get::<EntityId>(root).unwrap().0,
            "ship_a",
            "the ship keeps its own id"
        );
    }

    /// A wreck that severs again is itself the source, so the grandchild's id
    /// derives from the wreck's own minted id, not the ship's.
    #[test]
    fn a_wreck_severed_again_derives_its_id_from_the_wreck() {
        let mut app = unfinished_integrity_physics_app();
        app.add_plugins(ShipIntegrityPlugin);
        app.init_asset::<StandardMaterial>();
        app.add_plugins(EntropyPlugin::<WyRand>::default());
        app.finish();

        let root = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Transform::default(),
                SpaceshipRootMarker,
                EntityId::new("ship_a"),
            ))
            .id();
        let left = spawn_section(&mut app, root, Vec3::ZERO);
        app.world_mut()
            .entity_mut(left)
            .insert((ControllerSectionMarker, EntityId::new("left")));
        let bridge = spawn_section(&mut app, root, Vec3::X);
        let right = spawn_section(&mut app, root, Vec3::X * 2.0);
        app.world_mut()
            .entity_mut(right)
            .insert(EntityId::new("right"));
        let second_bridge = spawn_section(&mut app, root, Vec3::X * 3.0);
        let rear = spawn_section(&mut app, root, Vec3::X * 4.0);
        app.world_mut()
            .entity_mut(rear)
            .insert(EntityId::new("rear"));
        settle(&mut app);

        app.world_mut().trigger(HealthApplyDamage {
            entity: bridge,
            source: None,
            amount: 100.0,
        });
        app.update();
        let debris: Vec<_> = app
            .world_mut()
            .query_filtered::<Entity, With<DetachedPieceMarker>>()
            .iter(app.world())
            .collect();
        for entity in debris {
            app.world_mut().entity_mut(entity).despawn();
        }
        app.update();

        let fragments: Vec<_> = app
            .world_mut()
            .query_filtered::<Entity, With<ShipWreckFragmentMarker>>()
            .iter(app.world())
            .collect();
        assert_eq!(fragments.len(), 1, "one detached component makes one wreck");
        let fragment = fragments[0];
        let wreck_id = app
            .world()
            .get::<EntityId>(fragment)
            .expect("the first wreck must have minted an id")
            .0
            .clone();
        assert_eq!(
            wreck_id, "ship_a/wreck/rear",
            "'rear' is the least of the fragment's sections {{right, second_bridge, rear}}"
        );

        app.world_mut().trigger(HealthApplyDamage {
            entity: second_bridge,
            source: None,
            amount: 100.0,
        });
        app.update();
        let debris: Vec<_> = app
            .world_mut()
            .query_filtered::<Entity, With<DetachedPieceMarker>>()
            .iter(app.world())
            .collect();
        for entity in debris {
            app.world_mut().entity_mut(entity).despawn();
        }
        for _ in 0..3 {
            app.update();
        }

        let fragment_roots: Vec<_> = app
            .world_mut()
            .query_filtered::<Entity, With<ShipWreckFragmentMarker>>()
            .iter(app.world())
            .collect();
        assert_eq!(fragment_roots.len(), 2, "a wreck can sever again");
        let right_body = app.world().get::<ColliderOf>(right).unwrap().body;
        let rear_body = app.world().get::<ColliderOf>(rear).unwrap().body;
        assert_ne!(right_body, rear_body, "the cut made two wreck bodies");

        let (grandchild, grandchild_section_id) = if right_body == fragment {
            (rear_body, "rear")
        } else {
            (right_body, "right")
        };
        let grandchild_id = app
            .world()
            .get::<EntityId>(grandchild)
            .expect("the grandchild wreck must have minted an id")
            .0
            .clone();
        assert_eq!(
            grandchild_id,
            format!("{wreck_id}/wreck/{grandchild_section_id}"),
            "a wreck severing again derives its id from the wreck, not the ship"
        );
    }

    /// A minted id that is already live is never stolen: the collision is
    /// logged, the fragment stays id-less, and the live holder keeps its id.
    ///
    /// Calls `sever_disconnected_structures` directly off a hand-built
    /// `PendingSeverRoots` entry, as `a_sever_that_never_gets_mass_data_retries_once_then_expires_with_one_line`
    /// calls `apply_pending_sever_motion`: a scheduled `app.update()` runs the
    /// multi-threaded executor, which steps around a thread-local log capture.
    #[test]
    fn a_minted_id_already_live_leaves_the_wreck_idless() {
        use bevy::log::tracing_subscriber::{self, util::SubscriberInitExt};

        let mut app = integrity_physics_app();

        let left = app
            .world_mut()
            .spawn((
                SectionMarker,
                ConnectedTo::default(),
                Transform::default(),
                Health::new(100.0),
                ControllerSectionMarker,
                EntityId::new("left"),
            ))
            .id();
        let right = app
            .world_mut()
            .spawn((
                SectionMarker,
                ConnectedTo::default(),
                Transform::default(),
                Health::new(100.0),
                EntityId::new("right"),
            ))
            .id();
        let root = app
            .world_mut()
            .spawn((
                IntegrityRoot,
                SpaceshipRootMarker,
                Position::default(),
                Rotation::default(),
                LinearVelocity::default(),
                AngularVelocity::default(),
                EntityId::new("ship_a"),
            ))
            .id();
        app.world_mut()
            .entity_mut(root)
            .add_children(&[left, right]);

        let decoy = app
            .world_mut()
            .spawn(EntityId::new("ship_a/wreck/right"))
            .id();

        app.world_mut()
            .resource_mut::<PendingSeverRoots>()
            .0
            .insert(
                root,
                PendingSeverCut {
                    cut_offsets_from_com: vec![Vec3::ZERO],
                    old_origin_world: Vec3::ZERO,
                    old_rotation: Quat::IDENTITY,
                    old_com_local: Vec3::ZERO,
                    old_linear_velocity: Vec3::ZERO,
                    old_angular_velocity: Vec3::ZERO,
                },
            );

        let log = CapturedLog::default();
        let writer = log.clone();
        let _guard = tracing_subscriber::fmt()
            .with_writer(move || writer.clone())
            .set_default();

        app.world_mut()
            .run_system_cached(sever_disconnected_structures)
            .expect("the sever system runs");

        assert!(
            log.contents().contains("ERROR"),
            "a collision with a live id logs an error:\n{}",
            log.contents()
        );

        let fragments: Vec<_> = app
            .world_mut()
            .query_filtered::<Entity, With<ShipWreckFragmentMarker>>()
            .iter(app.world())
            .collect();
        assert_eq!(
            fragments.len(),
            1,
            "the disconnected section makes one wreck"
        );
        assert!(
            app.world().get::<EntityId>(fragments[0]).is_none(),
            "the wreck whose minted id collided stays id-less"
        );
        assert_eq!(
            app.world().get::<EntityId>(decoy).unwrap().0,
            "ship_a/wreck/right",
            "the live holder of the id is never overwritten"
        );
    }

    /// A severed wreck keeps the style its ship wore, and a frozen copy of it
    /// thaws wearing that style, so the plates it rebuilds dress the way the
    /// ship's did rather than undressed.
    #[test]
    fn a_wreck_fragment_keeps_its_ships_style_through_a_freeze() {
        let mut app = unfinished_integrity_physics_app();
        app.add_plugins(ShipIntegrityPlugin);
        app.init_asset::<StandardMaterial>();
        app.add_plugins(EntropyPlugin::<WyRand>::default());
        app.finish();

        let style = ShipStyle::plain("industrial");
        let root = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Transform::default(),
                SpaceshipRootMarker,
                style.clone(),
            ))
            .id();
        let hull = SectionConfig {
            base: BaseSectionConfig {
                id: "hull".to_string(),
                health: 100.0,
                ..default()
            },
            kind: SectionKind::Hull(HullSectionConfig::default()),
        };
        let sections: Vec<Entity> = (0..3)
            .map(|index| {
                let section = spawn_section(&mut app, root, Vec3::X * index as f32);
                // The base section bundle carries both in production.
                app.world_mut().entity_mut(section).insert((
                    SectionBuildConfig(hull.clone()),
                    SectionAnimations::new(Vec::new()),
                ));
                section
            })
            .collect();
        app.world_mut()
            .entity_mut(sections[0])
            .insert(ControllerSectionMarker);
        settle(&mut app);

        app.world_mut().trigger(HealthApplyDamage {
            entity: sections[1],
            source: None,
            amount: 100.0,
        });
        settle(&mut app);

        let fragments: Vec<_> = app
            .world_mut()
            .query_filtered::<Entity, With<ShipWreckFragmentMarker>>()
            .iter(app.world())
            .collect();
        let [fragment] = fragments[..] else {
            panic!("the cut makes one wreck, not {}", fragments.len());
        };
        assert_eq!(app.world().get::<ShipStyle>(fragment), Some(&style));

        let section = sections[2];
        let health = app.world_mut().get_mut::<Health>(section).unwrap();
        assert_eq!(
            health.max, 25.0,
            "the fragment pays a quarter of the intact cost"
        );
        app.world_mut().get_mut::<Health>(section).unwrap().current = 13.0;

        let frozen = freeze_wreck_fragment(app.world(), fragment).expect("a settled wreck freezes");
        app.world_mut().entity_mut(fragment).despawn();
        let mut commands = app.world_mut().commands();
        let mut thawed = commands.spawn(Transform::default());
        thaw_wreck_fragment(&mut thawed, frozen);
        let thawed = thawed.id();
        app.world_mut().flush();

        let [section] = app.world().get::<Children>(thawed).unwrap()[..] else {
            panic!("the thawed fragment has one section");
        };
        let health = app.world().get::<Health>(section).unwrap();
        assert_eq!((health.current, health.max), (13.0, 25.0));
        assert!(app.world().get::<WreckageSectionMarker>(section).is_some());
        assert_eq!(
            app.world().get::<ShipStyle>(thawed),
            Some(&style),
            "a thawed wreck dresses its plates in the style its ship wore"
        );
    }

    #[test]
    fn graph_build_uses_the_complete_section_spawn_batch() {
        let mut app = App::new();
        app.add_systems(Update, build_ship_integrity_graph);

        let root = app.world_mut().spawn(SpaceshipRootMarker).id();
        let left = spawn_section(&mut app, root, Vec3::ZERO);
        let right = spawn_section(&mut app, root, Vec3::X * 2.0);
        let bridge = spawn_section(&mut app, root, Vec3::X);

        app.update();

        assert_eq!(neighbors(&app, left), vec![bridge]);
        assert_eq!(neighbors(&app, right), vec![bridge]);
        let bridge_neighbors = neighbors(&app, bridge);
        assert_eq!(bridge_neighbors.len(), 2);
        assert!(bridge_neighbors.contains(&left));
        assert!(bridge_neighbors.contains(&right));
    }

    /// Spawned into a blast: the middle section is gone before the graph is
    /// built. Each side holds together; only the gap parts them.
    #[test]
    fn a_ship_that_spawns_without_a_section_keeps_its_other_links() {
        let mut app = App::new();
        app.add_systems(Update, build_ship_integrity_graph);
        let root = app.world_mut().spawn(SpaceshipRootMarker).id();
        let [a, b, c, d] = [0.0, 1.0, 3.0, 4.0].map(|x| spawn_section(&mut app, root, Vec3::X * x));

        app.update();

        assert_eq!(neighbors(&app, a), vec![b]);
        assert_eq!(neighbors(&app, b), vec![a]);
        assert_eq!(neighbors(&app, c), vec![d]);
        assert_eq!(neighbors(&app, d), vec![c]);
    }

    #[test]
    fn a_section_despawned_in_the_graph_build_frame_leaves_the_rest_connected() {
        #[derive(Resource)]
        struct Doomed(Entity);
        fn despawn_doomed(mut commands: Commands, doomed: Res<Doomed>) {
            commands.entity(doomed.0).despawn();
        }

        let mut app = App::new();
        // The death path's despawn is queued first and applies first, after
        // the builder has read every section of the spawn batch: no sync
        // point between them, as in a frame where both land.
        app.add_systems(
            Update,
            (despawn_doomed, build_ship_integrity_graph).chain_ignore_deferred(),
        );
        let root = app.world_mut().spawn(SpaceshipRootMarker).id();
        let left = spawn_section(&mut app, root, Vec3::ZERO);
        let right = spawn_section(&mut app, root, Vec3::X);
        let doomed = spawn_section(&mut app, root, Vec3::X * 2.0);
        app.insert_resource(Doomed(doomed));

        app.update();

        assert!(app.world().get_entity(doomed).is_err());
        assert_eq!(neighbors(&app, left), vec![right]);
        assert!(neighbors(&app, right).contains(&left));
    }

    #[test]
    fn link_points_connect_sections_at_non_grid_distances() {
        let mut app = integrity_physics_app();
        let root = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Transform::default(),
                SpaceshipRootMarker,
            ))
            .id();
        let left = spawn_section_with_points(
            &mut app,
            root,
            Vec3::ZERO,
            vec![LinkPoint {
                id: "out".to_string(),
                position: Vec3::X,
                normal: Vec3::X,
            }],
        );
        let right = spawn_section_with_points(
            &mut app,
            root,
            Vec3::X * 2.0,
            vec![LinkPoint {
                id: "in".to_string(),
                position: Vec3::NEG_X,
                normal: Vec3::NEG_X,
            }],
        );

        settle(&mut app);

        assert_eq!(neighbors(&app, left), vec![right]);
        assert_eq!(neighbors(&app, right), vec![left]);
    }

    #[test]
    fn adjacent_sections_without_link_points_do_not_gain_distance_edges() {
        let mut app = integrity_physics_app();
        let root = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Transform::default(),
                SpaceshipRootMarker,
            ))
            .id();
        let left = spawn_section_with_points(&mut app, root, Vec3::ZERO, Vec::new());
        let right = spawn_section_with_points(&mut app, root, Vec3::X, Vec::new());

        settle(&mut app);

        assert!(neighbors(&app, left).is_empty());
        assert!(neighbors(&app, right).is_empty());
    }

    /// When a section is gone, the body's mass, center of mass and angular
    /// inertia must follow the
    /// survivors. This is avian ground truth (direct despawn), separating
    /// "avian does not recompute on collider removal" from "our destroy path
    /// never removes the collider".
    #[test]
    fn mass_properties_follow_a_despawned_section() {
        let mut app = integrity_physics_app();
        let root = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Transform::default(),
                SpaceshipRootMarker,
            ))
            .id();
        let _left = spawn_section(&mut app, root, Vec3::ZERO);
        let right = spawn_section(&mut app, root, Vec3::X);
        settle(&mut app);

        let mass_before = app.world().get::<ComputedMass>(root).unwrap().value();
        let com_before = app.world().get::<ComputedCenterOfMass>(root).unwrap().0;
        let (inertia_before, _) = app
            .world()
            .get::<ComputedAngularInertia>(root)
            .unwrap()
            .principal_angular_inertia_with_local_frame();
        assert!(
            (mass_before - 2.0).abs() < 1e-3,
            "two unit-density unit cubes should weigh 2: {mass_before}"
        );
        assert!(
            (com_before.x - 0.5).abs() < 1e-3,
            "COM should start midway between the sections: {com_before:?}"
        );

        app.world_mut().entity_mut(right).despawn();
        settle(&mut app);

        let mass_after = app.world().get::<ComputedMass>(root).unwrap().value();
        let com_after = app.world().get::<ComputedCenterOfMass>(root).unwrap().0;
        let (inertia_after, _) = app
            .world()
            .get::<ComputedAngularInertia>(root)
            .unwrap()
            .principal_angular_inertia_with_local_frame();
        assert!(
            (mass_after - 1.0).abs() < 1e-3,
            "mass must drop with the lost section: {mass_before} -> {mass_after}"
        );
        assert!(
            com_after.x.abs() < 1e-3,
            "COM must shift onto the survivor: {com_before:?} -> {com_after:?}"
        );
        // Analytic solid-cuboid values (sorted principal components; the
        // principal frame may permute axes): two unit cubes side by side are
        // [2*(1/6), 2*(1/6) + 2*(1/4), same] = [1/3, 5/6, 5/6]; the lone
        // survivor is a plain unit cube, 1/6 on every axis.
        let sorted = |v: Vec3| {
            let mut a = v.to_array();
            a.sort_by(f32::total_cmp);
            a
        };
        for (got, expected) in
            sorted(inertia_before)
                .into_iter()
                .zip([1.0 / 3.0, 5.0 / 6.0, 5.0 / 6.0])
        {
            assert!(
                (got - expected).abs() < 0.02,
                "pre-despawn principal inertia off: {inertia_before:?}"
            );
        }
        for got in sorted(inertia_after) {
            assert!(
                (got - 1.0 / 6.0).abs() < 0.02,
                "post-despawn principal inertia off: {inertia_after:?}"
            );
        }
    }

    /// Every cut queued in one frame is measured against the SAME pre-cut
    /// centre of mass, including a cut queued after an earlier section has
    /// already left the world.
    ///
    /// That is the ordering a real collapse has: `detach_destroyed_body`
    /// despawns a destroyed section inside the flush that depleted it, so the
    /// section depleted after it sees a lighter, differently-balanced hull. The
    /// mean of the offsets is added to an `old_com_world` derived from the FIRST
    /// section's snapshot (`apply_pending_sever_motion`), so an offset taken
    /// against a moved centre of mass is arithmetic against the wrong origin.
    ///
    /// Three unit cubes in a row put the pre-cut centre of mass on the middle
    /// one, so the two flank cuts are +1 and -1 from it. Recomputing the centre
    /// after the first cube left would put the second at -0.5 instead.
    #[test]
    fn every_cut_in_one_frame_measures_from_the_same_centre_of_mass() {
        let mut app = integrity_physics_app();
        let root = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Transform::default(),
                SpaceshipRootMarker,
            ))
            .id();
        let left = spawn_section(&mut app, root, Vec3::ZERO);
        let _mid = spawn_section(&mut app, root, Vec3::X);
        let right = spawn_section(&mut app, root, Vec3::X * 2.0);
        settle(&mut app);

        app.world_mut().entity_mut(right).insert(HealthZeroMarker);
        if let Ok(gone) = app.world_mut().get_entity_mut(right) {
            gone.despawn();
        }
        app.world_mut().entity_mut(left).insert(HealthZeroMarker);

        let pending = app.world().resource::<PendingSeverRoots>();
        let cut = pending
            .0
            .get(&root)
            .expect("both depleted sections queue against their own root");
        assert!(
            (cut.old_com_local.x - 1.0).abs() < 1e-3,
            "the snapshot should be the pre-cut centre of mass: {:?}",
            cut.old_com_local
        );
        let offsets: Vec<f32> = cut.cut_offsets_from_com.iter().map(|cut| cut.x).collect();
        assert_eq!(offsets.len(), 2, "both cuts are on record: {offsets:?}");
        assert!(
            (offsets[0] - 1.0).abs() < 1e-3 && (offsets[1] + 1.0).abs() < 1e-3,
            "both cuts must be measured from the same centre of mass: {offsets:?}"
        );
    }

    /// The same claim through the real pipeline: a section driven to zero
    /// health is disabled, destroyed (it is a leaf), despawned - and the mass
    /// properties follow. Exercises health -> integrity -> explode end to end.
    #[test]
    fn mass_properties_follow_a_section_destroyed_by_damage() {
        let mut app = unfinished_integrity_physics_app();
        app.add_plugins(ShipIntegrityPlugin);
        // The destroy path's debris observers need material assets and the
        // global rng even in a headless run.
        app.init_asset::<StandardMaterial>();
        app.add_plugins(EntropyPlugin::<WyRand>::default());
        app.finish();

        let root = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Transform::default(),
                SpaceshipRootMarker,
            ))
            .id();
        let _left = spawn_section(&mut app, root, Vec3::ZERO);
        let right = spawn_section(&mut app, root, Vec3::X);
        settle(&mut app);

        let mass_before = app.world().get::<ComputedMass>(root).unwrap().value();
        let com_before = app.world().get::<ComputedCenterOfMass>(root).unwrap().0;

        // Exactly the section's health, torpedo-blast scale. The amount also
        // propagates through ChildOf to the root's aggregate health (200 ->
        // 100 here); exact damage leaves the root alive, while overkill would
        // zero it and kill the whole ship.
        app.world_mut().trigger(HealthApplyDamage {
            entity: right,
            source: None,
            amount: 100.0,
        });
        for _ in 0..10 {
            app.update();
        }

        assert!(
            !app.world().entities().contains(right),
            "a zero-health leaf section should be destroyed and despawned"
        );
        let mass_after = app.world().get::<ComputedMass>(root).unwrap().value();
        let com_after = app.world().get::<ComputedCenterOfMass>(root).unwrap().0;
        assert!(
            (mass_after - 1.0).abs() < 1e-3,
            "mass must follow the destroyed section: {mass_before} -> {mass_after}"
        );
        assert!(
            com_after.x.abs() < 1e-3,
            "COM must shift onto the survivor: {com_before:?} -> {com_after:?}"
        );
    }

    /// Regression: overkill on ONE section must not kill the whole ship.
    /// A 1000-damage hit on a 100 hp section used to
    /// propagate its full amount to the root aggregate (200 -> -800 -> zeroed),
    /// dragging an otherwise-healthy ship through disable -> destroy. With the
    /// overkill clamp, the root is charged only the section's remaining 100, so the
    /// other section and the ship root survive.
    #[test]
    fn overkill_on_one_section_does_not_kill_the_ship() {
        let mut app = unfinished_integrity_physics_app();
        app.add_plugins(ShipIntegrityPlugin);
        // The destroy path's debris observers need material assets and the
        // global rng even in a headless run.
        app.init_asset::<StandardMaterial>();
        app.add_plugins(EntropyPlugin::<WyRand>::default());
        app.finish();

        let root = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Transform::default(),
                SpaceshipRootMarker,
            ))
            .id();
        let survivor = spawn_section(&mut app, root, Vec3::ZERO);
        let hit = spawn_section(&mut app, root, Vec3::X);
        settle(&mut app);

        // Sanity: the aggregate starts at both sections' health.
        assert_eq!(app.world().get::<Health>(root).unwrap().current, 200.0);

        // Ten times the section's health, well past its 100 hp.
        app.world_mut().trigger(HealthApplyDamage {
            entity: hit,
            source: None,
            amount: 1000.0,
        });
        for _ in 0..10 {
            app.update();
        }

        // The hit section is destroyed and gone...
        assert!(
            !app.world().entities().contains(hit),
            "the over-killed section should be destroyed and despawned"
        );

        // ...but the ship survives it: the root still exists, is not marked for
        // death, and its aggregate health is exactly the surviving section's.
        assert!(
            app.world().entities().contains(root),
            "the ship root must not die from overkill on one section"
        );
        assert!(
            app.world().get::<HealthZeroMarker>(root).is_none(),
            "the root must never be marked zero-health while a section lives"
        );
        // The root should have lost only the destroyed section's ~100 hp, not the
        // 1000 overkill (which would zero it). A wide tolerance absorbs the tiny
        // contact damage the two touching unit-cube sections trade in avian - the
        // point is 100, decisively not 0.
        let root_health = app.world().get::<Health>(root).unwrap().current;
        assert!(
            (root_health - 100.0).abs() < 1.0,
            "the ship should have lost only the destroyed section (~100 hp), not \
             the 1000 overkill: root health = {root_health}"
        );

        // The other section survives, carrying essentially all its health (again
        // modulo negligible section-to-section contact damage).
        assert!(
            app.world().entities().contains(survivor),
            "the healthy section must survive its neighbor's destruction"
        );
        let survivor_health = app.world().get::<Health>(survivor).unwrap().current;
        assert!(
            (survivor_health - 100.0).abs() < 1.0,
            "the surviving section should take no damage from the overkill: \
             survivor health = {survivor_health}"
        );
    }

    #[test]
    fn a_lone_body_becomes_an_empty_leaf_root() {
        // An asteroid-shaped body: a single collider node with no sections. It gets an empty
        // neighbor list (so it is a leaf, destroyed as soon as it is disabled) and its body is
        // marked the integrity root.
        let mut app = integrity_physics_app();
        let body = app
            .world_mut()
            .spawn((RigidBody::Dynamic, Transform::default(), IntegrityRoot))
            .id();
        let node = app
            .world_mut()
            .spawn((
                ChildOf(body),
                Collider::sphere(1.0),
                ConnectedTo::default(),
                ColliderDensity(1.0),
                Health::new(100.0),
            ))
            .id();

        settle(&mut app);

        assert!(app.world().get::<IntegrityRoot>(body).is_some());
        assert_eq!(neighbors(&app, node), Vec::<Entity>::new());
    }

    /// How many severs are still waiting to be applied.
    fn pending_motion(app: &App) -> usize {
        app.world().resource::<PendingSeverMotion>().0.len()
    }

    /// A sever with a hole in it is DROPPED, not held.
    ///
    /// The cut is queued in `Update` and applied in `FixedPostUpdate`, so a
    /// hull whose root dies in between leaves a batch naming an entity that no
    /// longer exists. That batch used to go straight back on the queue, with no
    /// counter and no expiry, and `recompute_pending_sever_mass` then rewrote
    /// mass properties for every live body in it on every tick for the rest of
    /// the process.
    #[test]
    fn a_sever_whose_root_died_first_is_dropped_rather_than_held_forever() {
        let mut app = unfinished_integrity_physics_app();
        app.add_plugins(ShipIntegrityPlugin);
        app.init_asset::<StandardMaterial>();
        app.add_plugins(EntropyPlugin::<WyRand>::default());
        app.finish();

        let root = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Transform::default(),
                SpaceshipRootMarker,
            ))
            .id();
        spawn_section(&mut app, root, Vec3::ZERO);
        let bridge = spawn_section(&mut app, root, Vec3::X);
        spawn_section(&mut app, root, Vec3::X * 2.0);
        settle(&mut app);

        app.world_mut().trigger(HealthApplyDamage {
            entity: bridge,
            source: None,
            amount: 100.0,
        });
        // Stop on the frame the cut is queued: the next fixed step would apply
        // it, and this test is about what happens when the hull does not live
        // that long.
        for _ in 0..4 {
            app.update();
            if pending_motion(&app) > 0 {
                break;
            }
        }
        assert_eq!(
            pending_motion(&app),
            1,
            "fixture guard: the cut must be waiting for its fixed step"
        );

        app.world_mut().entity_mut(root).despawn();
        app.update();

        assert_eq!(
            pending_motion(&app),
            0,
            "a sever naming a body that no longer exists has no momentum-neutral \
             answer left and must be dropped"
        );
    }

    /// Mass data that never arrives costs ONE retry, then the batch goes.
    ///
    /// Distinct from a dead body: a live body whose mass avian has not computed
    /// yet is the one legitimate wait, and it is over in a step. The ghost here
    /// stands in for the body that never reports mass at all - what used to
    /// keep a batch, and the recompute behind it, alive for the whole process.
    #[test]
    fn a_sever_that_never_gets_mass_data_retries_once_then_expires_with_one_line() {
        use bevy::log::tracing_subscriber::{self, util::SubscriberInitExt};

        let log = CapturedLog::default();
        let writer = log.clone();
        let _guard = tracing_subscriber::fmt()
            .with_writer(move || writer.clone())
            .set_default();

        let mut app = integrity_physics_app();
        let ghost = app.world_mut().spawn(Transform::default()).id();
        app.world_mut()
            .resource_mut::<PendingSeverMotion>()
            .0
            .push(PendingSeverBatch {
                bodies: vec![ghost],
                origin_world: Vec3::ZERO,
                rotation: Quat::IDENTITY,
                cut_origin_world: Vec3::ZERO,
                old_com_world: Vec3::ZERO,
                old_linear_velocity: Vec3::ZERO,
                old_angular_velocity: Vec3::ZERO,
                waits: 0,
            });

        // One system, run directly, once per call: what is under test is how
        // many fixed steps a batch survives, not how many of them one frame
        // runs - and the log capture is the calling thread's, which a
        // multi-threaded schedule would step around.
        let step = |app: &mut App| {
            app.world_mut()
                .run_system_cached(apply_pending_sever_motion)
                .expect("the sever motion system runs");
        };

        step(&mut app);
        assert_eq!(
            pending_motion(&app),
            1,
            "the first step is the retry a body whose mass is one step late gets"
        );

        step(&mut app);
        assert_eq!(pending_motion(&app), 0, "the second step expires it");
        assert_eq!(
            log.contents().matches("dropping it").count(),
            1,
            "a batch that expires says so once; got: {}",
            log.contents()
        );

        step(&mut app);
        assert_eq!(
            log.contents().matches("dropping it").count(),
            1,
            "and never again - the batch is gone"
        );
    }

    /// Scenario teardown drops both stages of the pipeline.
    ///
    /// A cut queued in `Update` and a motion queued for `FixedPostUpdate` both
    /// name entities the teardown is about to despawn. Neither survives into
    /// the next scenario.
    #[test]
    fn clearing_pending_severs_empties_both_stages() {
        let mut app = integrity_physics_app();
        let ghost = app.world_mut().spawn(Transform::default()).id();
        app.world_mut()
            .resource_mut::<PendingSeverMotion>()
            .0
            .push(PendingSeverBatch {
                bodies: vec![ghost],
                origin_world: Vec3::ZERO,
                rotation: Quat::IDENTITY,
                cut_origin_world: Vec3::ZERO,
                old_com_world: Vec3::ZERO,
                old_linear_velocity: Vec3::ZERO,
                old_angular_velocity: Vec3::ZERO,
                waits: 0,
            });
        app.world_mut()
            .resource_mut::<PendingSeverRoots>()
            .0
            .insert(
                ghost,
                PendingSeverCut {
                    cut_offsets_from_com: Vec::new(),
                    old_origin_world: Vec3::ZERO,
                    old_rotation: Quat::IDENTITY,
                    old_com_local: Vec3::ZERO,
                    old_linear_velocity: Vec3::ZERO,
                    old_angular_velocity: Vec3::ZERO,
                },
            );

        clear_pending_severs(app.world_mut());

        assert_eq!(pending_motion(&app), 0);
        assert!(app.world().resource::<PendingSeverRoots>().0.is_empty());
    }
}

/// The ghost-ship boundary rig: a playtest saw an enemy "survive" its
/// shootdown as an empty 0-HP hull. Root death depends
/// on the fatal hit's bubble reaching the root with a nonzero amount
/// (HealthZeroMarker comes ONLY from `on_damage`), while the aggregate
/// recompute writes marker-less zeros - these tests walk every path a ship
/// can reach "all sections dead" and assert the root actually dies
/// (despawns) within a frame budget. Cases that were never buggy stay as
/// pins (null-result-becomes-a-pin).
#[cfg(test)]
mod ghost_ship_tests {
    use bevy_rand::prelude::*;
    use nova_events::prelude::{EntityTypeName, GameEvent, SPACESHIP_TYPE_NAME};
    use nova_gameplay::test_support::{settle, unfinished_integrity_physics_app};

    use super::*;

    /// Records lifecycle events so unified defeat and physical destruction remain distinct.
    ///
    /// Only the ROOT of these rigs carries an `EntityId`/`EntityTypeName`, so
    /// these counts are the SHIP's own events. Real scenario sections carry
    /// ids too and fire an `ondestroyed` of their own as they come apart,
    /// exactly as they already do when a ship is dismantled by gunfire.
    #[derive(Resource, Default)]
    struct FiredEvents(Vec<&'static str>);

    /// Every entity that reached [`IntegrityDestroyMarker`], recorded at the
    /// insert - the sections themselves are despawned in the same command
    /// flush, so there is nothing left to inspect afterwards.
    #[derive(Resource, Default)]
    struct Destroyed(Vec<Entity>);

    fn ghost_app() -> App {
        let mut app = unfinished_integrity_physics_app();
        app.add_plugins(ShipIntegrityPlugin);
        // The destroy path's debris observers need material assets and the
        // global rng even in a headless run.
        app.init_asset::<StandardMaterial>();
        app.add_plugins(EntropyPlugin::<WyRand>::default());
        app.init_resource::<FiredEvents>();
        app.init_resource::<Destroyed>();
        app.add_observer(|event: On<GameEvent>, mut fired: ResMut<FiredEvents>| {
            fired.0.push(event.name());
        });
        app.add_observer(
            |add: On<Add<IntegrityDestroyMarker>>, mut destroyed: ResMut<Destroyed>| {
                destroyed.0.push(add.entity);
            },
        );
        app.finish();
        app
    }

    fn count_events(app: &App, name: &str) -> usize {
        app.world()
            .resource::<FiredEvents>()
            .0
            .iter()
            .filter(|fired| **fired == name)
            .count()
    }

    fn destroy_events(app: &App) -> usize {
        count_events(app, "ondestroyed")
    }

    fn defeat_events(app: &App) -> usize {
        count_events(app, "ondefeated")
    }

    fn was_destroyed(app: &App, entity: Entity) -> bool {
        app.world().resource::<Destroyed>().0.contains(&entity)
    }

    fn destroyed_count(app: &App) -> usize {
        app.world().resource::<Destroyed>().0.len()
    }

    fn spawn_root(app: &mut App) -> Entity {
        app.world_mut()
            .spawn((
                RigidBody::Dynamic,
                Transform::default(),
                SpaceshipRootMarker,
                EntityId::new("rig_ship"),
                EntityTypeName::new(SPACESHIP_TYPE_NAME),
            ))
            .id()
    }

    fn spawn_section_at(app: &mut App, root: Entity, at: Vec3) -> Entity {
        app.world_mut()
            .spawn((
                ChildOf(root),
                SectionMarker,
                Transform::from_translation(at),
                SectionLinkPoints(unit_cube_link_points()),
                ConnectedTo::default(),
                Collider::cuboid(1.0, 1.0, 1.0),
                ColliderDensity(1.0),
                Health::new(100.0),
            ))
            .id()
    }

    fn spawn_ship(app: &mut App, section_count: usize) -> (Entity, Vec<Entity>) {
        let root = spawn_root(app);
        let sections = (0..section_count)
            .map(|i| spawn_section_at(app, root, Vec3::X * i as f32))
            .collect();
        settle(app);
        (root, sections)
    }

    /// Four unit cubes mated in a square: every section keeps two neighbours,
    /// so the graph has NO leaf and the ordinary disable -> destroy chain has
    /// nothing to start on.
    fn spawn_ring_ship(app: &mut App) -> (Entity, Vec<Entity>) {
        let root = spawn_root(app);
        let sections = [Vec3::ZERO, Vec3::X, Vec3::X + Vec3::Y, Vec3::Y]
            .into_iter()
            .map(|at| spawn_section_at(app, root, at))
            .collect::<Vec<_>>();
        settle(app);
        for section in &sections {
            assert_eq!(
                app.world().get::<ConnectedTo>(*section).unwrap().len(),
                2,
                "delivery guard: the rig must really be a ring"
            );
            assert!(
                app.world().get::<IntegrityLeafMarker>(*section).is_none(),
                "delivery guard: a ring has no leaves"
            );
        }
        (root, sections)
    }

    fn hit(app: &mut App, target: Entity, amount: f32) {
        app.world_mut().trigger(HealthApplyDamage {
            entity: target,
            source: None,
            amount,
        });
    }

    /// True when the root died all the way: entity gone (the meshless
    /// despawn leg of IntegrityDestroyMarker).
    fn root_dead(app: &mut App, root: Entity, budget: usize) -> bool {
        for _ in 0..budget {
            if !app.world().entities().contains(root) {
                return true;
            }
            app.update();
        }
        !app.world().entities().contains(root)
    }

    /// The canonical kill: sections die one at a time to exact hits; the
    /// last bubble must take the root with it.
    #[test]
    fn killing_every_section_kills_the_ship() {
        let mut app = ghost_app();
        let (root, sections) = spawn_ship(&mut app, 2);

        hit(&mut app, sections[0], 100.0);
        for _ in 0..5 {
            app.update();
        }
        hit(&mut app, sections[1], 100.0);

        assert!(
            root_dead(&mut app, root, 10),
            "all sections dead by damage, ship root must die (no 0-HP ghost)"
        );
        assert_eq!(
            destroy_events(&app),
            1,
            "the root's OnDestroyed fires exactly once"
        );
    }

    /// Both sections take fatal hits in the SAME frame (a blast co-hit):
    /// the bubbles land back to back before any recompute.
    #[test]
    fn simultaneous_fatal_hits_kill_the_ship() {
        let mut app = ghost_app();
        let (root, sections) = spawn_ship(&mut app, 2);

        hit(&mut app, sections[0], 100.0);
        hit(&mut app, sections[1], 100.0);

        assert!(
            root_dead(&mut app, root, 10),
            "same-frame fatal hits on every section must kill the ship"
        );
    }

    /// The last living section takes TWO hits in one frame (per-collider
    /// multi-hit): the second bubble is swallowed (amount = 0) by the
    /// already-zero section; the first must still have done the job.
    #[test]
    fn double_hit_on_the_last_section_kills_the_ship() {
        let mut app = ghost_app();
        let (root, sections) = spawn_ship(&mut app, 2);

        hit(&mut app, sections[0], 100.0);
        for _ in 0..5 {
            app.update();
        }
        hit(&mut app, sections[1], 100.0);
        hit(&mut app, sections[1], 100.0);

        assert!(
            root_dead(&mut app, root, 10),
            "a swallowed second bubble must not save the ship"
        );
    }

    /// Sustained small-arms fire (the playtest's actual shape: turret rounds
    /// with typed-resistance fractions): many sub-lethal hits alternating
    /// across sections, one hit per frame, until everything is dead.
    #[test]
    fn many_small_hits_kill_the_ship() {
        let mut app = ghost_app();
        let (root, sections) = spawn_ship(&mut app, 2);

        // 3.7 never divides 100 evenly, so every section death is a
        // fractional-residue kill (float-accumulation shape).
        for i in 0..60 {
            hit(&mut app, sections[i % 2], 3.7);
            app.update();
        }

        assert!(
            root_dead(&mut app, root, 20),
            "sustained fractional fire must kill the ship, not leave a ghost"
        );
    }

    /// Structural collapse end to end: a ship down to a fifteenth of the hull
    /// it was built with, under the default tenth, dies with that last section
    /// still ALIVE, through the same disable -> destroy chain (one
    /// OnDestroyed, no second death path).
    ///
    /// The section still alive at the collapse is DESTROYED - it bursts its
    /// debris like any other - rather than being despawned in silence with the
    /// root, which is what it used to do.
    #[test]
    fn a_ship_below_its_collapse_threshold_dies_with_a_section_still_alive() {
        let mut app = ghost_app();
        let (root, sections) = spawn_ship(&mut app, 15);

        for section in &sections[..13] {
            hit(&mut app, *section, 100.0);
            for _ in 0..5 {
                app.update();
            }
        }
        assert!(
            app.world().entities().contains(root),
            "two fifteenths of a hull still fly"
        );

        hit(&mut app, sections[13], 100.0);

        assert!(
            root_dead(&mut app, root, 10),
            "a fifteenth of a hull is wreckage, not a ship"
        );
        assert!(
            !app.world().entities().contains(sections[14]),
            "the last living section goes with the hull it hung from"
        );
        assert!(
            was_destroyed(&app, sections[14]),
            "it is DESTROYED on the way out, not quietly despawned - that is \
             what makes it burst"
        );
        assert_eq!(destroy_events(&app), 1, "exactly one OnDestroyed");
        assert_eq!(defeat_events(&app), 1, "exactly one OnDefeated");
    }

    /// The peel is progressive: a chain-shaped remnant comes apart from both
    /// ends inward over several frames, not all at once in the collapse frame.
    #[test]
    fn a_collapsing_ship_peels_apart_over_several_frames() {
        let mut app = ghost_app();
        // Six sections in a line, each shot down to four percent: 24 of a pinned
        // 600 is under the default threshold with the whole chain still
        // standing, so the remnant that collapses is the entire ship.
        let (root, sections) = spawn_ship(&mut app, 6);
        for section in &sections {
            hit(&mut app, *section, 96.0);
        }

        let mut destroyed_per_frame = Vec::new();
        let mut seen = destroyed_count(&app);
        for _ in 0..12 {
            app.update();
            let total = destroyed_count(&app);
            destroyed_per_frame.push(total - seen);
            seen = total;
        }

        assert!(
            !app.world().entities().contains(root),
            "the peel has to finish the ship off"
        );
        for section in &sections {
            assert!(was_destroyed(&app, *section), "every section bursts");
        }
        let peeling_frames = destroyed_per_frame
            .iter()
            .filter(|destroyed| **destroyed > 0)
            .count();
        assert!(
            peeling_frames > 1,
            "a chain must come apart over several frames, not vanish in one: \
             {destroyed_per_frame:?}"
        );
        assert!(
            destroyed_per_frame.iter().all(|destroyed| *destroyed < 6),
            "no single frame may take the whole chain: {destroyed_per_frame:?}"
        );
    }

    /// THE HAZARD, the control half. Disabling every section of a RING is not
    /// enough on its own: nothing in it is ever a leaf, so the ordinary chain
    /// destroys nothing, no section leaves the root's sum, and the ship would
    /// hang there as an immortal disabled hulk. Same app, same rig as the test
    /// below - the only difference is that this ship never crosses its
    /// threshold, so the collapse cascade (and its no-progress override) never
    /// runs on it.
    #[test]
    fn the_leaf_rule_alone_cannot_take_a_ring_apart() {
        let mut app = ghost_app();
        let (root, sections) = spawn_ring_ship(&mut app);
        for section in &sections {
            app.world_mut()
                .entity_mut(*section)
                .insert(IntegrityDisabledMarker);
        }

        for _ in 0..20 {
            app.update();
        }

        assert_eq!(
            destroyed_count(&app),
            0,
            "with no leaf to start on, the chain reaction never starts"
        );
        for section in &sections {
            assert!(
                app.world().entities().contains(*section),
                "every section of the ring is still standing"
            );
        }
        assert!(
            app.world().entities().contains(root),
            "and the root outlives them all - the hulk the override exists for"
        );
    }

    /// THE HAZARD, the real half: a ring-shaped remnant that DOES collapse is
    /// drained completely by the no-progress override and still fires its
    /// events exactly once.
    #[test]
    fn a_ring_shaped_remnant_still_collapses_completely() {
        let mut app = ghost_app();
        let (root, sections) = spawn_ring_ship(&mut app);
        // 16 of a pinned 400 with all four sections alive and still mated.
        for section in &sections {
            hit(&mut app, *section, 96.0);
        }

        assert!(
            root_dead(&mut app, root, 20),
            "a leafless wreck must still die"
        );
        for section in &sections {
            assert!(
                was_destroyed(&app, *section),
                "every section of the ring is destroyed, none left behind"
            );
        }
        assert_eq!(defeat_events(&app), 1, "exactly one OnDefeated");
        assert_eq!(destroy_events(&app), 1, "exactly one OnDestroyed");
    }

    /// A ship whose sections are disabled progressively can still be a
    /// combatant for a few frames, so the neutralize path fires the unified
    /// defeat edge BEFORE the root dies. It must not fire a second time when
    /// it does.
    #[test]
    fn an_armed_ship_that_collapses_is_defeated_exactly_once() {
        let mut app = ghost_app();
        let (root, sections) = spawn_ship(&mut app, 4);
        app.world_mut()
            .entity_mut(sections[1])
            .insert(TurretSectionMarker);
        for _ in 0..3 {
            app.update();
        }

        // 16 of a pinned 400, gun included: the ship collapses while it is
        // still armed.
        for section in &sections {
            hit(&mut app, *section, 96.0);
        }

        assert!(root_dead(&mut app, root, 20));
        assert_eq!(
            defeat_events(&app),
            1,
            "neutralization and destruction are the same defeat, counted once"
        );
        assert_eq!(destroy_events(&app), 1, "exactly one OnDestroyed");
    }

    /// A ship taken apart the ordinary way, never crossing its threshold, is
    /// untouched by any of this: healthy sections are not disabled behind its
    /// back, and it still dies exactly once when the last one goes.
    #[test]
    fn a_ship_dismantled_without_collapsing_is_unaffected() {
        let mut app = ghost_app();
        let (root, sections) = spawn_ship(&mut app, 3);
        app.world_mut()
            .entity_mut(root)
            .insert(StructuralCollapseThreshold::new(0.0));
        settle(&mut app);

        hit(&mut app, sections[0], 100.0);
        for _ in 0..5 {
            app.update();
        }

        assert!(
            app.world().get::<StructuralCollapseMarker>(root).is_none(),
            "two thirds of a hull is not a collapse at threshold 0"
        );
        for section in &sections[1..] {
            assert!(
                app.world()
                    .get::<IntegrityDisabledMarker>(*section)
                    .is_none(),
                "an undamaged section keeps working"
            );
            assert!(
                app.world().get::<Health>(*section).unwrap().current > 99.0,
                "and keeps its health"
            );
        }

        hit(&mut app, sections[1], 100.0);
        for _ in 0..5 {
            app.update();
        }
        hit(&mut app, sections[2], 100.0);

        assert!(root_dead(&mut app, root, 10));
        assert_eq!(destroy_events(&app), 1, "exactly one OnDestroyed");
        assert_eq!(defeat_events(&app), 1, "exactly one OnDefeated");
    }

    /// The structural hole: the last section is REMOVED without the damage
    /// path (direct destroy - the shape of any future detach/scripted
    /// removal). The aggregate recomputes to zero, but no bubble ever
    /// reaches the root, so nothing marks it - the reported 0-HP ghost.
    #[test]
    fn last_section_destroyed_without_damage_still_kills_the_ship() {
        let mut app = ghost_app();
        let (root, sections) = spawn_ship(&mut app, 2);

        hit(&mut app, sections[0], 100.0);
        for _ in 0..5 {
            app.update();
        }
        // Bypass health entirely: destroy the survivor the way a scripted
        // removal / detach would.
        app.world_mut()
            .entity_mut(sections[1])
            .insert(IntegrityDestroyMarker);

        assert!(
            root_dead(&mut app, root, 10),
            "a ship with no living sections is dead, however the last one went"
        );
        assert_eq!(
            destroy_events(&app),
            1,
            "the backstop kills the root exactly once, not zero, not twice"
        );
    }

    /// Damage landing on the ROOT body directly is overwritten by the next
    /// recompute (the aggregate mirrors sections, nothing else); the ship
    /// must still die exactly once when its sections then go, with the direct
    /// hit and the recompute interleaved.
    #[test]
    fn direct_root_damage_interleaved_with_the_recompute_still_kills_cleanly() {
        let mut app = ghost_app();
        let (root, sections) = spawn_ship(&mut app, 2);

        hit(&mut app, root, 50.0);
        for _ in 0..3 {
            app.update(); // recompute overwrites the direct dent
        }
        assert_eq!(
            app.world().get::<Health>(root).unwrap().current,
            200.0,
            "delivery guard: the recompute owns the root's number again"
        );

        hit(&mut app, sections[0], 100.0);
        for _ in 0..5 {
            app.update();
        }
        hit(&mut app, sections[1], 100.0);

        assert!(
            root_dead(&mut app, root, 10),
            "the interleaved direct dent must not confuse the kill"
        );
        assert_eq!(destroy_events(&app), 1, "exactly one OnDestroyed");
    }

    /// The separation rule itself, over the range of fragments the fleet makes:
    /// a cockpit-sized piece takes the floor, and everything big enough to need
    /// longer than two seconds to clear itself is given the speed that clears
    /// it in two.
    #[test]
    fn a_fragment_leaves_at_the_speed_its_own_size_asks_for() {
        let floor = SEVER_MIN_SEPARATION_SPEED.to_engine();
        // A single unit-cube section reaches less than a world unit, so nothing
        // its size asks for beats the floor.
        assert_eq!(sever_separation_speed(0.87), floor);
        assert_eq!(sever_separation_speed(0.0), floor);
        // The crossover is the envelope the floor already clears in two
        // seconds: 20 m.
        assert_eq!(
            sever_separation_speed(Meters(20.0).to_engine()),
            floor,
            "the floor and the rule have to meet, not step"
        );
        // Half a carrier - 182 m of envelope on the shipped hull - leaves at
        // 91 m/s and is clear of what it left in two seconds, where the flat
        // floor took eighteen.
        let carrier_half = Meters(182.0).to_engine();
        let speed = sever_separation_speed(carrier_half);
        assert!(
            (MetersPerSecond::from_engine(speed) - MetersPerSecond(91.0)).abs()
                < MetersPerSecond(0.5),
            "a carrier half leaves at 91 m/s, got {:?}",
            MetersPerSecond::from_engine(speed)
        );
        assert!(
            (carrier_half / speed - SEVER_CLEARANCE_SECS).abs() < 0.01,
            "and clears its own envelope in {SEVER_CLEARANCE_SECS} s"
        );
        // Monotone in between, so no size is served worse than a smaller one.
        let mut last = 0.0;
        for envelope in [0.0, 1.0, 2.0, 4.0, 8.0, 18.2] {
            let speed = sever_separation_speed(envelope);
            assert!(speed >= last, "{envelope} went backwards");
            last = speed;
        }
    }
}
