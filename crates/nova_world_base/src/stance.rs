//! What moves the player's [`CivilizationStances`] while the open world
//! streams, and what the moves reach.
//!
//! An offence is an intact generated hull the player's ship or a fleet
//! escort neutralized ([`record_offence`], on the hull's
//! [`NeutralizedMarker`] with the player as its recent [`LastAttacker`],
//! [`PlayerTakedown`]); a merit
//! is a job handed in at a civilization's station ([`record_merit`], called
//! by the station pane at the hand-in); a provocation is the player's fire
//! on a Neutral or Ally body crossing the AI's retaliation threshold
//! ([`record_provocation`], on [`ShipProvoked`]). A step an offence makes
//! reaches the civilization's living neighbours once, by the seeded edge
//! ([`CivilizationField::edge`]): an Ally follows one step down, an Enemy
//! warms one step up, and nothing reaches further. A merit, a ceasefire
//! or the decay moves the one civilization alone. A scenario writes a
//! stance outright ([`apply_stance_request`], on [`SetStanceRequest`]): the
//! one civilization moves to the stance asked for and nothing propagates.
//!
//! [`expire_stances`] lets the play clock pass over the table every frame,
//! and [`sync_civilization_sides`] writes each civilization's effective
//! stance as the [`Allegiance`] of every live generated body it owns, so
//! admission, the AI and the HUD keep reading the side alone. A station the
//! player owns, an escort in the player's fleet and a neutralized hull keep
//! the side they have: a bought station flies the player's, an escort the
//! player's, and a dead hull is merchandise.
//!
//! [`sync_civilization_hostility`] writes the seed's Enemy edges on the same
//! bodies as a [`CivilizationHostility`] ([`civilization_hostility`]), so
//! two ships of civilizations that are Enemy with each other fight on
//! contact whatever their sides toward the player, and a friendly or neutral
//! pair does not. The edges never move: the player's events step only the
//! stance toward the player. The player's ship, a station the player owns,
//! an escort in the player's fleet and a neutralized hull carry none.
//!
//! [`sync_lawful_stations`] marks every living generated station of a lawful
//! civilization ([`Civilization::lawful`](crate::Civilization::lawful)) with
//! [`LawfulStationMarker`], which a trade reads: such a station's market
//! does not deal in contraband. The marker is derived from the civilization id every frame, so
//! a thaw and a Load restore it with no saved field. An authored station has
//! no civilization and is never lawful.
//!
//! The price a station of a neighbour takes for a ceasefire with an Enemy
//! ([`ceasefire_cr`]) is flat by that civilization's advancement, between
//! [`CEASEFIRE_CR`]'s ends: a backwater forgives for about a start kit's
//! third, a core world for several.

use std::collections::BTreeMap;

use bevy::{ecs::system::SystemParam, prelude::*};
use nova_gameplay::prelude::{
    Allegiance, CivilizationHostility, CivilizationId, CivilizationStances, DerelictShipMarker,
    LawfulStationMarker, NeutralizedMarker, OwnedStationMarker, PlayerFleetMarker,
    PlayerSpaceshipMarker, SetStanceRequest, StanceChanged, StanceStep, StanceType, StationMarker,
    TraderMarket, ENEMY_DECAY_SECONDS, OFFENCE_WINDOW_SECONDS, PROVOKED_WINDOW_SECONDS,
};
use nova_ship::prelude::{LastAttacker, ShipProvoked};
use nova_world::prelude::WorldClock;

use crate::civilizations::CivilizationField;

/// The price of a ceasefire with a civilization, in credits, at advancement
/// 0 and at advancement 1. Content: a backwater near 0.01 asks about 1,090 cr,
/// below a 3,000 cr start kit; a core world near 1 asks 10,000 cr.
pub const CEASEFIRE_CR: (f32, f32) = (1_000.0, 10_000.0);

/// The stance the seed drew for `civilization` toward the player.
pub fn seeded_stance(civilization: &CivilizationId) -> StanceType {
    CivilizationField::new(civilization.world_seed)
        .civilization(civilization.node)
        .stance
}

/// Whether the seed drew `civilization` lawful: the markets of its living
/// stations do not deal in contraband.
pub fn seeded_lawful(civilization: &CivilizationId) -> bool {
    CivilizationField::new(civilization.world_seed)
        .civilization(civilization.node)
        .lawful
}

/// The [`CivilizationHostility`] a live body of `civilization` carries: its
/// living neighbours whose seeded edge with it is Enemy
/// ([`CivilizationField::edge`]), in node order.
pub fn civilization_hostility(civilization: CivilizationId) -> CivilizationHostility {
    let field = CivilizationField::new(civilization.world_seed);
    CivilizationHostility {
        civilization,
        enemies: field
            .neighbours(civilization.node)
            .into_iter()
            .filter(|neighbour| {
                field.edge(civilization.node, neighbour.id.node) == Some(StanceType::Enemy)
            })
            .map(|neighbour| neighbour.id)
            .collect(),
    }
}

