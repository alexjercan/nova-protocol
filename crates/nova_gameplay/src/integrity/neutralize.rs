//! Combat neutralization has two rules. An armed hull is out of the fight
//! when damage takes its last working weapon or flight computer. An unarmed
//! hull falls when damage takes its last working thruster or, for a station,
//! its last working flight computer. Unlike a destroyed hull (see [`explode`]),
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
    ControllerSectionMarker, DerelictShipMarker, PlayerSpaceshipMarker, RailgunSectionMarker,
    SectionInactiveMarker, SpaceshipRootMarker, StationMarker, ThrusterSectionMarker,
    TorpedoSectionMarker, TurretSectionMarker,
};

/// Defeat and neutralization state markers.
pub mod prelude {
    pub use super::{
        neutralize_verdict, rebase_defeat_for_refit, DefeatedMarker, HadFlightComputer,
        HadThruster, NeutralizeFacts, NeutralizedMarker, WasArmedCombatant,
    };
}

/// Marks a ship that has already crossed the unified scenario defeat edge.
/// Persists on a neutralized wreck so later physical destruction cannot fire
/// `OnDefeated` twice.
#[derive(Component, Debug, Clone, Copy, Default, Reflect)]
#[reflect(Component)]
pub struct DefeatedMarker;

/// Marks a ship root that has been NEUTRALIZED - either it was an armed
/// combatant and now has zero working weapon sections, or lost the flight
/// computer it once had (no brain: nothing aims or flies the ship); or it was
/// an unarmed hull and lost the last working thruster it once had. The ship
/// stays in the world (a drifting wreck). On an AI ship it is inserted once
/// and never removed; on the player ship it comes off when the rule stops
/// holding ([`restore_neutralized`]). Its presence gates the detection system
/// so a ship is not neutralized twice while the rule holds.
#[derive(Component, Debug, Clone, Copy, Default, Reflect)]
#[reflect(Component)]
pub struct NeutralizedMarker;

/// Stamped when a root carries a working weapon. A `WasArmedCombatant` root
/// uses the armed defeat rule until voluntary refit disarms it; otherwise
/// the root uses the unarmed rule.
#[derive(Component, Debug, Clone, Copy, Default, Reflect)]
#[reflect(Component)]
pub struct WasArmedCombatant;

/// Stamped when a root carries a working flight computer. A combat loss
/// keeps the stamp even after the last computer despawns.
#[derive(Component, Debug, Clone, Copy, Default, Reflect)]
#[reflect(Component)]
pub struct HadFlightComputer;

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
    /// The root carries [`HadFlightComputer`].
    pub had_computer: bool,
    /// The root carries [`HadThruster`].
    pub had_thruster: bool,
    /// The root is a [`StationMarker`] station.
    pub station: bool,
    /// At least one weapon section is live and not inactive.
    pub working_weapon: bool,
    /// At least one flight computer section is live and not inactive.
    pub working_computer: bool,
    /// At least one thruster section is live and not inactive.
    pub working_thruster: bool,
}

/// Whether `facts` neutralize a ship. Armed: no working weapon, or a lost
/// computer it had. Unarmed: a lost last thruster it had, or, for a station,
/// a lost computer it had. The one rule [`detect_neutralized`] and
/// [`restore_neutralized`] share.
pub fn neutralize_verdict(facts: NeutralizeFacts) -> bool {
    let brain_dead = facts.had_computer && !facts.working_computer;
    if facts.was_armed {
        !facts.working_weapon || brain_dead
    } else {
        (facts.had_thruster && !facts.working_thruster) || (facts.station && brain_dead)
    }
}

/// The section query both passes read: weapon, computer and thruster
/// sections, each with whether it is inactive.
type NeutralizeSection = (
    Has<SectionInactiveMarker>,
    Has<ControllerSectionMarker>,
    Has<ThrusterSectionMarker>,
    Has<TurretSectionMarker>,
    Has<TorpedoSectionMarker>,
    Has<RailgunSectionMarker>,
);
type NeutralizeSectionFilter = Or<(
    With<TurretSectionMarker>,
    With<TorpedoSectionMarker>,
    With<RailgunSectionMarker>,
    With<ControllerSectionMarker>,
    With<ThrusterSectionMarker>,
)>;
type NeutralizeSectionQuery<'w, 's> = Query<'w, 's, NeutralizeSection, NeutralizeSectionFilter>;

#[derive(Default)]
struct WorkingSections {
    weapon: bool,
    computer: bool,
    thruster: bool,
}

