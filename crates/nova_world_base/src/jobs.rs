//! What posts a [`JobBoard`] on every living generated station the open
//! world streams, what an accepted job puts in the world, and what marks a
//! held job done.
//!
//! Each slot's offer is drawn once, when the slot posts, from the world
//! seed, the station's id, the slot's posting ([`JobPostings`]), the cluster
//! types of its cell, the start role's job mix, the board's standing offers
//! and the [`JobField`] of wrecks and hostile hulls standing in the station's
//! cell and the 26 cells around it, less every body a held job or another
//! unexpired offer names and every body of the live encounter
//! ([`FieldBodies::field`]). The postings keep the offer as drawn, so a looted
//! wreck, a held job elsewhere, a thaw or a Load never changes a standing
//! offer. The board is put on the station root on the first frame every one
//! of those 27 cells is live and settled, and again whenever a slot renews:
//! an offer the player does not hold that was handed in, or that stood
//! longer than the price table's `jobs.offer_seconds` of play, or
//! `jobs.escort_offer_seconds` for an Escort, moves to its next posting, the
//! bodies its old posting could have put in the world are taken out, live or
//! frozen, and the
//! slot posts a new offer under a new id ([`post_station_boards`]). A held
//! job pins its slot. A dropped job's posting is retired and never accepted
//! again, but its slot waits out the same window before it reposts, same as
//! any offer the player does not hold: a second hauler under the first
//! one's id would sever wrecks under the first one's wreck ids, and a wreck
//! frozen in another cell makes the save refuse the duplicate. A paid
//! refresh of a dropped job's slot skips that wait
//! ([`JobPostings::request_paid_refresh`]): the slot reposts on the next
//! board pass regardless.
//! The player's record of the jobs taken off it is
//! [`nova_gameplay::prelude::Jobs`]; the postings and the jobs are saved
//! with the world and `chart::clear_chart` clears both.
//!
//! An Escort puts a hauler and its raiders in the world on the accept, and a
//! Distress call and a Supply job put their caller there
//! ([`spawn_job_bodies`]); every body is a
//! generated hull under the poster's cell root with a [`GeneratedBodyId`] the
//! job names, so the streaming layer adopts, freezes and saves it like any
//! cell body. The hauler waits off the poster until the player stands
//! undocked from it and within [`ESCORT_RENDEZVOUS`] of the hauler, then
//! flies its leg at [`HAULER_CRUISE`] so the escort can hold formation; the
//! leg is kept in the jobs, and a thaw or a Load keeps the hauler's Move
//! order and its cruise cap
//! ([`FrozenHelmOrder`](nova_ship::prelude::FrozenHelmOrder)); every raider
//! gets its hauler as [`AIPrey`] again, which no save keeps
//! ([`fly_escort_legs`]). A recovery is ready while the units it took off
//! its wreck ([`count_recover_transfers`]) are aboard, and a procurement
//! while the hold carries its stack ([`Jobs::is_ready`]): nothing marks
//! them, and [`announce_ready_item_jobs`] raises their [`JobDone`] on the
//! frame they turn ready. Each other located kind is marked done by one
//! observer over one existing `nova_events` kind: an escort on `onshipordercomplete`
//! ([`escort_on_arrival`]), a distress call on the player's `ondocked` with
//! its caller ([`distress_on_answer`]), a supply job on the same dock with
//! the whole stack aboard, which the dock takes ([`supply_on_dock`]), a
//! neutralize on `onneutralized` or `ondestroyed`
//! ([`neutralize_on_kill`]). A held job is dropped on the `onneutralized` or
//! `ondestroyed` of what retires it
//! ([`drop_on_loss`]): its poster, done or not, or its hauler, its wreck or
//! its caller before the job is ready, and an escort whose hauler's
//! leg order fails (`onshiporderfailed`): a hauler that cannot fly its leg
//! would hold the job for good. A ready job keeps its hand-in. Every drop,
//! a loss or the player's own, takes the job's spawned bodies out of the
//! world, the live ones and the ones a frozen cell holds
//! ([`retire_dropped_job_bodies`]).
//! Every standing body a held job sends the player to wears the HUD's
//! objective chip as `JOB-n` ([`mark_held_job_targets`]). Every standing
//! body a posting put in the world reads as its poster's civilization and
//! its hull's role while it keeps the name the accept gave it, after a thaw
//! and a Load too ([`identify_job_bodies`]).

use std::collections::{BTreeMap, BTreeSet};

use bevy::{
    ecs::{entity::EntityHashSet, system::SystemParam},
    prelude::*,
};
use nova_events::prelude::{
    EntityId, EventKind, GameEvent, GeneratedBodyId, JobDropCauseType, Meters, Meters3,
    MetersPerSecond, MetersPerSecond3, OnDestroyedEvent, OnDockedEvent, OnNeutralizedEvent,
    OnShipOrderCompleteEvent, OnShipOrderFailedEvent, SectorCoord, WorldExtentType,
};
use nova_gameplay::prelude::{
    escort_raider_size, plan_job_supply, station_job_offers, unit_sphere_point, Allegiance,
    CivilizationId, ClockFreeze, DerelictShipMarker, Encounters, Fnv32, GameItems, GamePriceTable,
    HullIdentity, HullIdentityType, ItemsTransferred, Job, JobAccepted, JobBoard, JobDone,
    JobDropped, JobField, JobHull, JobHullFit, JobId, JobMixType, JobOfferRule, JobPostings,
    JobSpawns, JobType, JobWreck, Jobs, NeutralizedMarker, ObjectiveMarkerTarget,
    PlayerSpaceshipMarker, RailgunSectionMarker, RefurbishedHullMarker, SectionInactiveMarker,
    SectionMarker, SeedStream, ShipInventory, ShipInventoryStock, ShipRoleType, ShipSizeType,
    SlotPosting, SpaceshipRootMarker, StarterBoardMarker, StationMarker, StationPosterCivilization,
    SupplyRefused, TorpedoSectionMarker, TraderMarket, TurretSectionMarker, JOBS_PER_BOARD,
};
use nova_scenario::prelude::{
    base_scenario_object, spaceship_scenario_object, AIControllerConfig, BaseScenarioObjectConfig,
    GameStartRoles, OpenWorldSession, ShipDesign, ShipDesignSource, SpaceshipConfig,
    SpaceshipController,
};
use nova_ship::prelude::{
    AIBehaviorState, AIPrey, DockedShip, DockingConnection, DockingSectionMarker, FlightCruiseCap,
    ShipCapabilities, ShipHelmOrder, ShipOrderDirective, ShipOrderHelmAuthority, ShipOrderReports,
};
use nova_world::prelude::{
    FrozenSectors, PendingSectorShip, SectorClusterTypes, SectorRoot, SectorShipConditionType,
    WorldClock, WorldConfig,
};

use crate::{
    civilizations::{Civilization, CivilizationField},
    sector_ships::ship_stock,
    ship_layout::{
        generate_ship, generate_wreck, ShipLayoutRequest, ShipMiningType, ShipSpareDriveType,
    },
    ship_parts::ShipPartSnapshot,
    NovaLayeredWorld,
};

/// How far from the poster the hauler starts its leg: past the largest
/// station's clearance and the largest hull's together, so the hauler never
/// starts across its poster's port arms. The mark, and the caller of a
/// distress call or a supply job, stand the job's own leg out
/// ([`Job::leg_m`]).
const HAULER_STANDOFF: Meters = Meters(2_000.0);
/// How close, undocked, the player must come to the waiting hauler before
/// it leaves for its mark: GOTO parks 500 m off a hull, inside this.
const ESCORT_RENDEZVOUS: Meters = Meters(1_000.0);
/// The hauler's cruise on its leg, so an escort can hold formation with
/// GOTO; the start hulls reach it in under 4 s.
pub const HAULER_CRUISE: MetersPerSecond = MetersPerSecond(100.0);
/// Where along the leg the raiders lie in wait, as a share of it.
const RAIDER_AMBUSH_SHARE: f32 = 0.75;
/// How far apart the raiders stand along the leg.
pub(crate) const RAIDER_SPACING: Meters = Meters(600.0);
/// How far off the leg's line the raiders lie in wait. Under the engage
/// range, so a raider springs as the hauler passes, about 1.7 km before it
/// draws level. On the shortest escort leg with the most raiders the nearest
/// one still waits 6.9 km from the hauler's start and 8.8 km from the
/// station, outside the engage range and the leash ([`RAIDER_LEASH`]) of
/// both.
const RAIDER_LATERAL: Meters = Meters(2_500.0);
/// How far a raider leaves its wait for a target.
pub(crate) const RAIDER_ENGAGE_RANGE: Meters = Meters(3_000.0);
/// How far a job body must stand from another generated body at spawn.
pub(crate) const JOB_SPAWN_CLEARANCE: Meters = Meters(2_000.0);
/// The hauler's minimum center separation from its poster during direction
/// selection, in place of the general 2 km body clearance. The 2 km standoff
/// exceeds the largest station and generated hull radii together (1514 +
/// 400 m; [`crate::station_layout::station_ceiling`] and
/// [`nova_world::prelude::SECTOR_SHIP_CLEARANCE_MAX`]).
const STATION_SPAWN_CLEARANCE: Meters = Meters(500.0);
/// How many seeded directions a spawn tries before it takes the clearest.
const JOB_SPAWN_TRIES: u32 = 8;
/// The tether a raider chases its prey within, from where it lay in wait.
/// Shorter than the way from every wait point to the poster and to the
/// hauler's start on the shortest escort leg, and than the shortest leg a
/// neutralize's own raider waits out (`NEUTRALIZE_LEG_M`), so a chase ends
/// short of the station and of a hauler that has not left.
const RAIDER_LEASH: Meters = Meters(6_000.0);

/// The civilization that supplies the board's hulls and difficulty, not
/// necessarily a public market. An adopted station keeps its origin.
fn poster_civilization(
    poster: &GeneratedBodyId,
    origin: Option<CivilizationId>,
    system: &str,
) -> Civilization {
    let civilization = origin.unwrap_or_else(|| {
        panic!("{system}: the station '{poster}' posts jobs with no civilization")
    });
    CivilizationField::new(civilization.world_seed).civilization(civilization.node)
}

/// The player's hull as the jobs read it: its live sections, its hold,
/// where it stands and what it is docked with. The starter board's draw and
/// the Jobs pane's gate share this one read, so an offer the draw fits to
/// the hull is one the pane lets it accept.
#[derive(SystemParam)]
pub struct PlayerHull<'w, 's> {
    player: Query<
        'w,
        's,
        (
            Entity,
            &'static GlobalTransform,
            Option<&'static ShipInventory>,
            Option<&'static DockedShip>,
        ),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    connections: Query<'w, 's, &'static DockingConnection>,
    bodies: Query<'w, 's, &'static GeneratedBodyId>,
    sections: Query<
        'w,
        's,
        (
            &'static ChildOf,
            Has<DockingSectionMarker>,
            Has<TurretSectionMarker>,
            Has<TorpedoSectionMarker>,
            Has<RailgunSectionMarker>,
        ),
        (With<SectionMarker>, Without<SectionInactiveMarker>),
    >,
}

impl PlayerHull<'_, '_> {
    /// The player ship's root, while one stands.
    pub fn entity(&self) -> Option<Entity> {
        self.player.single().ok().map(|(player, ..)| player)
    }

    /// The generated body the player ship is docked with: a station, or a
    /// hull such as a job's caller. `None` while it is docked with nothing
    /// or with a body no cell generated.
    pub fn docked_with(&self) -> Option<&GeneratedBodyId> {
        let (player, _, _, docked) = self.player.single().ok()?;
        let connection = self.connections.get(docked?.connection).ok()?;
        let partner = if connection.first_ship == player {
            connection.second_ship
        } else {
            connection.first_ship
        };
        self.bodies.get(partner).ok()
    }

    /// What the hull can do: its hold's capacity and whether a live docking
    /// section and a live weapon section stand on it. A scene with no player
    /// ship fits nothing.
    pub fn fit(&self) -> JobHullFit {
        let Ok((player, _, hold, _)) = self.player.single() else {
            return JobHullFit::default();
        };
        let mut fit = JobHullFit {
            hold_capacity_g: hold.map_or(0, ShipInventory::capacity_g),
            has_clamp: false,
            has_weapon: false,
        };
        for (&ChildOf(root), clamp, turret, bay, railgun) in &self.sections {
            if root != player {
                continue;
            }
            fit.has_clamp |= clamp;
            fit.has_weapon |= turret || bay || railgun;
        }
        fit
    }

    /// The cell the player ship stands in, on a streamed world of cell
    /// `edge`.
    pub fn cell(&self, edge: Option<Meters>) -> Option<SectorCoord> {
        let (_, transform, ..) = self.player.single().ok()?;
        Some(SectorCoord::containing(
            Meters3::from_engine(transform.translation()),
            edge?,
        ))
    }
}

/// Post the board on every living generated station, once the station's cell and the 26 cells
/// around it are live and settled: every root stands, no ship of theirs is
/// still held as a [`PendingSectorShip`], and every ship root of theirs
/// carries its hold. A station with no board yet draws its first offers
/// and posts them, stamped now. On every such frame each slot the player
/// does not hold whose job was handed in, or whose offer stood past the
/// table's `jobs.offer_seconds` of play, or `jobs.escort_offer_seconds` for
/// an Escort, renews: every body its old posting could have named is
/// taken out of the world, live or frozen ([`retire_job_bodies`]), and the
/// slot draws its next posting's offer
/// beside the standing ones, over the field less every
/// body [`JobPostings::named_bodies`] gives. Every station's renewals retire
/// their bodies before any station draws, so no board names a body another
/// board takes out on the same frame. Stations draw in id order, so a
/// board posted earlier on the frame counts for the next. A station with a
/// renewed slot, or with no board on its root yet, after a thaw or a Load,
/// carries its saved offers as its [`JobBoard`]. A dead
/// station posts nothing. A station the player owns posts like any other.
/// The mix is the session's start role's; a generated
/// scenario that runs with no session, a fixed-seed world no New Game
/// opened, posts the trade mix. A recovery or a neutralize drawn with no
/// wreck or no hostile hull left in the field names a target of its own,
/// which the accept puts in the world ([`spawn_job_bodies`]): the board
/// reads the wreck's hold off the same seed the accept builds it from
/// ([`job_wreck`]). The session's starting station carries the
/// [`StarterBoardMarker`] beside its board, for every posting of the
/// session; no other station does. Its draw alone reads the player's hull:
/// every slot that renews there posts a job that hull can do
/// ([`station_job_offers`]), so the board waits for the player's ship to
/// stand before it draws, and renews or retires nothing while it waits. In a
/// bounded world a slot whose drawn job would put a body outside the
/// extent on every draw of its leg posts a procurement instead, and logs a
/// warning ([`leg_fits_extent`]). A
/// slot that does not renew stays as it is, so a
/// board of held jobs posts nothing until one renews.
#[expect(
    clippy::too_many_arguments,
    reason = "one system reading the config, the table, the clock, the session, the jobs, the postings, the stations, the roots, the field and the ledger"
)]
#[expect(
    clippy::type_complexity,
    reason = "the station query reads seven facts off a station root"
)]
pub fn post_station_boards(
    mut commands: Commands,
    config: Res<WorldConfig<NovaLayeredWorld>>,
    items: Res<GameItems>,
    table: Res<GamePriceTable>,
    clock: Res<WorldClock>,
    session: Option<Res<OpenWorldSession>>,
    roles: Res<GameStartRoles>,
    jobs: Res<Jobs>,
    mut postings: ResMut<JobPostings>,
    stations: Query<
        (
            Entity,
            &GeneratedBodyId,
            &ChildOf,
            Has<DerelictShipMarker>,
            Option<&JobBoard>,
            Option<&TraderMarket>,
            Option<&StationPosterCivilization>,
            &GlobalTransform,
        ),
        With<StationMarker>,
    >,
    bodies: Query<(Entity, &GeneratedBodyId)>,
    roots: Query<(Entity, &SectorRoot, &SectorClusterTypes)>,
    unsettled: Query<
        &ChildOf,
        Or<(
            With<PendingSectorShip>,
            (With<SpaceshipRootMarker>, Without<ShipInventory>),
        )>,
    >,
    field_bodies: FieldBodies,
    hull: PlayerHull,
    mut frozen: ResMut<FrozenSectors>,
) {
    if stations.is_empty() {
        return;
    }
    let live: BTreeMap<SectorCoord, Entity> = roots
        .iter()
        .map(|(entity, root, _)| (root.0, entity))
        .collect();
    let unsettled: BTreeSet<Entity> = unsettled.iter().map(ChildOf::parent).collect();
    let mix = session.as_deref().map_or(JobMixType::Trade, |session| {
        roles
            .get_role(&session.role)
            .unwrap_or_else(|| panic!("post_station_boards: no start role '{}'", session.role))
            .jobs
    });
    let now = clock.play_seconds;
    let rule = table.0.jobs;
    // A visit posting that stood its window or that the player completed or
    // dropped comes off its board wherever its station is: the window runs
    // on the play clock, live or not.
    // Through the bypass: a frame that expires nothing must not mark the
    // postings changed.
    let gone = postings
        .bypass_change_detection()
        .expire_visit_postings(&jobs, now);
    if !gone.is_empty() {
        postings.set_changed();
    }
    for id in gone {
        info!(
            "nova_world_base: the visit posting '{id}' comes off its board at {now:.1} s of play"
        );
    }
    // A scenario posting has no window: only the hand-in or the drop takes
    // it off, wherever its station is.
    let gone = postings
        .bypass_change_detection()
        .retire_scenario_postings(&jobs);
    if !gone.is_empty() {
        postings.set_changed();
    }
    for id in gone {
        info!(
            "nova_world_base: the scenario posting '{id}' comes off its board at {now:.1} s of \
             play"
        );
    }
    // One pass over the live bodies: a renewed slot looks its few possible
    // ids up here instead of scanning every body again.
    let worn: BTreeMap<&GeneratedBodyId, Entity> = bodies
        .iter()
        .map(|(body, body_id)| (body_id, body))
        .collect();
    // Id order: a board posted earlier this frame names its bodies before
    // the next station draws, the same in every process.
    let mut ordered: Vec<_> = stations.iter().collect();
    ordered.sort_by(|a, b| a.1.cmp(b.1));
    // Every body a renewal takes out this frame, live or frozen. The despawn
    // is deferred, so a station's queries still see the live ones: every
    // renewal retires first, then every board draws, so no board names a
    // body a board later in id order takes out on the same frame.
    let mut retired: BTreeSet<GeneratedBodyId> = BTreeSet::new();
    let mut passes = Vec::new();
    for (entity, id, parent, derelict, posted, market, origin, at) in ordered {
        if derelict {
            continue;
        }
        let Ok((_, root, clusters)) = roots.get(parent.parent()) else {
            continue;
        };
        let around = cube_around(root.0);
        let Some(around): Option<Vec<Entity>> = around
            .iter()
            .map(|coord| live.get(coord).copied())
            .collect()
        else {
            continue;
        };
        if around.iter().any(|root| unsettled.contains(root)) {
            continue;
        }
        let starter = session
            .as_deref()
            .is_some_and(|session| session.is_starting_station(id));
        let board = postings.board(id);
        // The starter board draws for the player's hull; a draw before the
        // ship stands would fit nothing and post what it cannot do. Nothing
        // renews or retires while it waits: a slot taken out now would have
        // no offer to put in its place.
        let draws = board.is_none_or(|slots| {
            slots
                .iter()
                .any(|posting| slot_renews(&jobs, posting, rule, now))
        });
        if starter && draws && hull.entity().is_none() {
            continue;
        }
        let mut renewing: Vec<JobId> = Vec::new();
        let mut standing: Vec<Job> = Vec::new();
        let mut window_renewed = false;
        match board {
            None => {
                renewing.extend((0..JOBS_PER_BOARD).map(|slot| JobId::slot(id.clone(), slot, 0)))
            }
            Some(slots) => {
                for (slot, posting) in slots.iter().enumerate() {
                    let job_id = &posting.offer.id;
                    if !slot_renews(&jobs, posting, rule, now) {
                        standing.push(posting.offer.clone());
                        continue;
                    }
                    let (why, expired) = if jobs.is_completed(job_id) {
                        ("handed in", false)
                    } else if posting.paid_refresh_requested {
                        ("paid refresh", false)
                    } else if jobs.is_dropped(job_id) {
                        ("dropped", false)
                    } else {
                        ("expired", true)
                    };
                    // A renewal the slot's offer window caused takes every
                    // visit posting the player does not hold off the board;
                    // a hand-in, a drop or a paid refresh leaves them.
                    window_renewed |= expired;
                    let gone = job_id.possible_bodies();
                    let taken_out = retire_job_bodies(&mut commands, &worn, &mut frozen, &gone);
                    retired.extend(gone);
                    let next = job_id.next_posting();
                    info!(
                        "nova_world_base: the station '{id}' renews slot {slot} at {now:.1} s of \
                         play ({why}): '{job_id}' -> '{next}', {taken_out} body(ies) taken out"
                    );
                    renewing.push(next);
                }
            }
        }
        if window_renewed {
            let retired = postings.retire_visit_postings(id, &jobs, now);
            if retired > 0 {
                info!(
                    "nova_world_base: the station '{id}' retires {retired} visit posting(s) as a \
                     slot window passes"
                );
            }
        }
        passes.push(BoardPass {
            entity,
            id,
            // Engine boundary: a transform counts engine units.
            at: Meters3::from_engine(at.translation()),
            around,
            clusters,
            posted,
            origin: origin
                .map(|origin| origin.0)
                .or_else(|| market.map(|market| market.civilization)),
            starter,
            renewing,
            standing,
        });
    }
    for pass in passes {
        let BoardPass {
            entity,
            id,
            at,
            around,
            clusters,
            posted,
            origin,
            starter,
            renewing,
            standing,
        } = pass;
        if !renewing.is_empty() {
            let fitted = starter.then(|| hull.fit());
            let mut excluded = postings.named_bodies(rule, now, &jobs);
            excluded.extend(retired.iter().cloned());
            let field = field_bodies.field(entity, &around, &excluded);
            let civilization = poster_civilization(id, origin, "post_station_boards");
            let wreck_hold = |job: &JobId| {
                let (_, stock) = job_wreck(
                    config.generator.parts(),
                    &items,
                    &civilization,
                    config.seed,
                    job,
                );
                stock
                    .stacks()
                    .map(|(item, count)| (item.clone(), count))
                    .collect()
            };
            // A bounded world posts no job whose bodies would stand outside
            // it: the slot posts a procurement instead.
            let leg_fits = |job: &Job| {
                let fits = leg_fits_extent(
                    config.seed,
                    at,
                    config.sector_edge,
                    config.generator.extent(),
                    job,
                );
                if !fits {
                    warn!(
                        "nova_world_base: no leg of '{}' from '{id}' stands in the extent; the \
                         slot posts a procurement",
                        job.id
                    );
                }
                fits
            };
            let offers = station_job_offers(
                config.seed,
                &renewing,
                &clusters.0,
                civilization.advancement,
                &items,
                mix,
                &field,
                &JobSpawns {
                    wreck_name: derelict_name(&civilization),
                    wreck_hold: &wreck_hold,
                    raider_name: raider_name(&civilization),
                    leg_fits: &leg_fits,
                },
                &standing,
                fitted,
            );
            if let Some(fit) = fitted {
                info!("nova_world_base: the starter board '{id}' draws for the hull {fit:?}");
            }
            info!(
                "nova_world_base: the station '{id}' posts {} offer(s) over {} wreck(s) and {} \
                 hostile(s): {}",
                offers.len(),
                field.wrecks.len(),
                field.hostiles.len(),
                offers
                    .iter()
                    .map(|job| format!("{} ({})", job.title(&items), job.id))
                    .collect::<Vec<_>>()
                    .join("; ")
            );
            postings.post(offers, now);
        }
        let board: Vec<Job> = postings
            .board(id)
            .expect("the station's board was posted above or before")
            .iter()
            .map(|slot| slot.offer.clone())
            .chain(
                postings
                    .visit_postings(id)
                    .iter()
                    .map(|posting| posting.offer.clone()),
            )
            .chain(
                postings
                    .scenario_postings(id)
                    .iter()
                    .map(|posting| posting.offer.clone()),
            )
            .collect();
        // The board on the root changes only when a slot renewed or a visit
        // or scenario posting came or went: an unchanged insert would wake
        // every reader of the board each frame.
        if posted.is_some_and(|posted| posted.0 == board) {
            continue;
        }
        let mut station = commands.entity(entity);
        station.insert(JobBoard(board));
        if starter {
            station.insert(StarterBoardMarker);
        } else {
            station.remove::<StarterBoardMarker>();
        }
    }
}