/// The price a station takes for the player's ceasefire with
/// `civilization`: [`CEASEFIRE_CR`] read at its advancement.
pub fn ceasefire_cr(civilization: &CivilizationId) -> u64 {
    let advancement = CivilizationField::new(civilization.world_seed)
        .civilization(civilization.node)
        .advancement;
    let (low, high) = CEASEFIRE_CR;
    (low + (high - low) * advancement).round() as u64
}

/// Apply an offence against `civilization` at `now`: the offence is
/// recorded and the step it made, if any, reaches the neighbours. Every
/// step made, the civilization's own first.
pub fn apply_offence(
    stances: &mut CivilizationStances,
    civilization: CivilizationId,
    now: f64,
) -> Vec<StanceStep> {
    let Some(step) = stances.offence(civilization, seeded_stance(&civilization), now) else {
        return Vec::new();
    };
    let mut steps = vec![step];
    let field = CivilizationField::new(civilization.world_seed);
    for neighbour in field.neighbours(civilization.node) {
        let by = match field.edge(civilization.node, neighbour.id.node) {
            Some(StanceType::Ally) => -1,
            Some(StanceType::Enemy) => 1,
            Some(StanceType::Neutral) | None => continue,
        };
        if let Some(step) = stances.propagate(neighbour.id, neighbour.stance, by, now) {
            steps.push(step);
        }
    }
    steps
}

/// Record a merit for `civilization` at `now`: the player handed in a job
/// one of its stations posted. The step it made, if any.
pub fn record_merit(
    stances: &mut CivilizationStances,
    civilization: CivilizationId,
    now: f64,
) -> Option<StanceStep> {
    stances.merit(civilization, seeded_stance(&civilization), now)
}

/// The player's ceasefire with `civilization` at `now`: its price is paid.
/// The step it made, or `None` when it was not Enemy.
pub fn ceasefire(
    stances: &mut CivilizationStances,
    civilization: CivilizationId,
    now: f64,
) -> Option<StanceStep> {
    stances.ceasefire(civilization, seeded_stance(&civilization), now)
}

/// Where one civilization stands with the player at a play time, and what
/// moves it next, as the Factions pane shows it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StanceStanding {
    /// The table stance: the seed's, moved by the player's events.
    pub table: StanceType,
    /// The stance its bodies act on: Enemy while a provocation holds.
    pub effective: StanceType,
    /// Offences inside [`OFFENCE_WINDOW_SECONDS`] toward the next step down.
    pub offences: u32,
    /// Jobs handed in toward the next step up.
    pub merits: u32,
    /// Play seconds until a provocation stops reading Enemy, while one holds.
    pub provoked_left: Option<f64>,
    /// Play seconds with no new offence until an Enemy by events returns to
    /// Neutral. `None` while not Enemy, and for an Enemy by the seed alone,
    /// which time never clears: only a ceasefire does.
    pub decay_left: Option<f64>,
}

/// How `civilization` stands with the player at `now`.
pub fn standing(
    stances: &CivilizationStances,
    civilization: &CivilizationId,
    now: f64,
) -> StanceStanding {
    let seeded = seeded_stance(civilization);
    let table = stances.stance(civilization, seeded);
    let record = stances.record(civilization);
    StanceStanding {
        table,
        effective: stances.effective(civilization, seeded, now),
        offences: record.map_or(0, |record| {
            record
                .offences
                .iter()
                .filter(|at| now - **at < OFFENCE_WINDOW_SECONDS)
                .count() as u32
        }),
        merits: record.map_or(0, |record| record.merits),
        provoked_left: record
            .and_then(|record| record.provoked_at)
            .map(|at| PROVOKED_WINDOW_SECONDS - (now - at))
            .filter(|left| *left > 0.0),
        decay_left: record
            .filter(|record| record.stance == StanceType::Enemy)
            .and_then(|record| record.enemy_since)
            .map(|since| (ENEMY_DECAY_SECONDS - (now - since)).max(0.0)),
    }
}

/// The living neighbours of `civilization` whose table stance is Enemy,
/// each with its ceasefire price ([`ceasefire_cr`]) in the balance's unit:
/// the ceasefires a station of `civilization` sells. The table stance, not
/// the effective one: a provocation reads Enemy for its window but
/// [`ceasefire`] steps only a true Enemy, and a price must never move without
/// a step.
pub fn enemy_neighbours(
    civilization: CivilizationId,
    stances: &CivilizationStances,
) -> Vec<(CivilizationId, u32)> {
    CivilizationField::new(civilization.world_seed)
        .neighbours(civilization.node)
        .into_iter()
        .filter(|neighbour| stances.stance(&neighbour.id, neighbour.stance) == StanceType::Enemy)
        .map(|neighbour| {
            let price = u32::try_from(ceasefire_cr(&neighbour.id))
                .expect("CEASEFIRE_CR's ends fit a balance");
            (neighbour.id, price)
        })
        .collect()
}