impl WorkingSections {
    fn add(
        &mut self,
        (inactive, computer, thruster, turret, torpedo, railgun): (
            bool,
            bool,
            bool,
            bool,
            bool,
            bool,
        ),
    ) {
        if !inactive {
            self.weapon |= turret || torpedo || railgun;
            self.computer |= computer;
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
    let had_computer = hull.contains::<HadFlightComputer>();
    let had_thruster = hull.contains::<HadThruster>();
    let station = hull.contains::<StationMarker>();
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
        had_computer,
        had_thruster,
        station,
        working_weapon: left.weapon || removed.weapon,
        working_computer: left.computer || removed.computer,
        working_thruster: left.thruster || removed.thruster,
    }) {
        // Damage can have crossed the defeat threshold before the detector ran.
        return;
    }
    let disarmed = removed.weapon && !left.weapon;
    let mut hull = world.entity_mut(root);
    if disarmed {
        hull.remove::<WasArmedCombatant>();
    }
    if removed.computer && !left.computer {
        hull.remove::<HadFlightComputer>();
    }
    if (removed.thruster || disarmed) && !left.thruster {
        // Disarming selects the unarmed rule. Do not count thruster damage
        // that the armed rule had already ignored as a new combat loss.
        hull.remove::<HadThruster>();
    }
}

/// Take [`NeutralizedMarker`] off the player ship the frame
/// [`neutralize_verdict`] stops holding for it: a rebuilt gun, computer or
/// thruster puts it back in the fight, and AI targets it again.
/// [`DefeatedMarker`] stays, so a later destruction fires no second
/// `OnDefeated`. AI ships keep the marker for good.
fn restore_neutralized(
    mut commands: Commands,
    q_root: Query<
        (
            Entity,
            &Children,
            Has<WasArmedCombatant>,
            Has<HadFlightComputer>,
            Has<HadThruster>,
            Has<StationMarker>,
        ),
        (
            With<SpaceshipRootMarker>,
            With<PlayerSpaceshipMarker>,
            With<NeutralizedMarker>,
            Without<DerelictShipMarker>,
        ),
    >,
    q_section: NeutralizeSectionQuery,
) {
    for (root, children, was_armed, had_computer, had_thruster, station) in &q_root {
        let WorkingSections {
            weapon: working_weapon,
            computer: working_computer,
            thruster: working_thruster,
        } = working_sections(children, &q_section);
        let neutralized = neutralize_verdict(NeutralizeFacts {
            was_armed,
            had_computer,
            had_thruster,
            station,
            working_weapon,
            working_computer,
            working_thruster,
        });
        if !neutralized {
            debug!("restore_neutralized: player ship {root:?} is back in the fight");
            commands.entity(root).try_remove::<NeutralizedMarker>();
        }
    }
}

