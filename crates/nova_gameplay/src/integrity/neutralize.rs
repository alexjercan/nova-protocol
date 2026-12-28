//! Combat neutralization has one rule: a hull is out of the fight when it has
//! no working weapon and no working thruster left, and damage took at least
//! one of them. A disarmed ship that still has a thruster can run, and a ship
//! without thrusters still shoots. The flight computer plays no part: its
//! guns still fire without it. Unlike a destroyed hull (see [`explode`]),
//! a neutralized hull stays in the world. This module inserts [`NeutralizedMarker`]
//! and fires [`OnNeutralizedEvent`] so scenarios can treat it as defeated.
//!
//! For an AI ship the marker is one-way. For the player ship it is a live
//! verdict: [`restore_neutralized`] removes it the frame the rule
//! ([`neutralize_verdict`]) stops holding, after a field, station or rescue
//! rebuild, so AI targets the player again. [`DefeatedMarker`] stays. A
//! player neutralized again later fires [`OnNeutralizedEvent`] again but no
//! second `OnDefeated`; while the rule holds the marker stays and nothing
//! fires twice.
//!
//! It does NOT know about AI. Taking a neutralized enemy out of combat is the
//! AI's own reaction to [`NeutralizedMarker`] landing (`input::ai`), which is
//! what keeps this module free of the AI vocabulary.
//!
//! The "was armed" guard ([`WasArmedCombatant`]) and its thruster-side
//! sibling ([`HadThruster`]) record working capability, not just sections
//! present. Voluntary removal can retire a capability without a defeat.
//! Fitting a working replacement makes that capability vulnerable again.
//!
//! [`explode`]: super::explode

use bevy::prelude::*;
use nova_events::prelude::{CommandsGameEventExt, *};

use super::{core::prelude::*, health::prelude::HealthZeroMarker};
use crate::prelude::{
    DerelictShipMarker, PlayerSpaceshipMarker, RailgunSectionMarker, SectionInactiveMarker,
    SpaceshipRootMarker, ThrusterSectionMarker, TorpedoSectionMarker, TurretSectionMarker,
};

/// Defeat and neutralization state markers.
pub mod prelude {
    pub use super::{
        neutralize_verdict, rebase_defeat_for_refit, DefeatedMarker, HadThruster, NeutralizeFacts,
        NeutralizedMarker, WasArmedCombatant,
    };
}

/// Marks a ship that has already crossed the unified scenario defeat edge.
/// Persists on a neutralized wreck so later physical destruction cannot fire
/// `OnDefeated` twice.
#[derive(Component, Debug, Clone, Copy, Default, Reflect)]
#[reflect(Component)]
pub struct DefeatedMarker;

/// Marks a ship root that has been NEUTRALIZED: it has no working weapon and
/// no working thruster, and it once had one of them. The ship
/// stays in the world (a drifting wreck). On an AI ship it is inserted once
/// and never removed; on the player ship it comes off when the rule stops
/// holding ([`restore_neutralized`]). Its presence gates the detection system
/// so a ship is not neutralized twice while the rule holds.
#[derive(Component, Debug, Clone, Copy, Default, Reflect)]
#[reflect(Component)]
pub struct NeutralizedMarker;

/// Stamped when a root carries a working weapon. A combat loss keeps the
/// stamp; a voluntary refit that disarms the hull removes it. A root with the
/// stamp and no working weapon is a disarmed ship, which the AI makes run.
#[derive(Component, Debug, Clone, Copy, Default, Reflect)]
#[reflect(Component)]
pub struct WasArmedCombatant;

/// Stamped when a root carries a working thruster. A combat loss keeps the
/// stamp even after the last thruster despawns.
#[derive(Component, Debug, Clone, Copy, Default, Reflect)]
#[reflect(Component)]
pub struct HadThruster;

pub(super) struct NeutralizePlugin;

impl Plugin for NeutralizePlugin {
    fn build(&self, app: &mut App) {
        trace!("NeutralizePlugin: build");

        // The integrity pass runs first, but its observers can still queue
        // section disable or destruction. The verdict can lag one frame.
        app.add_systems(
            Update,
            (detect_neutralized, restore_neutralized)
                .chain()
                .after(IntegritySystems),
        );
    }
}

