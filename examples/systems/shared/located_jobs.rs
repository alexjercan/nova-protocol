//! The walk the five located-job ranges share: New Game on a pinned seed as
//! the start role whose boards lean to the wanted kind, stream the window,
//! find a living station whose board posts a job of that kind, dock there,
//! accept it off the Jobs tab, read no Hand in claim while it is not done,
//! undock, do the job's work in the world, see the open world mark it done,
//! dock again and hand it in for the reward.
//!
//! Include with `#[path = "shared/located_jobs.rs"] mod located_jobs;` and
//! build the app with [`LocatedJobWalkPlugin`] and [`script`] for one
//! [`LocatedKindType`]. A caller that needs beats between the done and the
//! hand-in, or no hand-in, builds on [`walk_to_done`] and, when it hands in,
//! closes with [`hand_in`]. `NOVA_JOB_SEED=<u32>` plays another world seed than
//! the kind's pinned one, to hunt a seed whose window posts the kind. The
//! recover and the neutralize ranges take a job that names its own target
//! ([`Job::spawns_target`]): the board found no wreck or hostile in its
//! field, so the accept puts a derelict or one raider in the world at the
//! job's leg, and claim 1 reads it there. The neutralize range does not
//! fight: it spends the raider's sections as a scripted hit does. Each range
//! asserts the same four claims for its kind:
//!
//! | # | marker | claim |
//! | - | - | - |
//! | 1 | `outcome: a <kind> job is posted and accepted` | a living station's board posts the kind; after its row is picked and the row's Accept clicked, the job is held and its bodies, if the kind puts any in the world, stand under the poster's cell root |
//! | 2 | `outcome: the hand-in is refused until the <kind> job is done` | docked at the poster with the job held and its Assigned row picked, the row shows no Hand in claim and shows the hand-in station mark, hover `Hand in at <name>` |
//! | 3 | `outcome: the world marks the <kind> job done` | after the work the job reads ready while still held ([`Jobs::is_ready`]): listed done, or for a recovery its stack aboard with no done mark |
//! | 4 | `outcome: the hand-in pays the <kind> job` | docked again, with the done job's Assigned row picked, the Hand in claim's click pays the reward from the station, the played scenario grants its [`HandInGrant`], nothing leaves the hold and the job is listed completed |
//!
//! The escort range flies its work instead of editing the world: the player
//! flies to the waiting hauler with GOTO, holds formation on the leg, meets
//! the ambush and fights it with the hull's own turrets, the raider firing on
//! the hauler first and its mounts pinned, until the hauler reaches its
//! mark. Nothing teleports the hauler. It asserts four more claims
//! ([`EscortMarkers`]): the hauler waits for the rendezvous, leaves
//! when the escort arrives, the raiders spring with the escort in formation,
//! and the hauler outlives its first hit by the defense window.
//!
//! The distress and supply ranges park in flight off the caller first and
//! assert its objective marker chip. The supply range walks a medkit rescue
//! and docks with its caller twice: first with the hold one medkit short,
//! and asserts one more claim ([`LocatedJobMarkers::short`]), the job still
//! open under the HUD line `JOB-n: SHORT 1 MEDKIT` with the hold unchanged;
//! then it undocks, puts the last medkit in the hold and docks again, and
//! the done assert reads every medkit gone.

use std::{collections::BTreeSet, sync::Arc};

use avian3d::prelude::{AngularVelocity, LinearVelocity, Position, Rotation};
use bevy::prelude::*;
use nova_protocol::{
    nova_debug::harness::{press_action, release_action, shoot, AutopilotPlugin, Predicate},
    nova_interface::{
        jobs::prelude::{
            JOBS_ASSIGNED_ROW_PREFIX, JOBS_AVAILABLE_ROW_PREFIX, JOBS_GOAL_STEP_PREFIX,
            JOB_ACCEPT_PREFIX, JOB_HAND_IN_AT_PREFIX, JOB_HAND_IN_PREFIX,
        },
        pane::InterfacePaneType,
    },
    prelude::*,
};
use nova_ui::{
    prelude::{Selected, Tooltip},
    widget::TextFieldValue,
};
use nova_world::prelude::{desired_sectors, SectorRoot, WorldConfig};

/// The four `outcome:` markers a range emits, held as literals in the
/// including example so the probe roster test reads them beside the range.
#[derive(Clone, Copy, Debug)]
pub struct LocatedJobMarkers {
    /// Claim 1: the job is posted and the accept holds it and spawns its bodies.
    pub accepted: &'static str,
    /// Claim 2: the hand-in is refused while the job is not done.
    pub refused: &'static str,
    /// Claim 3: the world marks the job done.
    pub done: &'static str,
    /// Claim 4: the hand-in pays the job.
    pub paid: &'static str,
    /// The escort's flight claims; `None` for every other kind.
    pub escort: Option<EscortMarkers>,
    /// The supply range's claim that a dock with the hold short leaves the
    /// job open and the hold unchanged; `None` for every other kind.
    pub short: Option<&'static str>,
}

/// The four `outcome:` markers the escort range emits for its flight, held
/// as literals in the including example so the probe roster test reads them
/// beside the range.
#[derive(Clone, Copy, Debug)]
pub struct EscortMarkers {
    /// On the undock the leg is laid, not started, and the hauler wears no
    /// order while the player is farther than the rendezvous.
    pub waits: &'static str,
    /// The leg starts with the player inside the rendezvous, and the hauler
    /// wears its order and its cruise cap.
    pub leaves: &'static str,
    /// The first raider engages with the hauler at its cruise and the player
    /// in formation.
    pub springs: &'static str,
    /// The job is done, not lost, and the hauler outlived its first hit by
    /// the defense window.
    pub survives: &'static str,
}

/// Which located kind a range walks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocatedKindType {
    /// Take a stack off a wreck into the hold.
    Recover,
    /// See a hauler to its mark.
    Escort,
    /// Reach a caller: dock with a neutral derelict hull.
    Distress,
    /// Neutralize a named hostile hull.
    Neutralize,
    /// Bring a caller the goods it asks for: dock with it with them aboard.
    Supply,
}

impl LocatedKindType {
    /// The word the markers and the log lines use.
    pub const fn label(self) -> &'static str {
        match self {
            LocatedKindType::Recover => "recover",
            LocatedKindType::Escort => "escort",
            LocatedKindType::Distress => "distress",
            LocatedKindType::Neutralize => "neutralize",
            LocatedKindType::Supply => "supply",
        }
    }

    /// The start role whose boards post the kind and whose hull can do it.
    /// Escort and Supply play the military start: its Patrol mix weighs
    /// both, and the Bounty mix posts no Supply. Neutralize plays the bounty
    /// hunter, whose kill list counts the hand-in; Distress plays it too.
    pub const fn role(self) -> &'static str {
        match self {
            LocatedKindType::Recover => "base/scavenger",
            LocatedKindType::Escort => "base/military",
            LocatedKindType::Distress => "base/bounty_hunter",
            LocatedKindType::Neutralize => "base/bounty_hunter",
            LocatedKindType::Supply => "base/military",
        }
    }

    /// The world seed the range plays: `NOVA_JOB_SEED` when set, else one
    /// whose window around the docked start holds a living station posting
    /// the kind where the Jobs pane lists it.
    pub fn seed(self) -> u32 {
        if let Ok(seed) = std::env::var("NOVA_JOB_SEED") {
            return seed
                .parse()
                .unwrap_or_else(|error| panic!("NOVA_JOB_SEED '{seed}' is not a u32: {error}"));
        }
        self.pinned_seed()
    }

    const fn pinned_seed(self) -> u32 {
        match self {
            LocatedKindType::Recover => 15,
            LocatedKindType::Escort => 37,
            LocatedKindType::Distress => 16,
            LocatedKindType::Neutralize => 16,
            LocatedKindType::Supply => 5,
        }
    }

    /// Whether `kind` is this kind. A supply walk takes only a medkit
    /// rescue: the framing the range proves.
    pub fn wants(self, kind: &JobType, items: &GameItems) -> bool {
        match (self, kind) {
            (LocatedKindType::Recover, JobType::Salvage { .. })
            | (LocatedKindType::Escort, JobType::Escort { .. })
            | (LocatedKindType::Distress, JobType::Distress { .. })
            | (LocatedKindType::Neutralize, JobType::Bounty { .. }) => true,
            (LocatedKindType::Supply, JobType::Supply { item, .. }) => {
                *item == items.design(&ItemDesignId::from("base/Medkit")).id
            }
            _ => false,
        }
    }
}

const NEW_GAME_BUTTON: &str = "New Game Button";
const WORLD_NAME_FIELD: &str = "World Name Field";
const WORLD_NAME: &str = "Located Jobs World";
const SEED_FIELD: &str = "World Seed Field";
const CREATE_WORLD_BUTTON: &str = "Create World Button";
const WORLD_NEXT_BUTTON: &str = "World Next Button";
const JOBS_TAB: &str = "InterfaceTabJobs";

/// How far from a hull the player parks before the berth.
const PARK_DISTANCE: Meters = Meters(2_000.0);
/// The open world's escort rendezvous: how close the undocked player must
/// come to the waiting hauler before it leaves (`ESCORT_RENDEZVOUS` in
/// `nova_world_base::jobs`).
const ESCORT_RENDEZVOUS: Meters = Meters(1_000.0);
/// How much closer than the rendezvous the walk may read the player on the
/// frame after the leg starts: one clamped frame of GOTO approach.
const RENDEZVOUS_SLACK: Meters = Meters(250.0);
/// The hauler's cruise on its leg (`HAULER_CRUISE` in `nova_world_base::jobs`).
const HAULER_CRUISE: MetersPerSecond = MetersPerSecond(100.0);
/// How far over its cruise the hauler may read: the cap is a desired
/// velocity the drive settles on.
const CRUISE_SLACK: MetersPerSecond = MetersPerSecond(10.0);
/// How far from the hauler the player counts as in formation when the
/// raiders spring: GOTO parks 500 m off the hull.
const FORMATION: Meters = Meters(1_500.0);
/// Seconds of play after the spring the raiders must keep a living one in
/// Engage, and the window the hauler must outlive its first hit by when it
/// takes one: the fight a solo escort has to carry.
const DEFENSE_WINDOW_SECS: f32 = 20.0;
/// How far the base turret sections reach: 1000 m/s muzzle speed over a 2 s
/// projectile lifetime. The player holds fire outside it.
const TURRET_REACH: Meters = Meters(2_000.0);
/// The stand-off the player closes to on the raider it intercepts and holds
/// at while the turrets work, see [`CLOSE_SECONDS`]. Inside the raiders' own
/// 1.8 km fire gate, so the hold is a stand-off, not a range exploit; a
/// light-plate hull that closed to 1 km was shredded in 1.5 s.
const INTERCEPT_HOLD: Meters = Meters(1_600.0);
/// Seconds the player's closing speed takes to fall off toward
/// [`INTERCEPT_HOLD`]: the speed is the gap over this, so it eases out over
/// several seconds the RCS can brake without turning the hull.
const CLOSE_SECONDS: f32 = 8.0;
/// The fastest the player closes on, or opens from, the raider.
const CLOSE_SPEED_MAX: MetersPerSecond = MetersPerSecond(240.0);
/// Seconds the fight pins the component lock on the raider's mount for, and
/// refreshes it well inside: the game's own cycle pin is 2 s. A raider is
/// beaten when it has no working weapon left, so the escort shoots the
/// mounts off the raider with the fewest, not its hull plating.
const TURRET_PIN_SECS: f32 = 2.0;
/// Seconds of play between `escort job:` flight log lines.
const ESCORT_LOG_PERIOD_SECS: f32 = 1.0;

/// Seconds a load, a stream or a beat gets on a software-rendered GPU.
pub const SESSION_SECS: f32 = 240.0;
/// Seconds the work in the world gets.
const WORK_SECS: f32 = 480.0;
/// Seconds a click gets.
pub const BEAT_SECS: f32 = 60.0;
/// Frames a pane gets to draw.
pub const SETTLE_FRAMES: u32 = 6;
/// The virtual clock's clamp on the software rasterizer.
const WALK_CLOCK_SECS: f32 = 1.0;
/// What the open world's once `OnJobHandedIn` handler grants the player on a
/// world's first hand-in, over the job's reward, in credits.
pub const FIRST_DELIVERY_BONUS_CR: u32 = 50;

/// The credits the played scenario's `OnJobHandedIn` handlers grant the
/// player on the walk's hand-in, over the job's reward. The walk is a world's
/// first hand-in, so the open world grants [`FIRST_DELIVERY_BONUS_CR`]; a
/// range that plays a fixture with a grant of its own inserts the sum before
/// [`LocatedJobWalkPlugin`].
#[derive(Resource, Clone, Copy, Debug)]
pub struct HandInGrant(pub u32);

