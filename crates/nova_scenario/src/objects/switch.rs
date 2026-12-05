//! Switch: the player hands its control to another hull of its own.
//!
//! A station is a hull that has no thrusters. The player controls one hull
//! at a time, ship or station: the root that carries
//! [`PlayerSpaceshipMarker`]. A Switch moves that control, whole, to a
//! target hull, and the hull left keeps none of it: no player input, no
//! guns, no point defence, no world observer.
//!
//! The target is yours ([`SwitchTargets`]): a ship you own (in the fleet,
//! parked at a station or working for one of your stations), a ship you
//! hire, or a living station you own. The two hulls are together: docked to
//! each other ([`SwitchPlaceType::DockedPair`], a station being the hub of
//! every dock at it), or both docked at one station
//! ([`SwitchPlaceType::Station`]). [`plan_switch`] is the rule.
//!
//! The hull left takes up its own terms ([`FlownTerms`]):
//!
//! - a station gets its AI back and holds a fixed post where it stands;
//! - a station worker returns to its job;
//! - a fleet ship returns to its fleet slot and follows the hull now
//!   controlled;
//! - a ship of your own with no other terms, docked at the station taken,
//!   becomes a worker of that station on Idle, as an Assign makes one. It
//!   keeps its hold and balance until the player gives it work
//!   ([`SwitchWorkerLeft`]). A hull with no generated id takes one from
//!   [`OwnedHullIdAllocator`]; when none is left the Switch is refused
//!   ([`SwitchRefusalType::IdsExhausted`]);
//! - a ship of your own with no other terms parks where it lies at the
//!   station it is docked at when another hull there is taken, or, docked
//!   to the target ship, joins the fleet. The fleet has [`FLEET_SIDES`] slots: a Switch that would need a
//!   slot and finds none is refused ([`SwitchRefusalType::FleetFull`]).

use avian3d::prelude::*;
use bevy::{
    ecs::system::{SystemParam, SystemState},
    prelude::*,
};
use nova_events::prelude::{
    EntityId, GeneratedBodyId, ScenarioAddressableMarker, SectorCoord, OWNED_HULL_STEM,
};
use nova_gameplay::{
    prelude::*,
    transform::prelude::{PointRotation, PointRotationOutput},
};
use nova_ship::prelude::*;

use crate::{
    loader::{prelude::ScenarioScopedMarker, DockEcho, LockEcho, OrbitEcho},
    objects::{
        fleet::ESCORT_LEASH,
        parked_hulls::ParkedHullBerth,
        spaceship::{
            insert_ai_directives,
            prelude::{AIControllerConfig, PlayerControllerConfig, SpaceshipController},
        },
        start_role::prelude::section_start_bindings,
        station::{station_ai, station_capabilities},
    },
};

/// The Switch rule, its reading, the request and the terms.
pub mod prelude {
    pub use super::{
        plan_switch, switch_control, FlownTerms, FlownTermsType, OwnedHullIdAllocator,
        ResumedStationControl, ShipSwitchRequest, SwitchPlaceType, SwitchPlugin, SwitchRefusalType,
        SwitchTargetFacts, SwitchTargets, SwitchWorkerLeft,
    };
}

/// Where a Switch happens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwitchPlaceType {
    /// The target is docked to the controlled hull, either way.
    DockedPair,
    /// The controlled hull and the target are both docked at this station.
    Station(Entity),
}

/// Why a hull is no Switch target, in check order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwitchRefusalType {
    /// The hull is not yours.
    NotYours,
    /// The hull is dead.
    Derelict,
    /// The hull is not docked to the controlled hull, nor at the station
    /// the controlled hull is docked at, or it is the controlled hull.
    Apart,
    /// The ship left would join the fleet, and every fleet slot is taken.
    FleetFull,
    /// The ship left would become a worker of the station taken, it has no
    /// generated id, and [`OwnedHullIdAllocator`] has none left to mint.
    IdsExhausted,
}

/// Mints the [`GeneratedBodyId`]s of player hulls a Switch leaves as
/// station workers with no generated id, under [`OWNED_HULL_STEM`].
/// Initialized by [`SwitchPlugin`]. Within one world the counter only
/// grows, so an id a job, lock, mark or frozen record still holds is never
/// minted again. A new world starts it at zero: the open world's cleanup
/// resets it with the world's records. A saved world stores
/// [`Self::next_unminted`], and loading it calls [`Self::resume_after`].
#[derive(Resource, Default, Debug)]
pub struct OwnedHullIdAllocator(u32);