/// What the neutralize rule reads off a ship root and its sections.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NeutralizeFacts {
    /// The root carries [`WasArmedCombatant`].
    pub was_armed: bool,
    /// The root carries [`HadThruster`].
    pub had_thruster: bool,
    /// At least one weapon section is live and not inactive.
    pub working_weapon: bool,
    /// At least one thruster section is live and not inactive.
    pub working_thruster: bool,
}

/// Whether `facts` neutralize a ship: no working weapon and no working
/// thruster, on a hull that had at least one of the two. The one rule
/// [`detect_neutralized`] and [`restore_neutralized`] share.
pub fn neutralize_verdict(facts: NeutralizeFacts) -> bool {
    (facts.was_armed || facts.had_thruster) && !facts.working_weapon && !facts.working_thruster
}

/// The section query both passes read: weapon and thruster
/// sections, each with whether it is inactive.
type NeutralizeSection = (
    Has<SectionInactiveMarker>,
    Has<ThrusterSectionMarker>,
    Has<TurretSectionMarker>,
    Has<TorpedoSectionMarker>,
    Has<RailgunSectionMarker>,
);
type NeutralizeSectionFilter = Or<(
    With<TurretSectionMarker>,
    With<TorpedoSectionMarker>,
    With<RailgunSectionMarker>,
    With<ThrusterSectionMarker>,
)>;
type NeutralizeSectionQuery<'w, 's> = Query<'w, 's, NeutralizeSection, NeutralizeSectionFilter>;

#[derive(Default)]
struct WorkingSections {
    weapon: bool,
    thruster: bool,
}

impl WorkingSections {
    fn add(
        &mut self,
        (inactive, thruster, turret, torpedo, railgun): (bool, bool, bool, bool, bool),
    ) {
        if !inactive {
            self.weapon |= turret || torpedo || railgun;
            self.thruster |= thruster;
        }
    }
}

fn working_sections(children: &Children, q_section: &NeutralizeSectionQuery) -> WorkingSections {
    let mut working = WorkingSections::default();
    for child in children.iter() {
        if let Ok(section) = q_section.get(child) {
            working.add(section);
        }
    }
    working
}

/// Retire the capabilities that a voluntary refit takes off the hull.
/// Call immediately before despawning `section`, after validating that it
/// is a child of `root`. Do not use this for salvage or combat damage.
/// The same history stamps freeze and thaw with the hull, so an absent
/// capability does not turn into a combat loss on load.
///
/// # Panics
///
/// If `root` has no children.
pub fn rebase_defeat_for_refit(world: &mut World, root: Entity, section: Entity) {
    let hull = world.entity(root);
    if hull.contains::<NeutralizedMarker>() || hull.contains::<DerelictShipMarker>() {
        return;
    }
    let was_armed = hull.contains::<WasArmedCombatant>();
    let had_thruster = hull.contains::<HadThruster>();
    // A hit can zero a section before the integrity pass marks it inactive
    // or despawns it. Stripping that section must not forgive the hit.
    let mut sections = world
        .query_filtered::<NeutralizeSection, (NeutralizeSectionFilter, Without<HealthZeroMarker>)>(
        );
    let Ok(taken) = sections.get(world, section) else {
        return;
    };
    let mut removed = WorkingSections::default();
    removed.add(taken);
    let mut left = WorkingSections::default();
    let children = world
        .get::<Children>(root)
        .expect("refit hull has no children");
    for child in children.iter().filter(|&child| child != section) {
        if let Ok(part) = sections.get(world, child) {
            left.add(part);
        }
    }
    let armed_before = was_armed || left.weapon || removed.weapon;
    if neutralize_verdict(NeutralizeFacts {
        was_armed: armed_before,
        had_thruster,
        working_weapon: left.weapon || removed.weapon,
        working_thruster: left.thruster || removed.thruster,
    }) {
        // Damage can have crossed the defeat threshold before the detector ran.
        return;
    }
    // A voluntary removal of the last weapon or thruster also forgives the
    // damage that already took the other kind: this removal, not that damage,
    // is what leaves the hull with neither.
    let mut hull = world.entity_mut(root);
    if !left.weapon && (removed.weapon || removed.thruster && !left.thruster) {
        hull.remove::<WasArmedCombatant>();
    }
    if !left.thruster && (removed.thruster || removed.weapon && !left.weapon) {
        hull.remove::<HadThruster>();
    }
}