/// One station's part of a board pass, between the renewals and the draws:
/// the slots that renew, the offers that stand and what the draw reads off
/// the station.
struct BoardPass<'a> {
    entity: Entity,
    id: &'a GeneratedBodyId,
    at: Meters3,
    around: Vec<Entity>,
    clusters: &'a SectorClusterTypes,
    posted: Option<&'a JobBoard>,
    origin: Option<CivilizationId>,
    starter: bool,
    renewing: Vec<JobId>,
    standing: Vec<Job>,
}

/// Take the bodies `gone` out of the world, wherever they are: a live one
/// (`worn`, every live generated body by id) is despawned, and a frozen one
/// leaves its cell's record, so its cell does not thaw it later with no job
/// to own it. Returns how many were taken out.
fn retire_job_bodies(
    commands: &mut Commands,
    worn: &BTreeMap<&GeneratedBodyId, Entity>,
    frozen: &mut ResMut<FrozenSectors>,
    gone: &[GeneratedBodyId],
) -> usize {
    let mut taken_out = 0;
    for body_id in gone {
        if let Some(body) = worn.get(body_id) {
            let body = *body;
            commands.queue(move |world: &mut World| {
                if let Ok(body) = world.get_entity_mut(body) {
                    if !body.contains::<RefurbishedHullMarker>() {
                        body.despawn();
                    }
                }
            });
            taken_out += 1;
        }
    }
    let ids: BTreeSet<String> = gone.iter().map(ToString::to_string).collect();
    // Read first: a write marks the ledger changed.
    let held = frozen
        .iter()
        .flat_map(|(_, sector)| sector.each_body())
        .any(|body| !body.refurbished() && body.id().is_some_and(|id| ids.contains(id)));
    if held {
        for id in frozen.retire_bodies(&ids) {
            info!("nova_world_base: the frozen job body '{id}' leaves its cell's record");
            taken_out += 1;
        }
    }
    taken_out
}

/// Take a dropped job's bodies out of the world, live or frozen
/// ([`retire_job_bodies`]), so the board offers the slot again and no cell
/// thaws a hauler, a raider, a caller or a wreck that no job owns. Every
/// drop raises [`JobDropped`]: the Jobs pane's, a loss ([`drop_on_loss`])
/// and a hail whose caller no cell holds. A hail job and a job on a body of
/// the field put nothing in the world ([`Job::spawned_bodies`]), so their
/// drop takes nothing out.
///
/// Public so the Jobs pane's tests run the drop to its end in the world.
pub fn retire_dropped_job_bodies(
    dropped: On<JobDropped>,
    mut commands: Commands,
    bodies: Query<(Entity, &GeneratedBodyId)>,
    mut frozen: ResMut<FrozenSectors>,
) {
    let gone = dropped.job.spawned_bodies();
    if gone.is_empty() {
        return;
    }
    let worn: BTreeMap<&GeneratedBodyId, Entity> = bodies
        .iter()
        .filter(|(_, id)| gone.contains(id))
        .map(|(body, id)| (id, body))
        .collect();
    let taken_out = retire_job_bodies(&mut commands, &worn, &mut frozen, &gone);
    info!(
        "nova_world_base: the dropped job '{}' takes {taken_out} of its {} body(ies) out",
        dropped.job.id,
        gone.len()
    );
}

/// Whether the slot on `posting` renews at `now` of play under `rule`: its
/// job was handed in, a paid refresh was requested for it, or the offer the
/// player does not hold stood past its window. A held job pins its slot,
/// before any of those. A dropped job's slot is not held, so it renews the
/// same way as any unheld offer: once its window passes, not before, unless
/// a paid refresh skips the wait, even though its posting is already
/// retired and refuses a second accept.
fn slot_renews(jobs: &Jobs, posting: &SlotPosting, rule: JobOfferRule, now: f64) -> bool {
    let id = &posting.offer.id;
    if jobs.holds(id) {
        return false;
    }
    jobs.is_completed(id) || posting.paid_refresh_requested || posting.is_expired(rule, now)
}

/// The cell `centre` and the 26 cells around it.
fn cube_around(centre: SectorCoord) -> Vec<SectorCoord> {
    let mut cube = Vec::with_capacity(27);
    for x in -1..=1 {
        for y in -1..=1 {
            for z in -1..=1 {
                cube.push(centre.offset(x, y, z));
            }
        }
    }
    cube
}

/// The step a located job's leg is rounded to, in meters: a hull drifts,
/// so a finer figure would promise more than the board knows.
pub(crate) const FIELD_LEG_STEP: Meters = Meters(100.0);

/// The bodies a board's located jobs may name, as the poster reads them:
/// the derelicts, the intact hulls, their live weapon sections and where
/// each stands.
///
/// Public with [`post_station_boards`], which takes it, so a board census
/// runs the board pass and reads the field by this rule.
#[derive(SystemParam)]
pub struct FieldBodies<'w, 's> {
    wrecks: Query<
        'w,
        's,
        (
            Entity,
            &'static GeneratedBodyId,
            &'static Name,
            &'static ShipInventory,
            &'static ChildOf,
        ),
        (
            With<SpaceshipRootMarker>,
            With<DerelictShipMarker>,
            Without<StationMarker>,
        ),
    >,
    hulls: Query<
        'w,
        's,
        (
            Entity,
            &'static GeneratedBodyId,
            &'static Name,
            &'static Allegiance,
            &'static ChildOf,
        ),
        (
            With<SpaceshipRootMarker>,
            Without<DerelictShipMarker>,
            Without<NeutralizedMarker>,
            Without<StationMarker>,
        ),
    >,
    weapons: Query<
        'w,
        's,
        &'static ChildOf,
        (
            With<SectionMarker>,
            Without<SectionInactiveMarker>,
            Or<(
                With<TurretSectionMarker>,
                With<TorpedoSectionMarker>,
                With<RailgunSectionMarker>,
            )>,
        ),
    >,
    // Computed from the hierarchy, not read off `GlobalTransform`: a body
    // that settled this frame has not been through transform propagation
    // yet and would read as standing at the world origin.
    transforms: TransformHelper<'w, 's>,
    // Read here, not handed in by the caller: no field pick can leave the
    // live encounter's bodies in.
    encounters: Res<'w, Encounters>,
}

impl FieldBodies<'_, '_> {
    /// The wrecks with something aboard and the hostile intact hulls under
    /// the roots `around` the station `poster`, each list in id order, less
    /// the bodies in `excluded`: what a renewal this frame is taking out of
    /// the world, and every body a held job or an unexpired offer names
    /// ([`JobPostings::named_bodies`]), so a board never offers an escort's
    /// raiders as Neutralize targets, a distress caller as a wreck to
    /// recover, or a body another offer pays for. Every body the live
    /// encounter names is left out too, for as long as the record names it:
    /// the director owns its chip and its end, so a job on a find's wreck, a
    /// hailing hull or a raider in wait would give the body two owners. With
    /// the record ended the hull is an ordinary derelict or hostile. Each
    /// body carries its distance from the poster in true world meters,
    /// whichever cell root it stands under, rounded to [`FIELD_LEG_STEP`]; a
    /// hostile carries its live weapon sections.
    ///
    /// # Panics
    ///
    /// When the poster or a listed body has no transform up to its root:
    /// every generated body spawns with one, so that is an assembly fault.
    pub fn field(
        &self,
        poster: Entity,
        around: &[Entity],
        excluded: &BTreeSet<GeneratedBodyId>,
    ) -> JobField {
        let stands = |body: Entity| {
            self.transforms
                .compute_global_transform(body)
                .unwrap_or_else(|fault| {
                    panic!("post_station_boards: no transform of {body:?}: {fault:?}")
                })
                .translation()
        };
        let from = stands(poster);
        // Engine boundary: a transform counts engine units.
        let leg_m = |body: Entity| {
            let leg = Meters::from_engine(stands(body).distance(from));
            ((leg.get() / FIELD_LEG_STEP.get()).round() * FIELD_LEG_STEP.get()) as u32
        };
        let encounter: &[GeneratedBodyId] = self
            .encounters
            .live
            .as_ref()
            .map_or(&[], |live| live.bodies.as_slice());
        let excluded = |id: &GeneratedBodyId| excluded.contains(id) || encounter.contains(id);
        let mut field = JobField::default();
        for (entity, id, name, hold, parent) in &self.wrecks {
            if !around.contains(&parent.parent()) || hold.is_empty() || excluded(id) {
                continue;
            }
            field.wrecks.push(JobWreck {
                id: id.clone(),
                name: name.to_string(),
                stacks: hold
                    .stacks()
                    .map(|(item, count)| (item.clone(), count))
                    .collect(),
                leg_m: leg_m(entity),
            });
        }
        for (entity, id, name, allegiance, parent) in &self.hulls {
            if !around.contains(&parent.parent())
                || *allegiance != Allegiance::Enemy
                || excluded(id)
            {
                continue;
            }
            let weapons = self
                .weapons
                .iter()
                .filter(|section| section.parent() == entity)
                .count();
            field.hostiles.push(JobHull {
                id: id.clone(),
                name: name.to_string(),
                leg_m: leg_m(entity),
                weapons: u32::try_from(weapons).expect("a hull's sections fit a u32"),
            });
        }
        field.wrecks.sort_by(|a, b| a.id.cmp(&b.id));
        field.hostiles.sort_by(|a, b| a.id.cmp(&b.id));
        field
    }
}

/// Put an accepted job's bodies in the world, under the poster's cell root:
/// an escort's hauler beside the poster with no helm order, its leg laid in
/// the jobs to a mark the job's leg out ([`Job::leg_m`], [`Jobs::lay_leg`]), and its
/// raiders lying in wait off the leg ([`raider_wait_points`]), idle until a
/// hostile comes inside their engage range; a distress call's or a supply
/// job's caller at the mark, a neutral derelict civilian hull, lootable, its
/// hold stripped of the item a supply job asks for, so the player cannot
/// take the goods off the caller and hand them back; a recovery's own wreck
/// at the mark, the derelict civilian hull the board read the stack off
/// ([`job_wreck`]), adrift as a caller is; a neutralize's own raider at the
/// mark, one hull of the escort raiders' band, hostile, lying in wait on
/// their engage range and tether ([`raider_bundle`]) with no prey named, so
/// it stays out there until a hostile of its own comes to it. The leg's
/// direction is seeded by the job and chosen so every body stands [`JOB_SPAWN_CLEARANCE`] from
/// other generated bodies, with only the hauler allowed
/// [`STATION_SPAWN_CLEARANCE`] from its poster; the mark stays in the
/// poster's cell and every body in the world's extent. When none of
/// [`JOB_SPAWN_TRIES`] draws fits, the clearest is taken and logged
/// ([`leg_direction`]). A procurement, and a recovery or a neutralize of a
/// body of the field ([`Job::spawns_target`]), put nothing there. Every hull is the poster's civilization's
/// ([`poster_civilization`]), laid out at its advancement.
///
/// # Panics
///
/// When the poster is not a live station, when a body the job names or a
/// wreck severed off one already stands, when the poster carries no market,
/// or when the layout or the stock fails: every one is an assembly
/// fault, not a world state. A posting is accepted once ([`Jobs::accept`]),
/// so a live `<body>/wreck/<section>` of a named body means a posting's ids
/// were minted twice; the sever would leave the new wreck id-less and the
/// save would refuse the duplicate.
pub(crate) fn spawn_job_bodies(
    accepted: On<JobAccepted>,
    mut commands: Commands,
    config: Res<WorldConfig<NovaLayeredWorld>>,
    items: Res<GameItems>,
    mut jobs: ResMut<Jobs>,
    stations: Query<
        (
            &GeneratedBodyId,
            &GlobalTransform,
            &ChildOf,
            Option<&TraderMarket>,
            Option<&StationPosterCivilization>,
        ),
        With<StationMarker>,
    >,
    bodies: Query<(&GeneratedBodyId, &GlobalTransform)>,
    live_ids: Query<&EntityId>,
) {
    let job = &accepted.event().job;
    let spawned = job.spawned_bodies();
    if spawned.is_empty() {
        return;
    }
    for live in &live_ids {
        let taken = spawned.iter().find(|id| {
            let id = id.to_string();
            live.0 == id || live.0.starts_with(&format!("{id}/wreck/"))
        });
        if let Some(id) = taken {
            panic!(
                "spawn_job_bodies: the body '{id}' of '{}' or a wreck off it already stands as \
                 '{}'",
                job.id, live.0
            );
        }
    }
    let (_, station_at, parent, market, origin) = stations
        .iter()
        .find(|(id, ..)| *id == job.posted_by())
        .unwrap_or_else(|| {
            panic!(
                "spawn_job_bodies: the poster '{}' of '{}' is not a live station",
                job.posted_by(),
                job.id
            )
        });
    let root = parent.parent();
    // Engine boundary: a transform counts engine units.
    let station_at = Meters3::from_engine(station_at.translation());
    let standing: Vec<Meters3> = bodies
        .iter()
        .filter(|(id, _)| *id != job.posted_by())
        .map(|(_, at)| Meters3::from_engine(at.translation()))
        .collect();
    let key = |aspect: &[u8]| {
        Fnv32::new()
            .write(&config.seed.to_le_bytes())
            .write(aspect)
            .write(job.id.to_string().as_bytes())
            .finish()
    };
    let direction = leg_direction(
        config.seed,
        station_at,
        config.sector_edge,
        config.generator.extent(),
        job,
        &standing,
    );
    let parts = config.generator.parts();
    // The poster's own civilization, the one whose advancement drew the
    // escort's raiders at posting, so the ambush matches the posting.
    let origin = origin
        .map(|origin| origin.0)
        .or_else(|| market.map(|market| market.civilization));
    let civilization = poster_civilization(job.posted_by(), origin, "spawn_job_bodies");
    let facing = Quat::from_rotation_arc(Vec3::NEG_Z, direction);
    let hull = |id: &GeneratedBodyId,
                aspect: &[u8],
                role: ShipRoleType,
                size,
                condition,
                spare_drive: ShipSpareDriveType| {
        job_hull(
            parts,
            &items,
            &civilization,
            key(aspect),
            role,
            size,
            condition,
            spare_drive,
        )
        .unwrap_or_else(|fault| panic!("spawn_job_bodies: '{id}': {fault}"))
    };
    let raider = |id: &GeneratedBodyId, index: u32, at: Meters3| {
        let (design, stock) = hull(
            id,
            format!("job_raider_{index}").as_bytes(),
            ShipRoleType::Scavenger,
            // A raider stays a fair fight for the escort its poster's
            // advancement offers.
            escort_raider_size(civilization.advancement),
            SectorShipConditionType::Intact,
            ShipSpareDriveType::Without,
        );
        raider_bundle(
            id,
            &civilization,
            at,
            Quat::from_rotation_arc(Vec3::NEG_Z, -direction),
            design,
            stock,
            root,
        )
    };
    let leg = job_leg(job);
    let mark = Meters3(station_at.get() + direction * leg.get());
    match &job.kind {
        JobType::Escort {
            hauler, cargo_cr, ..
        } => {
            // A working hull with a spare drive pair beside its primary
            // flight computer. Raider fire aims at the hull's centre of mass,
            // and an industrial hull can narrow there to one row of cubes
            // between that computer and the drive bank: a split keeps the
            // piece with more live flight computers, so without the pair one
            // cut there leaves the hauler with no drive and fails its leg.
            let (design, stock) = hull(
                hauler,
                b"job_hauler",
                ShipRoleType::Industrial,
                ShipSizeType::Advancement,
                SectorShipConditionType::Intact,
                ShipSpareDriveType::BesidePrimaryComputer,
            );
            let start = Meters3(station_at.get() + direction * HAULER_STANDOFF.get());
            let hauler_root = commands
                .spawn((
                    base_scenario_object(&BaseScenarioObjectConfig {
                        id: hauler.to_string(),
                        name: hauler_name(&civilization),
                        position: start,
                        rotation: facing,
                    }),
                    hauler.clone(),
                    spaceship_scenario_object(SpaceshipConfig {
                        design: ShipDesignSource::Inline(design),
                        controller: SpaceshipController::AI(AIControllerConfig {
                            non_combatant: true,
                            ..AIControllerConfig::default()
                        }),
                        initial_velocity: MetersPerSecond3::ZERO,
                        allegiance: Some(Allegiance::Player),
                        capabilities: ShipCapabilities::default(),
                        inventory: stock,
                        lootable: false,
                        credits: 0,
                    }),
                    ChildOf(root),
                ))
                .id();
            jobs.lay_leg(&job.id, mark);
            let ids = job.raider_ids();
            let raiders = ids.len();
            for (index, at) in raider_wait_points(station_at, direction, leg, raiders)
                .into_iter()
                .enumerate()
            {
                // The raiders hunt the hauler: an escort that shoots one
                // draws that one, not every raider that finds it nearest.
                commands.spawn((raider(&ids[index], index as u32, at), AIPrey(hauler_root)));
            }
            info!(
                "nova_world_base: '{}' puts the hauler '{hauler}' ({cargo_cr} cr) on a {} m leg \
                 with {raiders} raider(s) in wait",
                job.id,
                leg.get()
            );
        }
        JobType::Distress { caller } | JobType::Supply { caller, .. } => {
            let (design, stock) = hull(
                caller,
                b"job_caller",
                ShipRoleType::Civilian,
                ShipSizeType::Advancement,
                SectorShipConditionType::Derelict,
                ShipSpareDriveType::Without,
            );
            let stock = caller_stock(&job.kind, stock);
            commands.spawn(caller_bundle(
                caller,
                caller_name(&civilization),
                mark,
                facing,
                design,
                stock,
                0,
                root,
            ));
            info!(
                "nova_world_base: '{}' puts the caller '{caller}' {} m out",
                job.id,
                leg.get()
            );
        }
        JobType::Recover { wreck, .. } => {
            let (design, stock) = job_wreck(parts, &items, &civilization, config.seed, &job.id);
            commands.spawn(caller_bundle(
                wreck,
                derelict_name(&civilization),
                mark,
                facing,
                design,
                stock,
                0,
                root,
            ));
            info!(
                "nova_world_base: '{}' puts the wreck '{wreck}' {} m out",
                job.id,
                leg.get()
            );
        }
        JobType::Neutralize { hull, .. } => {
            commands.spawn(raider(hull, 0, mark));
            info!(
                "nova_world_base: '{}' puts the raider '{hull}' in wait {} m out",
                job.id,
                leg.get()
            );
        }
        JobType::Procure { .. } => {
            unreachable!("a procurement puts no body in the world")
        }
    }
}