impl OwnedHullIdAllocator {
    /// A new id in the cell `origin`, or `None` when every `u32` index was
    /// minted: the index after the last could not be saved as the next.
    pub fn mint(&mut self, origin: SectorCoord) -> Option<GeneratedBodyId> {
        let index = self.0;
        self.0 = self.0.checked_add(1)?;
        Some(GeneratedBodyId::new(origin, OWNED_HULL_STEM, index))
    }

    /// The index the next [`Self::mint`] takes. Every minted index is below
    /// it; at `u32::MAX` no mint is left.
    pub fn next_unminted(&self) -> u32 {
        self.0
    }

    /// Never mint below `saved_next`, the [`Self::next_unminted`] a saved
    /// world stored. Keeps the higher counter; the open world's cleanup
    /// started the loaded world at zero, so that is `saved_next`.
    pub fn resume_after(&mut self, saved_next: u32) {
        self.0 = self.0.max(saved_next);
    }
}

/// A Switch left the player's own ship `entity` as a worker on Idle of the
/// station `station`, under the id `worker`. Triggered inside
/// [`switch_control`], before it returns, so the station's books take the
/// worker before any worker tick reads it. The books hold its hand-in until
/// the player gives it work: its hold and balance stay its own.
#[derive(EntityEvent, Clone, Debug)]
pub struct SwitchWorkerLeft {
    /// The ship left.
    pub entity: Entity,
    /// Its station.
    pub station: GeneratedBodyId,
    /// Its id.
    pub worker: GeneratedBodyId,
}

/// What [`plan_switch`] knows of the target.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SwitchTargetFacts {
    /// The target is yours: see [`SwitchTargets`].
    pub yours: bool,
    /// The target is dead.
    pub derelict: bool,
    /// The target is a station.
    pub station: bool,
}

/// Asks to move the player's control from the root `entity` to the hull
/// `target`, which stands at `place`. Raised by a pane's Switch after
/// [`SwitchTargets::plan`] allowed it.
#[derive(EntityEvent, Clone, Debug)]
pub struct ShipSwitchRequest {
    /// The root the player controls.
    pub entity: Entity,
    /// The hull that takes the control.
    pub target: Entity,
    /// Where the two stand together.
    pub place: SwitchPlaceType,
}

/// What a ship the player controls returns to when the player leaves it.
/// On every ship root that carries [`PlayerSpaceshipMarker`]; a station
/// needs none, it returns to its post. Saved with the controlled ship.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct FlownTerms(pub FlownTermsType);

/// The terms of a ship the player controls, by what it was before.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum FlownTermsType {
    /// The player's own ship. Left at a station it parks there; left
    /// docked to the target ship it joins the fleet.
    Own,
    /// A fleet ship: left, it follows the controlled hull on `side`, hired
    /// under `contract`, or your own with none.
    Fleet {
        /// Its fleet slot, one of [`FLEET_SIDES`].
        side: Vec3,
        /// Its hire; `None` on a ship of your own.
        contract: Option<HireContract>,
    },
    /// A worker of one of your stations: left, it flies its run again
    /// under the driver and capabilities it had.
    Worker {
        /// Its AI driver.
        controller: SpaceshipController,
        /// What its software permits.
        capabilities: ShipCapabilities,
    },
}

/// Whether the player's control may move from `controlled` to `target`, and
/// where they stand together.
///
/// `controlled_partners` are the roots `controlled` is docked with, each
/// with whether it is a station: one for a ship, every hull docked at it for
/// a station. `target_partners` are the roots `target` is docked with.
/// `left_fleet_full` says the controlled root would join the fleet when it
/// is left docked to a ship (a ship of your own with no other terms) and no
/// fleet slot is free for it. `left_ids_exhausted` says the controlled root
/// would become a worker of a station target (a ship of your own with no
/// other terms) and needs an id no allocator has left.
///
/// # Errors
///
/// The first [`SwitchRefusalType`] that holds.
pub fn plan_switch(
    controlled: Entity,
    controlled_partners: &[(Entity, bool)],
    target: Entity,
    target_partners: &[Entity],
    facts: SwitchTargetFacts,
    left_fleet_full: bool,
    left_ids_exhausted: bool,
) -> Result<SwitchPlaceType, SwitchRefusalType> {
    if target == controlled {
        return Err(SwitchRefusalType::Apart);
    }
    if !facts.yours {
        return Err(SwitchRefusalType::NotYours);
    }
    if facts.derelict {
        return Err(SwitchRefusalType::Derelict);
    }
    let place = if controlled_partners
        .iter()
        .any(|(partner, _)| *partner == target)
    {
        SwitchPlaceType::DockedPair
    } else if let Some((station, _)) = controlled_partners
        .iter()
        .find(|(partner, station)| *station && target_partners.contains(partner))
    {
        SwitchPlaceType::Station(*station)
    } else {
        return Err(SwitchRefusalType::Apart);
    };
    if place == SwitchPlaceType::DockedPair && !facts.station && left_fleet_full {
        return Err(SwitchRefusalType::FleetFull);
    }
    if place == SwitchPlaceType::DockedPair && facts.station && left_ids_exhausted {
        return Err(SwitchRefusalType::IdsExhausted);
    }
    Ok(place)
}