/// What the run chose and recorded between beats.
#[derive(Resource, Debug)]
pub struct LocatedJobWatch {
    /// The kind the range walks.
    kind: LocatedKindType,
    /// The markers the range emits.
    markers: LocatedJobMarkers,
    /// The posting station's typed id, the cell it stands in and where it
    /// stood when chosen.
    station: Option<(GeneratedBodyId, SectorCoord, Meters3)>,
    /// The job the walk accepts, and its row on the posted list.
    job: Option<(usize, Job)>,
    /// Whether the work's one-shot world edit landed.
    worked: bool,
    /// The player's and the station's balances before the hand-in.
    before_cr: Option<(u32, u32)>,
    /// What the escort flight saw.
    escort: EscortWatch,
}

/// What the escort range records over its flight.
#[derive(Debug, Default)]
struct EscortWatch {
    /// The player's distance to the hauler on the last frame the approach
    /// step ran, meters.
    approach_m: Option<f32>,
    /// The raider the player's guns are locked on.
    lock: Option<Entity>,
    /// The locked raider's mount the component lock is pinned on.
    pinned: Option<Entity>,
    /// The raiders neutralized during the fight, in order.
    disarmed: Vec<GeneratedBodyId>,
    /// Whether the weapons are raised.
    raised: bool,
    /// Whether the turret trigger is held.
    trigger: bool,
    /// Whether the locked raider stood inside [`TURRET_REACH`] on the last
    /// fight frame.
    in_reach: bool,
    /// Play seconds at the spring, when the first raider engaged.
    sprung_at: Option<f32>,
    /// Play seconds of the fight that a living raider spent in Engage.
    threatened_secs: f32,
    /// Each raider that engaged, in the order it first did.
    engaged: Vec<RaiderEngage>,
    /// Each body's last damage before it was neutralized: play seconds, and
    /// whether a round the player owns dealt it ([`note_the_last_damage`]).
    last_damage: Vec<(GeneratedBodyId, f32, bool)>,
    /// Each raider's hit points when first seen in the fight, and its lowest
    /// since. The hauler flies unarmed, so a drop is the player's fire.
    raider_hp: Vec<(GeneratedBodyId, f32, f32)>,
    /// Play seconds at the hauler's first hit.
    first_hit_at: Option<f32>,
    /// The hauler's lowest hit points seen, and its maximum.
    hp_low: Option<(f32, f32)>,
    /// Play seconds at the last flight log line.
    logged_at: Option<f32>,
}

impl LocatedJobWatch {
    fn new(kind: LocatedKindType, markers: LocatedJobMarkers) -> Self {
        Self {
            kind,
            markers,
            station: None,
            job: None,
            worked: false,
            before_cr: None,
            escort: EscortWatch::default(),
        }
    }
}

/// One raider's Engage over the fight.
#[derive(Debug)]
struct RaiderEngage {
    id: GeneratedBodyId,
    /// Play seconds it first engaged at.
    engaged_at: f32,
    /// Play seconds it first stood out of Engage and Evade at while not yet
    /// neutralized: a raider that broke off, whatever the reason.
    left_at: Option<f32>,
    /// Play seconds it was neutralized at, and whether that was the player's
    /// fire: it carries [`NeutralizedMarker`] and the last damage it took
    /// before the marker was a round the player owns.
    neutralized: Option<(f32, bool)>,
}

/// The walk's record and its clock hold.
pub struct LocatedJobWalkPlugin(pub LocatedKindType, pub LocatedJobMarkers);

impl Plugin for LocatedJobWalkPlugin {
    fn build(&self, app: &mut App) {
        assert_eq!(
            self.1.escort.is_some(),
            self.0 == LocatedKindType::Escort,
            "located jobs: the escort range, and only it, names its flight markers"
        );
        assert_eq!(
            self.1.short.is_some(),
            self.0 == LocatedKindType::Supply,
            "located jobs: the supply range, and only it, names its short-dock marker"
        );
        app.insert_resource(LocatedJobWatch::new(self.0, self.1));
        if !app.world().contains_resource::<HandInGrant>() {
            app.insert_resource(HandInGrant(FIRST_DELIVERY_BONUS_CR));
        }
        app.add_systems(Update, hold_the_walk_clock);
        if self.0 == LocatedKindType::Escort {
            app.add_observer(note_the_last_damage);
        }
    }
}

/// Hold the virtual clock's clamp at [`WALK_CLOCK_SECS`] every frame: a
/// scenario load hands `Time<Virtual>` back at its default.
fn hold_the_walk_clock(mut time: ResMut<Time<Virtual>>) {
    let clamp = std::time::Duration::from_secs_f32(WALK_CLOCK_SECS);
    if time.max_delta() != clamp {
        time.set_max_delta(clamp);
    }
}

/// A predicate from a closure over the world.
pub fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
    Arc::new(check)
}

fn kind(world: &World) -> LocatedKindType {
    world.resource::<LocatedJobWatch>().kind
}

fn tag(world: &World) -> &'static str {
    kind(world).label()
}

fn markers(world: &World) -> LocatedJobMarkers {
    world.resource::<LocatedJobWatch>().markers
}

/// The one player ship, if exactly one stands.
fn the_player(world: &World) -> Option<Entity> {
    let mut players = world.try_query_filtered::<Entity, With<PlayerSpaceshipMarker>>()?;
    let mut players = players.iter(world);
    let player = players.next()?;
    players.next().is_none().then_some(player)
}

/// The player's cell, once the player stands in an armed world: the start
/// docks the player at its starting station, so the spawn's cell is the
/// station's, not the origin.
fn player_cell(world: &World) -> Option<SectorCoord> {
    let edge = world
        .get_resource::<WorldConfig<NovaLayeredWorld>>()?
        .sector_edge;
    let at = world.get::<Position>(the_player(world)?)?.0;
    Some(SectorCoord::containing(Meters3::from_engine(at), edge))
}

/// The one player ship.
pub fn player(world: &World) -> Entity {
    the_player(world).expect("located jobs: exactly one player ship")
}

/// Note the last damage each generated body takes before it is neutralized,
/// and whether a round the player owns dealt it: what tells a raider the
/// player's fire neutralized from one that fell to something else. Rounds
/// into the wreck after the marker lands are not the cause and are skipped.
fn note_the_last_damage(
    damage: On<HealthApplyDamage>,
    bodies: Query<&GeneratedBodyId, Without<NeutralizedMarker>>,
    rounds: Query<&ProjectileOwner>,
    players: Query<(), With<PlayerSpaceshipMarker>>,
    time: Res<Time<Virtual>>,
    mut watch: ResMut<LocatedJobWatch>,
) {
    if damage.amount <= 0.0 {
        return;
    }
    let Ok(id) = bodies.get(damage.entity) else {
        return;
    };
    let by_player = damage
        .source
        .and_then(|source| rounds.get(source).ok())
        .is_some_and(|ProjectileOwner(owner)| players.contains(*owner));
    let now = time.elapsed_secs();
    let last = &mut watch.escort.last_damage;
    match last.iter_mut().find(|(seen, ..)| seen == id) {
        Some(entry) => *entry = (id.clone(), now, by_player),
        None => last.push((id.clone(), now, by_player)),
    }
}

/// The entity wearing the generated id `id`, if one does.
fn body_wearing(world: &World, id: &GeneratedBodyId) -> Option<Entity> {
    let mut query = world.try_query::<(Entity, &GeneratedBodyId)>()?;
    query
        .iter(world)
        .find(|(_, worn)| *worn == id)
        .map(|(entity, _)| entity)
}

fn station_root(world: &World) -> Option<Entity> {
    let (id, ..) = world.resource::<LocatedJobWatch>().station.clone()?;
    body_wearing(world, &id)
}

/// The posting station's root.
pub fn station(world: &World) -> Entity {
    station_root(world).expect("located jobs: the station stands")
}

/// The job the walk accepts, and its row on the posted list.
pub fn the_job(world: &World) -> (usize, Job) {
    world
        .resource::<LocatedJobWatch>()
        .job
        .clone()
        .expect("located jobs: the job is chosen")
}

/// The body the held job is about: the wreck, the hauler, the caller or the
/// hull.
fn located_body(world: &World) -> GeneratedBodyId {
    let (_, job) = the_job(world);
    job.located_body()
        .cloned()
        .expect("located jobs: a located job names a body")
}

fn world_shape(world: &World) -> (Meters, i32) {
    let config = world.resource::<WorldConfig<NovaLayeredWorld>>();
    (config.sector_edge, config.active_radius)
}

fn live_cells(world: &World) -> BTreeSet<SectorCoord> {
    world
        .try_query::<&SectorRoot>()
        .map(|mut query| query.iter(world).map(|root| root.0).collect())
        .unwrap_or_default()
}

/// Advance once the world is armed around one player ship and the live set
/// is exactly the window around `centre`.
fn window_is(
    centre: impl Fn(&World) -> Option<SectorCoord> + Send + Sync + 'static,
) -> Arc<Predicate> {
    when(move |world| {
        if !world.contains_resource::<WorldConfig<NovaLayeredWorld>>()
            || the_player(world).is_none()
        {
            return false;
        }
        let Some(centre) = centre(world) else {
            return false;
        };
        let (_, radius) = world_shape(world);
        live_cells(world) == desired_sectors(centre, radius)
    })
}

fn the_job_is_chosen() -> Arc<Predicate> {
    when(|world| world.resource::<LocatedJobWatch>().job.is_some())
}

fn the_job_is_held() -> Arc<Predicate> {
    when(|world| {
        world
            .resource::<LocatedJobWatch>()
            .job
            .as_ref()
            .is_some_and(|(_, job)| world.resource::<Jobs>().holds(&job.id))
    })
}

/// The job reads ready for its hand-in ([`Jobs::is_ready`] against the
/// player's hold): a recovery once its stack is aboard, any other kind once
/// marked done.
fn the_job_is_done() -> Arc<Predicate> {
    when(|world| {
        world
            .resource::<LocatedJobWatch>()
            .job
            .as_ref()
            .is_some_and(|(_, job)| {
                let hold = the_player(world).and_then(|player| world.get::<ShipInventory>(player));
                world.resource::<Jobs>().is_ready(job, hold)
            })
    })
}

fn the_job_is_dropped() -> Arc<Predicate> {
    when(|world| {
        world
            .resource::<LocatedJobWatch>()
            .job
            .as_ref()
            .is_some_and(|(_, job)| world.resource::<Jobs>().is_dropped(&job.id))
    })
}

fn the_job_is_completed() -> Arc<Predicate> {
    when(|world| {
        world
            .resource::<LocatedJobWatch>()
            .job
            .as_ref()
            .is_some_and(|(_, job)| world.resource::<Jobs>().is_completed(&job.id))
    })
}

/// Whether the player is docked, and with `target` when one is named.
fn docked_with(world: &World, target: Option<Entity>) -> bool {
    the_player(world).is_some_and(|player| {
        world.get::<DockedShip>(player).is_some_and(|docked| {
            target.is_none_or(|target| {
                world
                    .get::<DockingConnection>(docked.connection)
                    .is_some_and(|connection| {
                        connection.first_ship == target || connection.second_ship == target
                    })
            })
        })
    })
}

/// The player is docked with the posting station.
pub fn player_docked_at_the_station() -> Arc<Predicate> {
    when(|world| docked_with(world, station_root(world)))
}

fn player_docked() -> Arc<Predicate> {
    when(|world| docked_with(world, None))
}

/// The player is docked with nothing.
pub fn player_free() -> Arc<Predicate> {
    when(|world| the_player(world).is_some_and(|player| world.get::<DockedShip>(player).is_none()))
}

fn the_interface_shows(pane: Option<InterfacePaneType>) -> Arc<Predicate> {
    when(move |world| {
        world
            .get_resource::<State<PauseStates>>()
            .is_some_and(|pause| *pause.get() == PauseStates::Interface)
            && pane.is_none_or(|pane| {
                world
                    .get_resource::<InterfacePaneType>()
                    .is_some_and(|shown| *shown == pane)
            })
    })
}

/// The game runs: no interface and no pause is up.
pub fn unpaused() -> Arc<Predicate> {
    when(|world| {
        world
            .get_resource::<State<PauseStates>>()
            .is_some_and(|pause| *pause.get() == PauseStates::Unpaused)
    })
}

/// Every UI text on screen.
fn texts(world: &mut World) -> Vec<String> {
    world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.clone())
        .collect()
}