/// Take [`NeutralizedMarker`] off the player ship the frame
/// [`neutralize_verdict`] stops holding for it: a rebuilt gun or
/// thruster puts it back in the fight, and AI targets it again.
/// [`DefeatedMarker`] stays, so a later destruction fires no second
/// `OnDefeated`. AI ships keep the marker for good.
fn restore_neutralized(
    mut commands: Commands,
    q_root: Query<
        (Entity, &Children, Has<WasArmedCombatant>, Has<HadThruster>),
        (
            With<SpaceshipRootMarker>,
            With<PlayerSpaceshipMarker>,
            With<NeutralizedMarker>,
            Without<DerelictShipMarker>,
        ),
    >,
    q_section: NeutralizeSectionQuery,
) {
    for (root, children, was_armed, had_thruster) in &q_root {
        let WorkingSections {
            weapon: working_weapon,
            thruster: working_thruster,
        } = working_sections(children, &q_section);
        let neutralized = neutralize_verdict(NeutralizeFacts {
            was_armed,
            had_thruster,
            working_weapon,
            working_thruster,
        });
        if !neutralized {
            debug!("restore_neutralized: player ship {root:?} is back in the fight");
            commands.entity(root).try_remove::<NeutralizedMarker>();
        }
    }
}

/// Per-frame predicate: stamp what each ship root has had, then neutralize it
/// when [`neutralize_verdict`] holds. A hull that never had a weapon or a
/// thruster is never neutralized. A [`DerelictShipMarker`] root is skipped:
/// its sections spawned inactive, and a wreck was never in the fight.
fn detect_neutralized(
    mut commands: Commands,
    q_root: Query<
        (
            Entity,
            &Children,
            Option<&EntityId>,
            Option<&EntityTypeName>,
            Has<WasArmedCombatant>,
            Has<HadThruster>,
            Has<DefeatedMarker>,
        ),
        (
            With<SpaceshipRootMarker>,
            Without<NeutralizedMarker>,
            Without<DerelictShipMarker>,
        ),
    >,
    // A weapon section is a turret, torpedo or railgun. Every kind
    // `spaceship.rs` counts as arming a ship belongs in the query, or a hull
    // keeping one of them is called beaten while it still shoots. A destroyed
    // leaf section is despawned and so is simply absent from the children.
    q_section: NeutralizeSectionQuery,
) {
    for (root, children, id, type_name, was_armed, had_thruster, defeated) in &q_root {
        let WorkingSections {
            weapon: working_weapon,
            thruster: working_thruster,
        } = working_sections(children, &q_section);

        // History stamps. Both land even on a not-yet-armed hull: history is
        // history, whichever section attaches first. try_insert, for the
        // reason the neutralization write below states: the root can be
        // despawned earlier in this same command flush, and a history stamp
        // that missed its entity is not worth a panic.
        if !had_thruster && working_thruster {
            commands.entity(root).try_insert(HadThruster);
        }

        // An inactive spare cannot rearm a hull after voluntary removal.
        // Give a newly armed hull one frame before evaluating the rule.
        if !was_armed && working_weapon {
            commands.entity(root).try_insert(WasArmedCombatant);
            continue;
        }
        if neutralize_verdict(NeutralizeFacts {
            was_armed,
            had_thruster,
            working_weapon,
            working_thruster,
        }) {
            neutralize(&mut commands, root, id, type_name, defeated);
        }
    }
}

/// Stamps the unified defeat edge and the persistent wreck state, then fires
/// the scenario-facing signal, mirroring the destroy path's use of the ship's
/// scenario id/type name.
fn neutralize(
    commands: &mut Commands,
    root: Entity,
    id: Option<&EntityId>,
    type_name: Option<&EntityTypeName>,
    already_defeated: bool,
) {
    // The integrity root can be destroyed later in this same command flush.
    // A stale neutralization reaction must not turn that valid race into a panic.
    commands
        .entity(root)
        .try_insert((DefeatedMarker, NeutralizedMarker));

    if let (Some(id), Some(type_name)) = (id, type_name) {
        debug!(
            "detect_neutralized: entity {:?} neutralized (id: {:?}, type: {:?})",
            root, id, type_name
        );
        let defeated = OnDefeatedEventInfo {
            id: id.to_string(),
            type_name: type_name.to_string(),
        };
        if !already_defeated {
            commands.fire::<OnDefeatedEvent>(defeated.clone());
        }
        commands.fire::<OnNeutralizedEvent>(OnNeutralizedEventInfo {
            id: defeated.id,
            type_name: defeated.type_name,
        });
    } else {
        // A shipped scenario ship always carries both, so this is a
        // mis-spawned ship: mark it neutralized but leave a trace so the
        // silently-un-neutralized-at-the-scenario-layer case is diagnosable.
        debug!(
            "detect_neutralized: entity {:?} neutralized but has no EntityId/EntityTypeName - \
             no OnNeutralizedEvent fired",
            root
        );
    }
}