/// Who took a hull out, for every rule that credits the player with one:
/// the offence ([`record_offence`]) and the hull taken
/// (`goal::count_hull_taken`) both ask here, so they never disagree.
#[derive(SystemParam)]
pub(crate) struct PlayerTakedown<'w, 's> {
    time: Res<'w, Time<Virtual>>,
    attackers: Query<'w, 's, &'static LastAttacker>,
    player: Query<'w, 's, (), Or<(With<PlayerSpaceshipMarker>, With<PlayerFleetMarker>)>>,
}

impl PlayerTakedown<'_, '_> {
    /// Whether the player's ship or a fleet escort took `hull` out now: the
    /// hull's last attributed hit was theirs and landed inside
    /// [`LAST_ATTACKER_WINDOW`](nova_ship::prelude::LAST_ATTACKER_WINDOW)
    /// ([`LastAttacker::recent`]). A hull the player hit once and left, taken
    /// out later by a rock or by fire nobody owns, is not the player's. A
    /// hull thawed already neutralized names its attacker only after its
    /// neutralization latched (`resolve_thawed_ship_refs`), so its thaw is
    /// no takedown.
    pub(crate) fn took_out(&self, hull: Entity) -> bool {
        self.attackers
            .get(hull)
            .ok()
            .and_then(|last| last.recent(self.time.elapsed_secs_f64()))
            .is_some_and(|attacker| self.player.contains(attacker))
    }
}

/// Record an offence for a generated hull the player just neutralized: the
/// hull carries a [`TraderMarket`] (every intact generated ship and living
/// station does, but a worker of a station the player owns does not) and
/// the player's ship or a fleet escort took it out
/// ([`PlayerTakedown::took_out`]). A station the player owns left its
/// civilization: its loss is no offence. A hull thawed already neutralized
/// records nothing. Every step the offence made
/// raises one [`StanceChanged`], the civilization's own first.
pub(crate) fn record_offence(
    add: On<Add<NeutralizedMarker>>,
    hulls: Query<(Option<&Name>, &TraderMarket), Without<OwnedStationMarker>>,
    takedown: PlayerTakedown,
    clock: Res<WorldClock>,
    mut stances: ResMut<CivilizationStances>,
    mut commands: Commands,
) {
    let Ok((name, market)) = hulls.get(add.entity) else {
        return;
    };
    if !takedown.took_out(add.entity) {
        return;
    }
    let label = name.map_or_else(|| format!("{:?}", add.entity), |name| name.to_string());
    info!(
        "stance: the player neutralized '{label}' of {} at {:.1} s of play",
        market.civilization.name(),
        clock.play_seconds
    );
    for step in apply_offence(&mut stances, market.civilization, clock.play_seconds) {
        log_step(&step, clock.play_seconds);
        commands.trigger(StanceChanged(step));
    }
}

/// Stamp a provocation for the civilization of a generated body the
/// player's ship just provoked. A body the player owns is the player's; a
/// shooter other than the player's ship is the AI's business.
pub(crate) fn record_provocation(
    provoked: On<ShipProvoked>,
    bodies: Query<(Option<&Name>, &TraderMarket), Without<OwnedStationMarker>>,
    player: Query<(), With<PlayerSpaceshipMarker>>,
    clock: Res<WorldClock>,
    mut stances: ResMut<CivilizationStances>,
) {
    if !player.contains(provoked.shooter) {
        return;
    }
    let Ok((name, market)) = bodies.get(provoked.ship) else {
        return;
    };
    let label = name.map_or_else(|| format!("{:?}", provoked.ship), |name| name.to_string());
    info!(
        "stance: the player provoked '{label}' of {} at {:.1} s of play; it reads Enemy for the window",
        market.civilization.name(),
        clock.play_seconds
    );
    stances.provoke(
        market.civilization,
        seeded_stance(&market.civilization),
        clock.play_seconds,
    );
}

/// Put a civilization on the stance a scenario asked for
/// ([`CivilizationStances::set`]) and raise one [`StanceChanged`] when it
/// moved. A civilization already on that stance raises nothing. The write
/// reaches no neighbour: a script names each civilization it moves.
pub(crate) fn apply_stance_request(
    request: On<SetStanceRequest>,
    clock: Res<WorldClock>,
    mut stances: ResMut<CivilizationStances>,
    mut commands: Commands,
) {
    let SetStanceRequest {
        civilization,
        stance,
    } = *request;
    let Some(step) = stances.set(
        civilization,
        seeded_stance(&civilization),
        stance,
        clock.play_seconds,
    ) else {
        return;
    };
    log_step(&step, clock.play_seconds);
    commands.trigger(StanceChanged(step));
}