/// The index and texts of the Jobs pane's Available row
/// `JobsAvailableRow-<i>` whose title cell reads `title`.
pub fn posted_row(world: &World, title: &str) -> Option<(usize, Vec<String>)> {
    let rows: Vec<(usize, Entity)> = world
        .try_query::<(Entity, &Name)>()?
        .iter(world)
        .filter_map(|(entity, name)| {
            let index = name
                .as_str()
                .strip_prefix(JOBS_AVAILABLE_ROW_PREFIX)?
                .parse()
                .ok()?;
            Some((index, entity))
        })
        .collect();
    rows.into_iter().find_map(|(index, row)| {
        let mut texts = Vec::new();
        let mut stack = vec![row];
        while let Some(entity) = stack.pop() {
            let entity = world.entity(entity);
            if let Some(text) = entity.get::<Text>() {
                texts.push(text.0.clone());
            }
            if let Some(children) = entity.get::<Children>() {
                stack.extend(children.iter());
            }
        }
        texts
            .iter()
            .any(|text| text == title)
            .then_some((index, texts))
    })
}

/// The `Name` of the Jobs pane's picked row: the one Available, Assigned or
/// Goal row that carries [`Selected`]. The open tab carries it too, so the
/// row prefixes tell the rows from it. `None` with no row or more than one
/// picked.
pub fn picked_row(world: &World) -> Option<String> {
    let picked: Vec<String> = world
        .try_query_filtered::<&Name, With<Selected>>()?
        .iter(world)
        .map(Name::as_str)
        .filter(|name| {
            [
                JOBS_AVAILABLE_ROW_PREFIX,
                JOBS_ASSIGNED_ROW_PREFIX,
                JOBS_GOAL_STEP_PREFIX,
            ]
            .iter()
            .any(|prefix| name.starts_with(prefix))
        })
        .map(str::to_string)
        .collect();
    match picked.as_slice() {
        [one] => Some(one.clone()),
        _ => None,
    }
}

/// The Available row of the chosen job is the picked row and shows its
/// Accept.
fn the_posted_job_is_picked() -> Arc<Predicate> {
    when(|world| {
        let (_, job) = the_job(world);
        let title = job.title(world.resource::<GameItems>());
        posted_row(world, &title).is_some_and(|(row, _)| {
            picked_row(world) == Some(format!("{JOBS_AVAILABLE_ROW_PREFIX}{row}"))
                && ui_node_named(format!("{JOB_ACCEPT_PREFIX}{row}"))(world)
        })
    })
}

/// The Accept icon of the chosen job's Available row.
fn the_posted_accept(world: &World) -> String {
    let (_, job) = the_job(world);
    let title = job.title(world.resource::<GameItems>());
    let (row, _) = posted_row(world, &title)
        .unwrap_or_else(|| panic!("located jobs: the Jobs tab lists no row '{title}'"));
    format!("{JOB_ACCEPT_PREFIX}{row}")
}

/// The Hand in claim of the held job's row, `JobsAssignedRow-0`.
fn the_held_hand_in() -> String {
    format!("{JOB_HAND_IN_PREFIX}0")
}

/// The held job's row, `JobsAssignedRow-0`, is the picked row and its verb
/// box shows the node `<verb_prefix>0`.
fn the_held_job_is_picked(verb_prefix: &'static str) -> Arc<Predicate> {
    when(move |world| {
        picked_row(world) == Some(format!("{JOBS_ASSIGNED_ROW_PREFIX}0"))
            && ui_node_named(format!("{verb_prefix}0"))(world)
    })
}

/// Every text and hover under the held job's row, spans aside.
fn held_row_reads(world: &World) -> Vec<String> {
    let name = format!("{JOBS_ASSIGNED_ROW_PREFIX}0");
    let Some(row) = world.try_query::<(Entity, &Name)>().and_then(|mut query| {
        query
            .iter(world)
            .find(|(_, found)| found.as_str() == name)
            .map(|(entity, _)| entity)
    }) else {
        return Vec::new();
    };
    let mut reads = Vec::new();
    let mut stack = vec![row];
    while let Some(entity) = stack.pop() {
        let entity = world.entity(entity);
        if let Some(text) = entity.get::<Text>() {
            reads.push(text.0.clone());
        }
        if let Some(hover) = entity.get::<Tooltip>() {
            reads.push(hover.0.clone());
        }
        if let Some(children) = entity.get::<Children>() {
            stack.extend(children.iter());
        }
    }
    reads
}

/// A text or hover of the held job's row reads `word`.
fn the_held_row_reads(word: &'static str) -> Arc<Predicate> {
    when(move |world| held_row_reads(world).iter().any(|read| read == word))
}

/// The held job's row ends a read with the chosen job's title: the Job
/// cell's hover reads it whole when the cell cuts it.
fn the_held_row_reads_the_title() -> Arc<Predicate> {
    when(|world| {
        let (_, job) = the_job(world);
        let title = job.title(world.resource::<GameItems>());
        held_row_reads(world)
            .iter()
            .any(|read| read.ends_with(&title))
    })
}

fn ui_node_named(name: impl Into<String>) -> Arc<Predicate> {
    let name = name.into();
    when(move |world| {
        world
            .try_query::<&Name>()
            .is_some_and(|mut query| query.iter(world).any(|found| found.as_str() == name))
    })
}

/// Teleport the player to `position`, at rest.
fn park_player(world: &mut World, position: Meters3) {
    let player = player(world);
    world.entity_mut(player).insert((
        Position(position.to_engine()),
        LinearVelocity::ZERO,
        AngularVelocity::ZERO,
    ));
    info!("{} job: the player jumps to {position:?}", tag(world));
}

/// Where the player parks beside the body `root`: [`PARK_DISTANCE`] from it
/// toward the world origin.
fn park_beside(world: &mut World, root: Entity) {
    let at = world
        .get::<Position>(root)
        .map(|position| Meters3::from_engine(position.0))
        .expect("located jobs: the body stands");
    let toward_origin = (-at.get()).normalize_or(Vec3::X);
    park_player(
        world,
        Meters3(at.get() + toward_origin * PARK_DISTANCE.get()),
    );
}

/// Teleport the player to the posting station's side, at rest.
pub fn park_beside_the_station(world: &mut World) {
    let station = station(world);
    park_beside(world, station);
}

/// `section`'s position and rotation in `root`'s frame, by its mount chain.
fn local_pose(world: &World, section: Entity, root: Entity) -> (Vec3, Quat) {
    let (mut position, mut rotation, mut at) = (Vec3::ZERO, Quat::IDENTITY, section);
    while at != root {
        let transform = world
            .get::<Transform>(at)
            .expect("located jobs: a mounted section has a transform");
        position = transform.translation + transform.rotation * position;
        rotation = transform.rotation * rotation;
        at = world
            .get::<ChildOf>(at)
            .expect("located jobs: a section's chain reaches its root")
            .parent();
    }
    (position, rotation)
}

/// Whether `entity`'s mount chain reaches `root`.
fn mounted_on(world: &World, entity: Entity, root: Entity) -> bool {
    let mut at = entity;
    while let Some(parent) = world.get::<ChildOf>(at).map(ChildOf::parent) {
        if parent == root {
            return true;
        }
        at = parent;
    }
    false
}

/// The free, live docking ports mounted on `root`, in `Entity` order. Bevy
/// stores the entity index inverted, so this is the newest index first; the
/// harness only needs the order to be stable between docks.
fn free_ports(world: &mut World, root: Entity) -> Vec<Entity> {
    let ports: Vec<Entity> = world
        .query_filtered::<Entity, (
            With<DockingSectionMarker>,
            Without<DockedPort>,
            Without<SectionInactiveMarker>,
        )>()
        .iter(world)
        .collect();
    let mut ports: Vec<Entity> = ports
        .into_iter()
        .filter(|port| mounted_on(world, *port, root))
        .collect();
    ports.sort();
    ports
}

/// The first free, live docking port mounted on `root`, in `Entity` order.
fn free_port(world: &mut World, root: Entity) -> Entity {
    free_ports(world, root)
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("located jobs: {root:?} has no free docking port"))
}