/// The world as [`plan_switch`] reads it.
///
/// A hull is yours when it is a ship you own ([`OwnedShipMarker`]), a ship
/// you hire ([`HireContract`]), a worker on your side ([`StationAssignment`]
/// with [`Allegiance::Player`]) or a station you own
/// ([`OwnedStationMarker`]).
#[derive(SystemParam)]
pub struct SwitchTargets<'w, 's> {
    roots: Query<
        'w,
        's,
        (
            Option<&'static DockedShip>,
            Option<&'static StationDocks>,
            Has<StationMarker>,
            Has<DerelictShipMarker>,
            Option<&'static FlownTerms>,
            Has<GeneratedBodyId>,
        ),
        With<SpaceshipRootMarker>,
    >,
    yours: Query<
        'w,
        's,
        (
            Has<OwnedShipMarker>,
            Has<HireContract>,
            Option<&'static StationAssignment>,
            Option<&'static Allegiance>,
            Has<OwnedStationMarker>,
        ),
    >,
    connections: Query<'w, 's, &'static DockingConnection>,
    fleet: Query<'w, 's, (Entity, &'static AIFollow), With<PlayerFleetMarker>>,
    owned_hull_ids: Res<'w, OwnedHullIdAllocator>,
}

impl SwitchTargets<'_, '_> {
    /// Every root `root` is docked with.
    fn partners(&self, root: Entity) -> Vec<Entity> {
        let Ok((docked, docks, ..)) = self.roots.get(root) else {
            return Vec::new();
        };
        let other = |connection: Entity| {
            let connection = self.connections.get(connection).ok()?;
            Some(if connection.first_ship == root {
                connection.second_ship
            } else {
                connection.first_ship
            })
        };
        docked
            .map(|docked| docked.connection)
            .into_iter()
            .chain(docks.into_iter().flat_map(|docks| docks.iter()))
            .filter_map(other)
            .collect()
    }

    /// Whether `hull` is yours.
    pub fn yours(&self, hull: Entity) -> bool {
        self.yours
            .get(hull)
            .is_ok_and(|(owned, hired, assignment, side, station)| {
                owned
                    || hired
                    || station
                    || (assignment.is_some() && side == Some(&Allegiance::Player))
            })
    }

    /// Whether every fleet slot but the one `target` holds is taken.
    fn fleet_full(&self, target: Entity) -> bool {
        let taken: Vec<Vec3> = self
            .fleet
            .iter()
            .filter(|(escort, _)| *escort != target)
            .map(|(_, follow)| follow.side)
            .collect();
        FLEET_SIDES.iter().all(|side| taken.contains(side))
    }

    /// Whether the player's control may move from `controlled` to
    /// `target`, and where.
    ///
    /// # Errors
    ///
    /// The first [`SwitchRefusalType`] that holds; a target that is no hull
    /// is [`SwitchRefusalType::NotYours`].
    pub fn plan(
        &self,
        controlled: Entity,
        target: Entity,
    ) -> Result<SwitchPlaceType, SwitchRefusalType> {
        let Ok((_, _, station, derelict, ..)) = self.roots.get(target) else {
            return Err(SwitchRefusalType::NotYours);
        };
        let controlled_partners: Vec<(Entity, bool)> = self
            .partners(controlled)
            .into_iter()
            .map(|partner| {
                let station = self
                    .roots
                    .get(partner)
                    .is_ok_and(|(_, _, station, ..)| station);
                (partner, station)
            })
            .collect();
        let (left_own, left_id) =
            self.roots
                .get(controlled)
                .map_or((false, false), |(.., terms, id)| {
                    (
                        terms.is_some_and(|terms| terms.0 == FlownTermsType::Own),
                        id,
                    )
                });
        plan_switch(
            controlled,
            &controlled_partners,
            target,
            &self.partners(target),
            SwitchTargetFacts {
                yours: self.yours(target),
                derelict,
                station,
            },
            left_own && self.fleet_full(target),
            left_own && !left_id && self.owned_hull_ids.next_unminted() == u32::MAX,
        )
    }
}

/// A Load of a world where the player controls a station: the station's
/// id and the fleet that follows it. Inserted by the code that loads a
/// save, before the scenario loads; `SpawnStartRole` then spawns no ship,
/// and the loader gives the thawed station the control and thaws the fleet
/// beside it.
#[derive(Resource, Debug)]
pub struct ResumedStationControl {
    /// The controlled station.
    pub station: GeneratedBodyId,
    /// The escorts that follow it.
    pub fleet: Vec<crate::objects::fleet::FleetEscort>,
}

/// Registers the Switch.
pub struct SwitchPlugin;

impl Plugin for SwitchPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<OwnedHullIdAllocator>()
            .add_observer(on_ship_switch);
    }
}

