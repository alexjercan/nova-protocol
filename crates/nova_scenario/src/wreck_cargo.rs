//! Cargo a beaten ship leaves: its hold and the parts of its lost sections,
//! as a few cargo canisters.
//!
//! A destroyed section drops no canister. Its share of build parts,
//! [`section_strip_parts_at`] of its recipe (`floor(strip_yield * count)`
//! of each part, at least one unit of its `strip_keep` part; a part that
//! rounds down to zero gives nothing), goes into the [`ShipSalvage`] pool of
//! the body it hangs off: its ship root, or the severed wreck fragment it was
//! cut onto. A fragment's pool
//! drops where its last section dies. A ship's pool pays out whole in one
//! of three ways:
//!
//! - a destroyed ship root ([`IntegrityDestroyMarker`], once per entity)
//!   drops every stack still in its hold with its whole pool, and a
//!   destroyed station root also drops the player's [`StationStorage`], so
//!   the stored items outlive the station;
//! - a neutralized AI ship drops its pool once ([`release_salvage`]), and
//!   an Enemy one with no live docking port surrenders its hold into the
//!   same drop;
//! - a whole-hull strip puts the pool in the stripping ship's hold with the
//!   berth's parts (`plan_strip_step`, in the Inventory pane's strip).
//!
//! A section dies before its ship root does: a structural collapse peels
//! every section first, and the root dies only with no section standing.
//! The observer that pools a section's parts runs before the root's own, so
//! a ship destroyed whole leaves one drop holding everything.
//!
//! One drop's stacks pack together into a few mixed canisters of whole items
//! by [`CargoCanister::pack_wreck`]. A ship's drops share one budget of
//! [`SHIP_DROP_MAX_CANISTERS`]: its pool counts the canisters its neutralize
//! drops packed, and its destruction drop packs into what is left, at least
//! one ([`ShipSalvage::canister_budget`]), so a kill is quick to loot.
//! Separate drops never share a canister. The
//! canisters wait in a [`MinedOreDrop`](crate::mining::MinedOreDrop) at the
//! dead body's position, under the parent its ship root had, so a sector
//! retirement freezes it. The mining ejector
//! ([`MiningPlugin`](crate::mining::MiningPlugin)) lets them out one at a
//! time from one birth point, each as soon as the last one cleared it, so
//! they leave in a short line along the root's up. A neutralize drop off a
//! hull that lives on carries the hull's velocity at that point
//! ([`MinedDropDrift`]) and hands it to every canister, so a moving hull does
//! not ram its own salvage. Each canister takes its id from
//! `CargoCanisterIdAllocator` at birth, so a waiting drop and a born canister
//! both freeze, thaw and save like mined ore.
//!
//! The latches are saved ship state: the pool with its canister count, the
//! hold and [`SalvageReleasedMarker`] save and load with the ship and the drop saves
//! like any other, so a Load never pays out twice and never loses the pool.

use std::collections::BTreeMap;

use avian3d::prelude::{AngularVelocity, ComputedCenterOfMass, LinearVelocity};
use bevy::prelude::*;
use nova_events::prelude::EntityId;
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;

use crate::mining::{ore_drop, MinedCanisterQueue, MinedDropDrift};

/// `WreckCargoPlugin`.
pub mod prelude {
    pub use super::WreckCargoPlugin;
}