/// Let the play clock pass over the table: windows close and an Enemy by
/// events decays, raising one [`StanceChanged`] per decay.
pub(crate) fn expire_stances(
    clock: Res<WorldClock>,
    mut stances: ResMut<CivilizationStances>,
    mut commands: Commands,
) {
    if stances.is_empty() {
        return;
    }
    for step in stances.expire(clock.play_seconds, seeded_stance) {
        log_step(&step, clock.play_seconds);
        commands.trigger(StanceChanged(step));
    }
}

/// Write each civilization's effective stance as the side of every live
/// generated body it owns. The seed stance of each civilization met is
/// cached: the draw is pure in the id.
pub(crate) fn sync_civilization_sides(
    clock: Res<WorldClock>,
    stances: Res<CivilizationStances>,
    mut bodies: Query<
        (&TraderMarket, &mut Allegiance),
        (
            Without<OwnedStationMarker>,
            Without<PlayerFleetMarker>,
            Without<NeutralizedMarker>,
        ),
    >,
    mut seeded: Local<BTreeMap<CivilizationId, StanceType>>,
) {
    for (market, mut allegiance) in &mut bodies {
        let seed = *seeded
            .entry(market.civilization)
            .or_insert_with(|| seeded_stance(&market.civilization));
        let side = stances
            .effective(&market.civilization, seed, clock.play_seconds)
            .side();
        allegiance.set_if_neq(side);
    }
}

/// Keep [`CivilizationHostility`] on exactly the bodies whose side
/// [`sync_civilization_sides`] writes from their civilization: a body with a
/// [`TraderMarket`] that is not the player's ship, a station the player
/// owns, an escort in the player's fleet or neutralized. A body that leaves
/// that set loses it, and one that joins it again (a hire whose shift ends)
/// takes it back. The hostility of each civilization met is cached: it is
/// pure in the id.
///
/// Public so a range that stages generated bodies without a streamed world
/// runs the world layer's own writer.
#[expect(
    clippy::type_complexity,
    reason = "the body query reads each marker that takes a body out of its civilization"
)]
pub fn sync_civilization_hostility(
    mut commands: Commands,
    bodies: Query<
        (
            Entity,
            Option<&TraderMarket>,
            Option<&CivilizationHostility>,
            Has<PlayerSpaceshipMarker>,
            Has<OwnedStationMarker>,
            Has<PlayerFleetMarker>,
            Has<NeutralizedMarker>,
        ),
        Or<(With<TraderMarket>, With<CivilizationHostility>)>,
    >,
    mut seeded: Local<BTreeMap<CivilizationId, CivilizationHostility>>,
) {
    for (body, market, carried, player, owned, fleet, neutralized) in &bodies {
        let wanted = market
            .filter(|_| !(player || owned || fleet || neutralized))
            .map(|market| {
                seeded
                    .entry(market.civilization)
                    .or_insert_with(|| civilization_hostility(market.civilization))
            });
        match (wanted, carried) {
            (Some(wanted), Some(carried)) if wanted == carried => {}
            (Some(wanted), _) => {
                commands.entity(body).insert(wanted.clone());
            }
            (None, Some(_)) => {
                commands.entity(body).remove::<CivilizationHostility>();
            }
            (None, None) => {}
        }
    }
}

/// Keep [`LawfulStationMarker`] on exactly the living generated stations of
/// a lawful civilization: a station the player bought, a derelict and a
/// neutralized station lose it. The draw of each civilization met is cached:
/// it is pure in the id.
#[expect(
    clippy::type_complexity,
    reason = "the station query reads each marker the rule names"
)]
pub(crate) fn sync_lawful_stations(
    mut commands: Commands,
    stations: Query<
        (
            Entity,
            &TraderMarket,
            Has<LawfulStationMarker>,
            Has<OwnedStationMarker>,
            Has<DerelictShipMarker>,
            Has<NeutralizedMarker>,
        ),
        With<StationMarker>,
    >,
    mut seeded: Local<BTreeMap<CivilizationId, bool>>,
) {
    for (station, market, marked, owned, derelict, neutralized) in &stations {
        let lawful = !(owned || derelict || neutralized)
            && *seeded
                .entry(market.civilization)
                .or_insert_with(|| seeded_lawful(&market.civilization));
        if lawful && !marked {
            commands.entity(station).insert(LawfulStationMarker);
        } else if !lawful && marked {
            commands.entity(station).remove::<LawfulStationMarker>();
        }
    }
}