/// Answer a [`ShipSwitchRequest`]. The move needs the whole world, so it
/// runs as a queued command ([`switch_control`]).
fn on_ship_switch(request: On<ShipSwitchRequest>, mut commands: Commands) {
    let request = request.event().clone();
    commands.queue(move |world: &mut World| switch_control(world, request));
}

/// What a target was before the player took it, read before it changes.
enum TakenType {
    Station,
    Terms(FlownTermsType),
}

/// Move the player's control from `request.entity` to `request.target`.
///
/// The root left loses every part of the player's control
/// ([`release_player_control`]) and takes up its own terms. The target
/// loses its AI ([`release_ai_control`]) and its old terms, takes the
/// start-role bindings for its sections, the capabilities its parts allow,
/// the player's side, and the player marker last, so every observer of the
/// marker sees the finished root. Every escort that followed the root left
/// follows the target. Both hulls keep their names, holds and balances,
/// and their ids, but a ship left as a worker with no generated id takes a
/// minted one.
///
/// # Panics
///
/// On a target that is not yours, or a request [`SwitchTargets::plan`]
/// would refuse: a pane raises a Switch only for an allowed target. On a
/// root left that is no station and carries no [`FlownTerms`].
pub fn switch_control(world: &mut World, request: ShipSwitchRequest) {
    let ShipSwitchRequest {
        entity: left,
        target,
        place,
    } = request;
    // A system state, not a cached system: a cached system leaves a
    // resource that names it, which a Load of the world does not have.
    let mut plan = SystemState::<SwitchTargets>::new(world);
    let planned = plan
        .get_mut(world)
        .expect("switch_control: the plan reads the world")
        .plan(left, target);
    assert_eq!(
        planned,
        Ok(place),
        "switch_control: {left:?} cannot switch to {target:?} at {place:?}"
    );
    let taken = taken_terms(world, target);
    let left_station = world.get::<StationMarker>(left).is_some();
    let left_terms = if left_station {
        None
    } else {
        let Some(FlownTerms(terms)) = world.entity_mut(left).take::<FlownTerms>() else {
            panic!("switch_control: the controlled ship {left:?} has no terms");
        };
        Some(terms)
    };
    info!(
        "switch_control: control moves from {:?} to {:?} at {place:?}",
        world.get::<Name>(left),
        world.get::<Name>(target)
    );

    *world.get_resource_or_init::<PlayerControlSwitch>() =
        PlayerControlSwitch(Some(SwitchedHulls {
            from: left,
            to: target,
        }));
    release_player_control(world, left);
    // The scenario's lock and dock events name the player's hull.
    world.entity_mut(left).remove::<LockEcho>();
    world.flush();

    take_control(world, target, taken);
    match left_terms {
        None => leave_station(world, left),
        Some(terms) => leave_ship(world, left, target, terms),
    }
    world.flush();
    *world.resource_mut::<PlayerControlSwitch>() = PlayerControlSwitch(None);

    // The fleet follows the hull the player controls.
    let followers: Vec<Entity> = world
        .query::<(Entity, &AIFollow)>()
        .iter(world)
        .filter(|(_, follow)| follow.leader == left)
        .map(|(escort, _)| escort)
        .collect();
    for escort in followers {
        if let Some(mut follow) = world.get_mut::<AIFollow>(escort) {
            follow.leader = target;
        }
    }
    // The hull slews toward the chase camera's aim: point every rig along
    // the hull taken, or it turns toward where the hull left looked.
    if let Some(turn) = world.get::<Rotation>(target).map(|rotation| rotation.0) {
        let rigs: Vec<Entity> = world
            .query_filtered::<Entity, With<PointRotationOutput>>()
            .iter(world)
            .collect();
        for rig in rigs {
            world.entity_mut(rig).insert((
                PointRotation {
                    initial_rotation: turn,
                },
                PointRotationOutput(turn),
            ));
        }
    }
}