/// The free port of `target` that faces most squarely away from its root,
/// so the berth sets the player outside the hull.
fn outward_port(world: &mut World, target: Entity) -> Entity {
    free_ports(world, target)
        .into_iter()
        .map(|port| {
            let (at, rotation) = local_pose(world, port, target);
            let facing = (rotation * Vec3::NEG_Z).dot(at.normalize_or_zero());
            (port, facing)
        })
        .max_by(|a, b| a.1.total_cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
        .map(|(port, _)| port)
        .unwrap_or_else(|| panic!("located jobs: {target:?} has no free docking port"))
}

/// Put the player on the berth at `target`'s collar and ask to dock, every
/// frame until the dock takes.
fn berth_and_dock(world: &mut World, target: Entity) {
    let player = player(world);
    if world.get::<DockedShip>(player).is_some() {
        return;
    }
    let target_port = outward_port(world, target);
    let player_port = free_port(world, player);
    let body = |entity: Entity| {
        (
            world
                .get::<Position>(entity)
                .expect("a hull has a position")
                .0,
            world
                .get::<Rotation>(entity)
                .expect("a hull has a rotation")
                .0,
            world
                .get::<LinearVelocity>(entity)
                .map_or(Vec3::ZERO, |v| v.0),
            world
                .get::<AngularVelocity>(entity)
                .map_or(Vec3::ZERO, |w| w.0),
        )
    };
    let (target_at, target_rot, target_velocity, target_spin) = body(target);
    let (port_at, port_rot) = local_pose(world, target_port, target);
    let (own_at, own_rot) = local_pose(world, player_port, player);
    let (position, rotation) = parked_hull_pose(
        (target_at, target_rot),
        (port_at, port_rot),
        (own_at, own_rot),
    );
    world.entity_mut(player).insert((
        Position(position),
        Rotation(rotation),
        LinearVelocity(target_velocity),
        AngularVelocity(target_spin),
    ));
    world.trigger(DockingConnectionRequest {
        entity: player,
        target,
    });
}

/// One frame of the berth and dock with the posting station.
pub fn berth_and_dock_at_the_station(world: &mut World) {
    let station = station(world);
    berth_and_dock(world, station);
}

/// Activate the UI node named `name`, as a click on it would.
pub fn activate_named(world: &mut World, name: &str) {
    let target = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .find(|(_, found)| found.as_str() == name)
        .map(|(entity, _)| entity)
        .unwrap_or_else(|| panic!("located jobs: no node named '{name}'"));
    world.trigger(bevy::ui_widgets::Activate { entity: target });
}

fn set_field_text(world: &mut World, name: &str, text: &str) {
    let mut fields = world.query::<(&Name, &mut TextFieldValue)>();
    let (_, mut value) = fields
        .iter_mut(world)
        .find(|(found, _)| found.as_str() == name)
        .unwrap_or_else(|| panic!("located jobs: no field named '{name}'"));
    value.0 = text.to_string();
}

/// Every living, non-Enemy station board in the window, nearest the origin
/// first: the id, the cell, the position and the jobs.
fn posted_boards(world: &mut World) -> Vec<(GeneratedBodyId, SectorCoord, Meters3, Vec<Job>)> {
    let (edge, _) = world_shape(world);
    let mut boards: Vec<(GeneratedBodyId, SectorCoord, Meters3, Vec<Job>)> = world
        .query_filtered::<(
            &GeneratedBodyId,
            &Position,
            &JobBoard,
            Has<DerelictShipMarker>,
            Option<&Allegiance>,
        ), With<StationMarker>>()
        .iter(world)
        .filter(|(.., derelict, allegiance)| !derelict && *allegiance != Some(&Allegiance::Enemy))
        .map(|(id, position, board, ..)| {
            let position = Meters3::from_engine(position.0);
            (
                id.clone(),
                SectorCoord::containing(position, edge),
                position,
                board.0.clone(),
            )
        })
        .collect();
    boards.sort_by(|a, b| {
        a.2.distance(Meters3::ZERO)
            .get()
            .total_cmp(&b.2.distance(Meters3::ZERO).get())
            .then_with(|| a.0.cmp(&b.0))
    });
    boards
}

/// Whether the player's hold takes the whole stack a recovery or a supply
/// asks for.
fn stack_fits(world: &World, job: &Job) -> bool {
    let (JobType::Salvage { item, count, .. } | JobType::Supply { item, count, .. }) = &job.kind
    else {
        return true;
    };
    let items = world.resource::<GameItems>();
    the_player(world)
        .and_then(|player| world.get::<ShipInventory>(player))
        .is_some_and(|hold| {
            items.design(item).stack_mass_g(*count) <= u64::from(hold.free_g(items))
        })
}

/// Pick the nearest living, non-Enemy station whose board posts a job of
/// the walked kind the hull can do, and that job; nothing while no board
/// does, so the step keeps looking as boards post. A recovery or a
/// neutralize is taken only when it names its own target.
fn choose_the_job(world: &mut World) {
    let kind = kind(world);
    let boards = posted_boards(world);
    // The Jobs pane disables Accept on a job the hull cannot do.
    let player = player(world);
    let mut fit = JobHullFit {
        has_cargo_intake: false,
        hold_capacity_g: world
            .get::<ShipInventory>(player)
            .map_or(0, ShipInventory::capacity_g),
        has_clamp: false,
        has_weapon: false,
    };
    for (&ChildOf(root), clamp, turret, bay, railgun) in world
        .query_filtered::<(
            &ChildOf,
            Has<DockingSectionMarker>,
            Has<TurretSectionMarker>,
            Has<TorpedoSectionMarker>,
            Has<RailgunSectionMarker>,
        ), (With<SectionMarker>, Without<SectionInactiveMarker>)>()
        .iter(world)
    {
        if root == player {
            fit.has_clamp |= clamp;
            fit.has_weapon |= turret || bay || railgun;
        }
    }
    let items = world.resource::<GameItems>();
    let found = boards.iter().find_map(|(id, cell, position, board)| {
        board
            .iter()
            .enumerate()
            .find(|(_, job)| {
                let own_target = match job.kind {
                    JobType::Salvage { .. } | JobType::Bounty { .. } => job.spawns_target(),
                    _ => true,
                };
                kind.wants(&job.kind, items)
                    && own_target
                    && stack_fits(world, job)
                    && plan_job_hull_fit(job, items, fit).is_ok()
            })
            .map(|(index, job)| (id.clone(), *cell, *position, index, job.clone()))
    });
    let Some((id, cell, position, index, job)) = found else {
        return;
    };
    let items = world.resource::<GameItems>().clone();
    info!(
        "{} job: '{id}' in cell {cell} posts row {index}: {} for {} cr",
        kind.label(),
        job.title(&items),
        job.reward.total_cr()
    );
    let mut watch = world.resource_mut::<LocatedJobWatch>();
    watch.station = Some((id, cell, position));
    watch.job = Some((index, job));
}

/// Every station board in the window, for the log when none posts the kind.
fn describe_the_boards(world: &World) -> String {
    let items = world.resource::<GameItems>();
    let Some(mut boards) =
        world.try_query_filtered::<(&GeneratedBodyId, &JobBoard), With<StationMarker>>()
    else {
        return "no boards".to_string();
    };
    boards
        .iter(world)
        .map(|(id, board)| {
            format!(
                "{id}: {}",
                board
                    .0
                    .iter()
                    .map(|job| job.title(items))
                    .collect::<Vec<_>>()
                    .join("; ")
            )
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

/// Press and release a key action, one frame each.
pub fn tap(
    script: AutopilotPlugin<GameStates>,
    label: &str,
    action: &'static str,
    landed: Arc<Predicate>,
) -> AutopilotPlugin<GameStates> {
    script
        .step(format!("located jobs: press {label}"))
        .on_enter(press_action(action))
        .until(frames(1))
        .add()
        .step(format!("located jobs: let {label} up"))
        .on_enter(release_action(action))
        .until(landed)
        .deadline(SESSION_SECS)
        .add()
}

/// Open the interface and its Jobs tab.
fn open_the_jobs_tab(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
    tap(
        script,
        "the interface key",
        "interface_toggle",
        the_interface_shows(None),
    )
    .click_named(
        "located jobs: open the Jobs tab",
        JOBS_TAB,
        the_interface_shows(Some(InterfacePaneType::Jobs)),
        BEAT_SECS,
    )
    .step("located jobs: settle the Jobs tab")
    .until(frames(SETTLE_FRAMES))
    .add()
}

/// Claim 1: the accept holds the job and its bodies stand.
fn assert_the_accept(world: &mut World) {
    let tag = tag(world);
    let (_, job) = the_job(world);
    let items = world.resource::<GameItems>().clone();
    let jobs = world.resource::<Jobs>().clone();
    assert_eq!(
        jobs.held(),
        std::slice::from_ref(&job),
        "{tag} job: the job is held"
    );
    assert!(
        !jobs.is_done(&job.id),
        "{tag} job: the job is not done at the accept"
    );
    let station = station(world);
    let root = world
        .get::<ChildOf>(station)
        .expect("a generated station stands under its cell root")
        .parent();
    let mut bodies = Vec::new();
    for id in job.spawned_bodies() {
        let entity = body_wearing(world, &id)
            .unwrap_or_else(|| panic!("{tag} job: the accept put '{id}' in the world"));
        assert_eq!(
            world.get::<ChildOf>(entity).map(ChildOf::parent),
            Some(root),
            "{tag} job: '{id}' stands under the poster's cell root"
        );
        bodies.push(id.to_string());
    }
    match &job.kind {
        JobType::Escort {
            hauler, raiders, ..
        } => {
            let entity = body_wearing(world, hauler).expect("the hauler stands");
            assert!(
                world.get::<ShipHelmOrder>(entity).is_none(),
                "{tag} job: the hauler waits with no helm order while the player is docked"
            );
            assert!(
                jobs.legs().any(|(id, leg)| *id == job.id && !leg.started),
                "{tag} job: the hauler's leg is laid and not started"
            );
            let waiting = job
                .id
                .possible_bodies()
                .iter()
                .filter(|id| id.stem.ends_with("_raider") && body_wearing(world, id).is_some())
                .count();
            assert_eq!(
                waiting as u32, *raiders,
                "{tag} job: the accept puts the posted raider count in wait"
            );
        }
        JobType::Distress { caller } | JobType::Supply { caller, .. } => {
            let entity = body_wearing(world, caller).expect("the caller stands");
            assert!(
                world.get::<DerelictShipMarker>(entity).is_some(),
                "{tag} job: the caller drifts derelict"
            );
            assert_eq!(
                world.get::<Allegiance>(entity),
                Some(&Allegiance::Neutral),
                "{tag} job: the caller is neutral"
            );
            if let JobType::Supply { item, .. } = &job.kind {
                assert_eq!(
                    world
                        .get::<ShipInventory>(entity)
                        .map_or(0, |hold| hold.count(item)),
                    0,
                    "{tag} job: the caller carries none of the {item} it asks for"
                );
            }
        }
        JobType::Salvage {
            wreck, item, count, ..
        } => {
            let entity = body_wearing(world, wreck).expect("the wreck stands");
            let aboard = world
                .get::<ShipInventory>(entity)
                .map_or(0, |hold| hold.count(item));
            assert!(
                aboard >= *count,
                "{tag} job: the wreck carries {aboard} of the {count} {item} asked"
            );
            assert!(
                job.spawns_target(),
                "{tag} job: the walk took a recovery that names its own wreck"
            );
            assert!(
                world.get::<DerelictShipMarker>(entity).is_some(),
                "{tag} job: the job's own wreck drifts derelict"
            );
            assert_eq!(
                world.get::<Allegiance>(entity),
                Some(&Allegiance::Neutral),
                "{tag} job: the job's own wreck is neutral"
            );
            assert_the_leg(world, &job, entity);
        }
        JobType::Bounty { hull, .. } => {
            let entity = body_wearing(world, hull).expect("the hull stands");
            assert!(
                world.get::<NeutralizedMarker>(entity).is_none(),
                "{tag} job: the hull is not neutralized yet"
            );
            assert!(
                job.spawns_target(),
                "{tag} job: the walk took a neutralize that names its own raider"
            );
            assert_eq!(
                world.get::<Allegiance>(entity),
                Some(&Allegiance::Enemy),
                "{tag} job: the job's own raider is Enemy"
            );
            assert_the_leg(world, &job, entity);
        }
        JobType::Delivery { .. } => panic!("{tag} job: a located job was chosen"),
    }
    let title = job.title(&items);
    let shown = texts(world);
    // A heading renders upper-case; the Map's job lamp reads `Assigned`, so
    // an exact match tells the Jobs heading from it.
    assert!(
        shown.contains(&"ASSIGNED".to_string()),
        "{tag} job: the Assigned header shows: {shown:?}"
    );
    assert_eq!(
        picked_row(world),
        Some(format!("{JOBS_ASSIGNED_ROW_PREFIX}0")),
        "{tag} job: the pick follows the accepted job into Assigned"
    );
    nova_probe::probe_marker(
        world,
        markers(world).accepted,
        serde_json::json!({ "job": job.id.to_string(), "title": title, "bodies": bodies }),
    );
    info!("{tag} job: holds '{}' ({title}); bodies {bodies:?}", job.id);
}

/// How far off its posted leg a job's own target may read at the accept
/// assert: the wreck drifts and the raider holds its wait point on its
/// drive, a few frames after the spawn.
const LEG_SLACK: Meters = Meters(500.0);

/// The job's own target `entity` stands the job's leg from its poster,
/// within [`LEG_SLACK`].
fn assert_the_leg(world: &World, job: &Job, entity: Entity) {
    let tag = tag(world);
    let out = distance_between(world, station(world), entity);
    assert!(
        (out - job.leg_m as f32).abs() <= LEG_SLACK.get(),
        "{tag} job: the job's own target stands {out:.0} m from the poster on a {} m leg",
        job.leg_m
    );
    info!(
        "{tag} job: the job's own target stands {out:.0} m out on a {} m leg",
        job.leg_m
    );
}

/// Claim 2: while the job is not done, the held job's row shows no Hand in
/// claim and shows its hand-in station mark.
fn assert_the_refusal(world: &mut World) {
    let tag = tag(world);
    let (_, job) = the_job(world);
    assert_eq!(
        picked_row(world),
        Some(format!("{JOBS_ASSIGNED_ROW_PREFIX}0")),
        "{tag} job: the held job's row is picked"
    );
    assert!(
        !ui_node_named(the_held_hand_in())(world),
        "{tag} job: no Hand in claim shows while the job is not done"
    );
    let mark = format!("{JOB_HAND_IN_AT_PREFIX}0");
    let hover = world
        .query::<(&Name, &Tooltip)>()
        .iter(world)
        .find(|(name, _)| name.as_str() == mark)
        .map(|(_, hover)| hover.0.clone())
        .unwrap_or_else(|| panic!("{tag} job: the held job's row shows its station mark"));
    assert!(
        hover.starts_with("Hand in at "),
        "{tag} job: the station mark's hover names the hand-in station: {hover}"
    );
    nova_probe::probe_marker(
        world,
        markers(world).refused,
        serde_json::json!({ "job": job.id.to_string(), "station_mark": hover }),
    );
    info!("{tag} job: no Hand in claim; the station mark reads '{hover}'");
}

/// Spend every weapon, controller and thruster section mounted on `root`
/// to zero health, as a scripted hit does, so the hull neutralizes.
fn disable_the_hull(world: &mut World, root: Entity) {
    let sections: Vec<Entity> = world
        .query_filtered::<Entity, (
            With<Health>,
            Or<(
                With<TurretSectionMarker>,
                With<TorpedoSectionMarker>,
                With<RailgunSectionMarker>,
                With<ControllerSectionMarker>,
                With<ThrusterSectionMarker>,
            )>,
        )>()
        .iter(world)
        .filter(|section| mounted_on(world, *section, root))
        .collect();
    for section in sections {
        let left = world.get::<Health>(section).expect("queried").current;
        if left > 0.0 {
            world.trigger(HealthApplyDamage {
                entity: section,
                source: None,
                amount: left,
            });
        }
    }
}

/// The hauler the held escort names, standing.
fn the_hauler(world: &World) -> Entity {
    let body = located_body(world);
    body_wearing(world, &body).unwrap_or_else(|| panic!("escort job: no hauler '{body}' stands"))
}

/// The distance between two standing bodies, meters.
fn distance_between(world: &World, a: Entity, b: Entity) -> f32 {
    let at = |entity: Entity| {
        Meters3::from_engine(
            world
                .get::<Position>(entity)
                .unwrap_or_else(|| panic!("escort job: {entity:?} has no position"))
                .0,
        )
    };
    at(a).distance(at(b)).get()
}

/// The unit direction from `from` to `to`, or `None` when they coincide.
fn facing_toward(world: &World, from: Entity, to: Entity) -> Option<Dir3> {
    let at = |entity: Entity| {
        world
            .get::<Position>(entity)
            .unwrap_or_else(|| panic!("escort job: {entity:?} has no position"))
            .0
    };
    Dir3::new(at(to) - at(from)).ok()
}

/// A body's speed, meters per second.
fn speed_of(world: &World, entity: Entity) -> f32 {
    world.get::<LinearVelocity>(entity).map_or(0.0, |velocity| {
        MetersPerSecond3::from_engine(velocity.0).get().length()
    })
}

/// Whether the held escort's leg started.
fn the_leg_started() -> Arc<Predicate> {
    when(|world| {
        let (_, job) = the_job(world);
        world
            .resource::<Jobs>()
            .legs()
            .any(|(id, leg)| *id == job.id && leg.started)
    })
}

/// The held escort's raiders that stand and are not neutralized, with each
/// one's behavior state.
fn living_raiders(world: &World) -> Vec<(Entity, GeneratedBodyId, Option<AIBehaviorState>)> {
    let (_, job) = the_job(world);
    job.raider_ids()
        .into_iter()
        .filter_map(|id| {
            let raider = body_wearing(world, &id)?;
            world
                .get::<NeutralizedMarker>(raider)
                .is_none()
                .then(|| (raider, id, world.get::<AIBehaviorState>(raider).copied()))
        })
        .collect()
}

/// A raider's working turret mounts in stable order: the sections the
/// neutralize rule counts as its weapons.
fn working_mounts(world: &mut World, raider: Entity) -> Vec<Entity> {
    let mut mounts: Vec<Entity> = world
        .query_filtered::<(Entity, &ChildOf), (With<TurretSectionMarker>, Without<SectionInactiveMarker>)>()
        .iter(world)
        .filter(|(_, ChildOf(parent))| *parent == raider)
        .map(|(entity, _)| entity)
        .collect();
    mounts.sort();
    mounts
}

/// Whether any raider of the held escort is engaging.
fn a_raider_engages() -> Arc<Predicate> {
    when(|world| {
        living_raiders(world)
            .iter()
            .any(|(.., state)| *state == Some(AIBehaviorState::Engage))
    })
}

/// Put the player on a GOTO to the hauler when it flies none: a completed
/// GOTO parks 500 m off the hull and drops the autopilot, and the hauler
/// moves on.
fn goto_the_hauler(world: &mut World) {
    let player = player(world);
    if world.get::<Autopilot>(player).is_some() {
        return;
    }
    let hauler = the_hauler(world);
    world
        .entity_mut(player)
        .insert(Autopilot::engage(AutopilotAction::Goto { target: hauler }));
}

/// One line of the flight, once per [`ESCORT_LOG_PERIOD_SECS`] of play: the
/// hauler's speed and hit points, the player's distance and each living
/// raider's state and distances.
fn log_the_flight(world: &mut World, stage: &str) {
    let now = world.resource::<Time<Virtual>>().elapsed_secs();
    let due = world
        .resource::<LocatedJobWatch>()
        .escort
        .logged_at
        .is_none_or(|last| now - last >= ESCORT_LOG_PERIOD_SECS);
    if !due {
        return;
    }
    world.resource_mut::<LocatedJobWatch>().escort.logged_at = Some(now);
    let player = player(world);
    let hauler = the_hauler(world);
    let hp = world
        .get::<Health>(hauler)
        .map_or("none".to_string(), |health| {
            format!("{:.0}/{:.0}", health.current, health.max)
        });
    let raiders: Vec<String> = living_raiders(world)
        .into_iter()
        .map(|(raider, id, state)| {
            let hp = world
                .get::<Health>(raider)
                .map_or("none".to_string(), |health| {
                    format!("{:.0}/{:.0}", health.current, health.max)
                });
            format!(
                "{id}: {state:?} hp={hp} to_hauler={:.0}m to_player={:.0}m",
                distance_between(world, raider, hauler),
                distance_between(world, raider, player)
            )
        })
        .collect();
    info!(
        "escort job: {stage} t={now:.1} hauler_speed={:.1}m/s hauler_hp={hp} \
         player_dist={:.0}m player_speed={:.1}m/s raiders=[{}]",
        speed_of(world, hauler),
        distance_between(world, player, hauler),
        speed_of(world, player),
        raiders.join(", ")
    );
}

/// One frame of the approach: fly GOTO to the hauler and note the distance,
/// so the departure assert reads where the player stood as the leg started.
fn approach_the_hauler(world: &mut World) {
    goto_the_hauler(world);
    let player = player(world);
    let hauler = the_hauler(world);
    let distance = distance_between(world, player, hauler);
    world.resource_mut::<LocatedJobWatch>().escort.approach_m = Some(distance);
    log_the_flight(world, "approach");
}

/// One frame of the formation leg: keep GOTO on the hauler and log.
fn hold_formation(world: &mut World) {
    goto_the_hauler(world);
    log_the_flight(world, "formation");
}

/// How much nearer the hauler another raider must stand before the fight
/// drops a lock on a raider that is not firing on it, meters: two raiders
/// closing on the hauler side by side would otherwise trade the lock every
/// frame and the lock focus would never complete.
const THREAT_SWITCH_MARGIN: Meters = Meters(300.0);

/// The raider the escort shoots: one in Engage on the hauler, keeping the
/// current lock while it still is one, else the one nearest the hauler; a
/// lock on a raider that is not firing on the hauler holds unless another
/// stands [`THREAT_SWITCH_MARGIN`] nearer the hauler.
fn the_threat(
    world: &World,
    hauler: Entity,
    raiders: &[(Entity, GeneratedBodyId, Option<AIBehaviorState>)],
    lock: Option<Entity>,
) -> Option<Entity> {
    let to_hauler = |raider: Entity| distance_between(world, raider, hauler);
    let firing: Vec<Entity> = raiders
        .iter()
        .filter(|(raider, _, state)| {
            *state == Some(AIBehaviorState::Engage)
                && world.get::<AITarget>(*raider).and_then(|target| **target) == Some(hauler)
        })
        .map(|(raider, ..)| *raider)
        .collect();
    if let Some(lock) = lock.filter(|lock| firing.contains(lock)) {
        return Some(lock);
    }
    if let Some(nearest) = firing
        .iter()
        .copied()
        .min_by(|a, b| to_hauler(*a).total_cmp(&to_hauler(*b)))
    {
        return Some(nearest);
    }
    let nearest = raiders
        .iter()
        .map(|(raider, ..)| *raider)
        .min_by(|a, b| to_hauler(*a).total_cmp(&to_hauler(*b)))?;
    match lock.filter(|lock| raiders.iter().any(|(living, ..)| living == lock)) {
        Some(lock) if to_hauler(lock) - to_hauler(nearest) < THREAT_SWITCH_MARGIN.get() => {
            Some(lock)
        }
        _ => Some(nearest),
    }
}

/// One frame of the fight: intercept the raider that threatens the hauler
/// ([`the_threat`]) on a steered velocity hold with the nose on it, lock it,
/// raise the weapons and hold the turret trigger once they are hot and it
/// stands inside [`TURRET_REACH`], pin the component lock on its first working
/// mount once the lock focus completes and on the next as each dies, retarget
/// when the threat changes or falls, and note each raider's hit points, the
/// raiders neutralized, the seconds a raider spent in Engage, and the hauler's
/// first hit and lowest hit points. The trigger is released on a re-lock: the
/// fire inputs latch and a safety interrupt needs a fresh press.
fn fight_the_ambush(world: &mut World, player: Entity, hauler: Entity, job: &Job) {
    let (now, dt) = {
        let time = world.resource::<Time<Virtual>>();
        (time.elapsed_secs(), time.delta_secs())
    };
    let raiders = living_raiders(world);
    let lock_now = world.resource::<LocatedJobWatch>().escort.lock;
    let threat = the_threat(world, hauler, &raiders, lock_now).map(|raider| {
        let id = raiders
            .iter()
            .find(|(living, ..)| *living == raider)
            .map(|(_, id, _)| id.clone())
            .expect("the threat is one of the living raiders");
        let mounts = working_mounts(world, raider);
        let hp = world
            .get::<Health>(raider)
            .map_or(f32::INFINITY, |health| health.current);
        (
            raider,
            id,
            distance_between(world, raider, player),
            mounts,
            hp,
        )
    });
    let (lock, raised, trigger, in_reach) = {
        let escort = &world.resource::<LocatedJobWatch>().escort;
        (escort.lock, escort.raised, escort.trigger, escort.in_reach)
    };
    let picked = threat.as_ref().map(|(raider, ..)| *raider);
    if picked != lock {
        if trigger {
            release_mouse(MouseButton::Left)(world);
            world.resource_mut::<LocatedJobWatch>().escort.trigger = false;
        }
        world.entity_mut(player).insert(CombatLock(picked));
        let mut watch = world.resource_mut::<LocatedJobWatch>();
        watch.escort.lock = picked;
        watch.escort.in_reach = false;
        watch.escort.pinned = None;
        info!(
            "escort job: fight: the player locks {:?}, the raider threatening the hauler \
             {:.0} m from it, with {} working mount(s), for '{}'",
            threat.as_ref().map(|(_, id, ..)| id.to_string()),
            picked.map_or(0.0, |raider| distance_between(world, raider, hauler)),
            threat.as_ref().map_or(0, |(.., mounts, _)| mounts.len()),
            job.id
        );
    }
    pin_a_mount(
        world,
        player,
        threat
            .as_ref()
            .map(|(raider, id, _, mounts, _)| (*raider, id, mounts.as_slice())),
    );
    let nearest = threat
        .as_ref()
        .map(|(raider, id, distance, ..)| (*raider, id.clone(), *distance));
    match &nearest {
        Some((raider, id, distance)) => {
            // One steered velocity hold for the whole fight, renewed every
            // frame: the raider's velocity plus a closing speed that tapers
            // to nothing at the stand-off, with the nose on the raider. A
            // GOTO flipped the hull to brake on arrival, and a hold left to
            // its burn did too, putting the raider under the keel in every
            // mount's blind cone for the whole fight; a velocity that moves
            // this little a frame stays inside the RCS's reach, so the nose
            // holds.
            let raider_velocity = world
                .get::<LinearVelocity>(*raider)
                .map_or(Vec3::ZERO, |velocity| velocity.0);
            let facing = facing_toward(world, player, *raider);
            let closing = MetersPerSecond(
                ((distance - INTERCEPT_HOLD.get()) / CLOSE_SECONDS)
                    .clamp(-CLOSE_SPEED_MAX.get(), CLOSE_SPEED_MAX.get()),
            )
            .to_engine();
            let velocity = raider_velocity + facing.map_or(Vec3::ZERO, |dir| *dir * closing);
            let held = world
                .get_mut::<Autopilot>(player)
                .and_then(|mut autopilot| match &mut autopilot.action {
                    AutopilotAction::MatchVelocity {
                        velocity: held_velocity,
                        facing: held_facing,
                        ..
                    } => {
                        *held_velocity = velocity;
                        *held_facing = facing;
                        Some(())
                    }
                    _ => None,
                });
            if held.is_none() {
                world.entity_mut(player).insert(Autopilot::engage(
                    AutopilotAction::MatchVelocity {
                        velocity,
                        facing,
                        rcs: true,
                    },
                ));
                info!(
                    "escort job: fight: the player closes on '{id}' from {distance:.0} m to a \
                     {:.0} m stand-off, nose on it",
                    INTERCEPT_HOLD.get()
                );
            }
        }
        None => {
            if world.get::<Autopilot>(player).is_some() {
                world.entity_mut(player).remove::<Autopilot>();
            }
        }
    }
    if !raised {
        press_action("combat_stance")(world);
        world.resource_mut::<LocatedJobWatch>().escort.raised = true;
    }
    let hot = world.get::<WeaponsHot>(player).is_some_and(|hot| hot.0);
    let within = nearest
        .as_ref()
        .is_some_and(|(.., distance)| *distance <= TURRET_REACH.get());
    if within != in_reach {
        world.resource_mut::<LocatedJobWatch>().escort.in_reach = within;
        if let Some((_, id, distance)) = &nearest {
            info!(
                "escort job: fight: '{id}' is {} the {:.0} m turret reach at {distance:.0} m",
                if within { "inside" } else { "outside" },
                TURRET_REACH.get()
            );
        }
    }
    let trigger = world.resource::<LocatedJobWatch>().escort.trigger;
    if hot && within && !trigger {
        press_mouse(MouseButton::Left)(world);
        world.resource_mut::<LocatedJobWatch>().escort.trigger = true;
        info!("escort job: fight: weapons hot, the player holds the trigger");
    }
    if raiders
        .iter()
        .any(|(.., state)| *state == Some(AIBehaviorState::Engage))
    {
        world
            .resource_mut::<LocatedJobWatch>()
            .escort
            .threatened_secs += dt;
    }
    for (_, id, state) in &raiders {
        // Evade is the fight's own under-fire jink: the guns stay on target
        // and it decays back to Engage. Any other state breaks off.
        let engaging = matches!(
            state,
            Some(AIBehaviorState::Engage | AIBehaviorState::Evade)
        );
        let mut watch = world.resource_mut::<LocatedJobWatch>();
        let engaged = &mut watch.escort.engaged;
        match engaged.iter_mut().find(|engage| engage.id == *id) {
            None if engaging => engaged.push(RaiderEngage {
                id: id.clone(),
                engaged_at: now,
                left_at: None,
                neutralized: None,
            }),
            Some(engage) if !engaging && engage.left_at.is_none() => {
                engage.left_at = Some(now);
                info!("escort job: fight: '{id}' leaves Engage at t={now:.1} ({state:?})");
            }
            _ => {}
        }
    }
    for (raider, id, _) in &raiders {
        let Some(current) = world.get::<Health>(*raider).map(|health| health.current) else {
            continue;
        };
        let mut watch = world.resource_mut::<LocatedJobWatch>();
        match watch
            .escort
            .raider_hp
            .iter_mut()
            .find(|(seen, ..)| seen == id)
        {
            Some((_, first, low)) => {
                if current < *low {
                    if *low == *first {
                        info!(
                            "escort job: fight: the player's fire lands on '{id}' at t={now:.1} \
                             ({current:.0}/{first:.0} hp)"
                        );
                    }
                    *low = current;
                }
            }
            None => watch.escort.raider_hp.push((id.clone(), current, current)),
        }
    }
    let seen: Vec<GeneratedBodyId> = world
        .resource::<LocatedJobWatch>()
        .escort
        .raider_hp
        .iter()
        .map(|(id, ..)| id.clone())
        .collect();
    for id in seen {
        let living = raiders.iter().any(|(_, living, _)| *living == id);
        let noted = world
            .resource::<LocatedJobWatch>()
            .escort
            .disarmed
            .contains(&id);
        if !living && !noted {
            let marked = body_wearing(world, &id)
                .is_some_and(|raider| world.get::<NeutralizedMarker>(raider).is_some());
            let mut watch = world.resource_mut::<LocatedJobWatch>();
            let by_player = marked
                && watch
                    .escort
                    .last_damage
                    .iter()
                    .any(|(seen, _, by_player)| *seen == id && *by_player);
            watch.escort.disarmed.push(id.clone());
            let engaged_at = watch
                .escort
                .engaged
                .iter_mut()
                .find(|engage| engage.id == id)
                .map(|engage| {
                    engage.neutralized = Some((now, by_player));
                    engage.engaged_at
                });
            info!(
                "escort job: fight: '{id}' is neutralized at t={now:.1}, engaged since \
                 {engaged_at:?} (marked {marked}, the player's fire {by_player})"
            );
        }
    }
    if let Some((current, max)) = world
        .get::<Health>(hauler)
        .map(|health| (health.current, health.max))
    {
        let mut watch = world.resource_mut::<LocatedJobWatch>();
        if current < max && watch.escort.first_hit_at.is_none() {
            watch.escort.first_hit_at = Some(now);
            info!(
                "escort job: fight: the hauler takes its first hit at t={now:.1} \
                 ({current:.0}/{max:.0} hp)"
            );
        }
        let low = watch
            .escort
            .hp_low
            .map_or(current, |(low, _)| low.min(current));
        watch.escort.hp_low = Some((low, max));
    }
    log_the_flight(world, "fight");
}

/// Pin the player's component lock on the locked raider's first working
/// mount once the lock focus completes, and keep it pinned: the pin expires
/// after [`TURRET_PIN_SECS`] or with its section, so it is refreshed inside
/// the window and moved to the next mount as each dies. Without a focused
/// lock the game clears the component lock itself.
fn pin_a_mount(
    world: &mut World,
    player: Entity,
    locked: Option<(Entity, &GeneratedBodyId, &[Entity])>,
) {
    let Some((raider, id, mounts)) = locked else {
        return;
    };
    let focused = world
        .get::<LockFocus>(player)
        .is_some_and(|focus| focus.focused_on(raider));
    let Some(mount) = mounts.first().copied() else {
        return;
    };
    if !focused {
        return;
    }
    let now = world.resource::<Time>().elapsed_secs();
    let current = world
        .get::<ComponentLock>(player)
        .cloned()
        .unwrap_or_default();
    let expiring = match current.mode {
        ComponentLockMode::Pinned { until } => until - now < TURRET_PIN_SECS / 2.0,
        ComponentLockMode::Snap => true,
    };
    if current.section == Some(mount) && !expiring {
        return;
    }
    world.entity_mut(player).insert(ComponentLock {
        section: Some(mount),
        mode: ComponentLockMode::Pinned {
            until: now + TURRET_PIN_SECS,
        },
    });
    let pinned = world.resource::<LocatedJobWatch>().escort.pinned;
    if pinned != Some(mount) {
        world.resource_mut::<LocatedJobWatch>().escort.pinned = Some(mount);
        info!(
            "escort job: fight: the player pins mount {mount:?} of '{id}', {} working mount(s) \
             left on it",
            mounts.len()
        );
    }
}

/// Lower the guns and drop the intercept after the fight so the docking
/// beats fire nothing and fly nowhere.
fn stand_down(world: &mut World) {
    let player = player(world);
    let (raised, trigger) = {
        let escort = &world.resource::<LocatedJobWatch>().escort;
        (escort.raised, escort.trigger)
    };
    if trigger {
        release_mouse(MouseButton::Left)(world);
    }
    if raised {
        release_action("combat_stance")(world);
    }
    world
        .entity_mut(player)
        .insert((CombatLock(None), ComponentLock::default()))
        .remove::<Autopilot>();
    let mut watch = world.resource_mut::<LocatedJobWatch>();
    watch.escort.trigger = false;
    watch.escort.raised = false;
    watch.escort.lock = None;
    watch.escort.pinned = None;
}

/// Escort claim: on the undock the leg is laid and not started, and the
/// hauler wears no order and no cap while the player stands farther than the
/// rendezvous.
fn assert_the_hauler_waits(world: &mut World) {
    let (_, job) = the_job(world);
    let markers = markers(world)
        .escort
        .expect("the escort range names its markers");
    let player = player(world);
    let hauler = the_hauler(world);
    let distance = distance_between(world, player, hauler);
    let jobs = world.resource::<Jobs>().clone();
    assert!(
        jobs.legs().any(|(id, leg)| *id == job.id && !leg.started),
        "escort job: the leg is laid and not started on the undock"
    );
    assert!(
        distance > ESCORT_RENDEZVOUS.get(),
        "escort job: the player undocks {distance:.0} m off the hauler, outside the rendezvous"
    );
    assert!(
        world.get::<ShipHelmOrder>(hauler).is_none(),
        "escort job: the hauler wears no helm order before the rendezvous"
    );
    assert!(
        world.get::<FlightCruiseCap>(hauler).is_none(),
        "escort job: the hauler wears no cruise cap before the rendezvous"
    );
    nova_probe::probe_marker(
        world,
        markers.waits,
        serde_json::json!({ "job": job.id.to_string(), "player_distance_m": distance }),
    );
    info!(
        "escort job: the hauler waits {distance:.0} m off the undocked player for '{}'",
        job.id
    );
}

/// Escort claim: the leg started with the player inside the rendezvous, and
/// the hauler wears its Move and its cruise cap.
fn assert_the_departure(world: &mut World) {
    let (_, job) = the_job(world);
    let markers = markers(world)
        .escort
        .expect("the escort range names its markers");
    let hauler = the_hauler(world);
    let approach = world
        .resource::<LocatedJobWatch>()
        .escort
        .approach_m
        .expect("the approach step ran");
    let limit = ESCORT_RENDEZVOUS.get() + RENDEZVOUS_SLACK.get();
    assert!(
        approach <= limit,
        "escort job: the leg started with the player {approach:.0} m off the hauler, past \
         {limit:.0} m"
    );
    let order = world
        .get::<ShipHelmOrder>(hauler)
        .expect("escort job: the started leg orders the hauler");
    assert!(
        matches!(order.directive, ShipOrderDirective::Move { .. }),
        "escort job: the hauler flies a Move, not {:?}",
        order.directive
    );
    let cap = world
        .get::<FlightCruiseCap>(hauler)
        .map(|cap| MetersPerSecond::from_engine(**cap).get())
        .expect("escort job: the ordered hauler wears a cruise cap");
    assert!(
        (cap - HAULER_CRUISE.get()).abs() < 1e-3,
        "escort job: the hauler's cruise cap reads {cap} m/s"
    );
    nova_probe::probe_marker(
        world,
        markers.leaves,
        serde_json::json!({
            "job": job.id.to_string(),
            "player_distance_m": approach,
            "cruise_mps": cap,
        }),
    );
    info!(
        "escort job: the hauler leaves with the player {approach:.0} m off it at a {cap:.0} m/s \
         cruise"
    );
}

/// Escort claim: the first raider engages with the hauler at its cruise and
/// the player in formation.
fn assert_the_ambush(world: &mut World) {
    let (_, job) = the_job(world);
    let markers = markers(world)
        .escort
        .expect("the escort range names its markers");
    let player = player(world);
    let hauler = the_hauler(world);
    let engaged: Vec<String> = living_raiders(world)
        .into_iter()
        .filter(|(.., state)| *state == Some(AIBehaviorState::Engage))
        .map(|(_, id, _)| id.to_string())
        .collect();
    assert!(!engaged.is_empty(), "escort job: a raider engages");
    let now = world.resource::<Time<Virtual>>().elapsed_secs();
    world.resource_mut::<LocatedJobWatch>().escort.sprung_at = Some(now);
    let hauler_speed = speed_of(world, hauler);
    let limit = HAULER_CRUISE.get() + CRUISE_SLACK.get();
    assert!(
        hauler_speed <= limit,
        "escort job: the hauler flies {hauler_speed:.1} m/s at the ambush, over {limit:.0}"
    );
    let distance = distance_between(world, player, hauler);
    assert!(
        distance <= FORMATION.get(),
        "escort job: the raiders spring with the player {distance:.0} m off the hauler, out of \
         formation"
    );
    let hp = world
        .get::<Health>(hauler)
        .map(|health| (health.current, health.max));
    nova_probe::probe_marker(
        world,
        markers.springs,
        serde_json::json!({
            "job": job.id.to_string(),
            "engaged": engaged,
            "hauler_speed_mps": hauler_speed,
            "player_distance_m": distance,
            "hauler_hp": hp,
        }),
    );
    info!(
        "escort job: raiders {engaged:?} spring with the hauler at {hauler_speed:.1} m/s and the \
         player {distance:.0} m off it"
    );
}

/// Escort claim: the job is done, not lost; the player's fire landed on a
/// raider; the raiders made a real fight of it: a living raider spent
/// [`DEFENSE_WINDOW_SECS`] of the flight in Engage, or every raider that
/// engaged held Engage (or its under-fire Evade) until the player's fire
/// neutralized it, so the player's guns, not a leash or a retreat, ended the
/// threat early; and when the hauler took a hit it outlived the first one by
/// the same window. An unhit hauler is reported as unhit, not as surviving.
fn assert_the_survival(world: &mut World) {
    let (_, job) = the_job(world);
    let markers = markers(world)
        .escort
        .expect("the escort range names its markers");
    let jobs = world.resource::<Jobs>().clone();
    assert!(
        !jobs.is_dropped(&job.id),
        "escort job: '{}' was lost: the hauler was disabled, neutralized or destroyed before \
         its mark",
        job.id
    );
    assert!(
        jobs.is_done(&job.id),
        "escort job: the hauler reached its mark"
    );
    let now = world.resource::<Time<Virtual>>().elapsed_secs();
    let escort = &world.resource::<LocatedJobWatch>().escort;
    let hit_raiders: Vec<String> = escort
        .raider_hp
        .iter()
        .filter(|(_, first, low)| low < first)
        .map(|(id, first, low)| format!("{id} {low:.0}/{first:.0}"))
        .collect();
    assert!(
        !hit_raiders.is_empty(),
        "escort job: the player's fire landed on no raider: {:?}",
        escort.raider_hp
    );
    let sprung_at = escort
        .sprung_at
        .expect("the ambush assert ran before the fight");
    let threatened = escort.threatened_secs;
    let fought_down = !escort.engaged.is_empty()
        && escort
            .engaged
            .iter()
            .all(|engage| engage.left_at.is_none() && engage.neutralized.is_some_and(|(_, by)| by));
    assert!(
        threatened >= DEFENSE_WINDOW_SECS || fought_down,
        "escort job: a raider engaged for {threatened:.1} s of the {:.1} s flight after the \
         spring, under the {DEFENSE_WINDOW_SECS} s window, and not every raider that engaged \
         held Engage or Evade until the player's fire neutralized it: {:?}",
        now - sprung_at,
        escort.engaged
    );
    let survived = escort.first_hit_at.map(|hit| now - hit);
    if let Some(survived) = survived {
        assert!(
            survived >= DEFENSE_WINDOW_SECS,
            "escort job: the hauler was done {survived:.1} s after its first hit, under the \
             {DEFENSE_WINDOW_SECS} s defense window"
        );
    }
    let raiders_left = living_raiders(world).len();
    let disarmed: Vec<String> = escort.disarmed.iter().map(ToString::to_string).collect();
    let payload = serde_json::json!({
        "job": job.id.to_string(),
        "sprung_at_secs": sprung_at,
        "threatened_secs": threatened,
        "raiders_fought_down": fought_down,
        "raiders_hit": hit_raiders,
        "raiders_disarmed": disarmed,
        "first_hit_at_secs": escort.first_hit_at,
        "survived_secs": survived,
        "hauler_hp_low": escort.hp_low,
        "raiders_left": raiders_left,
        "raiders": job.raider_ids().len(),
    });
    nova_probe::probe_marker(world, markers.survives, payload);
    let escort = &world.resource::<LocatedJobWatch>().escort;
    let hauler = match (escort.first_hit_at, survived) {
        (Some(hit), Some(survived)) => {
            format!("hit first at t={hit:.1} and survived {survived:.1} s after it")
        }
        _ => "never hit".to_string(),
    };
    info!(
        "escort job: the hauler reached its mark {hauler}, hp low {:?}; raiders threatened for \
         {threatened:.1} s after the spring at t={sprung_at:.1}; the player's fire landed on \
         {hit_raiders:?}; {disarmed:?} neutralized; {raiders_left} of {} raiders left",
        escort.hp_low,
        job.raider_ids().len()
    );
    stand_down(world);
}

/// What the escort flight shows when a step times out.
fn describe_the_flight(world: &World) -> String {
    let player = player(world);
    let hauler = the_hauler(world);
    let raiders: Vec<String> = living_raiders(world)
        .into_iter()
        .map(|(raider, id, state)| {
            format!(
                "{id}: {state:?} {:.0} m from the hauler",
                distance_between(world, raider, hauler)
            )
        })
        .collect();
    format!(
        "hauler at {:.1} m/s, player {:.0} m off it, raiders {raiders:?}",
        speed_of(world, hauler),
        distance_between(world, player, hauler)
    )
}

/// One frame of the kind's work in the world, until the job is done.
fn do_the_work(world: &mut World) {
    let kind = kind(world);
    let (_, job) = the_job(world);
    let player = player(world);
    let body = located_body(world);
    let Some(target) = body_wearing(world, &body) else {
        return;
    };
    match (kind, &job.kind) {
        (LocatedKindType::Recover, JobType::Salvage { item, count, .. }) => {
            let worked = world.resource::<LocatedJobWatch>().worked;
            if !docked_with(world, Some(target)) && !worked {
                berth_and_dock(world, target);
            } else if !worked {
                let items = world.resource::<GameItems>().clone();
                let aboard = world
                    .get::<ShipInventory>(target)
                    .map_or(0, |hold| hold.count(item));
                world
                    .get_mut::<ShipInventory>(target)
                    .expect("the wreck has a hold")
                    .remove(item, aboard);
                world
                    .get_mut::<ShipInventory>(player)
                    .expect("the player has a hold")
                    .add(&items, item, aboard);
                // The Inventory pane's Take reports the move so the held
                // recovery counts it; this direct move reports it the same.
                world.trigger(ItemsTransferred {
                    partner: target,
                    transfer: ItemTransferType::Take,
                    item: item.clone(),
                    count: aboard,
                });
                world.resource_mut::<LocatedJobWatch>().worked = true;
                info!("recover job: took {aboard} {item} off '{body}' ({count} asked)");
            }
        }
        (LocatedKindType::Escort, JobType::Escort { .. }) => {
            fight_the_ambush(world, player, target, &job);
        }
        (LocatedKindType::Distress, JobType::Distress { .. })
        | (LocatedKindType::Supply, JobType::Supply { .. }) => {
            berth_and_dock(world, target);
        }
        (LocatedKindType::Neutralize, JobType::Bounty { .. }) => {
            disable_the_hull(world, target);
        }
        (kind, other) => panic!("{} job: the chosen job is {other:?}", kind.label()),
    }
}

/// Claim 3: the world marked the job done while it is still held.
fn assert_the_done(world: &mut World) {
    let tag = tag(world);
    let (_, job) = the_job(world);
    let jobs = world.resource::<Jobs>().clone();
    assert!(jobs.holds(&job.id), "{tag} job: the done job is still held");
    let hold = world.get::<ShipInventory>(player(world));
    assert!(jobs.is_ready(&job, hold), "{tag} job: the job is ready");
    // A recovery is ready off the hold and never marked; every other kind
    // is marked done.
    let marked: &[JobId] = if matches!(job.kind, JobType::Salvage { .. }) {
        &[]
    } else {
        std::slice::from_ref(&job.id)
    };
    assert_eq!(jobs.done(), marked, "{tag} job: the job is done");
    assert!(
        jobs.completed().is_empty(),
        "{tag} job: nothing is completed before the hand-in"
    );
    if kind(world) == LocatedKindType::Neutralize {
        assert_eq!(
            world.resource::<GoalProgress>().steps[0].line,
            GoalLine::new("Raider bounty", 0, 3),
            "{tag} job: the kill alone counts no bounty"
        );
    }
    if let JobType::Supply { item, .. } = &job.kind {
        assert_eq!(
            aboard(world, item),
            0,
            "{tag} job: the dock took every {item} aboard"
        );
    }
    let body = located_body(world);
    let standing = body_wearing(world, &body).is_some();
    nova_probe::probe_marker(
        world,
        markers(world).done,
        serde_json::json!({ "job": job.id.to_string(), "body": body.to_string(), "body_stands": standing }),
    );
    info!(
        "{tag} job: '{}' is done; '{body}' stands: {standing}",
        job.id
    );
}

/// Note both balances before the hand-in.
fn note_the_balances(world: &mut World) {
    let (_, job) = the_job(world);
    let player = player(world);
    let station = station(world);
    let own_cr = world.get::<ShipCredits>(player).expect("credits").0;
    let station_cr = world.get::<ShipCredits>(station).expect("credits").0;
    assert!(
        station_cr >= job.reward.total_cr(),
        "{} job: the station holds {station_cr} cr, the job pays {}",
        tag(world),
        job.reward.total_cr()
    );
    world.resource_mut::<LocatedJobWatch>().before_cr = Some((own_cr, station_cr));
}

/// Claim 4: the hand-in paid the reward, the scenario granted its
/// [`HandInGrant`], nothing left the hold and the job is completed.
fn assert_the_hand_in(world: &mut World) {
    let tag = tag(world);
    let (_, job) = the_job(world);
    let (own_before, station_before) = world
        .resource::<LocatedJobWatch>()
        .before_cr
        .expect("recorded");
    let player = player(world);
    let station = station(world);
    let jobs = world.resource::<Jobs>().clone();
    assert!(jobs.held().is_empty(), "{tag} job: nothing is held");
    assert!(jobs.done().is_empty(), "{tag} job: nothing is done");
    let completed: Vec<&JobId> = jobs.completed().iter().map(|done| &done.id).collect();
    assert_eq!(completed, [&job.id], "{tag} job: the job is completed");
    let own_cr = world.get::<ShipCredits>(player).expect("credits").0;
    let station_cr = world.get::<ShipCredits>(station).expect("credits").0;
    let granted = world.resource::<HandInGrant>().0;
    assert_eq!(
        own_cr,
        own_before + job.reward.total_cr() + granted,
        "{tag} job: the player was paid the reward and the scenario's {granted} cr"
    );
    assert_eq!(
        station_cr,
        station_before - job.reward.total_cr(),
        "{tag} job: the station paid"
    );
    let buttons: Vec<String> = world
        .query::<&Name>()
        .iter(world)
        .map(|name| name.to_string())
        .filter(|name| name.starts_with(JOB_HAND_IN_PREFIX))
        .collect();
    assert!(
        buttons.is_empty(),
        "{tag} job: no Hand in claim remains after the hand-in: {buttons:?}"
    );
    if kind(world) == LocatedKindType::Neutralize {
        assert_eq!(
            world.resource::<GoalProgress>().steps[0].line,
            GoalLine::new("Raider bounty", 1, 3),
            "{tag} job: the hand-in counts one bounty"
        );
    }
    nova_probe::probe_marker(
        world,
        markers(world).paid,
        serde_json::json!({
            "job": job.id.to_string(),
            "reward_cr": job.reward.total_cr(),
            "scenario_grant_cr": granted,
            "player_cr": own_cr,
            "station_cr": station_cr,
        }),
    );
    info!(
        "{tag} job: PASS the hand-in paid {} cr and the scenario granted {granted} cr",
        job.reward.total_cr()
    );
}

/// How many of `item` the player's hold carries.
fn aboard(world: &World, item: &ItemDesignId) -> u32 {
    world
        .get::<ShipInventory>(player(world))
        .expect("the player has a hold")
        .count(item)
}

/// The supply job's item and count.
fn the_supply(world: &World) -> (ItemDesignId, u32) {
    let (_, job) = the_job(world);
    let JobType::Supply { item, count, .. } = job.kind else {
        panic!("supply job: the chosen job is {:?}", job.kind);
    };
    (item, count)
}

/// Set the player's hold to carry exactly `count` of `item`.
fn stage_aboard(world: &mut World, item: &ItemDesignId, count: u32) {
    let items = world.resource::<GameItems>().clone();
    let player = player(world);
    let mut hold = world
        .get_mut::<ShipInventory>(player)
        .expect("the player has a hold");
    let have = hold.count(item);
    // The hold refuses a move of zero units.
    if have > count {
        hold.remove(item, have - count);
    } else if have < count {
        hold.add(&items, item, count - have);
    }
    info!("supply job: the hold carries {count} {item}");
}

/// The HUD line a dock with the caller posts with the hold one short.
fn short_notice(world: &World) -> String {
    let (_, job) = the_job(world);
    let (item, _) = the_supply(world);
    let code = world
        .resource::<Jobs>()
        .mark_code(&job.id)
        .expect("supply job: the job is held");
    let name = world
        .resource::<GameItems>()
        .design(&item)
        .name
        .to_uppercase();
    format!("{code}: SHORT 1 {name}")
}

/// The HUD notice column shows the short-dock line.
fn the_short_notice_shows() -> Arc<Predicate> {
    when(|world| {
        let line = short_notice(world);
        hud_notice_texts(world).contains(&line)
    })
}

/// Supply-only claim: docked with the caller with the hold one short, the
/// job is still held and not done, the hold is unchanged and the HUD says
/// what is missing.
fn assert_the_short_dock(world: &mut World) {
    let (_, job) = the_job(world);
    let (item, count) = the_supply(world);
    let body = located_body(world);
    let caller =
        body_wearing(world, &body).unwrap_or_else(|| panic!("supply job: no '{body}' stands"));
    assert!(
        docked_with(world, Some(caller)),
        "supply job: the player is docked with the caller"
    );
    let jobs = world.resource::<Jobs>().clone();
    assert!(
        jobs.holds(&job.id) && !jobs.is_done(&job.id),
        "supply job: the job stays held and open with the hold short"
    );
    assert_eq!(
        aboard(world, &item),
        count - 1,
        "supply job: the short dock takes nothing from the hold"
    );
    let notice = short_notice(world);
    let marker = markers(world)
        .short
        .expect("the supply range names its short-dock marker");
    nova_probe::probe_marker(
        world,
        marker,
        serde_json::json!({ "job": job.id.to_string(), "notice": notice, "aboard": count - 1 }),
    );
    info!("supply job: PASS the short dock left the job open and the hold unchanged: '{notice}'");
}

/// Distress and supply: the caller wears the objective marker tag
/// `mark_held_job_targets` gives the held job's located body.
fn the_caller_wears_its_marker() -> Arc<Predicate> {
    when(|world| {
        let body = located_body(world);
        body_wearing(world, &body)
            .is_some_and(|caller| world.get::<ObjectiveMarkerTarget>(caller).is_some())
    })
}

/// Distress and supply: the HUD has grown the caller's marker chip.
fn a_chip_targets_the_caller() -> Arc<Predicate> {
    when(|world| {
        let body = located_body(world);
        let Some(caller) = body_wearing(world, &body) else {
            return false;
        };
        world
            .try_query_filtered::<&AnchoredChipTarget, With<ObjectiveMarkerChipHudMarker>>()
            .is_some_and(|mut query| query.iter(world).any(|target| **target == caller))
    })
}

/// Distress and supply claim: the caller carries the in-flight marker chip
/// while the player holds off it undocked, labelled with the job's code and
/// verb.
fn assert_the_in_flight_marker(world: &mut World) {
    let tag = tag(world);
    let (_, job) = the_job(world);
    let body = located_body(world);
    let caller =
        body_wearing(world, &body).unwrap_or_else(|| panic!("{tag} job: no '{body}' stands"));
    let jobs = world.resource::<Jobs>().clone();
    let code = jobs
        .mark_code(&job.id)
        .unwrap_or_else(|| panic!("{tag} job: the job is held"));
    let label = format!("{code} {}", job.verb(world.resource::<GameItems>()));
    let marker = world
        .get::<ObjectiveMarkerTarget>(caller)
        .unwrap_or_else(|| panic!("{tag} job: '{body}' wears no objective marker"));
    assert_eq!(
        marker.label, label,
        "{tag} job: the caller's marker reads '{label}'"
    );
    let chips = world
        .query_filtered::<&AnchoredChipTarget, With<ObjectiveMarkerChipHudMarker>>()
        .iter(world)
        .filter(|&target| **target == caller)
        .count();
    assert_eq!(chips, 1, "{tag} job: exactly one chip targets the caller");
    assert!(
        world.get::<DockedShip>(player(world)).is_none(),
        "{tag} job: the player is undocked"
    );
    info!("{tag} job: PASS the caller wears the in-flight marker '{label}'");
}

/// The walk for `kind`: [`walk_to_done`], then [`hand_in`]. Every beat waits
/// on a world value.
pub fn script(kind: LocatedKindType) -> AutopilotPlugin<GameStates> {
    hand_in(walk_to_done(kind), kind)
}

/// The walk for `kind` from the main menu through the done assert: New Game,
/// the accept, the refusal and the work. The player stands where the work
/// left it, in flight; the next beat a caller appends runs on from there.
pub fn walk_to_done(kind: LocatedKindType) -> AutopilotPlugin<GameStates> {
    let tag = kind.label();
    let board_shot = format!("job-{tag}-board.png");
    let role_button = format!("Start Role Button: {}", kind.role());
    let script = AutopilotPlugin::<GameStates>::new()
        .step("located jobs: reach the main menu")
        .until(ui_node_present(NEW_GAME_BUTTON))
        .deadline(SESSION_SECS)
        .add()
        .click_named(
            "located jobs: click New Game",
            NEW_GAME_BUTTON,
            ui_node_present(WORLD_NEXT_BUTTON),
            BEAT_SECS,
        )
        .step("located jobs: name the world and enter the seed")
        .on_enter(move |world: &mut World| {
            set_field_text(world, WORLD_NAME_FIELD, WORLD_NAME);
            set_field_text(world, SEED_FIELD, &kind.seed().to_string());
        })
        .until(frames(2))
        .add()
        .step("located jobs: click Next: the seed is drawn")
        .until(world_seed_drawn())
        .deadline(BEAT_DEADLINE_SECS)
        .add()
        .click_named(
            "located jobs: click Next",
            WORLD_NEXT_BUTTON,
            ui_node_present(CREATE_WORLD_BUTTON),
            BEAT_SECS,
        )
        .click_named(
            "located jobs: pick the start role",
            &role_button,
            pointer_released(),
            BEAT_SECS,
        )
        .click_named(
            "located jobs: click Create",
            CREATE_WORLD_BUTTON,
            state_is(GameStates::Playing),
            SESSION_SECS,
        )
        .step("located jobs: the window streams in around the start")
        .until(window_is(player_cell))
        .deadline(SESSION_SECS)
        .add()
        .step("located jobs: the start docks the player at its starting station")
        .until(player_docked())
        .deadline(SESSION_SECS)
        .add()
        .step("located jobs: undock from the starting station")
        .on_enter(|world: &mut World| {
            let player = the_player(world).expect("located jobs: one player ship");
            world.trigger(DockingReleaseRequest { entity: player });
        })
        .until(player_free())
        .deadline(SESSION_SECS)
        .add()
        .step(format!("{tag} job: find a board posting the kind"))
        .each(|world, _, _| choose_the_job(world))
        .until(the_job_is_chosen())
        .diagnose(describe_the_boards)
        .deadline(SESSION_SECS)
        .add()
        .step("located jobs: jump to the station's side")
        .on_enter(park_beside_the_station)
        .until(window_is(|world| {
            world
                .resource::<LocatedJobWatch>()
                .station
                .as_ref()
                .map(|(_, cell, _)| *cell)
        }))
        .deadline(SESSION_SECS)
        .add()
        .step("located jobs: berth and dock")
        .each(|world, _, _| berth_and_dock_at_the_station(world))
        .until(player_docked_at_the_station())
        .deadline(SESSION_SECS)
        .add();
    let board_shot_name = board_shot.clone();
    let script = open_the_jobs_tab(script)
        .step("located jobs: the board shows")
        .until(ui_node_present(format!("{JOB_ACCEPT_PREFIX}0")))
        .deadline(BEAT_SECS)
        .add()
        .step("located jobs: pick the job's row")
        .on_enter(|world: &mut World| {
            let (_, job) = the_job(world);
            let title = job.title(world.resource::<GameItems>());
            let (row, _) = posted_row(world, &title)
                .unwrap_or_else(|| panic!("located jobs: the Jobs tab lists no row '{title}'"));
            activate_named(world, &format!("{JOBS_AVAILABLE_ROW_PREFIX}{row}"));
        })
        .until(and(the_posted_job_is_picked(), frames(SETTLE_FRAMES)))
        .deadline(BEAT_SECS)
        .add()
        .step("located jobs: click Accept")
        .on_enter(|world: &mut World| {
            let accept = the_posted_accept(world);
            activate_named(world, &accept);
        })
        // The pick follows the job into Assigned, whose row ends in the
        // station mark the refusal assert reads.
        .until(and(
            and(
                the_job_is_held(),
                the_held_job_is_picked(JOB_HAND_IN_AT_PREFIX),
            ),
            frames(SETTLE_FRAMES),
        ))
        .deadline(BEAT_SECS)
        .add()
        .step(format!("{tag} job: assert the accept"))
        .on_enter(assert_the_accept)
        .add()
        .step(format!("{tag} job: assert the hand-in refusal"))
        .on_enter(assert_the_refusal)
        .add()
        .step("located jobs: pick the held job")
        .on_enter(|world: &mut World| {
            activate_named(world, &format!("{JOBS_ASSIGNED_ROW_PREFIX}0"));
        })
        .until(and(
            and(
                the_held_job_is_picked(JOB_HAND_IN_AT_PREFIX),
                the_held_row_reads_the_title(),
            ),
            frames(SETTLE_FRAMES),
        ))
        .deadline(BEAT_SECS)
        .add()
        .step("located jobs: shoot the board")
        .on_enter(move |world: &mut World| shoot(world, &board_shot_name))
        .until(shot_written(board_shot))
        .deadline(BEAT_SECS)
        .add();
    let script = tap(script, "the interface key", "interface_toggle", unpaused())
        .step("located jobs: undock")
        .on_enter(|world: &mut World| {
            let player = player(world);
            world.trigger(DockingReleaseRequest { entity: player });
        })
        .until(and(player_free(), frames(SETTLE_FRAMES)))
        .deadline(SESSION_SECS)
        .add();
    let script = if matches!(kind, LocatedKindType::Distress | LocatedKindType::Supply) {
        let inflight_shot = format!("job-{tag}-inflight.png");
        let inflight_shot_name = inflight_shot.clone();
        script
            .step(format!("{tag} job: park in flight off the caller"))
            .on_enter(|world: &mut World| {
                // The chip pins to the screen edge when the caller is off
                // screen, so the shot proves it whichever way the view faces.
                let body = located_body(world);
                let caller = body_wearing(world, &body)
                    .unwrap_or_else(|| panic!("located jobs: no '{body}' stands"));
                park_beside(world, caller);
            })
            .until(and(
                and(the_caller_wears_its_marker(), a_chip_targets_the_caller()),
                frames(SETTLE_FRAMES),
            ))
            .deadline(BEAT_SECS)
            .add()
            .step(format!("{tag} job: assert the in-flight marker"))
            .on_enter(assert_the_in_flight_marker)
            .add()
            .step(format!("{tag} job: shoot the caller in flight"))
            .on_enter(move |world: &mut World| shoot(world, &inflight_shot_name))
            .until(shot_written(inflight_shot))
            .deadline(BEAT_SECS)
            .add()
    } else {
        script
    };
    let script = if kind == LocatedKindType::Supply {
        let short_shot = format!("job-{tag}-short.png");
        let short_shot_name = short_shot.clone();
        script
            .step("supply job: dock with the hold one short")
            .on_enter(|world: &mut World| {
                let (item, count) = the_supply(world);
                stage_aboard(world, &item, count - 1);
            })
            .each(|world, _, _| {
                let body = located_body(world);
                if let Some(caller) = body_wearing(world, &body) {
                    berth_and_dock(world, caller);
                }
            })
            .until(and(
                when(|world| {
                    let body = located_body(world);
                    docked_with(world, body_wearing(world, &body))
                }),
                the_short_notice_shows(),
            ))
            .deadline(WORK_SECS)
            .add()
            .step("supply job: assert the short dock")
            .on_enter(assert_the_short_dock)
            .add()
            .step("supply job: shoot the short dock")
            .on_enter(move |world: &mut World| shoot(world, &short_shot_name))
            .until(shot_written(short_shot))
            .deadline(BEAT_SECS)
            .add()
            .step("supply job: undock and take the rest aboard")
            .on_enter(|world: &mut World| {
                let player = player(world);
                world.trigger(DockingReleaseRequest { entity: player });
                let (item, count) = the_supply(world);
                stage_aboard(world, &item, count);
            })
            .until(and(player_free(), frames(SETTLE_FRAMES)))
            .deadline(SESSION_SECS)
            .add()
    } else if kind == LocatedKindType::Escort {
        script
            .step("escort job: assert the hauler waits")
            .on_enter(assert_the_hauler_waits)
            .add()
            .step("escort job: fly to the hauler")
            .each(|world, _, _| approach_the_hauler(world))
            .until(the_leg_started())
            .diagnose(describe_the_flight)
            .deadline(WORK_SECS)
            .add()
            .step("escort job: assert the departure")
            .on_enter(assert_the_departure)
            .add()
            .step("escort job: hold formation")
            .each(|world, _, _| hold_formation(world))
            .until(a_raider_engages())
            .diagnose(describe_the_flight)
            .deadline(WORK_SECS)
            .add()
            .step("escort job: assert the ambush")
            .on_enter(assert_the_ambush)
            .add()
    } else {
        script
    };
    // A lost escort ends the work at once, so its assert names the loss
    // instead of the deadline.
    let worked = if kind == LocatedKindType::Escort {
        or(the_job_is_done(), the_job_is_dropped())
    } else {
        the_job_is_done()
    };
    let script = script
        .step(format!("{tag} job: do the work"))
        .each(|world, _, _| do_the_work(world))
        .until(worked)
        .deadline(WORK_SECS)
        .add();
    let script = if kind == LocatedKindType::Escort {
        script
            .step("escort job: assert the survival")
            .on_enter(assert_the_survival)
            .add()
    } else {
        script
    };
    script
        .step(format!("{tag} job: assert the done"))
        .on_enter(assert_the_done)
        .add()
}

/// Append the hand-in for `kind` to `script`, a walk that ends with its job
/// done ([`walk_to_done`]): jump back beside the posting station, dock again,
/// pick the done job's Assigned row and shoot it, click its Hand in claim,
/// assert the pay and shoot the Jobs tab.
pub fn hand_in(
    script: AutopilotPlugin<GameStates>,
    kind: LocatedKindType,
) -> AutopilotPlugin<GameStates> {
    let tag = kind.label();
    let done_shot = format!("job-{tag}-done.png");
    let row_shot = format!("job-{tag}-inspector-done.png");
    let script = script
        .step("located jobs: jump back to the station's side")
        .on_enter(|world: &mut World| {
            let player = player(world);
            if world.get::<DockedShip>(player).is_some() {
                world.trigger(DockingReleaseRequest { entity: player });
            }
        })
        .until(and(player_free(), frames(SETTLE_FRAMES)))
        .deadline(SESSION_SECS)
        .add()
        .step("located jobs: park beside the station")
        .on_enter(park_beside_the_station)
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("located jobs: berth and dock again")
        .each(|world, _, _| berth_and_dock_at_the_station(world))
        .until(player_docked_at_the_station())
        .deadline(SESSION_SECS)
        .add()
        .step("located jobs: note the balances")
        .on_enter(note_the_balances)
        .add();
    let done_shot_name = done_shot.clone();
    let row_shot_name = row_shot.clone();
    open_the_jobs_tab(script)
        .step("located jobs: pick the done job")
        .on_enter(|world: &mut World| {
            activate_named(world, &format!("{JOBS_ASSIGNED_ROW_PREFIX}0"));
        })
        // Done and docked: the row reads its title and a `Done` chip, and
        // ends in the claim.
        .until(and(
            and(
                the_held_job_is_picked(JOB_HAND_IN_PREFIX),
                and(the_held_row_reads_the_title(), the_held_row_reads("Done")),
            ),
            frames(SETTLE_FRAMES),
        ))
        .deadline(BEAT_SECS)
        .add()
        .step("located jobs: shoot the done job's row")
        .on_enter(move |world: &mut World| shoot(world, &row_shot_name))
        .until(shot_written(row_shot))
        .deadline(BEAT_SECS)
        .add()
        .step("located jobs: click Hand in")
        .on_enter(|world: &mut World| activate_named(world, &the_held_hand_in()))
        .until(and(the_job_is_completed(), frames(SETTLE_FRAMES)))
        .deadline(BEAT_SECS)
        .add()
        .step(format!("{tag} job: assert the hand-in"))
        .on_enter(assert_the_hand_in)
        .add()
        .step("located jobs: shoot the Jobs tab after the hand-in")
        .on_enter(move |world: &mut World| shoot(world, &done_shot_name))
        .until(shot_written(done_shot))
        .deadline(BEAT_SECS)
        .add()
}