fn log_step(step: &StanceStep, now: f64) {
    info!(
        "stance: {} moved from {:?} to {:?} at {now:.1} s of play",
        step.civilization.name(),
        step.from,
        step.to
    );
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use nova_gameplay::prelude::{ship_relation, Relation, RelationParty, OFFENCE_STEP};

    use super::*;
    use crate::civilizations::{
        sweep::{sweep_nodes, SWEEP_SEEDS},
        CivilizationStatusType,
    };

    /// A living civilization of `seed` with at least one living neighbour.
    fn a_civilization_with_neighbours(seed: u32) -> Option<CivilizationId> {
        let field = CivilizationField::new(seed);
        sweep_nodes().into_iter().find_map(|node| {
            let civilization = field.civilization(node);
            (civilization.status == CivilizationStatusType::Living
                && !field.neighbours(node).is_empty())
            .then_some(civilization.id)
        })
    }

    /// A generated station of `civilization`, living, with no stock target.
    fn station_of(app: &mut App, civilization: CivilizationId) -> Entity {
        app.world_mut()
            .spawn((
                StationMarker,
                TraderMarket {
                    cluster: nova_gameplay::prelude::ClusterType::RockOnly,
                    civilization,
                    role_preference: [1.0; 4],
                    target: BTreeMap::new(),
                    profile: None,
                },
            ))
            .id()
    }

    /// A living civilization of the sweep that the seed drew `lawful`.
    fn a_living_civilization(lawful: bool) -> CivilizationId {
        SWEEP_SEEDS
            .into_iter()
            .find_map(|seed| {
                let field = CivilizationField::new(seed);
                sweep_nodes().find_map(|node| {
                    let civilization = field.civilization(node);
                    (civilization.status == CivilizationStatusType::Living
                        && civilization.lawful == lawful)
                        .then_some(civilization.id)
                })
            })
            .unwrap_or_else(|| panic!("the sweep holds a living civilization lawful={lawful}"))
    }

    /// The marker follows the civilization's draw on a living station, and
    /// leaves a station the player buys, a neutralized one and a derelict.
    #[test]
    fn a_living_station_of_a_lawful_civilization_alone_is_marked_lawful() {
        let mut app = App::new();
        app.add_systems(Update, sync_lawful_stations);
        let lawful = station_of(&mut app, a_living_civilization(true));
        let lawless = station_of(&mut app, a_living_civilization(false));
        let marked =
            |app: &App, station: Entity| app.world().get::<LawfulStationMarker>(station).is_some();
        app.update();
        assert!(marked(&app, lawful), "a lawful civilization's station");
        assert!(!marked(&app, lawless), "a lawless civilization's station");

        app.world_mut()
            .entity_mut(lawful)
            .insert(OwnedStationMarker);
        app.update();
        assert!(
            !marked(&app, lawful),
            "the player's station deals in anything"
        );
        app.world_mut()
            .entity_mut(lawful)
            .remove::<OwnedStationMarker>();
        app.update();
        assert!(marked(&app, lawful), "the marker is derived again");

        app.world_mut().entity_mut(lawful).insert(NeutralizedMarker);
        app.update();
        assert!(!marked(&app, lawful), "a dead station is a hull to loot");
        app.world_mut()
            .entity_mut(lawful)
            .remove::<NeutralizedMarker>()
            .insert(DerelictShipMarker);
        app.update();
        assert!(
            !marked(&app, lawful),
            "a derelict station is a hull to loot"
        );
    }

    /// A civilization with one Enemy neighbour and one neighbour that is not
    /// Enemy, over the sweep: `(civilization, enemy, other)`.
    fn a_civilization_with_an_enemy_and_a_friend(
    ) -> (CivilizationId, CivilizationId, CivilizationId) {
        SWEEP_SEEDS
            .into_iter()
            .find_map(|seed| {
                let field = CivilizationField::new(seed);
                sweep_nodes().find_map(|node| {
                    let neighbours = field.neighbours(node);
                    let with = |enemy: bool| {
                        neighbours.iter().find(|other| {
                            (field.edge(node, other.id.node) == Some(StanceType::Enemy)) == enemy
                        })
                    };
                    Some((field.civilization(node).id, with(true)?.id, with(false)?.id))
                })
            })
            .expect("the sweep holds a civilization with an Enemy and a calm neighbour")
    }

    /// Bodies of two civilizations that are Enemy with each other carry it
    /// and read hostile on the same side; a neighbour that is not Enemy
    /// keeps the sides' relation; a body that leaves its civilization (the
    /// player's fleet) loses it and takes it back when it returns.
    #[test]
    fn bodies_of_enemy_civilizations_read_hostile_and_lose_it_outside_their_civilization() {
        let (civilization, enemy, friend) = a_civilization_with_an_enemy_and_a_friend();
        let mut app = App::new();
        app.add_systems(Update, sync_civilization_hostility);
        let [ours, theirs, calm] = [civilization, enemy, friend].map(|civilization| {
            let body = station_of(&mut app, civilization);
            app.world_mut().entity_mut(body).insert(Allegiance::Enemy);
            body
        });
        let unmarked = app.world_mut().spawn(Allegiance::Enemy).id();
        app.update();

        let relation = |app: &App, a: Entity, b: Entity| {
            let party = |entity| RelationParty {
                entity,
                allegiance: app.world().get::<Allegiance>(entity),
                retaliation: None,
                civilization: app.world().get::<CivilizationHostility>(entity),
            };
            ship_relation(party(a), party(b))
        };
        assert_eq!(
            app.world().get::<CivilizationHostility>(ours),
            Some(&civilization_hostility(civilization))
        );
        assert_eq!(relation(&app, ours, theirs), Relation::Hostile);
        assert_eq!(relation(&app, theirs, ours), Relation::Hostile);
        assert_eq!(
            relation(&app, ours, calm),
            Relation::Own,
            "a calm edge keeps the sides"
        );
        assert_eq!(
            relation(&app, ours, unmarked),
            Relation::Own,
            "a body without a civilization relates by its side"
        );
        assert!(app.world().get::<CivilizationHostility>(unmarked).is_none());

        app.world_mut().entity_mut(theirs).insert(PlayerFleetMarker);
        app.update();
        assert!(app.world().get::<CivilizationHostility>(theirs).is_none());
        assert_eq!(
            relation(&app, ours, theirs),
            Relation::Own,
            "the fleet flies its side"
        );

        app.world_mut()
            .entity_mut(theirs)
            .remove::<PlayerFleetMarker>();
        app.update();
        assert_eq!(
            relation(&app, ours, theirs),
            Relation::Hostile,
            "derived again"
        );
    }

    /// Three offences inside the window step a civilization down one and
    /// reach its living neighbours alone: an Ally edge follows the step, an
    /// Enemy edge warms, a Neutral edge moves nothing, and no civilization
    /// outside the neighbourhood gets a record. Over every sweep seed.
    #[test]
    fn a_flip_moves_only_the_civilization_and_its_neighbours() {
        let mut swept = 0;
        for seed in SWEEP_SEEDS {
            let Some(id) = a_civilization_with_neighbours(seed) else {
                continue;
            };
            swept += 1;
            let field = CivilizationField::new(seed);
            let before = seeded_stance(&id);
            let mut stances = CivilizationStances::default();
            let mut steps = Vec::new();
            for offence in 0..OFFENCE_STEP {
                steps = apply_offence(&mut stances, id, 10.0 * f64::from(offence));
            }
            assert_eq!(
                stances.stance(&id, before),
                before.stepped(-1),
                "seed {seed}: {} steps down once at the third offence",
                id.name()
            );
            let neighbours = field.neighbours(id.node);
            let allowed: BTreeSet<CivilizationId> = neighbours
                .iter()
                .map(|neighbour| neighbour.id)
                .chain([id])
                .collect();
            let recorded: BTreeSet<CivilizationId> = stances.entries().map(|(id, _)| *id).collect();
            assert!(
                recorded.is_subset(&allowed),
                "seed {seed}: a flip reached outside the neighbourhood: {recorded:?} vs {allowed:?}"
            );
            if before == StanceType::Enemy {
                // Nothing lies below Enemy: no step, no propagation.
                assert!(steps.is_empty(), "seed {seed}: an Enemy has no step below");
                continue;
            }
            assert_eq!(steps[0].civilization, id, "seed {seed}: the own step leads");
            for neighbour in &neighbours {
                let expected = match field.edge(id.node, neighbour.id.node) {
                    Some(StanceType::Ally) => neighbour.stance.stepped(-1),
                    Some(StanceType::Enemy) => neighbour.stance.stepped(1),
                    Some(StanceType::Neutral) => neighbour.stance,
                    None => panic!("seed {seed}: a neighbour has an edge"),
                };
                assert_eq!(
                    stances.stance(&neighbour.id, neighbour.stance),
                    expected,
                    "seed {seed}: {} follows its edge to {}",
                    neighbour.id.name(),
                    id.name()
                );
            }
        }
        assert!(
            swept >= 8,
            "the sweep found {swept} civilizations with neighbours"
        );
    }

    /// A civilization the player's offences made Enemy reads the time left
    /// on its decay, counted from the last offence; one the seed drew Enemy
    /// reads none, since only a ceasefire clears it.
    #[test]
    fn an_enemy_by_events_reads_time_left_and_a_seeded_enemy_reads_none() {
        let living = |wanted: StanceType| {
            SWEEP_SEEDS
                .into_iter()
                .find_map(|seed| {
                    let field = CivilizationField::new(seed);
                    sweep_nodes().into_iter().find_map(|node| {
                        let civilization = field.civilization(node);
                        (civilization.status == CivilizationStatusType::Living
                            && civilization.stance == wanted)
                            .then_some(civilization.id)
                    })
                })
                .unwrap_or_else(|| panic!("the sweep holds a living {wanted:?} civilization"))
        };
        let mut stances = CivilizationStances::default();

        let seeded_enemy = living(StanceType::Enemy);
        let read = standing(&stances, &seeded_enemy, 100.0);
        assert_eq!(read.table, StanceType::Enemy);
        assert_eq!(read.decay_left, None, "time never clears a seeded Enemy");

        let neutral = living(StanceType::Neutral);
        for offence in 0..OFFENCE_STEP {
            apply_offence(&mut stances, neutral, 10.0 * f64::from(offence));
        }
        let flipped_at = 10.0 * f64::from(OFFENCE_STEP - 1);
        let read = standing(&stances, &neutral, flipped_at + 600.0);
        assert_eq!(read.table, StanceType::Enemy);
        assert_eq!(read.offences, 0, "the step clears the window's tally");
        assert_eq!(
            read.decay_left,
            Some(ENEMY_DECAY_SECONDS - 600.0),
            "the decay counts from the flipping offence"
        );
    }

    /// Every `StanceChanged` raised so far, in order.
    #[derive(Resource, Default)]
    struct Raised(Vec<StanceStep>);

    /// The offence observer and the expiry system over an empty table at
    /// zero play seconds, with every `StanceChanged` recorded.
    fn stance_app() -> App {
        let mut app = App::new();
        app.init_resource::<WorldClock>();
        app.init_resource::<Time<Virtual>>();
        app.init_resource::<CivilizationStances>();
        app.init_resource::<Raised>();
        app.add_observer(record_offence);
        app.add_observer(apply_stance_request);
        app.add_systems(Update, expire_stances);
        app.add_observer(|changed: On<StanceChanged>, mut raised: ResMut<Raised>| {
            raised.0.push(changed.0);
        });
        app
    }

    /// A living civilization the seed drew Neutral, with a living neighbour.
    fn a_neutral_civilization_with_neighbours() -> CivilizationId {
        SWEEP_SEEDS
            .into_iter()
            .find_map(|seed| {
                let field = CivilizationField::new(seed);
                sweep_nodes().into_iter().find_map(|node| {
                    let civilization = field.civilization(node);
                    (civilization.status == CivilizationStatusType::Living
                        && civilization.stance == StanceType::Neutral
                        && !field.neighbours(node).is_empty())
                    .then_some(civilization.id)
                })
            })
            .expect("the sweep holds a living Neutral civilization with a neighbour")
    }

    /// The player neutralizes one intact hull of `civilization`.
    fn neutralize_a_hull(app: &mut App, player: Entity, civilization: CivilizationId) {
        let hull = station_of(app, civilization);
        let at = app.world().resource::<Time<Virtual>>().elapsed_secs_f64();
        app.world_mut().entity_mut(hull).insert((
            LastAttacker {
                attacker: player,
                at,
            },
            NeutralizedMarker,
        ));
        app.world_mut().flush();
    }

    /// Two offences raise nothing; the third raises one `StanceChanged` per
    /// step it made, the civilization's own first and then each neighbour
    /// the step reached.
    #[test]
    fn the_third_offence_raises_one_stance_changed_per_step_it_made() {
        let civilization = a_neutral_civilization_with_neighbours();
        let mut app = stance_app();
        let player = app.world_mut().spawn(PlayerSpaceshipMarker).id();

        let mut replay = CivilizationStances::default();
        let mut expected = Vec::new();
        for offence in 0..OFFENCE_STEP {
            assert!(
                app.world().resource::<Raised>().0.is_empty(),
                "offence {offence} of the grace count raises nothing"
            );
            neutralize_a_hull(&mut app, player, civilization);
            expected = apply_offence(&mut replay, civilization, 0.0);
        }

        assert_eq!(
            expected[0],
            StanceStep {
                civilization,
                from: StanceType::Neutral,
                to: StanceType::Enemy,
            }
        );
        assert_eq!(app.world().resource::<Raised>().0, expected);
    }

    /// A station the player owns left its civilization: taking it out is
    /// no offence, however often.
    #[test]
    fn an_owned_station_s_loss_is_no_offence() {
        let civilization = a_neutral_civilization_with_neighbours();
        let mut app = stance_app();
        let player = app.world_mut().spawn(PlayerSpaceshipMarker).id();
        for _ in 0..OFFENCE_STEP {
            let station = station_of(&mut app, civilization);
            let at = app.world().resource::<Time<Virtual>>().elapsed_secs_f64();
            app.world_mut().entity_mut(station).insert((
                OwnedStationMarker,
                LastAttacker {
                    attacker: player,
                    at,
                },
                NeutralizedMarker,
            ));
            app.world_mut().flush();
        }
        assert!(app.world().resource::<Raised>().0.is_empty());
        assert!(app.world().resource::<CivilizationStances>().is_empty());
    }

    /// The frame the decay returns an Enemy by events to Neutral raises one
    /// `StanceChanged` for it, and the frames around it none.
    #[test]
    fn a_decayed_enemy_raises_one_stance_changed() {
        let civilization = a_neutral_civilization_with_neighbours();
        let mut app = stance_app();
        let mut replay = CivilizationStances::default();
        for _ in 0..OFFENCE_STEP {
            apply_offence(&mut replay, civilization, 0.0);
        }
        app.insert_resource(replay.clone());

        app.world_mut().resource_mut::<WorldClock>().play_seconds = ENEMY_DECAY_SECONDS - 1.0;
        app.update();
        assert!(
            app.world().resource::<Raised>().0.is_empty(),
            "the window has not passed"
        );

        app.world_mut().resource_mut::<WorldClock>().play_seconds = ENEMY_DECAY_SECONDS;
        app.update();
        app.update();
        let expected = replay.expire(ENEMY_DECAY_SECONDS, seeded_stance);
        let own = StanceStep {
            civilization,
            from: StanceType::Enemy,
            to: StanceType::Neutral,
        };
        assert_eq!(
            expected.iter().filter(|step| **step == own).count(),
            1,
            "the decay returns the civilization to Neutral"
        );
        assert_eq!(app.world().resource::<Raised>().0, expected);
    }

    /// A stance request moves the one civilization and raises one
    /// `StanceChanged` for it; a request for the stance it already holds
    /// changes nothing and raises none; a request for the seed's stance
    /// leaves no record, and the civilization stays met.
    #[test]
    fn a_stance_request_moves_one_civilization_and_raises_one_stance_changed() {
        let civilization = a_neutral_civilization_with_neighbours();
        let mut app = stance_app();
        app.world_mut().resource_mut::<WorldClock>().play_seconds = 30.0;
        let ask = |app: &mut App, stance: StanceType| {
            app.world_mut().trigger(SetStanceRequest {
                civilization,
                stance,
            });
            app.world_mut().flush();
        };
        let step = |from: StanceType, to: StanceType| StanceStep {
            civilization,
            from,
            to,
        };

        ask(&mut app, StanceType::Neutral);
        assert!(app.world().resource::<Raised>().0.is_empty());
        assert!(app.world().resource::<CivilizationStances>().is_empty());

        ask(&mut app, StanceType::Enemy);
        ask(&mut app, StanceType::Enemy);
        assert_eq!(
            app.world().resource::<Raised>().0,
            [step(StanceType::Neutral, StanceType::Enemy)]
        );
        let stances = app.world().resource::<CivilizationStances>();
        assert_eq!(
            stances.entries().map(|(id, _)| *id).collect::<Vec<_>>(),
            [civilization],
            "no neighbour follows a scripted stance"
        );
        assert_eq!(
            stances
                .record(&civilization)
                .map(|record| record.enemy_since),
            Some(Some(30.0))
        );
        assert_eq!(stances.validate(30.0), Ok(()));

        ask(&mut app, StanceType::Neutral);
        assert_eq!(
            app.world().resource::<Raised>().0,
            [
                step(StanceType::Neutral, StanceType::Enemy),
                step(StanceType::Enemy, StanceType::Neutral)
            ]
        );
        let stances = app.world().resource::<CivilizationStances>();
        assert_eq!(
            stances.entries().count(),
            0,
            "the seed's stance is no record"
        );
        assert_eq!(
            stances.met().iter().copied().collect::<Vec<_>>(),
            [civilization],
            "a civilization a script moved stays met"
        );
    }

    /// The ceasefire price reads the low end at advancement 0 and the high
    /// end at 1, and a backwater's price stays under a start kit.
    #[test]
    fn the_ceasefire_price_runs_between_its_ends_by_advancement() {
        let mut prices: Vec<(f32, u64)> = SWEEP_SEEDS
            .iter()
            .flat_map(|&seed| {
                let field = CivilizationField::new(seed);
                sweep_nodes().map(move |node| {
                    let civilization = field.civilization(node);
                    (civilization.advancement, ceasefire_cr(&civilization.id))
                })
            })
            .collect();
        prices.sort_by(|a, b| a.0.total_cmp(&b.0));
        for pair in prices.windows(2) {
            assert!(
                pair[0].1 <= pair[1].1,
                "the price rises with advancement: {pair:?}"
            );
        }
        for (advancement, price) in &prices {
            assert!((1_000..=10_000).contains(price), "{advancement}: {price}");
            if *advancement < 0.05 {
                assert!(
                    *price < 3_000,
                    "a backwater's price stays under the start kit: {price}"
                );
            }
        }
    }
}