/// What `target` was, and take it out of that role.
fn taken_terms(world: &mut World, target: Entity) -> TakenType {
    let mut root = world.entity_mut(target);
    if root.contains::<StationMarker>() {
        return TakenType::Station;
    }
    if root.contains::<PlayerFleetMarker>() {
        let side = root
            .get::<AIFollow>()
            .unwrap_or_else(|| panic!("switch_control: fleet ship {target:?} follows nobody"))
            .side;
        let contract = root.get::<HireContract>().copied();
        root.remove::<(PlayerFleetMarker, AIFollow, HireContract, OwnedShipMarker)>();
        return TakenType::Terms(FlownTermsType::Fleet { side, contract });
    }
    if root.contains::<ParkedHull>() {
        root.remove::<(ParkedHull, ParkedHullBerth, OwnedShipMarker)>();
        return TakenType::Terms(FlownTermsType::Own);
    }
    if root.contains::<StationAssignment>() {
        let controller = root
            .get::<SpaceshipController>()
            .cloned()
            .unwrap_or_else(|| panic!("switch_control: worker {target:?} has no controller"));
        let capabilities = root.get::<ShipCapabilities>().copied().unwrap_or_default();
        return TakenType::Terms(FlownTermsType::Worker {
            controller,
            capabilities,
        });
    }
    if root.take::<OwnedShipMarker>().is_some() {
        return TakenType::Terms(FlownTermsType::Own);
    }
    panic!("switch_control: {target:?} is not yours");
}

/// The section ids and kinds `root` places, in design order.
fn placed_sections(world: &World, root: Entity) -> Vec<(String, SectionKind)> {
    world
        .get::<ShipDesignSections>(root)
        .unwrap_or_else(|| panic!("switch_control: {root:?} has no design sections"))
        .0
        .iter()
        .map(|section| (section.id.clone(), section.config.kind.clone()))
        .collect()
}

/// The live section children of `root`: entity, section id.
fn live_sections(world: &mut World, root: Entity) -> Vec<(Entity, String)> {
    let children: Vec<Entity> = world
        .get::<Children>(root)
        .into_iter()
        .flatten()
        .copied()
        .collect();
    children
        .into_iter()
        .filter(|child| world.get::<SectionMarker>(*child).is_some())
        .filter_map(|child| world.get::<EntityId>(child).map(|id| (child, id.0.clone())))
        .collect()
}

/// Give the player control of `target`.
fn take_control(world: &mut World, target: Entity, taken: TakenType) {
    release_ai_control(world, target);
    cancel_ship_order(world, target);
    world
        .entity_mut(target)
        .remove::<(Autopilot, OrbitEcho, FlightCruiseCap)>();
    world.flush();

    let placed = placed_sections(world, target);
    let bindings = section_start_bindings(placed.iter().map(|(id, kind)| (id.as_str(), kind)));
    let has_thruster = placed
        .iter()
        .any(|(_, kind)| matches!(kind, SectionKind::Thruster(_)));
    // A station has no drive, and its STOP brakes on the RCS alone; GOTO and
    // ORBIT need a drive.
    let rcs_stop = matches!(taken, TakenType::Station);
    for (section, id) in live_sections(world, target) {
        let Some(sources) = bindings.get(&id).cloned() else {
            continue;
        };
        let Some((_, kind)) = placed.iter().find(|(placed, _)| *placed == id) else {
            continue;
        };
        let mut section = world.entity_mut(section);
        match kind {
            SectionKind::Turret(_) => {
                section.insert(SpaceshipTurretInputBinding(sources));
            }
            SectionKind::Torpedo(_) => {
                section.insert(SpaceshipTorpedoInputBinding(sources));
            }
            SectionKind::Railgun(_) => {
                section.insert(SpaceshipRailgunInputBinding(sources));
            }
            SectionKind::Mining(_) => {
                section.insert(SpaceshipMiningInputBinding(sources));
            }
            SectionKind::Hull(_)
            | SectionKind::Thruster(_)
            | SectionKind::Controller(_)
            | SectionKind::Docking(_)
            | SectionKind::CargoIntake(_) => {}
        }
    }

    let id = (matches!(taken, TakenType::Terms(FlownTermsType::Own))
        && world.get::<EntityId>(target).is_none())
    .then(|| unique_player_id(world, target));
    let mut root = world.entity_mut(target);
    root.insert((
        SpaceshipController::Player(PlayerControllerConfig {
            input_mapping: bindings,
        }),
        ShipCapabilities {
            stop_enabled: has_thruster || rcs_stop,
            goto_enabled: has_thruster,
            orbit_enabled: has_thruster,
            ..ShipCapabilities::default()
        },
        Allegiance::Player,
    ));
    match taken {
        TakenType::Station => {}
        TakenType::Terms(terms) => {
            // A parked hull has no id: the controlled ship is saved by one.
            if let Some(id) = id {
                root.insert(EntityId::new(id));
            }
            // A controlled ship belongs to no cell: the world streams around
            // it, and the save keeps it in the player's record.
            root.remove::<ChildOf>();
            root.insert((
                ScenarioAddressableMarker,
                ScenarioScopedMarker,
                FlownTerms(terms),
            ));
        }
    }
    world.entity_mut(target).insert(PlayerSpaceshipMarker);
}