/// Per-frame predicate, covering two independent rules. An armed ship root
/// (one with `WasArmedCombatant`): no working weapon left - or a lost
/// computer the ship once had - neutralizes it; thrusters play no part here.
/// An unarmed ship root: losing the last
/// working thruster it once had (`HadThruster`) neutralizes it instead; a
/// hull that never had a thruster is never neutralized by this rule, unless
/// it is a station, which the lost computer it once had neutralizes. A
/// [`DerelictShipMarker`] root is skipped: its sections spawned inactive, and
/// a wreck was never in the fight.
fn detect_neutralized(
    mut commands: Commands,
    q_root: Query<
        (
            Entity,
            &Children,
            Option<&EntityId>,
            Option<&EntityTypeName>,
            Has<WasArmedCombatant>,
            Has<HadFlightComputer>,
            Has<HadThruster>,
            Has<StationMarker>,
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
    for (root, children, id, type_name, was_armed, had_computer, had_thruster, station, defeated) in
        &q_root
    {
        let WorkingSections {
            weapon: working_weapon,
            computer: working_computer,
            thruster: working_thruster,
        } = working_sections(children, &q_section);

        // History stamps. Both land even on a not-yet-armed hull: history is
        // history, whichever section attaches first. try_insert, for the
        // reason the neutralization write below states: the root can be
        // despawned earlier in this same command flush, and a history stamp
        // that missed its entity is not worth a panic.
        if !had_computer && working_computer {
            commands.entity(root).try_insert(HadFlightComputer);
        }
        if !had_thruster && working_thruster {
            commands.entity(root).try_insert(HadThruster);
        }

        // An inactive spare cannot rearm a hull after voluntary removal.
        // Give a newly armed hull one frame before evaluating the armed rule.
        if !was_armed && working_weapon {
            commands.entity(root).try_insert(WasArmedCombatant);
            continue;
        }
        if neutralize_verdict(NeutralizeFacts {
            was_armed,
            had_computer,
            had_thruster,
            station,
            working_weapon,
            working_computer,
            working_thruster,
        }) {
            neutralize(&mut commands, root, id, type_name, defeated);
        }
    }
}

/// Stamps the unified defeat edge and the persistent wreck state, then fires
/// the scenario-facing signal, mirroring the destroy path's use of the ship's
/// scenario id/type name. Shared by both neutralization rules so neither
/// duplicates the event-firing code.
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
        prelude::{SectionMarker, ThrusterSectionMarker},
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
    /// history stamps - the arming stamp and the flight-computer stamp - that
    /// used to be plain inserts.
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
        // arming stamp and the flight-computer stamp.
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
        let (player, player_guns, ..) = spawn_ship(&mut app, 1, 1, 1);
        app.world_mut()
            .entity_mut(player)
            .insert(PlayerSpaceshipMarker);
        let (npc, npc_guns, ..) = spawn_ship(&mut app, 1, 1, 1);
        app.update();
        disable(&mut app, player_guns[0]);
        disable(&mut app, npc_guns[0]);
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

    #[test]
    fn a_ship_keeping_a_working_lance_is_not_yet_neutralized() {
        let mut app = neutralize_app();
        let (root, turrets, _thrusters, _controllers, _hull) = spawn_ship(&mut app, 1, 1, 1);
        let lance = app
            .world_mut()
            .spawn((ChildOf(root), SectionMarker, RailgunSectionMarker))
            .id();

        app.update();
        assert!(
            !is_neutralized(&app, root),
            "must not neutralize while armed"
        );

        // Every turret gone, the lance still working: a spinal gun is a weapon,
        // so the ship is still in the fight.
        disable(&mut app, turrets[0]);
        app.update();
        assert!(
            !is_neutralized(&app, root),
            "a hull that lost its turrets but keeps a working lance still shoots"
        );

        // The lance goes too: now there is nothing left to fire.
        disable(&mut app, lance);
        app.update();
        assert!(
            is_neutralized(&app, root),
            "losing the lance as well disarms the ship"
        );
    }

    #[test]
    fn armed_ship_losing_all_weapons_is_neutralized() {
        let mut app = neutralize_app();
        let (root, weapons, _thrusters, _controllers, hull) = spawn_ship(&mut app, 1, 1, 1);

        // Frame with working weapon: armed-stamp only, not neutral.
        app.update();
        assert!(
            !is_neutralized(&app, root),
            "must not neutralize while armed"
        );
        assert!(fired(&app).is_empty(), "no event while still able to fight");

        // Lose the weapon ONLY - the thruster and the computer keep working.
        // Thrusters play no part in the rule: a disarmed ship that can still
        // run is beaten, not fighting.
        disable(&mut app, weapons[0]);
        app.update();

        assert!(
            is_neutralized(&app, root),
            "all weapons gone => neutralized, working thrusters notwithstanding"
        );
        assert!(
            app.world().entities().contains(root),
            "a neutralized ship is NOT despawned - it lingers as a wreck"
        );
        assert!(
            app.world().entity(hull).get::<Health>().unwrap().current > 0.0,
            "hull health is untouched by neutralization"
        );
        assert_eq!(
            fired(&app),
            [OnDefeatedEvent::name(), OnNeutralizedEvent::name()],
            "unified defeat precedes the detailed neutralization edge"
        );

        // It stays neutralized and neither edge re-fires on later frames.
        app.update();
        app.update();
        assert_eq!(fired(&app).len(), 2, "neutralization does not re-fire");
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
        let (armed, armed_weapons, ..) = spawn_ship(&mut app, 1, 1, 1);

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

    /// The thruster half of the rule: an
    /// unarmed ship of any allegiance is out of the fight when it loses the
    /// last working thruster it once had, even though a spare thruster keeps
    /// it running (the mirror of the computer stack curve test above).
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

    /// A ship that NEVER had a thruster (a stationary unarmed hull) is not
    /// neutralized by the thruster rule - only a ship that HAD one and lost
    /// it is.
    #[test]
    fn an_unarmed_ship_that_never_had_a_thruster_is_not_neutralized() {
        let mut app = neutralize_app();
        // No weapon and no thruster sections: a stationary unarmed hull.
        let (root, _weapons, _thrusters, controllers, _hull) = spawn_ship(&mut app, 0, 0, 1);
        app.update();

        disable(&mut app, controllers[0]);
        for _ in 0..3 {
            app.update();
        }
        assert!(
            !is_neutralized(&app, root),
            "no thruster to lose - a hull that never ran is never neutralized by this rule"
        );
        assert!(
            fired(&app).is_empty(),
            "no defeat event for an unarmed ship"
        );
    }

    /// An unarmed station never had a thruster, so the brain-death half
    /// neutralizes it: losing the last flight computer it had takes it out,
    /// while an unarmed hull that is not a station keeps going.
    #[test]
    fn an_unarmed_station_losing_its_last_computer_is_neutralized() {
        let mut app = neutralize_app();
        let (station, _weapons, _thrusters, station_controllers, _hull) =
            spawn_ship(&mut app, 0, 0, 2);
        app.world_mut().entity_mut(station).insert(StationMarker);
        let (hull, _weapons, _thrusters, hull_controllers, _plate) = spawn_ship(&mut app, 0, 0, 1);
        app.update();

        disable(&mut app, station_controllers[0]);
        app.update();
        assert!(
            !is_neutralized(&app, station),
            "a spare computer keeps the station running"
        );

        disable(&mut app, station_controllers[1]);
        disable(&mut app, hull_controllers[0]);
        app.update();
        app.update();
        assert!(
            is_neutralized(&app, station),
            "the station lost its last computer"
        );
        assert!(
            !is_neutralized(&app, hull),
            "an unarmed hull with no thruster is not a station"
        );
    }

    /// Thrusters play no part in the armed rule: an armed ship keeping a
    /// working weapon and computer is not neutralized by losing every
    /// thruster, however it runs.
    #[test]
    fn an_armed_ship_losing_all_thrusters_is_not_neutralized() {
        let mut app = neutralize_app();
        let (root, _weapons, thrusters, _controllers, _hull) = spawn_ship(&mut app, 1, 2, 1);
        app.update();

        for thruster in thrusters {
            disable(&mut app, thruster);
        }
        for _ in 0..3 {
            app.update();
        }
        assert!(
            !is_neutralized(&app, root),
            "thrusters play no part for an armed ship with a working weapon and computer"
        );
        assert!(fired(&app).is_empty(), "no defeat event");
    }

    /// The brain-death half of the rule (owner direction, 2026-08-14): an
    /// armed ship that loses the flight computer it HAD is out of the fight
    /// even with every gun and thruster working - nothing aims or flies it.
    /// Live motivation: a duel cripple whose computer died by integrity
    /// disconnection drifted un-defeated for 11 minutes.
    #[test]
    fn armed_ship_losing_its_computer_is_neutralized() {
        let mut app = neutralize_app();
        let (root, _weapons, _thrusters, controllers, _hull) = spawn_ship(&mut app, 1, 1, 1);
        app.update();
        assert!(!is_neutralized(&app, root));

        disable(&mut app, controllers[0]);
        app.update();

        assert!(
            is_neutralized(&app, root),
            "computer gone => neutralized, working guns notwithstanding"
        );
        assert_eq!(
            fired(&app),
            [OnDefeatedEvent::name(), OnNeutralizedEvent::name()],
        );
    }

    /// The rule is "no working computer LEFT", not "a computer died": a hull
    /// that stacks flight computers for the handling (see the controller
    /// section's stack curve) trades one for redundancy, so killing one of
    /// two degrades its steering and leaves it in the fight. Only the last
    /// one is brain death.
    #[test]
    fn an_armed_ship_with_a_spare_computer_survives_losing_one() {
        let mut app = neutralize_app();
        let (root, _weapons, _thrusters, controllers, _hull) = spawn_ship(&mut app, 1, 1, 2);
        app.update();

        disable(&mut app, controllers[0]);
        for _ in 0..3 {
            app.update();
        }
        assert!(
            !is_neutralized(&app, root),
            "a spare computer keeps the ship in the fight"
        );
        assert!(fired(&app).is_empty(), "and fires no defeat edge");

        disable(&mut app, controllers[1]);
        app.update();
        assert!(
            is_neutralized(&app, root),
            "the LAST computer dying is what is brain death"
        );
    }

    /// A ship that NEVER had a computer (a scripted battery emplacement) is
    /// not brain-dead - only the disarm half can neutralize it.
    #[test]
    fn a_computer_less_emplacement_only_neutralizes_by_disarm() {
        let mut app = neutralize_app();
        let (root, weapons, _thrusters, _controllers, _hull) = spawn_ship(&mut app, 1, 0, 0);
        for _ in 0..3 {
            app.update();
        }
        assert!(
            !is_neutralized(&app, root),
            "no computer to lose - the battery is not brain-dead"
        );

        disable(&mut app, weapons[0]);
        app.update();
        assert!(
            is_neutralized(&app, root),
            "its gun dying is what takes an emplacement out of the fight"
        );
    }
}