/// The wreck the slot job `job` of a world of `seed` names as its own, and
/// its hold: a derelict civilian hull of the poster's `civilization`
/// ([`derelict_hull`]), the same for the board that reads a recovery's
/// stack off it and for the accept that puts it in the world.
///
/// # Panics
///
/// When the layout or the stock fails: an assembly fault, as for every job
/// hull.
pub(crate) fn job_wreck(
    parts: &ShipPartSnapshot,
    items: &GameItems,
    civilization: &Civilization,
    seed: u32,
    job: &JobId,
) -> (ShipDesign, ShipInventoryStock) {
    let key = Fnv32::new()
        .write(&seed.to_le_bytes())
        .write(b"job_wreck")
        .write(job.to_string().as_bytes())
        .finish();
    derelict_hull(parts, items, civilization, key)
        .unwrap_or_else(|fault| panic!("job_wreck: the wreck of '{job}': {fault}"))
}

/// The wreck of a civilian hull of `civilization` and its hold, as a
/// sector's derelict is built: the layout ruined off `seed`, the stock drawn
/// off the next seed.
pub(crate) fn derelict_hull(
    parts: &ShipPartSnapshot,
    items: &GameItems,
    civilization: &Civilization,
    seed: u32,
) -> Result<(ShipDesign, ShipInventoryStock), String> {
    let role = ShipRoleType::Civilian;
    let request = ShipLayoutRequest {
        seed,
        civilization: civilization.id,
        role,
        advancement: civilization.advancement,
        size: ShipSizeType::Advancement,
        spare_drive: ShipSpareDriveType::Without,
        mining: ShipMiningType::Drawn,
    };
    let layout = generate_wreck(parts, request).map_err(|failure| failure.to_string())?;
    let stock = ship_stock(
        parts,
        items,
        &layout.design,
        role,
        SectorShipConditionType::Derelict,
        civilization.advancement,
        seed.wrapping_add(1),
    )
    .ok_or_else(|| "the hold cannot fit one unit of its lightest item".to_string())?;
    Ok((layout.design, stock))
}

/// What a derelict civilian hull of `civilization` is called.
pub(crate) fn derelict_name(civilization: &Civilization) -> String {
    format!("{} derelict", civilization.id.name())
}

/// A hull of `civilization` for a job or an encounter, laid out off `seed`
/// at the civilization's advancement, and its hold for `condition`, drawn
/// off the next seed. The fault names a layout the civilization's parts
/// cannot build or a hold that cannot fit one unit of its lightest item.
#[expect(
    clippy::too_many_arguments,
    reason = "one hull request: the catalogs, the builder, the seed and the four layout choices"
)]
pub(crate) fn job_hull(
    parts: &ShipPartSnapshot,
    items: &GameItems,
    civilization: &Civilization,
    seed: u32,
    role: ShipRoleType,
    size: ShipSizeType,
    condition: SectorShipConditionType,
    spare_drive: ShipSpareDriveType,
) -> Result<(ShipDesign, ShipInventoryStock), String> {
    let request = ShipLayoutRequest {
        seed,
        civilization: civilization.id,
        role,
        advancement: civilization.advancement,
        size,
        spare_drive,
        mining: ShipMiningType::Drawn,
    };
    let layout = generate_ship(parts, request).map_err(|failure| failure.to_string())?;
    let stock = ship_stock(
        parts,
        items,
        &layout.design,
        role,
        condition,
        civilization.advancement,
        seed.wrapping_add(1),
    )
    .ok_or_else(|| "the hold cannot fit one unit of its lightest item".to_string())?;
    Ok((layout.design, stock))
}

/// What a stranded civilian hull of `civilization` is called.
pub(crate) fn caller_name(civilization: &Civilization) -> String {
    format!("{} civilian", civilization.id.name())
}

/// A hull adrift under the cell `root`, as a distress caller, a supply
/// caller, a recovery's own wreck and a derelict find spawn: neutral, with no controller, lootable,
/// a derelict, with `credits` aboard.
#[expect(
    clippy::too_many_arguments,
    reason = "one spawn: the id, the name, the pose, the hull, its hold, its balance and its root"
)]
pub(crate) fn caller_bundle(
    id: &GeneratedBodyId,
    name: String,
    position: Meters3,
    rotation: Quat,
    design: ShipDesign,
    stock: ShipInventoryStock,
    credits: u32,
    root: Entity,
) -> impl Bundle {
    (
        base_scenario_object(&BaseScenarioObjectConfig {
            id: id.to_string(),
            name,
            position,
            rotation,
        }),
        id.clone(),
        spaceship_scenario_object(SpaceshipConfig {
            design: ShipDesignSource::Inline(design),
            controller: SpaceshipController::None,
            initial_velocity: MetersPerSecond3::ZERO,
            allegiance: Some(Allegiance::Neutral),
            capabilities: ShipCapabilities::default(),
            inventory: stock,
            lootable: true,
            credits,
        }),
        ChildOf(root),
        DerelictShipMarker,
    )
}

/// A raider of `civilization` lying in wait under the cell `root`: hostile,
/// idle until a hostile of its own comes inside [`RAIDER_ENGAGE_RANGE`],
/// tethered by [`RAIDER_LEASH`] to where it waits.
pub(crate) fn raider_bundle(
    id: &GeneratedBodyId,
    civilization: &Civilization,
    position: Meters3,
    rotation: Quat,
    design: ShipDesign,
    stock: ShipInventoryStock,
    root: Entity,
) -> impl Bundle {
    (
        base_scenario_object(&BaseScenarioObjectConfig {
            id: id.to_string(),
            name: raider_name(civilization),
            position,
            rotation,
        }),
        id.clone(),
        spaceship_scenario_object(SpaceshipConfig {
            design: ShipDesignSource::Inline(design),
            controller: SpaceshipController::AI(AIControllerConfig {
                leash: Some(RAIDER_LEASH),
                engage_range: Some(RAIDER_ENGAGE_RANGE),
                ..AIControllerConfig::default()
            }),
            initial_velocity: MetersPerSecond3::ZERO,
            allegiance: Some(Allegiance::Enemy),
            capabilities: ShipCapabilities::default(),
            inventory: stock,
            lootable: false,
            credits: 0,
        }),
        // A raider lies in wait: the AI state's default is Engage, which
        // would chase its prey from the spawn at any sensor range instead of
        // springing inside the engage range.
        AIBehaviorState::Idle,
        ChildOf(root),
    )
}

/// What a raider of `civilization` is called.
pub(crate) fn raider_name(civilization: &Civilization) -> String {
    format!("{} raider", civilization.id.name())
}

/// What an escort's hauler of `civilization` is called.
fn hauler_name(civilization: &Civilization) -> String {
    format!("{} hauler", civilization.id.name())
}

/// The [`HullIdentity`] the accept builds the body `id` of `job` with
/// ([`spawn_job_bodies`]) when its poster is of `civilization`, and the name
/// it gives the body: the hauler an industrial hull, every raider a
/// scavenger, the caller and a recovery's own wreck a civilian hull. `None`
/// for a body the job does not put in the world ([`Job::spawned_bodies`]),
/// such as a hail's caller or a field body.
fn job_body_identity(
    job: &Job,
    id: &GeneratedBodyId,
    civilization: &Civilization,
) -> Option<(HullIdentity, String)> {
    if !job.spawned_bodies().contains(id) {
        return None;
    }
    let (role, name) = match &job.kind {
        JobType::Escort { hauler, .. } if hauler == id => {
            (ShipRoleType::Industrial, hauler_name(civilization))
        }
        JobType::Escort { .. } | JobType::Neutralize { .. } => {
            (ShipRoleType::Scavenger, raider_name(civilization))
        }
        JobType::Distress { .. } | JobType::Supply { .. } => {
            (ShipRoleType::Civilian, caller_name(civilization))
        }
        JobType::Recover { .. } => (ShipRoleType::Civilian, derelict_name(civilization)),
        JobType::Procure { .. } => unreachable!("a procurement puts no body in the world"),
    };
    let identity = HullIdentity {
        civilization: civilization.id,
        kind: HullIdentityType::Ship(role),
    };
    Some((identity, name))
}

/// Give each standing body a live station's posting put in the world
/// ([`Job::spawned_bodies`]) the [`HullIdentity`] its accept built it with
/// ([`job_body_identity`]), while it carries the name the accept gave it.
/// The posting stands until the slot renews and takes its bodies out of the
/// world ([`retire_job_bodies`]), and a save keeps the postings and each
/// poster's market, so a thaw or a Load identifies the body again. A body
/// the player renamed reads its own name. A body whose poster is frozen
/// waits for the poster to thaw: the job's mark stays in the poster's cell.
/// Runs again when the postings change or a generated body spawns or thaws.
pub(crate) fn identify_job_bodies(
    mut commands: Commands,
    postings: Res<JobPostings>,
    added: Query<(), Added<GeneratedBodyId>>,
    stations: Query<
        (
            &GeneratedBodyId,
            Option<&TraderMarket>,
            Option<&StationPosterCivilization>,
        ),
        With<StationMarker>,
    >,
    bodies: Query<
        (Entity, &GeneratedBodyId, &Name),
        (With<SpaceshipRootMarker>, Without<HullIdentity>),
    >,
) {
    if !postings.is_changed() && added.is_empty() {
        return;
    }
    let mut built: BTreeMap<GeneratedBodyId, (HullIdentity, String)> = BTreeMap::new();
    for (station, market, origin) in &stations {
        let Some(board) = postings.board(station) else {
            continue;
        };
        let origin = origin
            .map(|origin| origin.0)
            .or_else(|| market.map(|market| market.civilization));
        let civilization = poster_civilization(station, origin, "identify_job_bodies");
        for posting in board {
            for id in posting.offer.spawned_bodies() {
                if let Some(entry) = job_body_identity(&posting.offer, &id, &civilization) {
                    built.insert(id, entry);
                }
            }
        }
    }
    for (entity, id, name) in &bodies {
        let Some((identity, generated)) = built.get(id) else {
            continue;
        };
        if name.as_str() == generated {
            // A body frozen on this frame is gone by the time the command
            // lands; its thaw identifies it again.
            commands.entity(entity).try_insert(*identity);
        }
    }
}

/// The hold a caller of `kind` spawns with: `stock` as drawn, less every
/// unit of the item a supply job asks for, so the goods the player brings
/// cannot come off the caller itself.
pub(crate) fn caller_stock(kind: &JobType, stock: ShipInventoryStock) -> ShipInventoryStock {
    match kind {
        JobType::Supply { item, .. } => ShipInventoryStock::new(
            stock
                .stacks()
                .filter(|(stacked, _)| *stacked != item)
                .map(|(stacked, count)| (stacked.clone(), count)),
        ),
        JobType::Procure { .. }
        | JobType::Recover { .. }
        | JobType::Escort { .. }
        | JobType::Distress { .. }
        | JobType::Neutralize { .. } => stock,
    }
}

/// The leg `job` was posted with, as a length.
fn job_leg(job: &Job) -> Meters {
    Meters(job.leg_m as f32)
}

/// The seed `job`'s leg is drawn off in a world of `seed`: the posting's
/// fit check and the accept draw the same directions.
fn leg_seed(seed: u32, job: &Job) -> u32 {
    Fnv32::new()
        .write(&seed.to_le_bytes())
        .write(b"job_leg")
        .write(job.id.to_string().as_bytes())
        .finish()
}

/// Every place `job`'s leg from `from` along `direction` puts a body: the
/// mark first, then for an escort the hauler and its raiders.
fn leg_points(from: Meters3, direction: Vec3, job: &Job) -> Vec<Vec3> {
    let leg = job_leg(job);
    let mut points = vec![from.get() + direction * leg.get()];
    if matches!(job.kind, JobType::Escort { .. }) {
        points.push(from.get() + direction * HAULER_STANDOFF.get());
        let raiders = raider_wait_points(from, direction, leg, job.raider_ids().len());
        points.extend(raiders.iter().map(|at| at.get()));
    }
    points
}

/// The [`JOB_SPAWN_TRIES`] directions `job`'s leg draws off `seed`, in draw
/// order, each with whether every body of the leg from `from` stands in a
/// cell of `extent`.
fn leg_draws(
    seed: u32,
    from: Meters3,
    edge: Meters,
    extent: &WorldExtentType,
    job: &Job,
) -> Vec<(Vec3, bool)> {
    let mut stream = SeedStream::new(seed);
    (0..JOB_SPAWN_TRIES)
        .map(|_| {
            let direction = unit_sphere_point(stream.next_u32());
            let inside = leg_points(from, direction, job)
                .into_iter()
                .all(|point| extent.contains(SectorCoord::containing(Meters3(point), edge)));
            (direction, inside)
        })
        .collect()
}

/// Whether a board at `from` may post `job` in a world of `seed` on cells of
/// `edge`: a job that puts no body on a leg always may, and so may any job
/// of the unbounded world; a bounded world needs one draw of the leg whose
/// every body stands in `extent`, or the job would send the player out of
/// the world.
pub(crate) fn leg_fits_extent(
    seed: u32,
    from: Meters3,
    edge: Meters,
    extent: &WorldExtentType,
    job: &Job,
) -> bool {
    if job.spawned_bodies().is_empty() || extent.cells().is_none() {
        return true;
    }
    leg_draws(leg_seed(seed, job), from, edge, extent, job)
        .into_iter()
        .any(|(_, inside)| inside)
}

/// The unit direction of `job`'s leg from `from` in a world of `seed`: the
/// first of [`JOB_SPAWN_TRIES`] draws ([`leg_draws`]) whose every body
/// stands in `extent` and [`JOB_SPAWN_CLEARANCE`] from each position in
/// `standing` (excluding the poster), and the mark and raiders stand that
/// far from `from`. Only the hauler may stand [`STATION_SPAWN_CLEARANCE`]
/// from the poster. The mark must be in the poster's cell; otherwise take
/// the clearest draw in the extent. The board posts a job only when one
/// draw stands in the extent ([`leg_fits_extent`]); a poster that drifted
/// since the posting may find none, and then the clearest draw of all is
/// taken and logged.
fn leg_direction(
    seed: u32,
    from: Meters3,
    edge: Meters,
    extent: &WorldExtentType,
    job: &Job,
    standing: &[Meters3],
) -> Vec3 {
    let cell = SectorCoord::containing(from, edge);
    let draws = leg_draws(leg_seed(seed, job), from, edge, extent, job);
    let any_inside = draws.iter().any(|(_, inside)| *inside);
    let mut best: Option<(f32, Vec3)> = None;
    for (direction, inside) in draws {
        if any_inside && !inside {
            continue;
        }
        let points = leg_points(from, direction, job);
        let nearest = points
            .iter()
            .flat_map(|point| standing.iter().map(move |body| point.distance(body.get())))
            .fold(f32::INFINITY, f32::min);
        let clears_station = points.iter().enumerate().all(|(index, point)| {
            let clearance = if index == 1 {
                STATION_SPAWN_CLEARANCE
            } else {
                JOB_SPAWN_CLEARANCE
            };
            point.distance(from.get()) >= clearance.get()
        });
        let in_cell = SectorCoord::containing(Meters3(points[0]), edge) == cell;
        if in_cell && clears_station && nearest >= JOB_SPAWN_CLEARANCE.get() {
            return direction;
        }
        let score = if in_cell { nearest } else { nearest / 2.0 };
        if best.is_none_or(|(best, _)| score > best) {
            best = Some((score, direction));
        }
    }
    let (score, direction) = best.expect("at least one draw");
    if !any_inside {
        warn!(
            "nova_world_base: no leg of '{}' stands in the extent from where its poster stands \
             now; taking the one {score:.0} m clear",
            job.id
        );
    } else {
        warn!(
            "nova_world_base: no leg of '{}' clears {} m; taking the one {score:.0} m clear",
            job.id,
            JOB_SPAWN_CLEARANCE.get()
        );
    }
    direction
}

/// Where each of `raiders` raiders waits on the leg of length `leg` from
/// `from` along `direction`: [`RAIDER_LATERAL`] off the leg's line,
/// [`RAIDER_SPACING`] apart along it, centred at [`RAIDER_AMBUSH_SHARE`] of
/// the leg.
fn raider_wait_points(from: Meters3, direction: Vec3, leg: Meters, raiders: usize) -> Vec<Meters3> {
    let across = direction.any_orthonormal_vector();
    (0..raiders)
        .map(|index| {
            let offset = (index as f32 - (raiders as f32 - 1.0) / 2.0) * RAIDER_SPACING.get();
            let along = leg.get() * RAIDER_AMBUSH_SHARE + offset;
            Meters3(from.get() + direction * along + across * RAIDER_LATERAL.get())
        })
        .collect()
}

/// The key of the helm order that flies `hauler`'s leg.
fn leg_order_key(hauler: &GeneratedBodyId) -> String {
    format!("{hauler}_leg")
}