/// An id no live root carries: `player`, else `player-2`, `player-3`, ...
fn unique_player_id(world: &mut World, except: Entity) -> String {
    let taken: Vec<String> = world
        .query::<(Entity, &EntityId)>()
        .iter(world)
        .filter(|(entity, _)| *entity != except)
        .map(|(_, id)| id.0.clone())
        .collect();
    std::iter::once("player".to_string())
        .chain((2..).map(|n| format!("player-{n}")))
        .find(|id| !taken.contains(id))
        .expect("an unbounded id sequence has a free id")
}

/// Whether a live weapon section stands on `root`.
fn armed(world: &mut World, root: Entity) -> bool {
    world
        .get::<Children>(root)
        .into_iter()
        .flatten()
        .any(|child| {
            let child = world.entity(*child);
            (child.contains::<TurretSectionMarker>()
                || child.contains::<TorpedoSectionMarker>()
                || child.contains::<RailgunSectionMarker>())
                && !child.contains::<SectionInactiveMarker>()
        })
}

/// The world position of `root`'s centre of mass.
fn centre_of_mass(world: &World, root: Entity) -> Vec3 {
    let root = world.entity(root);
    let position = root
        .get::<Position>()
        .map_or(Vec3::ZERO, |position| position.0);
    let rotation = root
        .get::<Rotation>()
        .map_or(Quat::IDENTITY, |rotation| rotation.0);
    let com = root
        .get::<ComputedCenterOfMass>()
        .map_or(Vec3::ZERO, |com| com.0);
    position + rotation * com
}

/// Give `root` the AI `controller` drives it with, and `capabilities`.
fn drive_by_ai(
    world: &mut World,
    root: Entity,
    controller: SpaceshipController,
    capabilities: ShipCapabilities,
) {
    let SpaceshipController::AI(config) = &controller else {
        panic!("switch_control: {root:?} returns to a driver that is no AI: {controller:?}");
    };
    let config: AIControllerConfig = config.clone();
    let armed = armed(world, root);
    let at = world
        .get::<Position>(root)
        .map_or(Vec3::ZERO, |position| position.0);
    let mut commands = world.commands();
    let mut entity = commands.entity(root);
    entity.insert((controller, capabilities));
    insert_ai_directives(&mut entity, &config, armed, at);
    world.flush();
}

/// A station left: its AI back, a fixed post at its centre of mass.
fn leave_station(world: &mut World, station: Entity) {
    let post = StationPost::Fixed {
        position: centre_of_mass(world, station),
    };
    drive_by_ai(world, station, station_ai(), station_capabilities(true));
    world.entity_mut(station).insert(post);
}

/// A ship left, on its `terms`; `taken` is the hull the player took.
fn leave_ship(world: &mut World, ship: Entity, taken: Entity, terms: FlownTermsType) {
    world
        .entity_mut(ship)
        .remove::<(ScenarioAddressableMarker, FlownTerms)>();
    match terms {
        FlownTermsType::Worker {
            controller,
            capabilities,
        } => drive_by_ai(world, ship, controller, capabilities),
        FlownTermsType::Fleet { side, contract } => {
            join_fleet(world, ship, taken, side, contract);
        }
        FlownTermsType::Own => {
            let station = docked_station(world, ship);
            match station {
                Some(station) if station == taken => work_for(world, ship, station),
                Some(station) => park(world, ship, station),
                None => {
                    let side = free_side(world, ship)
                        .unwrap_or_else(|| panic!("switch_control: no fleet slot for {ship:?}"));
                    join_fleet(world, ship, taken, side, None);
                }
            }
        }
    }
}