/// Pool a destroyed section's parts share on its body, dropping a wreck
/// fragment's pool with its last section, or drop a destroyed ship's hold
/// and pool, with a station's player storage.
///
/// # Panics
///
/// On a destroyed section whose parent carries no [`ShipSalvage`]: every
/// section hangs off a ship root or a wreck fragment, and both require the
/// pool.
#[expect(
    clippy::type_complexity,
    reason = "the dying body's pose, owner, recipe, hold and storage"
)]
#[expect(
    clippy::too_many_arguments,
    reason = "the dying body, the pools, the fragments and their standing sections"
)]
fn drop_wreck_cargo(
    add: On<Add<IntegrityDestroyMarker>>,
    mut commands: Commands,
    q_dying: Query<(
        &GlobalTransform,
        Option<&ChildOf>,
        Option<&SectionBuildConfig>,
        Option<&ShipInventory>,
        Option<&StationStorage>,
        Option<&EntityId>,
        Has<StationMarker>,
    )>,
    mut q_pools: Query<&mut ShipSalvage>,
    q_fragments: Query<(&Children, Option<&ChildOf>), With<ShipWreckFragmentMarker>>,
    q_standing: Query<(), (With<SectionMarker>, Without<IntegrityDestroyMarker>)>,
    q_frames: Query<&GlobalTransform>,
    items: Option<Res<GameItems>>,
    assembly: (Option<Res<GameRecipes>>, Option<Res<GameSalvageConsts>>),
    nova: Option<Res<ActiveEngineRules>>,
) {
    let entity = add.entity;
    let Ok((frame, child_of, build, hold, storage, id, station)) = q_dying.get(entity) else {
        return;
    };
    let parent = child_of.map(ChildOf::parent);
    let Some(hold) = hold else {
        let Some(SectionBuildConfig(config)) = build else {
            return;
        };
        let root = parent.unwrap_or_else(|| {
            panic!("drop_wreck_cargo: destroyed section {entity:?} hangs off no ship root")
        });
        let mut pool = q_pools.get_mut(root).unwrap_or_else(|_| {
            panic!("drop_wreck_cargo: section {entity:?} hangs off {root:?}, which has no pool")
        });
        if let Some(recipe) = assembly
            .0
            .as_deref()
            .and_then(|recipes| recipes.section_recipe(&config.base.id))
        {
            let strip_yield = config.base.strip_yield.unwrap_or_else(|| {
                assembly
                    .1
                    .as_deref()
                    .expect("assembly requires salvage constants")
                    .0
                    .default_strip_yield as f32
            });
            for (item, count) in section_strip_parts_at(
                &recipe.inputs,
                strip_yield,
                config.base.strip_keep.as_ref(),
                1.0,
            ) {
                pool.add(item, count);
            }
        }
        // A fragment has no hold and no destruction of its own: it goes
        // when its last section does, and its pool with that section.
        let Ok((sections, fragment_parent)) = q_fragments.get(root) else {
            return;
        };
        let last = !sections
            .iter()
            .any(|section| section != entity && q_standing.contains(section));
        if !last || pool.is_empty() {
            return;
        }
        let budget = pool.canister_budget();
        let stacks = pool.take_all();
        let items =
            items.expect("drop_wreck_cargo: a wreck fragment pooled items but no GameItems");
        debug!(
            "drop_wreck_cargo: wreck fragment {root:?} dropped {} item stacks with its last \
             section {entity:?}",
            stacks.len()
        );
        let owner = fragment_parent.and_then(|&ChildOf(owner)| {
            q_frames
                .get(owner)
                .ok()
                .map(|owner_frame| (owner, *owner_frame))
        });
        spawn_cargo_drop(
            &mut commands,
            &items,
            &stacks,
            budget,
            frame.translation(),
            frame.rotation() * Vec3::Y,
            owner,
            None,
        );
        return;
    };
    if !station
        && !nova
            .as_deref()
            .is_some_and(|rules| rules.ejects_ship_cargo_on_destroy(id.map(|id| id.0.as_str())))
    {
        return;
    }
    // A station or ship root carries its pool; the budget left after its
    // neutralize drop caps this one.
    let (mut stacks, budget) = q_pools
        .get_mut(entity)
        .map(|mut pool| (pool.take_all(), pool.canister_budget()))
        .unwrap_or_else(|_| (BTreeMap::new(), SHIP_DROP_MAX_CANISTERS));
    for (item, count) in hold
        .stacks()
        .chain(storage.into_iter().flat_map(StationStorage::stacks))
    {
        *stacks.entry(item.clone()).or_default() += count;
    }
    if stacks.is_empty() {
        return;
    }
    let items = items.expect("drop_wreck_cargo: a destroyed body holds items but no GameItems");
    debug!(
        "drop_wreck_cargo: {entity:?} dropped {} item stacks at {}",
        stacks.len(),
        frame.translation()
    );
    let owner = parent.and_then(|owner| {
        q_frames
            .get(owner)
            .ok()
            .map(|owner_frame| (owner, *owner_frame))
    });
    spawn_cargo_drop(
        &mut commands,
        &items,
        &stacks,
        budget,
        frame.translation(),
        frame.rotation() * Vec3::Y,
        owner,
        None,
    );
}

/// Spawn one drop of `stacks` in at most `max_canisters` canisters at world
/// point `at`, its canisters leaving along `normal`, under `owner` (the
/// sector and its frame) when there is one, handing `drift` to every
/// canister. Returns how many canisters it packed.
#[expect(
    clippy::too_many_arguments,
    reason = "the stacks, their budget, the pose, the sector and the drift of one drop"
)]
fn spawn_cargo_drop(
    commands: &mut Commands,
    items: &GameItems,
    stacks: &BTreeMap<ItemDesignId, u32>,
    max_canisters: usize,
    at: Vec3,
    normal: Vec3,
    owner: Option<(Entity, GlobalTransform)>,
    drift: Option<MinedDropDrift>,
) -> usize {
    let canisters = CargoCanister::pack_wreck(items, stacks, max_canisters);
    let packed = canisters.len();
    let queue = MinedCanisterQueue::leaving(canisters, Vec3::ZERO, normal)
        .expect("every stack above zero packs into a canister");
    let pose = GlobalTransform::from(Transform::from_translation(at));
    let mut drop = match owner {
        Some((owner, owner_frame)) => commands.spawn((
            ore_drop(queue),
            pose.reparented_to(&owner_frame),
            pose,
            ChildOf(owner),
        )),
        None => commands.spawn((ore_drop(queue), pose.compute_transform(), pose)),
    };
    if let Some(drift) = drift {
        drop.insert(drift);
    }
    packed
}