#[cfg(test)]
mod tests {
    use nova_events::prelude::GameEvent;

    use super::*;
    use crate::{
        integrity::health::prelude::Health,
        prelude::{ControllerSectionMarker, SectionMarker, ThrusterSectionMarker},
        test_support::unfinished_integrity_physics_app,
    };

    /// Records lifecycle event names in dispatch order.
    #[derive(Resource, Default)]
    struct FiredEvents(Vec<&'static str>);

    fn neutralize_app() -> App {
        let mut app = unfinished_integrity_physics_app();
        app.init_resource::<FiredEvents>();
        app.add_observer(|event: On<GameEvent>, mut fired: ResMut<FiredEvents>| {
            fired.0.push(event.name());
        });
        app.finish();
        app
    }

    fn fired(app: &App) -> &[&'static str] {
        &app.world().resource::<FiredEvents>().0
    }

    /// Spawn a ship root with `weapons` turret sections, `thrusters` thruster
    /// sections, `controllers` flight-computer sections and one always-intact
    /// hull section. Returns (root, weapons, thrusters, controllers, hull).
    fn spawn_ship(
        app: &mut App,
        weapons: usize,
        thrusters: usize,
        controllers: usize,
    ) -> (Entity, Vec<Entity>, Vec<Entity>, Vec<Entity>, Entity) {
        let root = app
            .world_mut()
            .spawn((
                SpaceshipRootMarker,
                EntityId::new("rig_ship"),
                EntityTypeName::new(SPACESHIP_TYPE_NAME),
            ))
            .id();
        let weapon_ents = (0..weapons)
            .map(|_| {
                app.world_mut()
                    .spawn((ChildOf(root), SectionMarker, TurretSectionMarker))
                    .id()
            })
            .collect();
        let thruster_ents = (0..thrusters)
            .map(|_| {
                app.world_mut()
                    .spawn((ChildOf(root), SectionMarker, ThrusterSectionMarker))
                    .id()
            })
            .collect();
        let controller_ents = (0..controllers)
            .map(|_| {
                app.world_mut()
                    .spawn((ChildOf(root), SectionMarker, ControllerSectionMarker))
                    .id()
            })
            .collect();
        // An intact hull section that is never touched, standing in for "hull
        // health notwithstanding".
        let hull = app
            .world_mut()
            .spawn((ChildOf(root), SectionMarker, Health::new(100.0)))
            .id();
        (root, weapon_ents, thruster_ents, controller_ents, hull)
    }

    /// Disable a section the way the integrity glue does for a destroyed
    /// non-leaf section, without touching hull health.
    fn disable(app: &mut App, section: Entity) {
        app.world_mut()
            .entity_mut(section)
            .insert(SectionInactiveMarker);
    }

    fn is_neutralized(app: &App, root: Entity) -> bool {
        app.world().entity(root).contains::<NeutralizedMarker>()
    }

    /// Every write this pass makes to a root is a `try_`, including the two
    /// history stamps, the arming stamp and the thruster stamp.
    ///
    /// The pass runs after `IntegritySystems`, and a destruction earlier in
    /// that same frame queues the root's despawn without applying it, so the
    /// stamp is written onto a root that will be gone by the time the buffers
    /// flush. `EntityCommands::insert` PANICS there, and a stamp that missed
    /// its entity costs nothing: a despawned root has no history to keep.
    #[test]
    fn a_root_despawned_in_the_same_flush_is_stamped_without_a_panic() {
        fn reap_every_root(
            mut commands: Commands,
            q_root: Query<Entity, With<SpaceshipRootMarker>>,
        ) {
            for root in &q_root {
                commands.entity(root).try_despawn();
            }
        }

        let mut app = neutralize_app();
        // The reaper runs first with the automatic sync points off, so its
        // despawn is still pending while the pass stamps the root - the same
        // pinning the audio teardown test uses.
        app.edit_schedule(Update, |schedule| {
            schedule.set_build_settings(bevy::ecs::schedule::ScheduleBuildSettings {
                auto_insert_apply_deferred: false,
                ..default()
            });
        });
        app.add_systems(Update, (reap_every_root, detect_neutralized).chain());
        // A first-frame root: never stamped, so this update writes BOTH the
        // arming stamp and the thruster stamp.
        let (root, ..) = spawn_ship(&mut app, 1, 1, 1);

        app.update();

        assert!(
            !app.world().entities().contains(root),
            "the reaper is the owner that wins: the root is gone"
        );
    }

    /// A neutralized player who gets a working gun back is in the fight
    /// again: the marker comes off, `DefeatedMarker` stays, and nothing
    /// fires while the rule held. Neutralized again, only `OnNeutralized`
    /// fires again.
    #[test]
    fn a_repaired_player_is_no_longer_neutralized_and_an_ai_ship_stays_neutralized() {
        let mut app = neutralize_app();
        let (player, player_guns, player_thrusters, ..) = spawn_ship(&mut app, 1, 1, 1);
        app.world_mut()
            .entity_mut(player)
            .insert(PlayerSpaceshipMarker);
        let (npc, npc_guns, npc_thrusters, ..) = spawn_ship(&mut app, 1, 1, 1);
        app.update();
        for section in [
            player_guns[0],
            player_thrusters[0],
            npc_guns[0],
            npc_thrusters[0],
        ] {
            disable(&mut app, section);
        }
        for _ in 0..3 {
            app.update();
        }
        assert!(is_neutralized(&app, player) && is_neutralized(&app, npc));
        assert_eq!(
            fired(&app).len(),
            4,
            "each ship fires OnDefeated and OnNeutralized once while the rule holds: {:?}",
            fired(&app)
        );

        for gun in [player_guns[0], npc_guns[0]] {
            app.world_mut()
                .entity_mut(gun)
                .remove::<SectionInactiveMarker>();
        }
        app.update();
        app.update();
        assert!(
            !is_neutralized(&app, player),
            "the player is back in the fight"
        );
        assert!(app.world().entity(player).contains::<DefeatedMarker>());
        assert!(is_neutralized(&app, npc), "an AI ship stays neutralized");
        assert_eq!(fired(&app).len(), 4, "a recovery fires nothing");

        disable(&mut app, player_guns[0]);
        app.update();
        app.update();
        assert!(is_neutralized(&app, player));
        assert_eq!(
            fired(&app)[4..],
            [OnNeutralizedEvent::name()],
            "a second neutralize fires OnNeutralized again and no second OnDefeated"
        );
    }

    /// The rule needs both: a ship keeping any weapon or any thruster is in
    /// the fight, whichever kind goes first, and a lost flight computer alone
    /// changes nothing.
    #[test]
    fn a_ship_is_neutralized_only_without_working_weapons_and_thrusters() {
        for weapons_first in [true, false] {
            let mut app = neutralize_app();
            let (root, turrets, thrusters, controllers, hull) = spawn_ship(&mut app, 1, 2, 1);
            let lance = app
                .world_mut()
                .spawn((ChildOf(root), SectionMarker, RailgunSectionMarker))
                .id();
            app.update();

            let weapons = [turrets[0], lance];
            let mut order = vec![controllers[0]];
            if weapons_first {
                order.extend(weapons);
                order.extend(&thrusters);
            } else {
                order.extend(&thrusters);
                order.extend(weapons);
            }
            let last = order.pop().unwrap();
            for section in order {
                disable(&mut app, section);
                app.update();
                app.update();
                assert!(
                    !is_neutralized(&app, root) && fired(&app).is_empty(),
                    "a working weapon or thruster is left (weapons first: {weapons_first})"
                );
            }

            disable(&mut app, last);
            for _ in 0..3 {
                app.update();
            }
            assert!(is_neutralized(&app, root), "neither kind is left");
            assert!(
                app.world().entity(hull).get::<Health>().unwrap().current > 0.0,
                "hull health is untouched by neutralization"
            );
            assert_eq!(
                fired(&app),
                [OnDefeatedEvent::name(), OnNeutralizedEvent::name()],
                "unified defeat precedes the detailed neutralization edge, once each"
            );
        }
    }

    /// A derelict spawns with its weapons and flight computer already
    /// inactive. It was never in the fight, so it is never neutralized and
    /// fires no defeat edge, while a normal armed ship beside it that loses
    /// its weapon still is.
    #[test]
    fn a_derelict_with_inactive_weapons_is_never_neutralized() {
        let mut app = neutralize_app();
        let (derelict, weapons, thrusters, controllers, _hull) = spawn_ship(&mut app, 1, 1, 1);
        app.world_mut()
            .entity_mut(derelict)
            .insert(DerelictShipMarker);
        for section in weapons.into_iter().chain(thrusters).chain(controllers) {
            disable(&mut app, section);
        }
        let (armed, armed_weapons, ..) = spawn_ship(&mut app, 1, 0, 1);

        app.update();
        disable(&mut app, armed_weapons[0]);
        app.update();
        app.update();

        assert!(
            !is_neutralized(&app, derelict),
            "a derelict must not be neutralized"
        );
        assert!(
            !app.world().entity(derelict).contains::<DefeatedMarker>(),
            "a derelict must not be defeated"
        );
        assert!(
            is_neutralized(&app, armed),
            "an armed ship that loses its weapon must still be neutralized"
        );
        assert_eq!(
            fired(&app),
            [OnDefeatedEvent::name(), OnNeutralizedEvent::name()],
            "only the armed ship fires the defeat and neutralization edges"
        );
    }

    /// An unarmed ship is out of the fight when it loses the last working
    /// thruster it once had; a spare thruster keeps it running.
    #[test]
    fn an_unarmed_ship_losing_its_last_thruster_is_neutralized() {
        let mut app = neutralize_app();
        // No weapon sections: an unarmed hull with two thrusters and a computer.
        let (root, _weapons, thrusters, _controllers, _hull) = spawn_ship(&mut app, 0, 2, 1);
        app.update();

        disable(&mut app, thrusters[0]);
        for _ in 0..3 {
            app.update();
        }
        assert!(
            !is_neutralized(&app, root),
            "a spare thruster keeps an unarmed ship running"
        );
        assert!(fired(&app).is_empty(), "and fires no defeat edge");

        disable(&mut app, thrusters[1]);
        app.update();
        assert!(
            is_neutralized(&app, root),
            "the LAST thruster dying takes an unarmed ship out of the fight"
        );
        assert_eq!(
            fired(&app),
            [OnDefeatedEvent::name(), OnNeutralizedEvent::name()],
            "unified defeat precedes the detailed neutralization edge"
        );
    }

    /// A hull that never had a weapon or a thruster (an unarmed station) is
    /// never neutralized, also not by the loss of its flight computer. An
    /// emplacement or an armed station has no thruster, so its last weapon
    /// decides.
    #[test]
    fn a_hull_without_thrusters_is_neutralized_by_its_last_weapon_only() {
        let mut app = neutralize_app();
        let (unarmed, _, _, unarmed_controllers, _) = spawn_ship(&mut app, 0, 0, 1);
        let (armed, weapons, _, controllers, _) = spawn_ship(&mut app, 2, 0, 1);
        app.update();

        for section in [unarmed_controllers[0], controllers[0], weapons[0]] {
            disable(&mut app, section);
        }
        for _ in 0..3 {
            app.update();
        }
        assert!(!is_neutralized(&app, armed), "one weapon still works");

        disable(&mut app, weapons[1]);
        app.update();
        assert!(is_neutralized(&app, armed), "the last weapon is gone");
        assert!(
            !is_neutralized(&app, unarmed),
            "a hull that never fought or ran is never neutralized"
        );
    }

    /// Damage took the guns, then the owner takes the last thruster off: the
    /// removal is no combat loss, so the hull is not neutralized. The same
    /// holds the other way round.
    #[test]
    fn a_refit_that_takes_the_last_working_part_is_no_defeat() {
        for strip_thruster in [true, false] {
            let mut app = neutralize_app();
            let (root, weapons, thrusters, ..) = spawn_ship(&mut app, 1, 1, 1);
            app.update();
            let (lost, taken) = if strip_thruster {
                (weapons[0], thrusters[0])
            } else {
                (thrusters[0], weapons[0])
            };
            disable(&mut app, lost);
            app.update();

            rebase_defeat_for_refit(app.world_mut(), root, taken);
            app.world_mut().entity_mut(taken).despawn();
            for _ in 0..3 {
                app.update();
            }
            assert!(!is_neutralized(&app, root) && fired(&app).is_empty());
        }
    }
}