/// The station `ship` is docked at, if any.
fn docked_station(world: &World, ship: Entity) -> Option<Entity> {
    let docked = world.get::<DockedShip>(ship)?;
    let connection = world.get::<DockingConnection>(docked.connection)?;
    let other = if connection.first_ship == ship {
        connection.second_ship
    } else {
        connection.first_ship
    };
    world.get::<StationMarker>(other).map(|_| other)
}

/// A fleet slot no escort but `ship` holds.
fn free_side(world: &mut World, ship: Entity) -> Option<Vec3> {
    let taken: Vec<Vec3> = world
        .query_filtered::<(Entity, &AIFollow), With<PlayerFleetMarker>>()
        .iter(world)
        .filter(|(escort, _)| *escort != ship)
        .map(|(_, follow)| follow.side)
        .collect();
    FLEET_SIDES
        .iter()
        .copied()
        .find(|side| !taken.contains(side))
}

/// `ship` joins the fleet following `leader` on `side`: hired under
/// `contract`, or your own with none.
fn join_fleet(
    world: &mut World,
    ship: Entity,
    leader: Entity,
    side: Vec3,
    contract: Option<HireContract>,
) {
    drive_by_ai(
        world,
        ship,
        SpaceshipController::AI(AIControllerConfig {
            leash: Some(ESCORT_LEASH),
            ..AIControllerConfig::default()
        }),
        ShipCapabilities::default(),
    );
    let mut root = world.entity_mut(ship);
    root.insert((PlayerFleetMarker, AIFollow { leader, side }));
    match contract {
        Some(contract) => root.insert(contract),
        None => root.insert(OwnedShipMarker),
    };
}

/// `ship` becomes a worker of `station` on Idle, as an Assign of a fleet
/// ship makes one: the escort's AI, the player's side, no
/// [`OwnedShipMarker`], a body of the station's cell. A hull with no
/// generated id takes one minted in the station's cell. The station's books
/// take it through [`SwitchWorkerLeft`] before this returns.
///
/// # Panics
///
/// On a station with no generated id, or a mint [`SwitchTargets::plan`]
/// would have refused.
fn work_for(world: &mut World, ship: Entity, station: Entity) {
    let home = world
        .get::<GeneratedBodyId>(station)
        .cloned()
        .unwrap_or_else(|| panic!("switch_control: station {station:?} has no generated id"));
    let worker = match world.get::<GeneratedBodyId>(ship).cloned() {
        Some(id) => id,
        None => {
            let id = world
                .resource_mut::<OwnedHullIdAllocator>()
                .mint(home.origin)
                .unwrap_or_else(|| panic!("switch_control: no owned hull id is left for {ship:?}"));
            // The dock echo names the pair by id: it names the new one, so
            // the release reports the worker and no second dock fires.
            let old = world.get::<EntityId>(ship).map(|old| old.0.clone());
            let new = id.to_string();
            for hull in [ship, station] {
                if let Some(mut echo) = world.get_mut::<DockEcho>(hull) {
                    let info = &mut echo.info;
                    for named in [&mut info.id, &mut info.other_id] {
                        if Some(&*named) == old.as_ref() {
                            named.clone_from(&new);
                        }
                    }
                }
            }
            world
                .entity_mut(ship)
                .insert((id.clone(), EntityId::from(id.clone())));
            id
        }
    };
    cancel_ship_order(world, ship);
    world
        .entity_mut(ship)
        .remove::<(Autopilot, OrbitEcho, FlightCruiseCap)>();
    drive_by_ai(
        world,
        ship,
        SpaceshipController::AI(AIControllerConfig {
            leash: Some(ESCORT_LEASH),
            ..AIControllerConfig::default()
        }),
        ShipCapabilities::default(),
    );
    let cell = world.get::<ChildOf>(station).map(ChildOf::parent);
    let mut root = world.entity_mut(ship);
    root.insert((
        StationAssignment {
            station: home.clone(),
            run: WorkerRunType::Idle,
        },
        Allegiance::Player,
    ));
    // A ship docked at a station is a body of the station's cell.
    if let Some(cell) = cell {
        root.insert(ChildOf(cell));
    }
    world.flush();
    world.trigger(SwitchWorkerLeft {
        entity: ship,
        station: home,
        worker,
    });
}