/// Fly every held escort's leg: start a leg not started once the player's
/// hull stands, is not docked with the leg's poster and is within
/// [`ESCORT_RENDEZVOUS`] of the standing hauler, and give a standing hauler
/// whose leg started and that carries no helm order a Move to its mark
/// under a [`FlightCruiseCap`] of [`HAULER_CRUISE`]. A hauler carries no
/// order when the leg just started; a thaw or a Load keeps the order with
/// its leg and cap ([`FrozenHelmOrder`](nova_ship::prelude::FrozenHelmOrder)),
/// and a completed or failed order stays on the hauler, so a leg is ordered
/// once. A hauler that is frozen or pending does not
/// stand, so its leg is not due. Every standing raider of a held escort is
/// set on its standing hauler as [`AIPrey`] when it names it no longer: a
/// thawed or loaded raider names none, and a thawed hauler is a new entity.
#[expect(
    clippy::type_complexity,
    reason = "the hauler query reads its id and its reports and filters on two markers"
)]
pub(crate) fn fly_escort_legs(
    mut commands: Commands,
    mut jobs: ResMut<Jobs>,
    player: Query<(&GlobalTransform, Option<&DockedShip>), With<PlayerSpaceshipMarker>>,
    connections: Query<&DockingConnection>,
    ids: Query<&GeneratedBodyId>,
    standing: Query<(&GeneratedBodyId, &GlobalTransform), With<SpaceshipRootMarker>>,
    haulers: Query<
        (Entity, &GeneratedBodyId, Has<ShipOrderReports>),
        (With<SpaceshipRootMarker>, Without<ShipHelmOrder>),
    >,
    preying: Query<(Entity, &GeneratedBodyId, Option<&AIPrey>), With<SpaceshipRootMarker>>,
) {
    let player_stands = player.single().ok().map(|(at, docked)| {
        let partner = docked
            .and_then(|docked| connections.get(docked.connection).ok())
            .map(|connection| {
                if player.contains(connection.first_ship) {
                    connection.second_ship
                } else {
                    connection.first_ship
                }
            })
            .and_then(|partner| ids.get(partner).ok());
        (Meters3::from_engine(at.translation()), partner)
    });
    // Read through the shared borrow: a mutable one would mark the jobs
    // changed every frame and `mark_held_job_targets` gates on that.
    let due: Vec<(JobId, f32)> = jobs
        .legs()
        .filter(|(_, leg)| !leg.started)
        .filter_map(|(id, _)| {
            let (player_at, partner) = player_stands.as_ref()?;
            if partner.is_some_and(|partner| *partner == id.poster) {
                return None;
            }
            let job = jobs.job(id).expect("a leg's escort is held");
            let JobType::Escort { hauler, .. } = &job.kind else {
                unreachable!("a leg belongs to an escort");
            };
            let (_, hauler_at) = standing.iter().find(|(body, _)| *body == hauler)?;
            let distance = player_at
                .distance(Meters3::from_engine(hauler_at.translation()))
                .get();
            (distance <= ESCORT_RENDEZVOUS.get()).then(|| (id.clone(), distance))
        })
        .collect();
    for (id, distance) in due {
        jobs.start_leg(&id);
        info!(
            "nova_world_base: '{id}' starts its leg: the player stands {distance:.0} m off the \
             hauler"
        );
    }
    for (entity, body, reported) in &haulers {
        let Some((job, leg)) = jobs.legs().find_map(|(id, leg)| {
            let job = jobs.job(id).expect("a leg's escort is held");
            matches!(&job.kind, JobType::Escort { hauler, .. } if hauler == body)
                .then_some((job, leg))
        }) else {
            continue;
        };
        if !leg.started {
            continue;
        }
        if !reported {
            commands.entity(entity).insert(ShipOrderReports::default());
        }
        commands.entity(entity).insert((
            ShipHelmOrder::new(
                leg_order_key(body),
                ShipOrderDirective::Move {
                    // Engine boundary: a helm mark counts engine units.
                    position: leg.mark.to_engine(),
                    arrival_standoff: None,
                },
            ),
            ShipOrderHelmAuthority,
            // Engine boundary: the cap rides with the order so a thawed or
            // loaded hauler, which keeps neither, gets both back together.
            FlightCruiseCap(HAULER_CRUISE.to_engine()),
        ));
        info!(
            "nova_world_base: '{}' orders the hauler '{body}' to its mark at {} m/s",
            job.id,
            HAULER_CRUISE.get()
        );
    }
    for job in jobs.held() {
        let JobType::Escort { hauler, .. } = &job.kind else {
            continue;
        };
        let Some(hauler_root) = preying
            .iter()
            .find(|(_, body, _)| *body == hauler)
            .map(|(entity, ..)| entity)
        else {
            continue;
        };
        for raider in job.raider_ids() {
            let Some((entity, _, prey)) = preying.iter().find(|(_, body, _)| **body == raider)
            else {
                continue;
            };
            if prey.is_none_or(|prey| **prey != hauler_root) {
                commands.entity(entity).insert(AIPrey(hauler_root));
                info!(
                    "nova_world_base: '{}' sets the raider '{raider}' on the hauler '{hauler}'",
                    job.id
                );
            }
        }
    }
}

/// The `id` field of a fired event's payload, when it carries one.
pub(crate) fn event_subject(event: &GameEvent) -> Option<&str> {
    event.info().data.as_ref()?.get("id")?.as_str()
}

/// Whether `event` is `onneutralized` or `ondestroyed` naming `body`.
fn is_taken_out(event: &GameEvent, body: &GeneratedBodyId) -> bool {
    (event.name() == OnNeutralizedEvent::name() || event.name() == OnDestroyedEvent::name())
        && event_subject(event) == Some(body.to_string().as_str())
}

/// Drop every held job the `onneutralized` or `ondestroyed` of one body
/// retires; the drop takes the job's spawned bodies out of the world
/// ([`retire_dropped_job_bodies`]): every job of the poster, done or not,
/// since no hand-in is left; an escort whose hauler, a recovery whose wreck
/// or a distress call whose caller is taken out before the job is ready
/// ([`Jobs::is_ready`] against the player's hold). An undone escort is also
/// dropped on the `onshiporderfailed` of its hauler's leg order
/// ([`leg_order_key`]): a hauler that lost its engines or its flight
/// computer never reaches its mark. A ready job keeps its hand-in: a hauler
/// killed at its mark or a wreck shot with its stack aboard still pays. A
/// neutralize's hull taken out is [`neutralize_on_kill`]'s done.
pub(crate) fn drop_on_loss(
    event: On<GameEvent>,
    mut commands: Commands,
    mut jobs: ResMut<Jobs>,
    player: Query<&ShipInventory, With<PlayerSpaceshipMarker>>,
) {
    let failed = event.name() == OnShipOrderFailedEvent::name();
    if !failed
        && event.name() != OnNeutralizedEvent::name()
        && event.name() != OnDestroyedEvent::name()
    {
        return;
    }
    let Some(subject) = event_subject(&event) else {
        return;
    };
    let order = event
        .info()
        .data
        .as_ref()
        .and_then(|data| data.get("order"))
        .and_then(|order| order.as_str());
    let hold = player.single().ok();
    let lost: Vec<(Job, &'static str)> = jobs
        .held()
        .iter()
        .filter_map(|job| {
            if failed {
                return match &job.kind {
                    JobType::Escort { hauler, .. }
                        if !jobs.is_done(&job.id)
                            && hauler.to_string() == subject
                            && order == Some(leg_order_key(hauler).as_str()) =>
                    {
                        Some((job.clone(), "hauler's leg order"))
                    }
                    _ => None,
                };
            }
            if job.posted_by().to_string() == subject {
                return Some((job.clone(), "poster"));
            }
            if jobs.is_ready(job, hold) {
                return None;
            }
            let target = match &job.kind {
                JobType::Escort { hauler, .. } => Some((hauler, "hauler")),
                JobType::Recover { wreck, .. } => Some((wreck, "wreck")),
                JobType::Distress { caller } | JobType::Supply { caller, .. } => {
                    Some((caller, "caller"))
                }
                JobType::Procure { .. } | JobType::Neutralize { .. } => None,
            };
            target
                .filter(|(body, _)| body.to_string() == subject)
                .map(|(_, what)| (job.clone(), what))
        })
        .collect();
    for (job, what) in lost {
        jobs.drop(&job.id);
        commands.trigger(JobDropped {
            job: job.clone(),
            cause: JobDropCauseType::Lost,
        });
        warn!(
            "nova_world_base: '{}' is lost: its {what} '{subject}' was {}",
            job.id,
            event.name()
        );
    }
}

/// Count each Take and Give the Inventory pane moves between the player and
/// a held recovery's wreck, of that recovery's item, against the job
/// ([`Jobs::count_wreck_transfer`]). A transfer with any other body, or of
/// another item, counts nothing: units bought or taken elsewhere do not
/// recover the wreck's stack. Public for an app that brings its own game
/// plugins and still counts recoveries.
pub fn count_recover_transfers(
    event: On<ItemsTransferred>,
    mut jobs: ResMut<Jobs>,
    ids: Query<&GeneratedBodyId>,
) {
    let Ok(partner) = ids.get(event.partner) else {
        return;
    };
    let due: Vec<JobId> = jobs
        .held()
        .iter()
        .filter(|job| {
            matches!(&job.kind, JobType::Recover { wreck, item, .. }
                if wreck == partner && *item == event.item)
        })
        .map(|job| job.id.clone())
        .collect();
    for id in due {
        jobs.count_wreck_transfer(&id, event.transfer, event.count);
        info!(
            "nova_world_base: '{id}' counts {} taken off '{partner}' after a {:?} of {} {}",
            jobs.taken(&id),
            event.transfer,
            event.count,
            event.item
        );
    }
}

/// Raise [`JobDone`] for each held procurement and recovery on the frame it
/// turns ready ([`Jobs::is_ready`] against the player's hold), and again
/// each time it turns ready after its stack left. Nothing marks these jobs:
/// the pass compares this frame's ready set with the last one's. While a
/// Load puts the world back ([`ClockFreeze::is_resuming`]) or no player
/// hull stands, it forgets the last set, so the next pass only records it:
/// a job a Load restores ready, or a hull that comes back ready, raises
/// nothing.
pub(crate) fn announce_ready_item_jobs(
    mut commands: Commands,
    jobs: Res<Jobs>,
    freeze: Option<Res<ClockFreeze>>,
    player: Query<&ShipInventory, With<PlayerSpaceshipMarker>>,
    mut last: Local<Option<BTreeSet<JobId>>>,
) {
    let hold = player
        .single()
        .ok()
        .filter(|_| !ClockFreeze::is_resuming(freeze.as_deref()));
    let Some(hold) = hold else {
        *last = None;
        return;
    };
    let ready: BTreeSet<JobId> = jobs
        .held()
        .iter()
        .filter(|job| {
            matches!(job.kind, JobType::Procure { .. } | JobType::Recover { .. })
                && jobs.is_ready(job, Some(hold))
        })
        .map(|job| job.id.clone())
        .collect();
    if let Some(before) = last.as_ref() {
        for job in jobs.held() {
            if ready.contains(&job.id) && !before.contains(&job.id) {
                let (have, need) = jobs.progress(job, Some(hold));
                info!(
                    "nova_world_base: '{}' is ready: the hold carries {have} of {need}",
                    job.id
                );
                commands.trigger(JobDone { job: job.clone() });
            }
        }
    }
    if last.as_ref() != Some(&ready) {
        *last = Some(ready);
    }
}

/// Mark a held escort done on the `onshipordercomplete` of its hauler's Move
/// order. The hauler's loss is [`drop_on_loss`]'s.
pub(crate) fn escort_on_arrival(
    event: On<GameEvent>,
    mut commands: Commands,
    mut jobs: ResMut<Jobs>,
) {
    let arrived = event.name() == OnShipOrderCompleteEvent::name()
        && event
            .info()
            .data
            .as_ref()
            .and_then(|data| data.get("kind"))
            .and_then(|kind| kind.as_str())
            == Some("Move");
    if !arrived {
        return;
    }
    let Some(subject) = event_subject(&event) else {
        return;
    };
    let due: Vec<Job> = jobs
        .held()
        .iter()
        .filter(|job| {
            !jobs.is_done(&job.id)
                && matches!(&job.kind, JobType::Escort { hauler, .. } if hauler.to_string() == subject)
        })
        .cloned()
        .collect();
    for job in due {
        let JobType::Escort { hauler, .. } = &job.kind else {
            unreachable!()
        };
        jobs.mark_done(&job.id);
        commands.trigger(JobDone { job: job.clone() });
        info!(
            "nova_world_base: '{}' is done: the hauler '{hauler}' reached its mark",
            job.id
        );
    }
}

/// The id of the body the player's hull `own_id` just docked with, when
/// `event` is that `ondocked`. Another hull's dock reads `None`.
pub(crate) fn player_docked_with<'a>(event: &'a GameEvent, own_id: &EntityId) -> Option<&'a str> {
    if event.name() != OnDockedEvent::name() {
        return None;
    }
    let subject = event_subject(event)?;
    let docker = event
        .info()
        .data
        .as_ref()
        .and_then(|data| data.get("other_id"))
        .and_then(|id| id.as_str());
    (docker == Some(own_id.0.as_str())).then_some(subject)
}

/// The held, undone board jobs whose caller is the subject of the `ondocked`
/// `event` with the player's hull as the docker, `own_id`, picked by
/// `kind`. Another hull's dock with a caller answers nothing. A hail job is
/// left out: the encounter director owns its dock, where the accept of a
/// standing offer comes before the answer.
fn docked_callers(
    event: &GameEvent,
    jobs: &Jobs,
    own_id: &EntityId,
    kind: fn(&JobType) -> Option<&GeneratedBodyId>,
) -> Vec<Job> {
    let Some(subject) = player_docked_with(event, own_id) else {
        return Vec::new();
    };
    jobs.held()
        .iter()
        .filter(|job| {
            !job.id.is_hail()
                && !jobs.is_done(&job.id)
                && kind(&job.kind).is_some_and(|caller| caller.to_string() == subject)
        })
        .cloned()
        .collect()
}

/// Mark the held distress call `job` done and raise its [`JobDone`]: the
/// player docked with its caller.
pub(crate) fn answer_distress(commands: &mut Commands, jobs: &mut Jobs, job: Job) {
    jobs.mark_done(&job.id);
    info!(
        "nova_world_base: '{}' is done: the caller '{}' was docked with",
        job.id,
        job.located_body()
            .expect("a distress call names its caller")
    );
    commands.trigger(JobDone { job });
}

/// Deliver the held supply job `job` from the player's `hold` on the dock
/// with its caller: with the whole stack aboard ([`plan_job_supply`]) the
/// dock takes it and marks the job done; with the hold short the job stays
/// held and not done, the hold untouched, and [`SupplyRefused`] is raised.
pub(crate) fn deliver_supply(
    commands: &mut Commands,
    jobs: &mut Jobs,
    hold: &mut ShipInventory,
    job: Job,
) {
    let JobType::Supply {
        caller,
        item,
        count,
    } = &job.kind
    else {
        unreachable!("the caller of deliver_supply picked a supply job")
    };
    let id = job.id.clone();
    match plan_job_supply(hold, item, *count) {
        Ok(()) => {
            hold.remove(item, *count);
            jobs.mark_done(&id);
            info!(
                "nova_world_base: '{id}' is done: the caller '{caller}' was docked with and \
                 took {count} {item}"
            );
            commands.trigger(JobDone { job });
        }
        Err(refusal) => {
            info!(
                "nova_world_base: '{id}' is not done: the dock with '{caller}' was refused \
                 ({refusal:?})"
            );
            commands.trigger(SupplyRefused { id, refusal });
        }
    }
}

/// Mark a held distress call done on the `ondocked` of the player with its
/// caller. Another hull's dock with the caller answers nothing.
pub(crate) fn distress_on_answer(
    event: On<GameEvent>,
    mut commands: Commands,
    mut jobs: ResMut<Jobs>,
    player: Query<&EntityId, With<PlayerSpaceshipMarker>>,
) {
    let Ok(own_id) = player.single() else {
        return;
    };
    let answered = docked_callers(&event, &jobs, own_id, |kind| match kind {
        JobType::Distress { caller } => Some(caller),
        _ => None,
    });
    for job in answered {
        answer_distress(&mut commands, &mut jobs, job);
    }
}

/// Deliver a held supply job on the `ondocked` of the player with its
/// caller: with the whole stack aboard ([`plan_job_supply`]) the dock takes
/// it out of the player's hold, destroyed as a procurement's hand-in
/// destroys its goods, and marks the job done. With the hold short the job
/// stays held and not done, the hold untouched, and [`SupplyRefused`] is
/// raised, once per dock; a later dock with the whole stack aboard delivers
/// it. Another hull's dock with the caller delivers nothing.
pub(crate) fn supply_on_dock(
    event: On<GameEvent>,
    mut commands: Commands,
    mut jobs: ResMut<Jobs>,
    mut player: Query<(&EntityId, &mut ShipInventory), With<PlayerSpaceshipMarker>>,
) {
    let Ok((own_id, mut hold)) = player.single_mut() else {
        return;
    };
    let due = docked_callers(&event, &jobs, own_id, |kind| match kind {
        JobType::Supply { caller, .. } => Some(caller),
        _ => None,
    });
    for job in due {
        deliver_supply(&mut commands, &mut jobs, &mut hold, job);
    }
}

/// Mark a held neutralize done on the `onneutralized` or `ondestroyed` of
/// its hull.
pub(crate) fn neutralize_on_kill(
    event: On<GameEvent>,
    mut commands: Commands,
    mut jobs: ResMut<Jobs>,
) {
    let Some(subject) = event_subject(&event) else {
        return;
    };
    let held: Vec<Job> = jobs
        .held()
        .iter()
        .filter(|job| {
            !jobs.is_done(&job.id)
                && matches!(&job.kind, JobType::Neutralize { hull, .. } if hull.to_string() == subject)
        })
        .cloned()
        .collect();
    for job in held {
        let JobType::Neutralize { hull, .. } = &job.kind else {
            unreachable!()
        };
        if is_taken_out(&event, hull) {
            jobs.mark_done(&job.id);
            commands.trigger(JobDone { job: job.clone() });
            info!(
                "nova_world_base: '{}' is done: '{hull}' was {}",
                job.id,
                event.name()
            );
        }
    }
}

