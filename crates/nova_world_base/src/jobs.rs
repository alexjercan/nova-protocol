//! What posts a [`JobBoard`] on every living generated station the open
//! world streams, what an accepted job puts in the world, and what marks a
//! held job done.
//!
//! Each slot's offer is drawn once, when the slot posts, from the world
//! seed, the station's id, the slot's posting ([`JobPostings`]), the cluster
//! types of its cell, the authored job catalog, the board's standing offers
//! and the [`JobField`] of wrecks and hostile hulls standing in the station's
//! cell and the 26 cells around it, less every body a held job or another
//! unexpired offer names and every body of the live encounter
//! ([`FieldBodies::field`]). The postings keep the offer as drawn, so a looted
//! wreck, a held job elsewhere, a thaw or a Load never changes a standing
//! offer. The board is put on the station root on the first frame every one
//! of those 27 cells is live and settled, and again whenever a slot renews:
//! an offer the player does not hold that was handed in, or that stood
//! longer than `JOB_OFFERS.offer_seconds` of play, or
//! `JOB_OFFERS.escort_offer_seconds` for an Escort, moves to its next posting, the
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
//! its hull's role while it keeps the name the accept gave it
//! ([`identify_job_bodies`]); its sector record keeps that identity across a
//! thaw and a Load.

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
    CivilizationId, ClockFreeze, DerelictShipMarker, Encounters, Fnv32, GameItems, GameJobDesigns,
    HullIdentity, HullIdentityType, ItemsTransferred, Job, JobAccepted, JobBoard, JobDone,
    JobDropped, JobField, JobHull, JobHullFit, JobId, JobOfferRule, JobPostings, JobSpawns,
    JobType, JobWreck, Jobs, NeutralizedMarker, ObjectiveMarkerTarget, PlayerSpaceshipMarker,
    RailgunSectionMarker, RefurbishedHullMarker, SectionInactiveMarker, SectionMarker, SeedStream,
    ShipInventory, ShipInventoryStock, ShipRoleType, ShipSizeType, SlotPosting,
    SpaceshipRootMarker, StarterBoardMarker, StationMarker, StationPosterCivilization,
    SupplyRefused, TorpedoSectionMarker, TraderMarket, TurretSectionMarker, JOBS_PER_BOARD,
    JOB_OFFERS,
};
use nova_scenario::prelude::{
    base_scenario_object, spaceship_scenario_object, AIControllerConfig, BaseScenarioObjectConfig,
    OpenWorldSession, ShipDesign, ShipDesignSource, ShipLook, SpaceshipConfig, SpaceshipController,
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
            Has<nova_ship::prelude::CargoIntakeSectionMarker>,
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
            has_cargo_intake: false,
            hold_capacity_g: hold.map_or(0, ShipInventory::capacity_g),
            has_clamp: false,
            has_weapon: false,
        };
        for (&ChildOf(root), clamp, intake, turret, bay, railgun) in &self.sections {
            if root != player {
                continue;
            }
            fit.has_clamp |= clamp;
            fit.has_cargo_intake |= intake;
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
/// `JOB_OFFERS.offer_seconds` of play, or `JOB_OFFERS.escort_offer_seconds` for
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
/// session; no other station does. Every slot that renews there posts a job
/// the player's hull can do ([`station_job_offers`]), so that board alone
/// waits for the player's ship to stand before it draws, and renews or
/// retires nothing while it waits. In a
/// bounded world a slot whose drawn job would put a body outside the
/// extent on every draw of its leg posts a procurement instead, and logs a
/// warning ([`leg_fits_extent`]). A
/// slot that does not renew stays as it is, so a
/// board of held jobs posts nothing until one renews.
#[expect(
    clippy::too_many_arguments,
    reason = "one system reading the config, the clock, the session, the jobs, the postings, the stations, the roots, the field and the ledger"
)]
#[expect(
    clippy::type_complexity,
    reason = "the station query reads seven facts off a station root"
)]
pub fn post_station_boards(
    mut commands: Commands,
    config: Res<WorldConfig<NovaLayeredWorld>>,
    catalogs: (
        Res<GameItems>,
        Res<nova_gameplay::prelude::GamePricingConsts>,
    ),
    clock: Res<WorldClock>,
    session: Option<Res<OpenWorldSession>>,
    designs: Res<GameJobDesigns>,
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
            Option<&ShipInventory>,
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
    let (items, pricing) = catalogs;
    let live: BTreeMap<SectorCoord, Entity> = roots
        .iter()
        .map(|(entity, root, _)| (root.0, entity))
        .collect();
    let unsettled: BTreeSet<Entity> = unsettled.iter().map(ChildOf::parent).collect();
    let now = clock.play_seconds;
    let rule = JOB_OFFERS;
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
    // Built lazily on the first renewal that retires replaced slots:
    // steady-state frames and initial draws never scan live bodies.
    let mut worn: Option<BTreeMap<&GeneratedBodyId, Entity>> = None;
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
    for (entity, id, parent, derelict, posted, market, stock, poster, at) in ordered {
        if derelict {
            continue;
        }
        let Ok((_, root, clusters)) = roots.get(parent.parent()) else {
            continue;
        };
        let mut around = [Entity::PLACEHOLDER; 27];
        let mut settled_cube = true;
        for (slot, coord) in around.iter_mut().zip(cube_around(root.0)) {
            let Some(&sector_root) = live.get(&coord) else {
                settled_cube = false;
                break;
            };
            if unsettled.contains(&sector_root) {
                settled_cube = false;
                break;
            }
            *slot = sector_root;
        }
        if !settled_cube {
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
        if !draws && board_matches(posted, &postings, id) {
            continue;
        }
        let mut renewing: Vec<JobId> = Vec::new();
        let mut standing: Vec<Job> = Vec::new();
        let mut replaced = Vec::new();
        if draws {
            match board {
                None => {
                    renewing
                        .extend((0..JOBS_PER_BOARD).map(|slot| JobId::slot(id.clone(), slot, 0)));
                }
                Some(slots) => {
                    for (slot, posting) in slots.iter().enumerate() {
                        let job_id = &posting.offer.id;
                        if !slot_renews(&jobs, posting, rule, now) {
                            standing.push(posting.offer.clone());
                            continue;
                        }
                        let why = if jobs.is_completed(job_id) {
                            "handed in"
                        } else if posting.paid_refresh_requested {
                            "paid refresh"
                        } else if jobs.is_dropped(job_id) {
                            "dropped"
                        } else {
                            "expired"
                        };
                        retired.extend(job_id.possible_bodies());
                        replaced.push((slot, job_id.clone(), why));
                        let next = job_id.next_posting();
                        renewing.push(next);
                    }
                }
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
            market,
            stock,
            origin: poster
                .map(|poster| poster.0)
                .or_else(|| market.map(|market| market.civilization)),
            starter,
            renewing,
            standing,
            replaced,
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
            market,
            stock,
            origin,
            starter,
            renewing,
            standing,
            replaced,
        } = pass;
        if !renewing.is_empty() {
            let fitted = starter.then(|| hull.fit());
            let mut excluded = postings.named_bodies(rule, now, &jobs);
            excluded.extend(retired.iter().cloned());
            let field = field_bodies.field(entity, &around, &excluded);
            let civilization = poster_civilization(id, origin, "post_station_boards");
            let wreck_hold = |job: &JobId| {
                let (_, _, stock) = job_wreck(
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
            // it.
            let leg_fits = |job: &Job| {
                leg_fits_extent(
                    config.seed,
                    at,
                    config.sector_edge,
                    config.generator.extent(),
                    job,
                )
            };
            let raider_sections = |job: &JobId| {
                let seed = job_body_seed(config.seed, job, b"job_raider_0");
                let (design, _, _) = job_hull(
                    config.generator.parts(),
                    &items,
                    &civilization,
                    seed,
                    ShipRoleType::Scavenger,
                    escort_raider_size(civilization.advancement),
                    SectorShipConditionType::Intact,
                    ShipSpareDriveType::Without,
                )
                .unwrap_or_else(|fault| panic!("job '{job}': {fault}"));
                u32::try_from(design.sections.len()).expect("section count fits u32")
            };
            // A refurbished owned station trades nothing and still posts a
            // board: it quotes the reference price of a trader without a
            // market.
            let item_ask_cr = |item: &nova_gameplay::prelude::ItemDesign| {
                let quote = match market {
                    Some(market) => {
                        let quantity = stock.map_or(0, |hold| hold.count(&item.id));
                        nova_gameplay::prelude::price(&pricing, item, &market.target, quantity)
                    }
                    None => nova_gameplay::prelude::PriceQuote::reference(&pricing, item),
                };
                quote.price.ask_cr
            };
            let offers = station_job_offers(
                config.seed,
                &renewing,
                &clusters.0,
                civilization.advancement,
                &items,
                &designs,
                &field,
                &JobSpawns {
                    raider_sections: &raider_sections,
                    item_ask_cr: &item_ask_cr,
                    wreck_name: derelict_name(&civilization),
                    wreck_hold: &wreck_hold,
                    raider_name: raider_name(&civilization),
                    leg_fits: &leg_fits,
                },
                &standing,
                fitted,
                hull.fit(),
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
            if !offers.is_empty() {
                if !replaced.is_empty() {
                    let worn = worn.get_or_insert_with(|| {
                        bodies
                            .iter()
                            .map(|(body, body_id)| (body_id, body))
                            .collect()
                    });
                    for (slot, job_id, why) in replaced {
                        let gone = job_id.possible_bodies();
                        let taken_out = retire_job_bodies(&mut commands, worn, &mut frozen, &gone);
                        info!("nova_world_base: station '{id}' renews slot {slot} ({why}): '{job_id}', {taken_out} bodies retired");
                    }
                }
                postings.post(offers, now);
            }
        }
        // The board on the root changes only when a slot renewed or a
        // scenario posting came or went: an unchanged insert would wake
        // every reader of the board each frame.
        if board_matches(posted, &postings, id) {
            continue;
        }
        let board: Vec<Job> = postings
            .board(id)
            .unwrap_or_default()
            .iter()
            .map(|slot| slot.offer.clone())
            .chain(
                postings
                    .scenario_postings(id)
                    .iter()
                    .map(|posting| posting.offer.clone()),
            )
            .collect();
        let mut station = commands.entity(entity);
        station.insert(JobBoard(board));
        if starter {
            station.insert(StarterBoardMarker);
        } else {
            station.remove::<StarterBoardMarker>();
        }
    }
}

/// Whether the [`JobBoard`] already on `station` matches the offers in
/// `postings`, without cloning the offers.
fn board_matches(posted: Option<&JobBoard>, postings: &JobPostings, id: &GeneratedBodyId) -> bool {
    let Some(posted) = posted else {
        return false;
    };
    let slots = postings.board(id).unwrap_or_default();
    let scenario = postings.scenario_postings(id);
    posted.0.len() == slots.len() + scenario.len()
        && posted.0.iter().eq(slots
            .iter()
            .map(|slot| &slot.offer)
            .chain(scenario.iter().map(|posting| &posting.offer)))
}

/// One station's part of a board pass, between the renewals and the draws:
/// the slots that renew, the offers that stand and what the draw reads off
/// the station.
struct BoardPass<'a> {
    entity: Entity,
    id: &'a GeneratedBodyId,
    at: Meters3,
    around: [Entity; 27],
    clusters: &'a SectorClusterTypes,
    posted: Option<&'a JobBoard>,
    market: Option<&'a TraderMarket>,
    stock: Option<&'a ShipInventory>,
    origin: Option<CivilizationId>,
    starter: bool,
    renewing: Vec<JobId>,
    standing: Vec<Job>,
    replaced: Vec<(usize, JobId, &'static str)>,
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
fn cube_around(centre: SectorCoord) -> [SectorCoord; 27] {
    let mut cube = [centre; 27];
    let mut index = 0;
    for x in -1..=1 {
        for y in -1..=1 {
            for z in -1..=1 {
                cube[index] = centre.offset(x, y, z);
                index += 1;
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
    sections:
        Query<'w, 's, &'static ChildOf, (With<SectionMarker>, Without<SectionInactiveMarker>)>,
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
                sections: self
                    .sections
                    .iter()
                    .filter(|section| section.parent() == entity)
                    .count() as u32,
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
    let key = |aspect: &[u8]| job_body_seed(config.seed, &job.id, aspect);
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
        let (design, look, stock) = hull(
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
            look,
            stock,
            0,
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
            let (design, look, stock) = hull(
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
                        section_damage: default(),
                        design: ShipDesignSource::Inline(design),
                        look,
                        controller: SpaceshipController::AI(AIControllerConfig {
                            non_combatant: true,
                            ..AIControllerConfig::default()
                        }),
                        initial_spin_degrees: Vec3::ZERO,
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
            let (design, look, stock) = hull(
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
                look,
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
        JobType::Salvage { wreck, .. } => {
            let (design, look, stock) =
                job_wreck(parts, &items, &civilization, config.seed, &job.id);
            commands.spawn(caller_bundle(
                wreck,
                derelict_name(&civilization),
                mark,
                facing,
                design,
                look,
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
        JobType::Bounty { hull, .. } => {
            commands.spawn(raider(hull, 0, mark));
            info!(
                "nova_world_base: '{}' puts the raider '{hull}' in wait {} m out",
                job.id,
                leg.get()
            );
        }
        JobType::Delivery { .. } => {
            unreachable!("a procurement puts no body in the world")
        }
    }
}

fn job_body_seed(seed: u32, job: &JobId, aspect: &[u8]) -> u32 {
    Fnv32::new()
        .write(&seed.to_le_bytes())
        .write(aspect)
        .write(job.to_string().as_bytes())
        .finish()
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
) -> (ShipDesign, ShipLook, ShipInventoryStock) {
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
) -> Result<(ShipDesign, ShipLook, ShipInventoryStock), String> {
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
    Ok((layout.design, layout.look, stock))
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
) -> Result<(ShipDesign, ShipLook, ShipInventoryStock), String> {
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
    Ok((layout.design, layout.look, stock))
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
    reason = "one spawn: the id, the name, the pose, the hull, its look, its hold, its balance and its root"
)]
pub(crate) fn caller_bundle(
    id: &GeneratedBodyId,
    name: String,
    position: Meters3,
    rotation: Quat,
    design: ShipDesign,
    look: ShipLook,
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
            section_damage: default(),
            design: ShipDesignSource::Inline(design),
            look,
            controller: SpaceshipController::None,
            initial_spin_degrees: Vec3::ZERO,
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
/// tethered by [`RAIDER_LEASH`] to where it waits. It holds `stock` and
/// `credits`, which the player can take once it is neutralized.
pub(crate) fn raider_bundle(
    id: &GeneratedBodyId,
    civilization: &Civilization,
    position: Meters3,
    rotation: Quat,
    design: ShipDesign,
    look: ShipLook,
    stock: ShipInventoryStock,
    credits: u32,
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
            section_damage: default(),
            design: ShipDesignSource::Inline(design),
            look,
            controller: SpaceshipController::AI(AIControllerConfig {
                leash: Some(RAIDER_LEASH),
                engage_range: Some(RAIDER_ENGAGE_RANGE),
                ..AIControllerConfig::default()
            }),
            initial_spin_degrees: Vec3::ZERO,
            initial_velocity: MetersPerSecond3::ZERO,
            allegiance: Some(Allegiance::Enemy),
            capabilities: ShipCapabilities::default(),
            inventory: stock,
            lootable: false,
            credits,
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
        JobType::Escort { .. } | JobType::Bounty { .. } => {
            (ShipRoleType::Scavenger, raider_name(civilization))
        }
        JobType::Distress { .. } | JobType::Supply { .. } => {
            (ShipRoleType::Civilian, caller_name(civilization))
        }
        JobType::Salvage { .. } => (ShipRoleType::Civilian, derelict_name(civilization)),
        JobType::Delivery { .. } => unreachable!("a delivery puts no body in the world"),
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
/// world ([`retire_job_bodies`]). A body's sector record keeps the identity
/// it froze with, so a thawed or loaded body already carries it. A body the
/// player renamed reads its own name. A body whose poster is frozen waits
/// for the poster to thaw: the job's mark stays in the poster's cell. Runs
/// again when the postings change or a generated body spawns or thaws.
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
        JobType::Delivery { .. }
        | JobType::Salvage { .. }
        | JobType::Escort { .. }
        | JobType::Distress { .. }
        | JobType::Bounty { .. } => stock,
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
                JobType::Salvage { wreck, .. } => Some((wreck, "wreck")),
                JobType::Distress { caller } | JobType::Supply { caller, .. } => {
                    Some((caller, "caller"))
                }
                JobType::Delivery { .. } | JobType::Bounty { .. } => None,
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
            matches!(&job.kind, JobType::Salvage { wreck, item, .. }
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
            matches!(job.kind, JobType::Delivery { .. } | JobType::Salvage { .. })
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
                && matches!(&job.kind, JobType::Bounty { hull, .. } if hull.to_string() == subject)
        })
        .cloned()
        .collect();
    for job in held {
        let JobType::Bounty { hull, .. } = &job.kind else {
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
                        .try_insert(ObjectiveMarkerTarget { label, next: false });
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