/// `ship` parks where it lies at `station`, as a parked hull is: nobody
/// drives it, it is Neutral, every capability is off, and it is no body of
/// any cell and has no id. Its hold, balance and jobs stay.
fn park(world: &mut World, ship: Entity, station: Entity) {
    // A dock event names both hulls by id, and a parked hull has none.
    let connection = world
        .get::<DockedShip>(ship)
        .map(|docked| docked.connection);
    if world
        .get::<DockEcho>(station)
        .is_some_and(|echo| Some(echo.connection) == connection)
    {
        world.entity_mut(station).remove::<DockEcho>();
    }
    world.entity_mut(ship).remove::<(
        EntityId,
        GeneratedBodyId,
        ScenarioScopedMarker,
        ShipHelmOrder,
        ShipOrderHelmAuthority,
        Autopilot,
        OrbitEcho,
        DockEcho,
        FlightCruiseCap,
    )>();
    // Nobody aims a parked hull's guns.
    let sections: Vec<Entity> = world
        .get::<Children>(ship)
        .into_iter()
        .flatten()
        .copied()
        .collect();
    for section in sections {
        world.entity_mut(section).remove::<TurretDefenseTarget>();
    }

    world.entity_mut(ship).insert((
        SpaceshipController::None,
        crate::objects::spaceship::parked_capabilities(),
        Allegiance::Neutral,
        ParkedHull(station),
        OwnedShipMarker,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn entities() -> (Entity, Entity, Entity) {
        (
            Entity::from_raw_u32(1).unwrap(),
            Entity::from_raw_u32(2).unwrap(),
            Entity::from_raw_u32(3).unwrap(),
        )
    }

    fn yours() -> SwitchTargetFacts {
        SwitchTargetFacts {
            yours: true,
            ..default()
        }
    }

    /// A hull docked to the controlled one is a docked pair, either way
    /// round: a ship docked to a station it controls, or a station a
    /// controlled ship is docked at.
    #[test]
    fn a_docked_partner_is_a_docked_pair_whichever_holds_control() {
        let (ship, station, _) = entities();
        let station_facts = SwitchTargetFacts {
            station: true,
            ..yours()
        };
        assert_eq!(
            plan_switch(
                ship,
                &[(station, true)],
                station,
                &[ship],
                station_facts,
                false,
                false
            ),
            Ok(SwitchPlaceType::DockedPair)
        );
        assert_eq!(
            plan_switch(
                station,
                &[(ship, false)],
                ship,
                &[station],
                yours(),
                false,
                false
            ),
            Ok(SwitchPlaceType::DockedPair)
        );
    }

    /// Two ships docked at one station are together at that station.
    #[test]
    fn two_ships_at_one_station_switch_at_that_station() {
        let (ship, station, other) = entities();
        assert_eq!(
            plan_switch(
                ship,
                &[(station, true)],
                other,
                &[station],
                yours(),
                false,
                false
            ),
            Ok(SwitchPlaceType::Station(station))
        );
    }

    /// The rule refuses in order: the hull itself, not yours, dead, apart,
    /// and a full fleet only where the ship left would need a slot.
    #[test]
    fn a_switch_is_refused_in_check_order() {
        let (ship, station, other) = entities();
        assert_eq!(
            plan_switch(ship, &[(other, false)], ship, &[], yours(), false, false),
            Err(SwitchRefusalType::Apart)
        );
        assert_eq!(
            plan_switch(
                ship,
                &[(other, false)],
                other,
                &[ship],
                default(),
                false,
                false
            ),
            Err(SwitchRefusalType::NotYours)
        );
        let dead = SwitchTargetFacts {
            derelict: true,
            ..yours()
        };
        assert_eq!(
            plan_switch(ship, &[(other, false)], other, &[ship], dead, false, false),
            Err(SwitchRefusalType::Derelict)
        );
        assert_eq!(
            plan_switch(ship, &[(station, true)], other, &[], yours(), false, false),
            Err(SwitchRefusalType::Apart)
        );
        assert_eq!(
            plan_switch(
                ship,
                &[(other, false)],
                other,
                &[ship],
                yours(),
                true,
                false
            ),
            Err(SwitchRefusalType::FleetFull)
        );
        // Left at a station, the ship parks: no slot is needed.
        assert_eq!(
            plan_switch(
                ship,
                &[(station, true)],
                other,
                &[station],
                yours(),
                true,
                false
            ),
            Ok(SwitchPlaceType::Station(station))
        );
    }
}