/// Keep the HUD's objective chip on every standing body a held job sends the
/// player to ([`Jobs::marked_body`]): a recovery's wreck, escort's hauler,
/// distress call's or supply job's caller or neutralize's hull as `JOB-n
/// <verb>` ([`Job::verb`]: a supply job reads its framing) while it is not
/// ready, and a ready job's poster as `JOB-n Hand in` ([`Jobs::is_ready`]
/// against the player's hold). The codes of every job on one body share its
/// one tag (`JOB-1, JOB-2 Hand in`). A procurement not ready marks nothing:
/// its work is the hold. Runs again when the jobs, the player's hold or the
/// standing bodies change. A frozen or unspawned body has no entity and no chip; the
/// chart's JOB-n mark stands for it, and the body is tagged the frame it
/// thaws or spawns. A tag this system put on a body no held job names comes
/// off.
///
/// # Panics
///
/// When a body a held job names wears a tag this system did not put there:
/// a scenario and the jobs would both own its one chip.
pub(crate) fn mark_held_job_targets(
    mut commands: Commands,
    jobs: Res<Jobs>,
    items: Res<GameItems>,
    mut tagged: Local<EntityHashSet>,
    added: Query<(), Added<GeneratedBodyId>>,
    bodies: Query<(Entity, &GeneratedBodyId, Option<&ObjectiveMarkerTarget>)>,
    player: Query<Ref<ShipInventory>, With<PlayerSpaceshipMarker>>,
) {
    let hold = player.single().ok();
    if !jobs.is_changed()
        && added.is_empty()
        && !hold.as_ref().is_some_and(|hold| hold.is_changed())
    {
        return;
    }
    let hold = hold.as_deref();
    let mut wanted: BTreeMap<&GeneratedBodyId, Vec<(String, &'static str)>> = BTreeMap::new();
    for job in jobs.held() {
        let Some(body) = jobs.marked_body(job, hold) else {
            continue;
        };
        let verb = if jobs.is_ready(job, hold) {
            "Hand in"
        } else {
            job.verb(&items)
        };
        let code = jobs.mark_code(&job.id).expect("a held job has a mark code");
        wanted.entry(body).or_default().push((code, verb));
    }
    for (entity, id, tag) in &bodies {
        let ours = tagged.contains(&entity);
        match wanted.get(id) {
            Some(entries) => {
                assert!(
                    ours || tag.is_none(),
                    "mark_held_job_targets: '{id}' wears the objective tag '{}' that no held job put there",
                    tag.map_or("", |tag| tag.label.as_str())
                );
                // A run of one verb shares it, in accept order; runs join by `; `.
                let label = entries
                    .chunk_by(|a, b| a.1 == b.1)
                    .map(|run| {
                        let codes: Vec<&str> = run.iter().map(|(code, _)| code.as_str()).collect();
                        format!("{} {}", codes.join(", "), run[0].1)
                    })
                    .collect::<Vec<_>>()
                    .join("; ");
                if tag.is_none_or(|tag| tag.label != label) {
                    // A body frozen on this frame is gone by the time the
                    // command lands; the thaw tags it again.
                    commands
                        .entity(entity)
                        .try_insert(ObjectiveMarkerTarget { label });
                    tagged.insert(entity);
                }
            }
            None if ours => {
                commands
                    .entity(entity)
                    .try_remove::<ObjectiveMarkerTarget>();
                tagged.remove(&entity);
            }
            None => {}
        }
    }
    tagged.retain(|entity| bodies.contains(*entity));
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;
    use nova_events::prelude::{
        DockingEventInfo, OnDestroyedEventInfo, OnNeutralizedEventInfo,
        OnShipOrderCompleteEventInfo, OnShipOrderFailedEventInfo, ShipOrderKind,
    };
    use nova_gameplay::{
        prelude::{
            Clocks, FreezeOwner, ItemDesignId, ItemRoleType, ItemTransferType, JobReward,
            OwnedStationMarker, SupplyRefusalType, ESCORT_LEG_M, ESCORT_RAIDERS_MAX, JOB_LEG_M,
            NEUTRALIZE_LEG_M,
        },
        test_support::test_items,
    };
    use nova_scenario::prelude::SpaceshipSpawnPolicy;
    use nova_ship::prelude::DockedHelmType;
    use nova_world::prelude::SECTOR_SHIP_CLEARANCE_MAX;

    use super::*;
    use crate::station_layout::station_ceiling;

    fn poster() -> GeneratedBodyId {
        GeneratedBodyId::new(SectorCoord::new(0, 0, 0), "cluster_0_0_0_station", 0)
    }

    fn job_id(slot: u32) -> JobId {
        JobId::slot(poster(), slot, 0)
    }

    /// The id of body `index` of `part` the job `id` spawns, under the stem
    /// the gameplay crate mints; `job` checks the match with `Job::validate`.
    fn spawned(id: &JobId, part: &str, index: u32) -> GeneratedBodyId {
        GeneratedBodyId::new(
            id.poster.origin,
            format!(
                "{}_job_{}_{}_{part}",
                id.poster.stem,
                id.slot_posting().unwrap().0,
                id.slot_posting().unwrap().1
            ),
            index,
        )
    }

    fn wreck_id() -> GeneratedBodyId {
        GeneratedBodyId::new(SectorCoord::new(1, 0, 0), "cluster_1_0_0_hull", 2)
    }

    fn hull_id() -> GeneratedBodyId {
        GeneratedBodyId::new(SectorCoord::new(1, 0, 0), "cluster_1_0_0_hull", 0)
    }

    /// The first fixture item a market prices: a wreck's goods a board
    /// posts as a job, which a craft-only research pack never is.
    fn item() -> ItemDesignId {
        test_items()
            .iter()
            .find(|design| nova_gameplay::prelude::market_deals_in(design, true))
            .expect("the fixture catalog has a traded item")
            .id
            .clone()
    }

    fn job(slot: u32, kind: JobType) -> Job {
        let mut job = Job {
            id: job_id(slot),
            kind,
            target: poster(),
            leg_m: 0,
            threat: 0,
            reward: JobReward::flat(100),
        };
        // A job that puts bodies in the world lays them on a leg.
        if !job.spawned_bodies().is_empty() {
            job.leg_m = 10_000;
        }
        job.validate().expect("the test names the job's own bodies");
        job
    }

    /// A recovery whose wreck is its own: none stood in the field.
    fn own_recover(slot: u32) -> Job {
        let id = job_id(slot);
        job(
            slot,
            JobType::Recover {
                wreck: spawned(&id, "wreck", 0),
                wreck_name: "Vell derelict".to_string(),
                item: item(),
                count: 2,
            },
        )
    }

    /// A neutralize whose raider is its own, on the shortest leg a board
    /// draws for one.
    fn own_neutralize(slot: u32) -> Job {
        let id = job_id(slot);
        let mut job = job(
            slot,
            JobType::Neutralize {
                hull: spawned(&id, "raider", 0),
                hull_name: "Vell raider".to_string(),
            },
        );
        job.leg_m = NEUTRALIZE_LEG_M.0;
        job
    }

    /// An escort with the most raiders in wait.
    fn escort(slot: u32) -> Job {
        let id = job_id(slot);
        job(
            slot,
            JobType::Escort {
                hauler: spawned(&id, "hauler", 0),
                cargo_cr: 1_500,
                raiders: ESCORT_RAIDERS_MAX,
            },
        )
    }

    fn recover(slot: u32) -> Job {
        job(
            slot,
            JobType::Recover {
                wreck: wreck_id(),
                wreck_name: "Vell derelict".to_string(),
                item: item(),
                count: 2,
            },
        )
    }

    fn distress(slot: u32) -> Job {
        let id = job_id(slot);
        job(
            slot,
            JobType::Distress {
                caller: spawned(&id, "caller", 0),
            },
        )
    }

    /// A supply job asking for three medkits.
    fn supply(slot: u32) -> Job {
        let id = job_id(slot);
        job(
            slot,
            JobType::Supply {
                caller: spawned(&id, "caller", 0),
                item: ItemRoleType::Medkit.into(),
                count: 3,
            },
        )
    }

    fn neutralize(slot: u32) -> Job {
        job(
            slot,
            JobType::Neutralize {
                hull: hull_id(),
                hull_name: "Kessel armored".to_string(),
            },
        )
    }

    fn procure(slot: u32) -> Job {
        job(
            slot,
            JobType::Procure {
                item: item(),
                count: 2,
            },
        )
    }

    /// A census of legs in a one-sector world: over twenty world seeds,
    /// every kind that lays bodies on a leg, the shortest and the longest
    /// leg and posters from the cell centre out to a corner, a board posts a
    /// job only when a draw of its leg keeps every body in the cell, and the
    /// accept then lays every body there. At the centre and 12 km off it no
    /// slot posts a procurement instead; in a corner some do. The unbounded
    /// world refuses no leg.
    #[test]
    fn a_one_sector_board_posts_no_leg_that_leaves_the_cell() {
        let edge = crate::OPEN_WORLD_SECTOR_EDGE;
        let one = WorldExtentType::Sectors(vec![SectorCoord::ORIGIN]);
        let posters = [
            Meters3::ZERO,
            Meters3::new(8_000.0, 0.0, 0.0),
            Meters3::new(12_000.0, 4_000.0, -9_000.0),
            Meters3::new(15_000.0, 15_000.0, -15_000.0),
        ];
        let jobs = [escort(0), distress(1), own_recover(2), own_neutralize(0)];
        let (mut posted, mut refused, mut refused_off_corner) = (0, 0, 0);
        for seed in 1..=20 {
            for (at, from) in posters.into_iter().enumerate() {
                for base in &jobs {
                    for leg_m in [JOB_LEG_M.0, JOB_LEG_M.1] {
                        let job = Job {
                            leg_m,
                            ..base.clone()
                        };
                        assert!(leg_fits_extent(
                            seed,
                            from,
                            edge,
                            &WorldExtentType::Unbounded,
                            &job
                        ));
                        if !leg_fits_extent(seed, from, edge, &one, &job) {
                            refused += 1;
                            refused_off_corner += usize::from(at + 1 < posters.len());
                            continue;
                        }
                        posted += 1;
                        let direction = leg_direction(seed, from, edge, &one, &job, &[]);
                        for point in leg_points(from, direction, &job) {
                            assert_eq!(
                                SectorCoord::containing(Meters3(point), edge),
                                SectorCoord::ORIGIN,
                                "seed {seed}: '{}' from {from:?} lays a body outside the cell",
                                job.id
                            );
                        }
                    }
                }
            }
        }
        println!("one-sector leg census: {posted} posted, {refused} refused");
        assert_eq!(
            refused_off_corner, 0,
            "a poster off the corner fits every leg"
        );
        assert!(refused > 0, "no poster in the corner refuses a leg");
        assert!(posted > refused, "{posted} posted, {refused} refused");
    }

    fn taken_out(body: &GeneratedBodyId) -> GameEvent {
        GameEvent::new(
            OnDestroyedEvent::name(),
            OnDestroyedEventInfo {
                id: body.to_string(),
                type_name: "spaceship".to_string(),
                controlled: false,
            }
            .into(),
        )
    }

    fn neutralized(body: &GeneratedBodyId) -> GameEvent {
        GameEvent::new(
            OnNeutralizedEvent::name(),
            OnNeutralizedEventInfo {
                id: body.to_string(),
                type_name: "spaceship".to_string(),
            }
            .into(),
        )
    }

    fn docked_with(body: &GeneratedBodyId) -> GameEvent {
        GameEvent::new(
            OnDockedEvent::name(),
            DockingEventInfo {
                id: body.to_string(),
                type_name: "spaceship".to_string(),
                other_id: "player".to_string(),
                other_type_name: "spaceship".to_string(),
            }
            .into(),
        )
    }

    fn arrived(hauler: &GeneratedBodyId) -> GameEvent {
        GameEvent::new(
            OnShipOrderCompleteEvent::name(),
            OnShipOrderCompleteEventInfo {
                order: leg_order_key(hauler),
                id: hauler.to_string(),
                type_name: "spaceship".to_string(),
                kind: ShipOrderKind::Move,
            }
            .into(),
        )
    }

    fn failed(hauler: &GeneratedBodyId, order: String) -> GameEvent {
        GameEvent::new(
            OnShipOrderFailedEvent::name(),
            OnShipOrderFailedEventInfo {
                order,
                id: hauler.to_string(),
                type_name: "spaceship".to_string(),
                kind: ShipOrderKind::Move,
            }
            .into(),
        )
    }

    /// An app holding `held`, with every job observer over a `GameEvent`.
    fn held_app(held: impl IntoIterator<Item = Job>) -> App {
        let mut app = App::new();
        let mut jobs = Jobs::default();
        for job in held {
            jobs.accept(job);
        }
        app.insert_resource(jobs);
        app.insert_resource(test_items());
        app.init_resource::<FrozenSectors>();
        app.add_observer(count_recover_transfers);
        app.add_observer(escort_on_arrival);
        app.add_observer(distress_on_answer);
        app.add_observer(supply_on_dock);
        app.add_observer(neutralize_on_kill);
        app.add_observer(drop_on_loss);
        app.add_observer(retire_dropped_job_bodies);
        app
    }

    fn fire(app: &mut App, event: GameEvent) {
        app.world_mut().trigger(event);
        app.world_mut().flush();
    }

    /// Put every body of `ids` in the world, each under its id only.
    fn stand(app: &mut App, ids: &[GeneratedBodyId]) -> Vec<Entity> {
        ids.iter()
            .map(|id| app.world_mut().spawn(id.clone()).id())
            .collect()
    }

    fn standing(app: &App, entities: &[Entity]) -> usize {
        entities
            .iter()
            .filter(|entity| app.world().entities().contains(**entity))
            .count()
    }

    fn jobs(app: &App) -> &Jobs {
        app.world().resource::<Jobs>()
    }

    /// The hauler's arrival raises one `JobDone` with the escort's id; the
    /// same arrival again, the job done, raises none.
    #[test]
    fn an_escort_arrival_raises_one_job_done() {
        #[derive(Resource, Default)]
        struct DoneRaised(Vec<JobId>);

        let escort = escort(0);
        let JobType::Escort { hauler, .. } = &escort.kind else {
            unreachable!()
        };
        let mut app = held_app([escort.clone()]);
        app.init_resource::<DoneRaised>();
        app.add_observer(|done: On<JobDone>, mut raised: ResMut<DoneRaised>| {
            raised.0.push(done.job.id.clone());
        });

        fire(&mut app, arrived(hauler));
        fire(&mut app, arrived(hauler));
        assert!(jobs(&app).is_done(&escort.id), "the mark marks it done");
        assert_eq!(
            app.world().resource::<DoneRaised>().0,
            std::slice::from_ref(&escort.id),
            "one arrival marks once and raises once"
        );
    }

    #[test]
    fn done_escort_stays_done_when_the_hauler_dies_after_its_mark() {
        let escort = escort(0);
        let JobType::Escort { hauler, .. } = &escort.kind else {
            unreachable!()
        };
        let mut app = held_app([escort.clone()]);
        stand(&mut app, &escort.spawned_bodies());

        fire(&mut app, arrived(hauler));
        assert!(jobs(&app).is_done(&escort.id), "the mark marks it done");

        fire(&mut app, taken_out(hauler));
        assert!(
            jobs(&app).holds(&escort.id),
            "a hauler killed at its mark does not lose the job"
        );
        assert!(jobs(&app).is_done(&escort.id), "the hand-in still pays");
    }

    #[test]
    fn an_escort_is_dropped_and_its_bodies_taken_out_when_the_hauler_dies_before_its_mark() {
        let escort = escort(0);
        let JobType::Escort { hauler, .. } = &escort.kind else {
            unreachable!()
        };
        let mut app = held_app([escort.clone()]);
        let bodies = stand(&mut app, &escort.spawned_bodies());
        assert_eq!(bodies.len(), 4, "the hauler and three raiders");

        fire(&mut app, taken_out(hauler));
        assert!(!jobs(&app).holds(&escort.id), "the slot is free");
        assert!(jobs(&app).done().is_empty());
        assert_eq!(
            standing(&app, &bodies),
            0,
            "the remains and the raiders are taken out so a second accept can put them back"
        );
    }

    /// The hauler taken out before its mark raises one `JobDropped` with the
    /// whole escort and the cause `Lost`; the same loss again, the job gone,
    /// raises none.
    #[test]
    fn a_lost_escort_raises_one_job_dropped_with_the_cause_lost() {
        #[derive(Resource, Default)]
        struct DroppedRaised(Vec<(Job, JobDropCauseType)>);

        let escort = escort(0);
        let JobType::Escort { hauler, .. } = &escort.kind else {
            unreachable!()
        };
        let mut app = held_app([escort.clone()]);
        app.init_resource::<DroppedRaised>();
        app.add_observer(
            |dropped: On<JobDropped>, mut raised: ResMut<DroppedRaised>| {
                raised.0.push((dropped.job.clone(), dropped.cause));
            },
        );

        fire(&mut app, taken_out(hauler));
        fire(&mut app, taken_out(hauler));
        assert_eq!(
            app.world().resource::<DroppedRaised>().0,
            [(escort, JobDropCauseType::Lost)]
        );
    }

    #[test]
    fn an_escort_is_dropped_when_its_hauler_s_leg_order_fails() {
        let escort = escort(0);
        let JobType::Escort { hauler, .. } = &escort.kind else {
            unreachable!()
        };
        let mut app = held_app([escort.clone()]);
        app.world_mut()
            .resource_mut::<Jobs>()
            .lay_leg(&escort.id, Meters3::default());
        let bodies = stand(&mut app, &escort.spawned_bodies());

        fire(&mut app, failed(hauler, "another_order".to_string()));
        assert!(
            jobs(&app).holds(&escort.id),
            "only the leg's order failing loses the job"
        );

        fire(&mut app, failed(hauler, leg_order_key(hauler)));
        assert!(!jobs(&app).holds(&escort.id), "the slot is free");
        assert_eq!(jobs(&app).legs().count(), 0, "the leg is over");
        jobs(&app).validate().unwrap();
        assert_eq!(
            standing(&app, &bodies),
            0,
            "the stuck hauler and the raiders are taken out so a second accept can put them back"
        );
    }

    /// A lost hauler ends its posting but does not reroll it at once: the
    /// slot waits out its escort window, same as any offer the player does
    /// not hold, then renews and posts under the next number with fresh
    /// body ids, so a second hauler and its wrecks never carry the ids of
    /// the first. A held slot and a standing, unexpired slot stay.
    #[test]
    fn a_dropped_escort_s_slot_waits_out_its_window_before_it_renews() {
        let rule = JobOfferRule {
            offer_seconds: 1_200.0,
            escort_offer_seconds: 3_600.0,
        };
        let slot = |job: &Job| SlotPosting {
            posting: 0,
            posted_at: 0.0,
            offer: job.clone(),
            paid_refresh_requested: false,
        };
        let escort = escort(0);
        let JobType::Escort { hauler, .. } = &escort.kind else {
            unreachable!()
        };
        let held = procure(1);
        let standing = neutralize(2);
        let mut app = held_app([escort.clone(), held.clone()]);
        stand(&mut app, &escort.spawned_bodies());
        assert!(!slot_renews(jobs(&app), &slot(&escort), rule, 10.0));

        fire(&mut app, taken_out(hauler));
        assert!(
            jobs(&app).is_dropped(&escort.id),
            "the lost job is recorded"
        );
        assert!(
            !slot_renews(jobs(&app), &slot(&escort), rule, 10.0),
            "a dropped job's slot waits out its window before it renews"
        );
        assert!(
            slot_renews(jobs(&app), &slot(&escort), rule, 3_600.0),
            "a dropped job's slot renews once its window passes"
        );
        assert!(
            !slot_renews(jobs(&app), &slot(&held), rule, 10.0),
            "a held job pins its slot"
        );
        assert!(
            !slot_renews(jobs(&app), &slot(&standing), rule, 10.0),
            "an unheld offer stands until its window passes"
        );
        assert!(slot_renews(jobs(&app), &slot(&standing), rule, 1_200.0));
        jobs(&app).validate().unwrap();
    }

    /// A paid refresh skips the wait a drop or an expiry would otherwise
    /// hold the slot to: the slot renews next pass even on the frame the
    /// refresh was requested, well inside its window.
    #[test]
    fn a_paid_refresh_renews_its_slot_before_its_window_passes() {
        let rule = JobOfferRule {
            offer_seconds: 1_200.0,
            escort_offer_seconds: 3_600.0,
        };
        let job = procure(0);
        let jobs = Jobs::default();
        let standing = SlotPosting {
            posting: 0,
            posted_at: 0.0,
            offer: job.clone(),
            paid_refresh_requested: false,
        };
        assert!(
            !slot_renews(&jobs, &standing, rule, 10.0),
            "an unheld, unexpired offer with no refresh stands"
        );
        let refreshed = SlotPosting {
            paid_refresh_requested: true,
            ..standing
        };
        assert!(
            slot_renews(&jobs, &refreshed, rule, 10.0),
            "a paid refresh renews the slot well before its window passes"
        );
    }

    /// A held job's hand-in renews its slot at once, on the same frame,
    /// whatever its window says.
    #[test]
    fn a_completed_job_s_slot_renews_at_once() {
        let rule = JobOfferRule {
            offer_seconds: 1_200.0,
            escort_offer_seconds: 3_600.0,
        };
        let job = procure(0);
        let mut jobs = Jobs::default();
        jobs.accept(job.clone());
        jobs.complete(&job.id);
        let slot = SlotPosting {
            posting: 0,
            posted_at: 0.0,
            offer: job,
            paid_refresh_requested: false,
        };
        assert!(
            slot_renews(&jobs, &slot, rule, 0.0),
            "a hand-in renews its slot at once, on the posting frame itself"
        );
    }

    #[test]
    fn an_escort_leg_waits_until_the_player_undocked_from_its_poster_comes_within_the_rendezvous_and_flies_after_a_thaw_and_a_load(
    ) {
        let escort = escort(0);
        let JobType::Escort { hauler, .. } = escort.kind.clone() else {
            unreachable!()
        };
        let mark = Meters3(Vec3::new(0.0, 0.0, -10_000.0));
        // Engine units: the hauler waits 1 km down the leg; the player
        // starts 3 km farther and comes to 800 m of it.
        let hauler_at = Vec3::new(0.0, 0.0, -100.0);
        let far = Vec3::new(0.0, 0.0, -400.0);
        let near = Vec3::new(0.0, 0.0, -180.0);
        let mut saved = Jobs::default();
        saved.accept(escort.clone());
        saved.lay_leg(&escort.id, mark);
        let leg_app = |jobs: Jobs, player_at: Vec3| {
            let mut app = App::new();
            app.insert_resource(jobs);
            app.add_systems(Update, fly_escort_legs);
            app.world_mut().spawn(poster());
            let player = app
                .world_mut()
                .spawn((
                    PlayerSpaceshipMarker,
                    GlobalTransform::from_translation(player_at),
                ))
                .id();
            (app, player)
        };
        let stand_hauler = |app: &mut App| {
            app.world_mut()
                .spawn((
                    hauler.clone(),
                    SpaceshipRootMarker,
                    GlobalTransform::from_translation(hauler_at),
                ))
                .id()
        };
        let raider_id = escort.raider_ids()[0].clone();
        let stand_raider = |app: &mut App| {
            app.world_mut()
                .spawn((
                    raider_id.clone(),
                    SpaceshipRootMarker,
                    GlobalTransform::from_translation(hauler_at),
                ))
                .id()
        };
        let preys_on =
            |app: &App, raider: Entity| app.world().get::<AIPrey>(raider).map(|prey| **prey);
        let started = |app: &App| {
            app.world()
                .resource::<Jobs>()
                .legs()
                .map(|(_, leg)| leg.started)
                .collect::<Vec<_>>()
        };
        let flies_to_the_mark = |app: &App, entity: Entity| {
            let order = app.world().get::<ShipHelmOrder>(entity)?;
            let flies = order.key == leg_order_key(&hauler)
                && order.directive
                    == ShipOrderDirective::Move {
                        position: mark.to_engine(),
                        arrival_standoff: None,
                    }
                && app.world().get::<ShipOrderHelmAuthority>(entity).is_some()
                && app.world().get::<ShipOrderReports>(entity).is_some()
                && app
                    .world()
                    .get::<FlightCruiseCap>(entity)
                    .is_some_and(|cap| **cap == HAULER_CRUISE.to_engine());
            Some(flies)
        };

        let (mut app, player) = leg_app(saved.clone(), near);
        let station = app
            .world_mut()
            .query_filtered::<Entity, With<GeneratedBodyId>>()
            .single(app.world())
            .unwrap();
        let connection = app
            .world_mut()
            .spawn(DockingConnection {
                first_ship: player,
                first_section: player,
                second_ship: station,
                second_section: station,
                helm: DockedHelmType::Neutral,
                measurement_fault: false,
            })
            .id();
        app.world_mut().entity_mut(player).insert(DockedShip {
            connection,
            helm: Quat::IDENTITY,
            drives: false,
        });
        let first = stand_hauler(&mut app);
        let raider = stand_raider(&mut app);
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(started(&app), vec![false], "docked at the poster");
        assert_eq!(
            preys_on(&app, raider),
            Some(first),
            "a standing raider preys on the hauler before the leg"
        );
        assert_eq!(
            flies_to_the_mark(&app, first),
            None,
            "the hauler waits with no order while the player is docked"
        );

        app.world_mut().despawn(connection);
        app.world_mut().entity_mut(player).remove::<DockedShip>();
        app.world_mut()
            .entity_mut(player)
            .insert(GlobalTransform::from_translation(far));
        app.update();
        assert_eq!(
            started(&app),
            vec![false],
            "undocked 3 km off the hauler the leg waits"
        );
        assert_eq!(flies_to_the_mark(&app, first), None);

        app.world_mut()
            .entity_mut(player)
            .insert(GlobalTransform::from_translation(near));
        app.update();
        assert_eq!(
            started(&app),
            vec![true],
            "the player within the rendezvous starts the leg"
        );
        assert_eq!(flies_to_the_mark(&app, first), Some(true));

        app.world_mut().despawn(first);
        app.update();
        let thawed = stand_hauler(&mut app);
        app.update();
        assert_eq!(
            flies_to_the_mark(&app, thawed),
            Some(true),
            "a thawed hauler flies its started leg again"
        );
        assert_eq!(
            preys_on(&app, raider),
            Some(thawed),
            "the raider preys on the thawed hauler, a new entity"
        );
        app.world_mut().despawn(raider);
        app.update();
        let thawed_raider = stand_raider(&mut app);
        app.update();
        assert_eq!(
            preys_on(&app, thawed_raider),
            Some(thawed),
            "a thawed raider, which carries no prey, preys on the hauler again"
        );

        let record = ron::to_string(&saved).unwrap();
        let loaded: Jobs = ron::from_str(&record).unwrap();
        assert_eq!(loaded, saved, "the save keeps the leg");
        loaded.validate().unwrap();
        let (mut app, player) = leg_app(loaded, far);
        let reloaded = stand_hauler(&mut app);
        let reloaded_raider = stand_raider(&mut app);
        app.update();
        assert_eq!(
            started(&app),
            vec![false],
            "a Load before the rendezvous leaves the hauler waiting"
        );
        assert_eq!(flies_to_the_mark(&app, reloaded), None);
        assert_eq!(
            preys_on(&app, reloaded_raider),
            Some(reloaded),
            "a loaded raider preys on the loaded hauler while the leg waits"
        );
        app.world_mut()
            .entity_mut(player)
            .insert(GlobalTransform::from_translation(near));
        app.update();
        assert_eq!(started(&app), vec![true]);
        assert_eq!(flies_to_the_mark(&app, reloaded), Some(true));
    }

    #[test]
    fn every_raider_waits_beyond_its_engage_range_of_the_hauler_s_start_and_within_it_of_the_leg() {
        // One metre of slack for f32 rounding at sixteen kilometres.
        const SLACK: f32 = 1.0;
        let from = Meters3(Vec3::new(400.0, -250.0, 1_200.0));
        let direction = Vec3::new(1.0, 2.0, -0.5).normalize();
        let start = from.get() + direction * HAULER_STANDOFF.get();
        assert!(
            start.distance(from.get()) >= STATION_SPAWN_CLEARANCE.get(),
            "the hauler clears the posting station"
        );
        assert!(
            start.distance(from.get())
                > station_ceiling(1.0).get() + SECTOR_SHIP_CLEARANCE_MAX.get(),
            "station and generated hull maximum clearance radii do not overlap"
        );
        // The shortest and the longest leg an escort draws.
        for leg in [ESCORT_LEG_M.0, ESCORT_LEG_M.1].map(|leg| Meters(leg as f32)) {
            let flown = leg.get() - HAULER_STANDOFF.get();
            for raiders in 1..=ESCORT_RAIDERS_MAX as usize {
                let points = raider_wait_points(from, direction, leg, raiders);
                assert_eq!(points.len(), raiders);
                for (index, at) in points.iter().enumerate() {
                    let at = at.get();
                    let which = format!("raider {index} of {raiders} on a {} m leg", leg.get());
                    assert!(
                        at.distance(from.get()) > RAIDER_ENGAGE_RANGE.get(),
                        "{which} waits {} m from the posting station",
                        at.distance(from.get())
                    );
                    assert!(
                        at.distance(start) > RAIDER_ENGAGE_RANGE.get(),
                        "{which} waits {} m from the waiting hauler",
                        at.distance(start)
                    );
                    let along = (at - start).dot(direction).clamp(0.0, flown);
                    let off_leg = at.distance(start + direction * along);
                    assert!(
                        off_leg >= RAIDER_LATERAL.get() - SLACK
                            && off_leg < RAIDER_ENGAGE_RANGE.get(),
                        "{which} waits {off_leg} m off the leg"
                    );
                    for other in &points[..index] {
                        assert!(
                            at.distance(other.get()) >= RAIDER_SPACING.get() - SLACK,
                            "{which} stands apart from the others"
                        );
                    }
                }
            }
        }
    }

    /// A raider chases within [`RAIDER_LEASH`] of its wait point, so a wait
    /// point farther than that from the poster and from the hauler's start
    /// keeps the chase out of the station. The shortest leg puts the wait
    /// points nearest both.
    #[test]
    fn on_the_shortest_escort_leg_every_raider_waits_beyond_its_leash_of_the_poster_and_the_hauler_s_start(
    ) {
        let from = Meters3(Vec3::new(400.0, -250.0, 1_200.0));
        let direction = Vec3::new(1.0, 2.0, -0.5).normalize();
        let start = from.get() + direction * HAULER_STANDOFF.get();
        let leg = Meters(ESCORT_LEG_M.0 as f32);
        for raiders in 1..=ESCORT_RAIDERS_MAX as usize {
            for (index, at) in raider_wait_points(from, direction, leg, raiders)
                .iter()
                .enumerate()
            {
                let which = format!("raider {index} of {raiders} on a {} m leg", leg.get());
                let to_poster = at.get().distance(from.get());
                assert!(
                    to_poster > RAIDER_LEASH.get(),
                    "{which} waits {to_poster} m from the posting station"
                );
                let to_hauler = at.get().distance(start);
                assert!(
                    to_hauler > RAIDER_LEASH.get(),
                    "{which} waits {to_hauler} m from the waiting hauler"
                );
            }
        }
    }

    #[test]
    fn a_held_recovery_is_dropped_when_its_wreck_is_destroyed_unless_it_is_ready() {
        let recover = recover(0);
        let mut app = held_app([recover.clone()]);
        fire(&mut app, taken_out(&wreck_id()));
        assert!(
            !jobs(&app).holds(&recover.id),
            "a recovery with no wreck left to lift from is dropped"
        );

        let mut app = held_app([recover.clone()]);
        let hold = ShipInventory::new(&test_items(), 1_000_000, [(item(), 2)]);
        app.world_mut().spawn((PlayerSpaceshipMarker, hold.clone()));
        app.world_mut().resource_mut::<Jobs>().count_wreck_transfer(
            &recover.id,
            ItemTransferType::Take,
            2,
        );
        fire(&mut app, taken_out(&wreck_id()));
        assert!(
            jobs(&app).holds(&recover.id),
            "the stack is aboard; it pays"
        );
        assert!(jobs(&app).is_ready(&recover, Some(&hold)));
    }

    /// A recovery counts the units moved between the player and its own
    /// wreck only: plates aboard before the accept and a Take off another
    /// hull count none. It turns ready the frame the taken units aboard
    /// reach the stack, still docked, and raises one `JobDone` then; a Give
    /// back makes it not ready, and the next Take that fills the stack
    /// raises another. Nothing marks it done.
    #[test]
    fn a_held_recovery_counts_takes_off_its_wreck_and_raises_job_done_when_they_fill_the_stack() {
        #[derive(Resource, Default)]
        struct DoneRaised(Vec<JobId>);

        let recover = recover(0);
        let mut app = held_app([recover.clone()]);
        app.init_resource::<DoneRaised>();
        app.add_observer(|done: On<JobDone>, mut raised: ResMut<DoneRaised>| {
            raised.0.push(done.job.id.clone());
        });
        app.add_systems(Update, announce_ready_item_jobs);
        let [wreck, other] = stand(&mut app, &[wreck_id(), hull_id()])[..] else {
            unreachable!()
        };
        let player = app
            .world_mut()
            .spawn((
                EntityId::new("player"),
                PlayerSpaceshipMarker,
                ShipInventory::new(&test_items(), 1_000_000, [(item(), 2)]),
            ))
            .id();
        let take = |app: &mut App, partner: Entity, transfer, count| {
            let mut hold = app
                .world_mut()
                .get_mut::<ShipInventory>(player)
                .expect("the player has a hold");
            match transfer {
                ItemTransferType::Take => hold.add(&test_items(), &item(), count),
                ItemTransferType::Give => hold.remove(&item(), count),
            }
            app.world_mut().trigger(ItemsTransferred {
                partner,
                transfer,
                item: item(),
                count,
            });
            app.world_mut().flush();
            app.update();
        };
        let progress = |app: &App| {
            let hold = app.world().get::<ShipInventory>(player);
            jobs(app).progress(&recover, hold)
        };
        let raised = |app: &App| app.world().resource::<DoneRaised>().0.len();
        app.update();
        assert_eq!(progress(&app), (0, 2), "the plates aboard count none");

        take(&mut app, other, ItemTransferType::Take, 2);
        assert_eq!(
            progress(&app),
            (0, 2),
            "a take off another hull counts none"
        );
        take(&mut app, wreck, ItemTransferType::Take, 1);
        assert_eq!(progress(&app), (1, 2));
        assert_eq!(raised(&app), 0, "short of the stack raises nothing");

        take(&mut app, wreck, ItemTransferType::Take, 1);
        assert_eq!(progress(&app), (2, 2));
        assert_eq!(
            app.world().resource::<DoneRaised>().0,
            [recover.id.clone()],
            "the Take that fills the stack raises one done, still docked"
        );
        app.update();
        assert_eq!(raised(&app), 1, "a ready frame again raises none");

        take(&mut app, wreck, ItemTransferType::Give, 1);
        assert_eq!(progress(&app), (1, 2));
        take(&mut app, wreck, ItemTransferType::Take, 1);
        assert_eq!(raised(&app), 2, "ready again after the Give: done again");
        assert!(!jobs(&app).is_done(&recover.id), "nothing marks it");
        jobs(&app).validate().unwrap();
    }

    /// A held procurement raises one `JobDone` the frame the hold carries
    /// its stack, none while the hold is short, and none on the frames a
    /// Load puts the world back with the stack already aboard.
    #[test]
    fn a_held_procurement_raises_job_done_when_the_hold_carries_its_stack_not_on_a_load() {
        #[derive(Resource, Default)]
        struct DoneRaised(u32);

        let procure = procure(0);
        let mut app = held_app([procure.clone()]);
        app.init_resource::<DoneRaised>();
        app.init_resource::<ClockFreeze>();
        app.init_resource::<Time<Virtual>>();
        app.add_observer(|_: On<JobDone>, mut raised: ResMut<DoneRaised>| raised.0 += 1);
        app.add_systems(Update, announce_ready_item_jobs);
        let player = app
            .world_mut()
            .spawn((
                PlayerSpaceshipMarker,
                ShipInventory::new(&test_items(), 1_000_000, [(item(), 1)]),
            ))
            .id();
        let set_hold = |app: &mut App, count: u32| {
            app.world_mut()
                .entity_mut(player)
                .insert(ShipInventory::new(
                    &test_items(),
                    1_000_000,
                    (count > 0).then(|| (item(), count)),
                ));
            app.update();
        };
        let raised = |app: &App| app.world().resource::<DoneRaised>().0;
        app.update();
        set_hold(&mut app, 1);
        assert_eq!(raised(&app), 0, "one of two raises nothing");
        set_hold(&mut app, 2);
        assert_eq!(raised(&app), 1, "the stack aboard raises one done");
        set_hold(&mut app, 3);
        assert_eq!(raised(&app), 1, "still ready raises none");

        set_hold(&mut app, 0);
        app.world_mut()
            .run_system_once(|mut clocks: Clocks| clocks.hold(FreezeOwner::WorldResume))
            .unwrap();
        set_hold(&mut app, 2);
        app.world_mut()
            .run_system_once(|mut clocks: Clocks| clocks.release(FreezeOwner::WorldResume))
            .unwrap();
        app.update();
        assert_eq!(raised(&app), 1, "a job a Load restores ready raises none");
    }

    /// The player's hull under the id `docked_with` names as the docker,
    /// carrying `medkits` medkits.
    fn rescuer(app: &mut App, medkits: u32) -> Entity {
        let stock = (medkits > 0).then(|| (ItemDesignId::from(ItemRoleType::Medkit), medkits));
        app.world_mut()
            .spawn((
                EntityId::new("player"),
                PlayerSpaceshipMarker,
                ShipInventory::new(&test_items(), 1_000_000, stock),
            ))
            .id()
    }

    fn medkits(app: &App, hull: Entity) -> u32 {
        app.world()
            .get::<ShipInventory>(hull)
            .expect("the rescuer has a hold")
            .count(&ItemDesignId::from(ItemRoleType::Medkit))
    }

    /// The caller of a distress call or a supply job.
    fn caller(job: &Job) -> &GeneratedBodyId {
        match &job.kind {
            JobType::Distress { caller } | JobType::Supply { caller, .. } => caller,
            other => panic!("no caller on {other:?}"),
        }
    }

    #[test]
    fn a_held_distress_call_is_done_on_the_dock_with_its_caller_and_takes_nothing() {
        let answer = distress(0);
        let mut app = held_app([answer.clone()]);
        let bodies = stand(&mut app, &answer.spawned_bodies());
        let player = rescuer(&mut app, 2);
        fire(&mut app, docked_with(caller(&answer)));
        assert!(
            jobs(&app).holds(&answer.id),
            "the answered call waits for its hand-in"
        );
        assert!(jobs(&app).is_done(&answer.id));
        assert_eq!(medkits(&app, player), 2, "the answer takes no item");
        assert_eq!(standing(&app, &bodies), 1, "the caller stays in the world");
    }

    #[test]
    fn a_held_supply_job_is_done_on_the_dock_with_the_whole_stack_which_the_dock_takes() {
        #[derive(Resource, Default)]
        struct Done(u32);

        let delivery = supply(0);
        let mut app = held_app([delivery.clone()]);
        app.init_resource::<Done>();
        app.add_observer(|_: On<JobDone>, mut done: ResMut<Done>| done.0 += 1);
        let bodies = stand(&mut app, &delivery.spawned_bodies());
        let player = rescuer(&mut app, 5);
        fire(&mut app, docked_with(caller(&delivery)));
        assert!(jobs(&app).holds(&delivery.id), "it waits for its hand-in");
        assert!(jobs(&app).is_done(&delivery.id));
        assert_eq!(medkits(&app, player), 2, "the dock took the three asked");
        assert_eq!(app.world().resource::<Done>().0, 1);
        assert_eq!(standing(&app, &bodies), 1, "the caller stays in the world");

        fire(&mut app, docked_with(caller(&delivery)));
        assert_eq!(
            medkits(&app, player),
            2,
            "a dock with a delivered caller takes nothing"
        );
        assert_eq!(app.world().resource::<Done>().0, 1);
    }

    #[test]
    fn a_supply_dock_with_the_hold_short_stays_open_and_is_refused_once_per_dock() {
        #[derive(Resource, Default)]
        struct Refused(Vec<(JobId, SupplyRefusalType)>);

        let delivery = supply(0);
        let mut app = held_app([delivery.clone()]);
        app.init_resource::<Refused>();
        app.add_observer(|refused: On<SupplyRefused>, mut log: ResMut<Refused>| {
            log.0.push((refused.id.clone(), refused.refusal.clone()));
        });
        stand(&mut app, &delivery.spawned_bodies());
        let player = rescuer(&mut app, 1);

        fire(&mut app, docked_with(caller(&delivery)));
        assert!(jobs(&app).holds(&delivery.id), "the job stays held");
        assert!(!jobs(&app).is_done(&delivery.id), "nothing was delivered");
        assert_eq!(medkits(&app, player), 1, "the short hold is untouched");
        assert_eq!(
            app.world().resource::<Refused>().0,
            vec![(
                delivery.id.clone(),
                SupplyRefusalType::ShortItems {
                    item: ItemRoleType::Medkit.into(),
                    need: 3,
                    have: 1
                }
            )],
            "the dock is refused once, with the count it lacks"
        );

        fire(&mut app, docked_with(caller(&delivery)));
        assert_eq!(
            app.world().resource::<Refused>().0.len(),
            2,
            "a second short dock is refused again"
        );

        let items = test_items();
        app.world_mut()
            .get_mut::<ShipInventory>(player)
            .unwrap()
            .add(&items, &ItemRoleType::Medkit.into(), 2);
        fire(&mut app, docked_with(caller(&delivery)));
        assert!(
            jobs(&app).is_done(&delivery.id),
            "the dock with the whole stack aboard delivers it"
        );
        assert_eq!(medkits(&app, player), 0);
        assert_eq!(
            app.world().resource::<Refused>().0.len(),
            2,
            "the delivered dock raises no refusal"
        );
    }

    #[test]
    fn another_hull_s_dock_with_the_caller_answers_nothing() {
        for held in [distress(0), supply(0)] {
            let mut app = held_app([held.clone()]);
            stand(&mut app, &held.spawned_bodies());
            let player = rescuer(&mut app, 3);
            fire(
                &mut app,
                GameEvent::new(
                    OnDockedEvent::name(),
                    DockingEventInfo {
                        id: caller(&held).to_string(),
                        type_name: "spaceship".to_string(),
                        other_id: "trader".to_string(),
                        other_type_name: "spaceship".to_string(),
                    }
                    .into(),
                ),
            );
            assert!(!jobs(&app).is_done(&held.id), "{held:?}");
            assert_eq!(medkits(&app, player), 3, "the player's hold is untouched");
        }
    }

    #[test]
    fn a_supply_caller_spawns_without_the_item_it_asks_for() {
        let medkit = ItemDesignId::from(ItemRoleType::Medkit);
        let rations = ItemDesignId::from(ItemRoleType::Rations);
        let drawn = || ShipInventoryStock::new([(medkit.clone(), 2), (rations.clone(), 5)]);
        let stripped = caller_stock(&supply(0).kind, drawn());
        assert_eq!(stripped.stacks().collect::<Vec<_>>(), vec![(&rations, 5)]);
        assert_eq!(
            caller_stock(&distress(0).kind, drawn()),
            drawn(),
            "a distress caller keeps its hold as drawn"
        );
        let only_medkits = ShipInventoryStock::new([(medkit, 4)]);
        assert!(
            caller_stock(&supply(0).kind, only_medkits)
                .stacks()
                .next()
                .is_none(),
            "a hold of the asked item alone spawns empty"
        );
    }

    #[test]
    fn a_held_call_or_supply_job_is_dropped_not_done_when_its_caller_is_taken_out_before_the_dock()
    {
        for (what, taken) in [
            (
                "neutralized",
                neutralized as fn(&GeneratedBodyId) -> GameEvent,
            ),
            ("destroyed", taken_out),
        ] {
            for answer in [distress(0), supply(0)] {
                let mut app = held_app([answer.clone()]);
                let bodies = stand(&mut app, &answer.spawned_bodies());
                fire(&mut app, taken(caller(&answer)));
                assert!(
                    !jobs(&app).holds(&answer.id),
                    "a caller {what} before the dock is lost"
                );
                assert!(jobs(&app).done().is_empty(), "a caller {what} is no answer");
                assert_eq!(standing(&app, &bodies), 0, "the remains are taken out");
            }
        }
    }

    #[test]
    fn every_held_job_is_dropped_when_its_poster_dies_done_or_not() {
        let escort = escort(0);
        let JobType::Escort { hauler, .. } = &escort.kind else {
            unreachable!()
        };
        let held = [escort.clone(), procure(1), neutralize(2)];
        let mut app = held_app(held.clone());
        let bodies = stand(&mut app, &escort.spawned_bodies());
        fire(&mut app, arrived(hauler));
        assert!(jobs(&app).is_done(&escort.id));

        fire(&mut app, taken_out(&poster()));
        assert!(
            jobs(&app).held().is_empty(),
            "no hand-in is left for any of them: {:?}",
            jobs(&app).held()
        );
        assert!(jobs(&app).done().is_empty());
        assert_eq!(
            standing(&app, &bodies),
            0,
            "the dead poster never renews the slot, so the drop takes the bodies out"
        );
    }

    #[test]
    fn a_held_job_s_spawned_bodies_are_off_the_neighbouring_field() {
        let items = test_items();
        let escort = escort(0);
        let distress = distress(1);
        let JobType::Distress { caller, .. } = &distress.kind else {
            unreachable!()
        };
        let mut app = App::new();
        app.init_resource::<Encounters>();
        let root = app.world_mut().spawn(Transform::default()).id();
        let station = app
            .world_mut()
            .spawn((poster(), Transform::default(), ChildOf(root)))
            .id();
        let hostile = |app: &mut App, id: &GeneratedBodyId| {
            app.world_mut().spawn((
                id.clone(),
                Name::new(id.to_string()),
                Allegiance::Enemy,
                Transform::default(),
                ChildOf(root),
                SpaceshipRootMarker,
            ));
        };
        let wreck = |app: &mut App, id: &GeneratedBodyId| {
            app.world_mut().spawn((
                id.clone(),
                Name::new(id.to_string()),
                ShipInventory::new(&items, 1_000_000, [(item(), 1)]),
                Transform::default(),
                ChildOf(root),
                SpaceshipRootMarker,
                DerelictShipMarker,
            ));
        };
        for raider in escort.raider_ids() {
            hostile(&mut app, &raider);
        }
        hostile(&mut app, &hull_id());
        wreck(&mut app, caller);
        wreck(&mut app, &wreck_id());
        let field = |app: &mut App, held: Jobs| {
            let excluded = JobPostings::default().named_bodies(
                JobOfferRule {
                    offer_seconds: 100.0,
                    escort_offer_seconds: 300.0,
                },
                0.0,
                &held,
            );
            app.world_mut()
                .run_system_once(move |bodies: FieldBodies| {
                    bodies.field(station, &[root], &excluded)
                })
                .expect("the field reads the queries")
        };
        let ids = |hulls: &[JobHull]| hulls.iter().map(|hull| hull.id.clone()).collect::<Vec<_>>();
        let wreck_ids = |wrecks: &[JobWreck]| {
            wrecks
                .iter()
                .map(|wreck| wreck.id.clone())
                .collect::<Vec<_>>()
        };

        let open = field(&mut app, Jobs::default());
        assert_eq!(open.hostiles.len(), 4, "the raiders stand as hostiles");
        assert_eq!(open.wrecks.len(), 2, "the caller stands as a wreck");

        let mut jobs = Jobs::default();
        jobs.accept(escort.clone());
        jobs.accept(distress.clone());
        let posted = field(&mut app, jobs);
        assert_eq!(ids(&posted.hostiles), vec![hull_id()]);
        assert_eq!(wreck_ids(&posted.wrecks), vec![wreck_id()]);
    }

    /// The home cell root of a [`board_app`].
    fn home_root(app: &mut App) -> Entity {
        app.world_mut()
            .query::<(Entity, &nova_world::prelude::SectorRoot)>()
            .iter(app.world())
            .find(|(_, root)| root.0 == SectorCoord::ORIGIN)
            .map(|(entity, _)| entity)
            .expect("the board app has a home cell")
    }

    /// The accept of a recovery with no wreck in the field puts a derelict
    /// under the poster's cell at the job's leg, with the hold the board
    /// read its stack off; the accept of a neutralize with no hostile in
    /// the field puts one raider there, Enemy, idle and leashed, farther
    /// from the poster than its leash even on the shortest leg.
    #[test]
    fn the_accept_of_a_job_with_its_own_target_puts_that_body_at_its_leg() {
        let mut app = board_app();
        app.add_observer(spawn_job_bodies);
        let home = home_root(&mut app);
        let accept = |app: &mut App, job: &Job| -> Entity {
            app.world_mut().resource_mut::<Jobs>().accept(job.clone());
            app.world_mut().trigger(JobAccepted { job: job.clone() });
            app.world_mut().flush();
            let target = job.spawned_bodies();
            assert_eq!(target.len(), 1, "'{}' puts one body in the world", job.id);
            let entity = app
                .world_mut()
                .query::<(Entity, &GeneratedBodyId)>()
                .iter(app.world())
                .find(|(_, id)| **id == target[0])
                .map(|(entity, _)| entity)
                .unwrap_or_else(|| panic!("'{}' stands after the accept", target[0]));
            let world = app.world();
            assert_eq!(
                world.get::<ChildOf>(entity).map(ChildOf::parent),
                Some(home),
                "'{}' stands under the poster's cell",
                target[0]
            );
            assert_eq!(
                world.get::<EntityId>(entity).map(|id| id.0.clone()),
                Some(target[0].to_string()),
            );
            let out = Meters3::from_engine(world.get::<Transform>(entity).unwrap().translation);
            assert!(
                (out.get().length() - job.leg_m as f32).abs() < 1.0,
                "'{}' stands {} m from the poster on a {} m leg",
                target[0],
                out.get().length(),
                job.leg_m
            );
            entity
        };

        let recover = own_recover(0);
        let wreck = accept(&mut app, &recover);
        let world = app.world();
        let policy = world.get::<SpaceshipSpawnPolicy>(wreck).unwrap();
        assert_eq!(policy.allegiance, Some(Allegiance::Neutral));
        assert!(policy.lootable, "the player lifts the stack off the wreck");
        assert!(world.get::<DerelictShipMarker>(wreck).is_some());
        assert!(matches!(
            world.get::<SpaceshipController>(wreck),
            Some(SpaceshipController::None)
        ));
        let config = world.resource::<WorldConfig<NovaLayeredWorld>>();
        let civilization = CivilizationField::new(42).civilization([0, 0, 0]);
        let (_, hold) = job_wreck(
            config.generator.parts(),
            world.resource::<GameItems>(),
            &civilization,
            config.seed,
            &recover.id,
        );
        assert!(hold.stacks().next().is_some(), "the wreck has a hold");
        assert_eq!(
            world.get::<ShipInventoryStock>(wreck),
            Some(&hold),
            "the wreck spawns with the hold the board read"
        );

        let neutralize = own_neutralize(1);
        let raider = accept(&mut app, &neutralize);
        let world = app.world();
        let policy = world.get::<SpaceshipSpawnPolicy>(raider).unwrap();
        assert_eq!(policy.allegiance, Some(Allegiance::Enemy));
        assert!(!policy.lootable);
        assert_eq!(
            world.get::<AIBehaviorState>(raider),
            Some(&AIBehaviorState::Idle),
            "the raider lies in wait"
        );
        assert!(
            world.get::<AIPrey>(raider).is_none(),
            "a bounty's raider hunts no hauler"
        );
        let Some(SpaceshipController::AI(ai)) = world.get::<SpaceshipController>(raider) else {
            panic!("the raider flies under the AI");
        };
        assert_eq!(ai.leash, Some(RAIDER_LEASH));
        assert_eq!(ai.engage_range, Some(RAIDER_ENGAGE_RANGE));
        assert!(
            Meters(NEUTRALIZE_LEG_M.0 as f32) > RAIDER_LEASH,
            "on the shortest leg the raider's leash ends short of the poster"
        );
        assert_eq!(
            world.get::<Name>(raider).map(Name::as_str),
            Some(raider_name(&civilization).as_str())
        );
    }

    /// A job's own target leaves the world the way every job body does: a
    /// loss takes it out with the drop, and the slot's renewal after the
    /// hand-in takes out what the job left standing.
    #[test]
    fn a_job_s_own_target_leaves_with_the_drop_or_with_the_renewal_after_the_hand_in() {
        let recover = own_recover(0);
        let neutralize = own_neutralize(1);
        let mut app = held_app([recover.clone(), neutralize.clone()]);
        let wreck = stand(&mut app, &recover.spawned_bodies());
        let raider = stand(&mut app, &neutralize.spawned_bodies());
        fire(&mut app, taken_out(&recover.spawned_bodies()[0]));
        assert!(
            jobs(&app).is_dropped(&recover.id),
            "a recovery whose own wreck is destroyed before the lift is lost"
        );
        assert_eq!(standing(&app, &wreck), 0);
        fire(&mut app, neutralized(&neutralize.spawned_bodies()[0]));
        assert!(
            jobs(&app).is_done(&neutralize.id),
            "the kill of the job's own raider does the job"
        );
        assert_eq!(
            standing(&app, &raider),
            1,
            "the hull stands for the hand-in"
        );

        let mut app = board_app();
        set_clock(&mut app, 0.0);
        let posted: Vec<Job> = app
            .world()
            .resource::<JobPostings>()
            .board(&poster())
            .expect("the board posted")
            .iter()
            .map(|slot| slot.offer.clone())
            .collect();
        let held = posted[0].clone();
        let left = stand(
            &mut app,
            &[
                spawned(&held.id, "wreck", 0),
                spawned(&held.id, "raider", 0),
            ],
        );
        let mut jobs = app.world_mut().resource_mut::<Jobs>();
        jobs.accept(held.clone());
        jobs.complete(&held.id);
        set_clock(&mut app, 1.0);
        assert_eq!(
            standing(&app, &left),
            0,
            "the hand-in renews the slot, which takes the job's bodies out"
        );
    }

    #[test]
    fn a_claimed_job_wreck_loses_its_chip_keeps_its_recovery_and_survives_job_retirement() {
        let recover = own_recover(0);
        let mut app = held_app([recover.clone()]);
        app.add_systems(Update, mark_held_job_targets);
        app.world_mut().spawn((
            PlayerSpaceshipMarker,
            ShipInventory::new(&test_items(), 1_000_000, []),
        ));
        let wreck = stand(&mut app, &recover.spawned_bodies())[0];
        app.update();
        assert!(app.world().get::<ObjectiveMarkerTarget>(wreck).is_some());

        app.world_mut()
            .entity_mut(wreck)
            .insert(RefurbishedHullMarker);
        let body = recover.spawned_bodies()[0].clone();
        app.world_mut().resource_mut::<Jobs>().claim_body(body);
        app.update();
        assert!(
            app.world().get::<ObjectiveMarkerTarget>(wreck).is_none(),
            "an owned hull wears no job chip"
        );
        assert!(jobs(&app).marked_body(&recover, None).is_none());
        assert_eq!(jobs(&app).held(), &[recover.clone()]);
        assert!(!jobs(&app).is_done(&recover.id));
        assert_eq!(jobs(&app).taken(&recover.id), 0);
        app.world_mut().resource_mut::<Jobs>().drop(&recover.id);
        app.world_mut().trigger(JobDropped {
            job: recover,
            cause: JobDropCauseType::Lost,
        });
        app.world_mut().flush();
        assert!(app.world().entities().contains(wreck));
    }

    /// A derelict hull `id` with four units aboard, under `root`.
    fn stand_wreck(app: &mut App, root: Entity, id: &GeneratedBodyId) {
        app.world_mut().spawn((
            id.clone(),
            Name::new(id.to_string()),
            ShipInventory::new(&test_items(), 1_000_000, [(item(), 4)]),
            Transform::from_xyz(300.0, 0.0, 0.0),
            ChildOf(root),
            SpaceshipRootMarker,
            DerelictShipMarker,
        ));
    }

    /// An intact enemy hull `id` under `root`, its hold settled.
    fn stand_hostile(app: &mut App, root: Entity, id: &GeneratedBodyId) {
        app.world_mut().spawn((
            id.clone(),
            Name::new(id.to_string()),
            Allegiance::Enemy,
            ShipInventory::new(&test_items(), 1_000_000, []),
            Transform::from_xyz(0.0, 300.0, 0.0),
            ChildOf(root),
            SpaceshipRootMarker,
        ));
    }

    /// A live record over the wreck of a find and a raider, both standing
    /// under `root`: each a body a board would draw.
    fn live_encounter(app: &mut App, root: Entity) -> (GeneratedBodyId, GeneratedBodyId) {
        let found = GeneratedBodyId::new(SectorCoord::ORIGIN, "encounter_0_wreck", 0);
        let raider = GeneratedBodyId::new(SectorCoord::ORIGIN, "encounter_0_raider", 0);
        stand_wreck(app, root, &found);
        stand_hostile(app, root, &raider);
        app.insert_resource(Encounters {
            fired: 1,
            live: Some(nova_gameplay::prelude::EncounterLive {
                design: "test/find".into(),
                name: "Vell derelict".to_string(),
                bodies: vec![found.clone(), raider.clone()],
                started_at: 0.0,
            }),
            ..Encounters::default()
        });
        (found, raider)
    }

    #[test]
    fn a_body_of_the_live_encounter_is_off_the_field_until_its_record_ends() {
        let mut app = App::new();
        let root = app.world_mut().spawn(Transform::default()).id();
        let station = app
            .world_mut()
            .spawn((poster(), Transform::default(), ChildOf(root)))
            .id();
        let (found, raider) = live_encounter(&mut app, root);
        stand_wreck(&mut app, root, &wreck_id());
        stand_hostile(&mut app, root, &hull_id());
        let field = |app: &mut App| {
            app.world_mut()
                .run_system_once(move |bodies: FieldBodies| {
                    bodies.field(station, &[root], &BTreeSet::new())
                })
                .expect("the field reads the queries")
        };
        let named = |field: &JobField| -> (Vec<GeneratedBodyId>, Vec<GeneratedBodyId>) {
            (
                field.wrecks.iter().map(|wreck| wreck.id.clone()).collect(),
                field.hostiles.iter().map(|hull| hull.id.clone()).collect(),
            )
        };

        assert_eq!(
            named(&field(&mut app)),
            (vec![wreck_id()], vec![hull_id()]),
            "the live record's wreck and raider are no job's to name"
        );

        app.world_mut().resource_mut::<Encounters>().end();
        assert_eq!(
            named(&field(&mut app)),
            (vec![found, wreck_id()], vec![raider, hull_id()]),
            "with the record ended they are an ordinary wreck and an ordinary hostile"
        );
    }

    /// The board pass itself: with the find's wreck and the ambush's raider
    /// the only bodies in reach, no slot of any posting names either while
    /// the record is live.
    #[test]
    fn a_board_posts_no_job_on_a_body_of_the_live_encounter() {
        let mut app = board_app();
        let home = app
            .world_mut()
            .query::<(Entity, &nova_world::prelude::SectorRoot)>()
            .iter(app.world())
            .find(|(_, root)| root.0 == SectorCoord::ORIGIN)
            .map(|(entity, _)| entity)
            .unwrap();
        // Only the encounter's two bodies stand in reach.
        let (found, _) = live_encounter(&mut app, home);
        // The field bodies the board names: a slot with none in reach names
        // its own target, which is no body of the field.
        let names = |app: &App| -> Vec<GeneratedBodyId> {
            app.world()
                .resource::<JobPostings>()
                .board(&poster())
                .expect("the board posted")
                .iter()
                .filter(|slot| !slot.offer.spawns_target())
                .filter_map(|slot| match &slot.offer.kind {
                    JobType::Recover { wreck, .. } => Some(wreck.clone()),
                    JobType::Neutralize { hull, .. } => Some(hull.clone()),
                    _ => None,
                })
                .collect()
        };
        // Every slot renews each 1001 s: 40 postings of each slot.
        for pass in 0..40 {
            set_clock(&mut app, f64::from(pass) * 1_001.0);
            assert_eq!(
                names(&app),
                Vec::<GeneratedBodyId>::new(),
                "pass {pass} names a body of the live encounter"
            );
        }

        app.world_mut().resource_mut::<Encounters>().end();
        let mut drawn = BTreeSet::new();
        for pass in 40..80 {
            set_clock(&mut app, f64::from(pass) * 1_001.0);
            drawn.extend(names(&app));
        }
        assert!(
            drawn.contains(&found),
            "with the record ended a board draws the wreck: {drawn:?}"
        );
    }

    /// A hull that never went through transform propagation still reads at
    /// its place: the field computes each position from the hierarchy.
    #[test]
    fn a_field_body_carries_its_world_distance_from_the_poster_and_its_live_weapon_sections() {
        let items = test_items();
        let mut app = App::new();
        app.init_resource::<Encounters>();
        let home = app.world_mut().spawn(Transform::default()).id();
        // The next cell's root, 10 km along x: 1,000 engine units.
        let next = app
            .world_mut()
            .spawn(Transform::from_xyz(1_000.0, 0.0, 0.0))
            .id();
        let station = app
            .world_mut()
            .spawn((poster(), Transform::default(), ChildOf(home)))
            .id();
        // 2,520 m off the next root: 10,312.6 m from the poster.
        let hull = app
            .world_mut()
            .spawn((
                hull_id(),
                Name::new("Kessel armored"),
                Allegiance::Enemy,
                Transform::from_xyz(0.0, 0.0, 252.0),
                ChildOf(next),
                SpaceshipRootMarker,
            ))
            .id();
        let section = |app: &mut App, weapon: Option<u8>, live: bool| {
            let mut section = app.world_mut().spawn((SectionMarker, ChildOf(hull)));
            match weapon {
                Some(0) => section.insert(TurretSectionMarker),
                Some(1) => section.insert(TorpedoSectionMarker),
                Some(_) => section.insert(RailgunSectionMarker),
                None => &mut section,
            };
            if !live {
                section.insert(SectionInactiveMarker);
            }
        };
        section(&mut app, Some(0), true);
        section(&mut app, Some(0), true);
        section(&mut app, Some(1), true);
        section(&mut app, Some(2), true);
        section(&mut app, Some(0), false);
        section(&mut app, None, true);
        app.world_mut().spawn((
            wreck_id(),
            Name::new("Vell derelict"),
            ShipInventory::new(&items, 1_000_000, [(item(), 1)]),
            Transform::from_xyz(-43.0, 0.0, 0.0),
            ChildOf(home),
            SpaceshipRootMarker,
            DerelictShipMarker,
        ));
        let field = app
            .world_mut()
            .run_system_once(move |bodies: FieldBodies| {
                bodies.field(station, &[home, next], &BTreeSet::new())
            })
            .expect("the field reads the queries");
        assert_eq!(
            field.hostiles,
            vec![JobHull {
                id: hull_id(),
                name: "Kessel armored".to_string(),
                leg_m: 10_300,
                weapons: 4,
            }],
            "two turrets, a torpedo bay and a railgun stand live; the leg rounds to 100 m"
        );
        assert_eq!(field.wrecks.len(), 1);
        assert_eq!(field.wrecks[0].leg_m, 400, "430 m rounds to 400 m");
    }

    #[test]
    fn a_held_job_marks_its_body_until_ready_then_its_poster_and_remarks_a_thawed_body() {
        let answer = distress(0);
        let JobType::Distress { caller, .. } = answer.kind.clone() else {
            unreachable!()
        };
        let recovery = recover(1);
        let mut app = held_app([answer.clone(), recovery.clone(), procure(2)]);
        app.add_systems(Update, mark_held_job_targets);
        let player = app
            .world_mut()
            .spawn((
                PlayerSpaceshipMarker,
                ShipInventory::new(&test_items(), 1_000_000, []),
            ))
            .id();
        let tags = |app: &mut App| -> Vec<(GeneratedBodyId, String)> {
            let mut tags: Vec<_> = app
                .world_mut()
                .query::<(&GeneratedBodyId, &ObjectiveMarkerTarget)>()
                .iter(app.world())
                .map(|(id, tag)| (id.clone(), tag.label.clone()))
                .collect();
            tags.sort();
            tags
        };

        let [station, _] = stand(&mut app, &[poster(), wreck_id()])[..] else {
            unreachable!()
        };
        app.update();
        assert_eq!(
            tags(&mut app),
            vec![(wreck_id(), "JOB-2 Recover".to_string())],
            "the unspawned caller has no entity and no chip, the procurement marks nothing"
        );

        stand(&mut app, std::slice::from_ref(&caller));
        app.update();
        assert_eq!(
            tags(&mut app),
            vec![
                (caller.clone(), "JOB-1 Answer".to_string()),
                (wreck_id(), "JOB-2 Recover".to_string()),
            ],
            "the caller is marked the frame it spawns"
        );

        let mut jobs = app.world_mut().resource_mut::<Jobs>();
        jobs.mark_done(&answer.id);
        jobs.count_wreck_transfer(&recovery.id, ItemTransferType::Take, 2);
        app.update();
        assert_eq!(
            tags(&mut app),
            vec![
                (poster(), "JOB-1 Hand in".to_string()),
                (wreck_id(), "JOB-2 Recover".to_string()),
            ],
            "the plates taken are not aboard: the recovery is not ready"
        );

        app.world_mut()
            .get_mut::<ShipInventory>(player)
            .expect("the player has a hold")
            .add(&test_items(), &item(), 2);
        app.update();
        assert_eq!(
            tags(&mut app),
            vec![(poster(), "JOB-1, JOB-2, JOB-3 Hand in".to_string())],
            "the hold alone changed: the recovery and the procurement are ready, and \
             the ready jobs share their poster's one chip"
        );

        app.world_mut().despawn(station);
        app.update();
        assert!(tags(&mut app).is_empty(), "a frozen poster has no chip");
        stand(&mut app, &[poster()]);
        app.update();
        assert_eq!(
            tags(&mut app),
            vec![(poster(), "JOB-1, JOB-2, JOB-3 Hand in".to_string())],
            "the thawed poster is marked again"
        );

        app.world_mut().resource_mut::<Jobs>().complete(&answer.id);
        app.update();
        assert_eq!(
            tags(&mut app),
            vec![(poster(), "JOB-1, JOB-2 Hand in".to_string())],
            "the hand-in takes its code off and the next job moves up"
        );
    }

    /// An app that runs the board pass alone, with offers that stand 1000 s
    /// and the station [`poster`], which offers jobs, in a settled cube of
    /// cells.
    fn board_app() -> App {
        use nova_gameplay::prelude::{
            GameTradeProfiles, PriceClamp, PriceFactor, PriceTable, RestockRule, ScarcityRule,
            StationEconomyRule,
        };
        use nova_world::prelude::{SectorClusterTypes, SectorRoot};

        use crate::test_support::{fixture_loaded, fixture_styles};

        let items = test_items();
        let factor = PriceFactor { ask: 1.0, bid: 1.0 };
        let mut app = App::new();
        app.insert_resource(WorldConfig {
            seed: 42,
            sector_edge: crate::OPEN_WORLD_SECTOR_EDGE,
            active_radius: crate::OPEN_WORLD_ACTIVE_RADIUS,
            generator: NovaLayeredWorld::from_loaded(
                &fixture_loaded(),
                &fixture_styles(),
                &items,
                &nova_gameplay::prelude::GameConsumables::default(),
                &nova_gameplay::prelude::GameRecipes::default(),
                &crate::test_support::fixture_research(),
                &GameTradeProfiles::default(),
                WorldExtentType::Unbounded,
            )
            .unwrap(),
        });
        app.insert_resource(GamePriceTable(PriceTable {
            clamp: PriceClamp {
                min: 0.25,
                max: 3.0,
            },
            scarcity: ScarcityRule {
                starved: factor,
                glut: factor,
                glut_share: 3.0,
                unkept: factor,
            },
            restock: RestockRule {
                recovery_seconds: 600.0,
            },
            jobs: JobOfferRule {
                offer_seconds: 1_000.0,
                escort_offer_seconds: 1_000.0,
            },
            stations: StationEconomyRule {
                fee_share_per_run: 0.02,
                patrol_shift_seconds: 3_600.0,
                settle_step_seconds: 60.0,
                mine_seconds: 600.0,
                unload_seconds: 60.0,
                worker_cruise_mps: 100.0,
                unkept_target: 1_000_000,
                slot_prices_cr: vec![10_000, 15_000, 25_000],
            },
            clusters: Vec::new(),
            roles: Vec::new(),
        }));
        app.insert_resource(items);
        app.init_resource::<WorldClock>();
        app.init_resource::<GameStartRoles>();
        app.init_resource::<Jobs>();
        app.init_resource::<JobPostings>();
        app.init_resource::<Encounters>();
        app.init_resource::<FrozenSectors>();
        app.add_systems(Update, post_station_boards);
        let mut home = None;
        for coord in cube_around(SectorCoord::ORIGIN) {
            let root = app
                .world_mut()
                .spawn((
                    SectorRoot(coord),
                    SectorClusterTypes(Vec::new()),
                    Transform::default(),
                ))
                .id();
            if coord == SectorCoord::ORIGIN {
                home = Some(root);
            }
        }
        app.world_mut()
            .spawn((jobs_station(poster()), ChildOf(home.unwrap())));
        app
    }

    /// A living station `id` that offers jobs, of the civilization at the
    /// origin node of seed 42.
    fn jobs_station(id: GeneratedBodyId) -> impl Bundle {
        use nova_gameplay::prelude::{CivilizationId, ClusterType};

        (
            StationMarker,
            id,
            Transform::default(),
            TraderMarket {
                cluster: ClusterType::RockOnly,
                civilization: CivilizationId {
                    world_seed: 42,
                    node: [0, 0, 0],
                },
                role_preference: [1.0; 4],
                target: BTreeMap::new(),
                profile: None,
            },
        )
    }

    /// Open a session of the fixture role with the job mix `mix`, started
    /// at the station `start`.
    fn open_session(app: &mut App, mix: JobMixType, start: GeneratedBodyId) {
        use nova_scenario::prelude::StartingStation;

        let mut roles = crate::test_support::fixture_roles();
        roles.0[0].jobs = mix;
        let role = roles.0[0].id.clone();
        app.insert_resource(roles);
        app.insert_resource(OpenWorldSession {
            seed: 42,
            role,
            start: StartingStation {
                id: start,
                position: Meters3::ZERO,
                spawn: Meters3::ZERO,
            },
        });
    }

    /// A player ship with a hold, a docking section and a turret: a hull
    /// every job kind fits.
    fn stand_player(app: &mut App) -> Entity {
        let player = app
            .world_mut()
            .spawn((
                SpaceshipRootMarker,
                PlayerSpaceshipMarker,
                Transform::default(),
                ShipInventory::new(&test_items(), 1_000_000, []),
            ))
            .id();
        app.world_mut()
            .spawn((SectionMarker, DockingSectionMarker, ChildOf(player)));
        app.world_mut()
            .spawn((SectionMarker, TurretSectionMarker, ChildOf(player)));
        player
    }

    /// The offers on the slots of the board of `station`.
    fn slot_offers(app: &App, station: &GeneratedBodyId) -> Vec<Job> {
        app.world()
            .resource::<JobPostings>()
            .board(station)
            .unwrap_or_else(|| panic!("'{station}' posted its board"))
            .iter()
            .map(|slot| slot.offer.clone())
            .collect()
    }

    /// Every id a body on the ledger carries.
    fn frozen_ids(app: &App) -> BTreeSet<String> {
        app.world()
            .resource::<FrozenSectors>()
            .iter()
            .flat_map(|(_, sector)| sector.bodies())
            .filter_map(|body| body.id().map(str::to_string))
            .collect()
    }

    /// Freeze each ship of `ships` as its retiring cell would, take it out
    /// of the world and put the records on the ledger under the home cell.
    fn freeze_into_ledger(app: &mut App, ships: &[Entity]) {
        use avian3d::prelude::Rotation;
        use nova_gameplay::prelude::DamageMarks;
        use nova_ship::prelude::RcsBudget;
        use nova_world::prelude::{freeze_body, DockPolicy};

        let mut records = Vec::new();
        for ship in ships {
            // What the ship spawner settles on a root before its cell can
            // freeze it.
            app.world_mut().entity_mut(*ship).insert((
                ShipInventory::default(),
                DamageMarks::default(),
                RcsBudget::default(),
                Rotation::default(),
            ));
            let world = app.world();
            let record = freeze_body(
                world,
                *ship,
                DockPolicy::Refuse,
                world.resource::<WorldClock>(),
            )
            .expect("the ship is settled");
            records.push(ron::to_string(&record).unwrap());
            app.world_mut().despawn(*ship);
        }
        let ledger: FrozenSectors = ron::from_str(&format!(
            "{{{}: Visited([{}])}}",
            ron::to_string(&SectorCoord::ORIGIN).unwrap(),
            records.join(", ")
        ))
        .unwrap();
        app.insert_resource(ledger);
    }

    /// The bodies an accept put in the world leave it with their job even
    /// from a frozen cell: a dropped job's raider leaves its cell's record
    /// with the drop, and a handed-in job's wreck with its slot's renewal,
    /// so no cell thaws a hull that no job owns.
    #[test]
    fn a_job_s_frozen_bodies_leave_their_cell_s_record_with_the_drop_and_with_the_renewal() {
        let mut app = board_app();
        app.add_observer(spawn_job_bodies);
        app.add_observer(retire_dropped_job_bodies);
        let recover = own_recover(0);
        let neutralize = own_neutralize(1);
        let procure = job(
            2,
            JobType::Procure {
                item: item(),
                count: 1,
            },
        );
        app.world_mut()
            .resource_mut::<JobPostings>()
            .post(vec![recover.clone(), neutralize.clone(), procure], 0.0);
        let mut ships = Vec::new();
        for job in [&recover, &neutralize] {
            app.world_mut().resource_mut::<Jobs>().accept(job.clone());
            app.world_mut().trigger(JobAccepted { job: job.clone() });
            app.world_mut().flush();
            let target = job.spawned_bodies()[0].clone();
            ships.push(
                app.world_mut()
                    .query::<(Entity, &GeneratedBodyId)>()
                    .iter(app.world())
                    .find(|(_, id)| **id == target)
                    .map(|(entity, _)| entity)
                    .unwrap_or_else(|| panic!("'{target}' stands after the accept")),
            );
        }
        let wreck = recover.spawned_bodies()[0].to_string();
        let raider = neutralize.spawned_bodies()[0].to_string();
        freeze_into_ledger(&mut app, &ships);
        assert_eq!(
            frozen_ids(&app),
            BTreeSet::from([wreck.clone(), raider.clone()]),
            "the cell froze the wreck and the raider under the ids their jobs name"
        );

        let dropped = app.world_mut().resource_mut::<Jobs>().drop(&neutralize.id);
        app.world_mut().trigger(JobDropped {
            job: dropped,
            cause: JobDropCauseType::Abandoned,
        });
        app.world_mut().flush();
        assert_eq!(
            frozen_ids(&app),
            BTreeSet::from([wreck]),
            "the drop takes the job's raider off the ledger and leaves the held job's wreck"
        );

        app.world_mut().resource_mut::<Jobs>().complete(&recover.id);
        set_clock(&mut app, 1.0);
        assert_eq!(
            slot_offers(&app, &poster())[0].id,
            recover.id.next_posting(),
            "the hand-in renewed the slot"
        );
        assert_eq!(
            frozen_ids(&app),
            BTreeSet::new(),
            "the renewal takes the handed-in job's wreck off the ledger"
        );
    }

    /// Every renewal of a pass retires its bodies before any board draws: no
    /// station earlier in id order than the poster names the wreck the
    /// poster's renewal takes out on the same pass.
    #[test]
    fn a_board_names_no_body_another_board_s_renewal_takes_out_on_the_same_pass() {
        let mut app = board_app();
        open_session(
            &mut app,
            JobMixType::Salvage,
            GeneratedBodyId::new(SectorCoord::new(9, 9, 9), "cluster_0_0_0_station", 0),
        );
        set_clock(&mut app, 0.0);
        let home = home_root(&mut app);
        // A handed-in job left its own wreck standing with a stack aboard:
        // a wreck of the field to every board that draws.
        let held = slot_offers(&app, &poster())[0].clone();
        let wreck = spawned(&held.id, "wreck", 0);
        stand_wreck(&mut app, home, &wreck);
        let mut jobs = app.world_mut().resource_mut::<Jobs>();
        jobs.accept(held.clone());
        jobs.complete(&held.id);
        // Stations that open their boards on the same pass, each before the
        // poster in id order.
        let earlier: Vec<GeneratedBodyId> = (0..8)
            .map(|index| {
                GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_0_0_0_a_station", index)
            })
            .collect();
        for station in &earlier {
            assert!(*station < poster(), "'{station}' draws before the poster");
            app.world_mut()
                .spawn((jobs_station(station.clone()), ChildOf(home)));
        }

        set_clock(&mut app, 1.0);
        let offers: Vec<Job> = earlier
            .iter()
            .flat_map(|station| slot_offers(&app, station))
            .collect();
        assert!(
            offers
                .iter()
                .any(|job| matches!(job.kind, JobType::Recover { .. })),
            "an earlier board drew a recovery"
        );
        for offer in &offers {
            assert_ne!(
                offer.located_body(),
                Some(&wreck),
                "'{}' names the wreck the poster's renewal takes out",
                offer.id
            );
        }
        let left = app
            .world_mut()
            .query::<&GeneratedBodyId>()
            .iter(app.world())
            .filter(|id| **id == wreck)
            .count();
        assert_eq!(left, 0, "the poster's renewal took the wreck out");
    }

    /// The starter board waits for the player's ship before it draws, and
    /// nothing of it renews or leaves the world while it waits: a handed-in
    /// job's slot and bodies stand until the ship does.
    #[test]
    fn the_starter_board_renews_and_retires_nothing_while_it_waits_for_the_player_s_ship() {
        let mut app = board_app();
        open_session(&mut app, JobMixType::Trade, poster());
        let player = stand_player(&mut app);
        set_clock(&mut app, 0.0);
        let held = slot_offers(&app, &poster())[0].clone();
        let left = stand(&mut app, &[spawned(&held.id, "wreck", 0)]);
        let mut jobs = app.world_mut().resource_mut::<Jobs>();
        jobs.accept(held.clone());
        jobs.complete(&held.id);

        app.world_mut().despawn(player);
        set_clock(&mut app, 1.0);
        assert_eq!(
            slot_offers(&app, &poster())[0].id,
            held.id,
            "the slot does not renew with no ship to draw for"
        );
        assert_eq!(
            standing(&app, &left),
            1,
            "and its job's bodies stand while it waits"
        );

        stand_player(&mut app);
        set_clock(&mut app, 2.0);
        assert_eq!(
            slot_offers(&app, &poster())[0].id,
            held.id.next_posting(),
            "the slot renews once the ship stands"
        );
        assert_eq!(standing(&app, &left), 0);
    }

    /// A station that becomes the player's keeps its posted board and its
    /// starter marker, and a later pass still renews a done slot there.
    #[test]
    fn an_owned_station_keeps_its_board_and_renews_it() {
        let mut app = board_app();
        open_session(&mut app, JobMixType::Trade, poster());
        stand_player(&mut app);
        set_clock(&mut app, 0.0);
        let station = app
            .world_mut()
            .query_filtered::<Entity, With<StationMarker>>()
            .single(app.world())
            .unwrap();
        let ids = |app: &App| -> Vec<JobId> {
            slot_offers(app, &poster())
                .into_iter()
                .map(|offer| offer.id)
                .collect()
        };
        let posted = ids(&app);

        app.world_mut()
            .entity_mut(station)
            .insert(OwnedStationMarker);
        set_clock(&mut app, 1.0);
        let body = app.world().entity(station);
        assert!(
            body.contains::<JobBoard>(),
            "the owned station keeps its board"
        );
        assert!(
            body.contains::<StarterBoardMarker>(),
            "and its starter marker"
        );
        assert_eq!(ids(&app), posted, "the buy renews no slot");

        let done = slot_offers(&app, &poster())[0].clone();
        let mut jobs = app.world_mut().resource_mut::<Jobs>();
        jobs.accept(done.clone());
        jobs.complete(&done.id);
        set_clock(&mut app, 2.0);
        let renewed = done.id.next_posting();
        assert_eq!(ids(&app)[0], renewed, "a done slot renews there");
        assert!(
            app.world()
                .entity(station)
                .get::<JobBoard>()
                .is_some_and(|board| board.0.iter().any(|offer| offer.id == renewed)),
            "and the root's board carries the renewed offer"
        );
    }

    /// Set the play clock to `now` and run one board pass.
    fn set_clock(app: &mut App, now: f64) {
        app.world_mut().resource_mut::<WorldClock>().play_seconds = now;
        app.update();
    }

    /// A visitor's open job comes off the board at the first renewal its
    /// station's offer window causes, and stands through a paid refresh of
    /// another slot; a held one stands through both.
    #[test]
    fn an_open_visit_job_leaves_at_the_first_expiry_renewal_and_stands_through_a_paid_refresh() {
        use nova_gameplay::prelude::{JobSourceType, StationVisitId, VISIT_EXTRA_OFFER_SECONDS};

        let mut app = board_app();
        let visit_job = |index: u32| Job {
            id: JobId {
                poster: poster(),
                source: JobSourceType::Visit {
                    visit: StationVisitId {
                        ship: hull_id(),
                        ordinal: 0,
                    },
                    index,
                },
            },
            kind: JobType::Procure {
                item: item(),
                count: 1,
            },
            target: poster(),
            leg_m: 0,
            threat: 0,
            reward: JobReward::flat(10),
        };
        let (held, open) = (visit_job(0), visit_job(1));
        let standing = |app: &App, job: &Job| {
            app.world()
                .resource::<JobPostings>()
                .visit_posting(&job.id)
                .is_some()
        };

        set_clock(&mut app, 0.0);
        let board = app
            .world()
            .resource::<JobPostings>()
            .board(&poster())
            .unwrap()
            .to_vec();
        assert_eq!(
            board.len(),
            JOBS_PER_BOARD as usize,
            "the board posts its slots"
        );
        {
            let world = app.world_mut();
            let mut postings = world.resource_mut::<JobPostings>();
            postings.post_visit(held.clone(), 900.0);
            postings.post_visit(open.clone(), 900.0);
            postings.request_paid_refresh(&board[0].offer.id);
            world.resource_mut::<Jobs>().accept(held.clone());
        }
        set_clock(&mut app, 950.0);
        assert_eq!(
            app.world()
                .resource::<JobPostings>()
                .board(&poster())
                .unwrap()[0]
                .posting,
            1,
            "the paid refresh renewed its slot"
        );
        assert!(
            standing(&app, &open),
            "a paid refresh leaves an open visit job"
        );
        assert!(standing(&app, &held));

        set_clock(&mut app, 1_000.0);
        assert_eq!(
            app.world()
                .resource::<JobPostings>()
                .board(&poster())
                .unwrap()[1]
                .posting,
            1,
            "the window renewed the other slots"
        );
        assert!(
            !standing(&app, &open),
            "the first expiry renewal takes the open visit job, inside its own 20 minutes"
        );
        assert!(standing(&app, &held), "a held visit job stands");
        set_clock(&mut app, 900.0 + 2.0 * VISIT_EXTRA_OFFER_SECONDS);
        assert!(
            standing(&app, &held),
            "a held visit job outlives its own deadline"
        );
        app.world()
            .resource::<JobPostings>()
            .validate(900.0 + 2.0 * VISIT_EXTRA_OFFER_SECONDS)
            .unwrap();
    }

    /// A scenario's job stands beside the slots on the station's board
    /// through every renewal, with no window of its own, and comes off when
    /// the player hands it in.
    #[test]
    fn a_scenario_job_stands_on_the_board_through_every_renewal_until_handed_in() {
        let mut app = board_app();
        let job = Job {
            id: JobId::scenario(poster(), "walk"),
            kind: JobType::Procure {
                item: item(),
                count: 1,
            },
            target: poster(),
            leg_m: 0,
            threat: 0,
            reward: JobReward::flat(10),
        };
        let on_board = |app: &mut App| {
            let mut boards = app.world_mut().query::<&JobBoard>();
            let board = boards
                .single(app.world())
                .expect("the station posts a board");
            board.job(&job.id).is_some()
        };
        let slot_postings = |app: &App| -> Vec<u32> {
            let postings = app.world().resource::<JobPostings>();
            let slots = postings.board(&poster()).unwrap();
            slots.iter().map(|slot| slot.posting).collect()
        };

        set_clock(&mut app, 0.0);
        assert!(!on_board(&mut app));
        app.world_mut()
            .resource_mut::<JobPostings>()
            .post_scenario(job.clone(), 10.0);
        set_clock(&mut app, 10.0);
        assert!(on_board(&mut app), "the board carries it beside its slots");

        // Two offer windows pass: every slot renews twice and the job stands.
        for (now, posting) in [(1_000.0, 1), (2_000.0, 2)] {
            set_clock(&mut app, now);
            assert_eq!(slot_postings(&app), vec![posting; JOBS_PER_BOARD as usize]);
            assert!(
                on_board(&mut app),
                "it stands through the renewal at {now} s"
            );
        }

        app.world_mut().resource_mut::<Jobs>().accept(job.clone());
        set_clock(&mut app, 3_000.0);
        assert!(on_board(&mut app), "a held job stands");
        app.world_mut().resource_mut::<Jobs>().complete(&job.id);
        set_clock(&mut app, 3_001.0);
        assert!(!on_board(&mut app), "the hand-in takes it off the board");
        let postings = app.world().resource::<JobPostings>();
        assert!(postings.scenario_postings(&poster()).is_empty());
        postings.validate(3_001.0).unwrap();
    }
}