/// Pay out a neutralized AI ship's salvage: once, the first frame it is
/// neutralized, its whole pool, latched by [`SalvageReleasedMarker`]; and
/// while it is an Enemy with no live docking port, its whole hold too, as a
/// surrender, latched by the emptied hold. Both leave in one drop. The drop
/// stands on the hull's up axis, at its containment radius from its centre
/// of mass, so the first canister is born one unit clear of every section,
/// and the drop hands the hull's velocity at that point to every canister.
/// A port that goes inactive or is shot off later surrenders the hold then,
/// with whatever the pool gathered since. A hull with no section standing
/// is a kill in progress and pays nothing here: its destruction drops the
/// pool and the hold together.
#[expect(
    clippy::type_complexity,
    reason = "the beaten hull's side, hold, pool, latch, pose, size, motion, sector and sections"
)]
fn release_salvage(
    mut commands: Commands,
    mut q_beaten: Query<
        (
            Entity,
            &Allegiance,
            (
                &mut ShipInventory,
                &mut ShipSalvage,
                Has<SalvageReleasedMarker>,
            ),
            &GlobalTransform,
            &ComputedCenterOfMass,
            &HullEnvelopeRadius,
            (&LinearVelocity, &AngularVelocity),
            (Option<&ChildOf>, Option<&Children>),
        ),
        (
            With<AISpaceshipMarker>,
            With<NeutralizedMarker>,
            Without<StationMarker>,
            Without<IntegrityDestroyMarker>,
        ),
    >,
    q_ports: Query<&ChildOf, (With<DockingSectionMarker>, Without<SectionInactiveMarker>)>,
    q_standing: Query<(), (With<SectionMarker>, Without<IntegrityDestroyMarker>)>,
    q_frames: Query<&GlobalTransform>,
    items: Option<Res<GameItems>>,
) {
    for (
        root,
        side,
        (mut hold, mut pool, released),
        frame,
        centre_of_mass,
        envelope,
        (linear, angular),
        (child_of, children),
    ) in &mut q_beaten
    {
        let standing = children
            .is_some_and(|children| children.iter().any(|child| q_standing.contains(child)));
        if !standing {
            continue;
        }
        let surrender = *side == Allegiance::Enemy
            && !hold.is_empty()
            && !q_ports.iter().any(|mount| mount.parent() == root);
        if released && !surrender {
            continue;
        }
        if !released {
            commands.entity(root).insert(SalvageReleasedMarker);
        }
        let mut stacks = if pool.is_empty() {
            BTreeMap::new()
        } else {
            pool.take_all()
        };
        if surrender {
            let held: Vec<(ItemDesignId, u32)> = hold
                .stacks()
                .map(|(item, count)| (item.clone(), count))
                .collect();
            for (item, count) in held {
                hold.remove(&item, count);
                *stacks.entry(item).or_default() += count;
            }
        }
        if stacks.is_empty() {
            continue;
        }
        let items = items
            .as_deref()
            .expect("release_salvage: a beaten hull holds items but no GameItems");
        let centre = frame.transform_point(centre_of_mass.0);
        let up = frame.rotation() * Vec3::Y;
        let at = centre + up * envelope.0;
        let drift = MinedDropDrift(rigid_body_point_velocity(linear.0, angular.0, centre, at));
        let owner = child_of.and_then(|&ChildOf(owner)| {
            q_frames
                .get(owner)
                .ok()
                .map(|owner_frame| (owner, *owner_frame))
        });
        debug!(
            "release_salvage: {root:?} dropped {} item stacks at {at} (surrender: {surrender})",
            stacks.len()
        );
        let packed = spawn_cargo_drop(
            &mut commands,
            items,
            &stacks,
            pool.canister_budget(),
            at,
            up,
            owner,
            Some(drift),
        );
        pool.record_drop(packed);
    }
}

/// Adds the cargo drops of destroyed and neutralized ships and the pool a
/// lost section's parts wait in. The drops are
/// [`MinedOreDrop`](crate::mining::MinedOreDrop)s, which `MiningPlugin`'s
/// ejector drains, so an app adds both, as `NovaScenarioPlugin` does.
#[derive(Default, Clone, Debug)]
pub struct WreckCargoPlugin;

impl Plugin for WreckCargoPlugin {
    fn build(&self, app: &mut App) {
        trace!("WreckCargoPlugin: build");

        app.add_observer(drop_wreck_cargo);
        app.add_systems(Update, release_salvage);
    }
}

#[cfg(test)]
mod tests;
