//! drill_achievements: achievements earned by doing what each of them asks.
//!
//! The drill works down lists of deeds. Before a deed its achievement has to
//! be locked, after it unlocked, told of once, and nothing else may have
//! come with it. Between them stand near misses that must unlock nothing: one
//! credit short, a truce that is not paid, a dock with a hull that somebody
//! else beat. The deeds run through an open world, the list on the menu and a
//! scene started from the Scenarios picker. At last a second app loads the
//! record, as the next start of the game does.
//!
//! Basic Training and the charters of the other five roles are not played:
//! the lessons and the role goals have drills of their own.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::{ecs::system::RunSystemOnce, prelude::*};
use drill::{
    encounter_range::{berth_and_dock, park_off, park_player, the_player},
    kit, mark, Beat, Boot, Drill, DRILL_SEED,
};
use nova_achievements::prelude::*;
use nova_probe::fixtures::prelude::SectionSpec;
use nova_protocol::{
    nova_events::engine::GameEvent,
    nova_interface::{
        deals::prelude::{ShipSwitchCommand, StationBuyCommand, WorkerDealCommand},
        factions::prelude::CeasefireCommand,
        inventory::{HullStripCommand, INVENTORY_TAKE_ALL},
        jobs::prelude::{run_job_operation, GoalHandInCommand, JobOperationType},
        pane::InterfacePaneType,
    },
    prelude::*,
};
use nova_world_base::OPEN_WORLD_SECTOR_EDGE;

const NAME: &str = "drill_achievements";
/// Seconds between two steps of a deed.
const STEP: f32 = 0.25;
/// Seconds a deed may take, and those it is watched for once it is done.
const PATIENCE: f32 = 45.0;
const WATCHED: f32 = 1.0;
/// Enough for any station.
const FAT_PURSE: u32 = 2_000_000_000;
const PURSE: u32 = 500_000;
/// The job the charter of the drill's role asks for, and how many of them.
const ROLE_JOB: &str = "base/ore_delivery";
const ROLE_JOBS: u32 = 3;
const PLATE: &str = "base/HullPlate";
const CORES: &str = "base/UnmarkedCores";
const ORE: &str = "base/StoneOre";
const KIT: &str = "base/RepairKit";
const GUN: &str = "base/pdc_kinetic_turret_section";
/// What a plain hull block is built from, and more.
const LOT: [(&str, u32); 4] = [
    ("base/Frame", 6),
    ("base/Panel", 6),
    ("base/ArmorPlate", 4),
    ("base/Mechanism", 2),
];
/// The cells on both sides of 3,000 km, along one axis.
const NOT_FAR: i32 = 93;
const FAR: i32 = 94;
/// The planet of the scene: a ring at 500 m takes some 25 s.
const WELL: Meters3 = Meters3::new(0.0, 0.0, 12_000.0);
const WELL_MASS: f32 = 8_000.0;
const RING: f32 = 500.0;
/// More than any section holds.
const OVERKILL: f32 = 1.0e6;
/// Kills of [`AchievementType::AceOfTheBelt`].
const ACE: u32 = 25;

/// Where one frame stands inside its deed.
#[derive(Clone, Copy)]
struct Now {
    t: f32,
    /// A step begins on this frame, the `n`th.
    tick: bool,
    n: u32,
}

impl Now {
    /// The `n`th step begins on this frame.
    fn at(self, n: u32) -> bool {
        self.tick && self.n == n
    }

    fn every(self, steps: u32) -> bool {
        self.tick && self.n.is_multiple_of(steps)
    }
}

/// One frame of a deed. True once it is done.
type Work = fn(&mut World, Now) -> bool;

/// A thing to do and what it unlocks. A near miss unlocks nothing.
#[derive(Clone, Copy)]
struct Deed {
    name: &'static str,
    due: &'static [AchievementType],
    work: Work,
}

const fn deed(name: &'static str, due: &'static [AchievementType], work: Work) -> Deed {
    Deed { name, due, work }
}

#[derive(Resource, Default)]
struct Book {
    deeds: Vec<Deed>,
    at: usize,
    begun: bool,
    since: f32,
    ticks: u32,
    done_at: Option<f32>,
    /// What a deed keeps between its steps.
    phase: u32,
    before: u32,
    place: Option<Meters3>,
    job: Option<Job>,
    ship: Option<Entity>,
    station: Option<GeneratedBodyId>,
    /// Every unlock told of, and the lines the HUD was given.
    heard: Vec<AchievementType>,
    notices: Vec<String>,
    /// What the deeds so far should have unlocked.
    earned: Vec<AchievementType>,
    near_misses: u32,
    /// Asked again for what is unlocked already.
    encores: u32,
    /// Ships beaten in the player's name, and sectors entered, by x.
    kills: u32,
    entered: Vec<i64>,
    /// Rows of the menu's list that were read, and the wrong ones.
    rows: usize,
    faults: Vec<String>,
}

use AchievementType as A;

impl Book {
    /// The world has fights of its own, and a station the player flies shoots
    /// in them: a kill confirmed before its deed opens First Blood rightly.
    fn won_early(&self, achievement: AchievementType) -> bool {
        achievement == A::FirstBlood && self.kills > 0
    }
}

fn main() -> AppExit {
    Drill::new(
        NAME,
        Boot::OpenWorld {
            seed: DRILL_SEED,
            role: "base/industrial",
            save: false,
        },
    )
    .setup(|app| {
        // A scripted run awards nothing by itself. The record it writes is in
        // the drill's own profile.
        app.insert_resource(AchievementStoreAccess::ReadWrite);
        app.init_resource::<Book>();
        app.init_resource::<kit::Round>();
        app.init_resource::<kit::DealBook>();
        kit::watch_the_jobs(app);
        kit::keep_the_mine_log(app);
        kit::keep_the_repair_log(app);
        app.add_systems(Last, hear);
        app.add_observer(|_: On<PlayerKillConfirmed>, mut book: ResMut<Book>| book.kills += 1);
        app.add_observer(|event: On<GameEvent>, mut book: ResMut<Book>| {
            if event.name() != "onsectorentered" {
                return;
            }
            let x = event
                .info()
                .data
                .as_ref()
                .and_then(|data| data.get("x"))
                .and_then(|x| x.as_i64());
            book.entered.extend(x);
        });
    })
    .act("an empty record", 15.0, kit::watch_the_nodes)
    .enter(|world| {
        // The world may start with a dock, which counts as one.
        *world.resource_mut::<AchievementProgress>() = AchievementProgress::default();
        *world.resource_mut::<Book>() = Book::default();
    })
    .check("a pilot who does nothing earns nothing", |world| {
        let record = world.resource::<AchievementProgress>();
        let heard = &world.resource::<Book>().heard;
        kit::claim(
            record.unlocked_count() == 0 && heard.is_empty(),
            format!("{:?} unlocked, {heard:?} told of", record.unlocked_ids()),
        )
    })
    .act("money and science", 25.0, work_the_list)
    .enter(|world| {
        begin(
            world,
            vec![
                deed("9,999 cr", &[], |world, now| hold(world, now, 9_999)),
                deed("10,000 cr", &[A::Credits10k], |world, now| {
                    hold(world, now, 10_000)
                }),
                deed("99,999 cr", &[], |world, now| hold(world, now, 99_999)),
                deed("100,000 cr", &[A::Credits100k], |world, now| {
                    hold(world, now, 100_000)
                }),
                deed("nearly broke", &[], |world, now| hold(world, now, 5)),
                deed("composites", &[], |world, now| {
                    learn(world, now, "base/t3_composites")
                }),
                deed("the railgun", &[A::CapitalClass], |world, now| {
                    learn(world, now, "base/railgun")
                }),
                deed("a repeating node", &[A::BleedingEdge], |world, now| {
                    learn(world, now, "base/line_speed_3")
                }),
            ],
        );
    })
    .check("money and science unlock on the mark", judged)
    .check("the most credits held are kept", |world| {
        let best = world.resource::<AchievementProgress>().career.best_credits;
        // Nothing but the cheat moved the purse so far, and the encore only
        // counts up from the last sum.
        let purse = kit::purse(world);
        kit::claim(
            best == 100_000 && purse < 100_000,
            format!("best {best} cr, {purse} cr in the purse"),
        )
    })
    .act("ore, a dock and a repair", 55.0, work_the_list)
    .enter(|world| {
        begin(
            world,
            vec![
                deed("a canister, nothing mined", &[], scoop),
                deed("ore cut", &[], mine),
                deed("a canister after the ore", &[A::RockBreaker], scoop),
                deed("a dock", &[A::FirstDock], |world, now| {
                    now.tick && kit::tour(world).is_some()
                }),
                deed("a repair kit at the dock", &[], use_a_kit),
                deed(
                    "a repair kit in open space",
                    &[A::FieldMechanic],
                    |world, now| {
                        if now.at(0) {
                            kit::undock(world);
                        }
                        now.n >= 4 && use_a_kit(world, now)
                    },
                ),
            ],
        );
    })
    .check("ore, a dock and a repair unlock once each", judged)
    .act("ten contracts", 65.0, work_the_list)
    .enter(|world| {
        begin(
            world,
            vec![
                deed("the first job", &[A::FirstContract], |world, now| {
                    deliver(world, now, 1)
                }),
                deed("four jobs", &[], |world, now| deliver(world, now, 4)),
                deed("the fifth job", &[A::Contractor5], |world, now| {
                    deliver(world, now, 5)
                }),
                deed("nine jobs", &[], |world, now| deliver(world, now, 9)),
                deed("the tenth job", &[A::Contractor10], |world, now| {
                    deliver(world, now, 10)
                }),
                deed("a distress call", &[A::GoodSamaritan], |world, now| {
                    work_a_job(world, now, None, "Distress");
                    paid_of(world, "Distress") >= 1
                }),
            ],
        );
    })
    .check("the contracts unlock at one, five and ten", judged)
    .check("the career counts every hand-in", |world| {
        let counted = world
            .resource::<AchievementProgress>()
            .career
            .contracts_handed_in;
        let book = world.resource::<kit::JobBook>();
        let paid: u32 = book.paid.values().sum();
        kit::claim(
            paid >= 11 && counted == paid,
            format!("{counted} counted, {paid} paid: {:?}", book.paid),
        )
    })
    .act("dealings", 50.0, work_the_list)
    .enter(|world| {
        begin(
            world,
            vec![
                deed("a section added", &[A::CustomRig], add_a_section),
                deed("an honest sale", &[], |world, now| {
                    now.every(4) && sell(world, PLATE, false)
                }),
                deed("contraband sold", &[A::FreeportRegular], |world, now| {
                    now.every(2) && sell(world, CORES, true)
                }),
                deed("an escort hired", &[A::Wingman], hire),
                deed("a truce without the money", &[], |world, now| {
                    ask_for_a_truce(world, now, 1);
                    now.n >= 6
                }),
                deed("a truce paid", &[A::DiplomaticImmunity], |world, now| {
                    ask_for_a_truce(world, now, PURSE);
                    now.n >= 6
                }),
            ],
        );
    })
    .check("the dealings unlock once each", judged)
    .act("a landlord far from home", 70.0, work_the_list)
    .enter(|world| {
        begin(
            world,
            vec![
                deed("a station bought", &[A::LandlordOfTheVoid], buy_a_station),
                // The role's jobs are done and the station is the last step
                // of its charter, but each step counts once it is handed in.
                deed(
                    "a charter handed in",
                    &[A::CharterComplete],
                    |world, now| {
                        if now.every(4) {
                            world.write_message(GoalHandInCommand { step: 0 });
                        }
                        if now.tick && now.n % 4 == 2 {
                            world.write_message(GoalHandInCommand { step: 1 });
                        }
                        has(world, A::CharterComplete)
                    },
                ),
                deed("a slot and a worker", &[A::Industrialist], run_a_slot),
                deed("the helm of a station", &[A::FlyingBrick], |world, now| {
                    let station = world.resource::<Book>().station.clone();
                    let target =
                        station.and_then(|id| drill::encounter_range::body_wearing(world, &id));
                    switch_to(world, now, target)
                }),
                deed("back to the ship", &[], |world, now| {
                    let target = world.resource::<Book>().ship;
                    switch_to(world, now, target)
                }),
                deed("an SOS answered", &[A::Mayday], call_for_help),
                deed("just short of 3,000 km", &[], |world, now| {
                    jump(world, now, NOT_FAR)
                }),
                deed("3,000 km out", &[A::DeepSpacePioneer], |world, now| {
                    jump(world, now, FAR)
                }),
            ],
        );
    })
    .check("a station, a rescue and the deep unlock", judged)
    .act("the list on the menu", 25.0, |world, beat| {
        if beat.every(STEP) {
            read_the_list(world);
        }
    })
    .enter(|world| {
        begin(world, Vec::new());
        let scene = scene(world);
        world
            .resource_mut::<GameScenarios>()
            .insert(NAME.to_string(), scene);
    })
    .check("the menu lists the record as it stands", |world| {
        let book = world.resource::<Book>();
        let read = format!("{} rows read, faults {:?}", book.rows, book.faults);
        kit::claim(book.rows == A::ALL.len() && book.faults.is_empty(), read)
    })
    .act("a scene off the picker", 100.0, work_the_list)
    .enter(|world| {
        begin(
            world,
            vec![
                deed("a scenario played", &[A::CustomScenario], play_the_scene),
                deed("a ship nobody beat", &[], |world, now| {
                    if now.at(0) {
                        spawn_a_mark(world, "idle", Meters3::new(0.0, 900.0, 0.0));
                    }
                    if now.at(2) {
                        spend_the_computer(world, "idle", None);
                    }
                    now.n >= 6
                }),
                deed("a dock with a derelict", &[], |world, now| {
                    if now.at(0) {
                        spawn_a_wreck(world, "derelict", true);
                    }
                    dock_with(world, now, "derelict")
                }),
                deed("cargo off a derelict", &[], take_everything),
                deed(
                    "a hull stripped whole",
                    &[A::DownToTheBolts],
                    |world, now| {
                        if now.at(0) {
                            kit::show(world, PauseStates::Unpaused);
                            kit::load_the_hold(world, &[]);
                            kit::warp(world, 8.0);
                        }
                        if now.at(2) {
                            world.write_message(HullStripCommand);
                        }
                        has(world, A::DownToTheBolts)
                    },
                ),
                deed("a lap of an orbit", &[A::StableOrbit], fly_a_lap),
                deed("a ship shot down", &[A::FirstBlood], shoot_one_down),
                deed(
                    "a slug through a computer",
                    &[A::Railgunner],
                    shoot_the_lance,
                ),
                deed("a ship neutralized", &[], |world, now| {
                    if now.at(0) {
                        spawn_a_wreck(world, "prey", false);
                    }
                    if now.at(2) {
                        spend_the_computer(world, "prey", the_player(world));
                    }
                    now.n >= 4
                }),
                deed("a dock with the prey", &[A::DeadStickDock], |world, now| {
                    dock_with(world, now, "prey")
                }),
                deed("cargo off the prey", &[A::StandAndDeliver], take_everything),
                deed("24 ships", &[], |world, now| {
                    beat_ships(world, now, ACE - 1)
                }),
                deed("the 25th ship", &[A::AceOfTheBelt], |world, now| {
                    beat_ships(world, now, ACE)
                }),
            ],
        );
    })
    .check("the fight unlocks once each", judged)
    .check("the career counts every ship", |world| {
        let counted = world
            .resource::<AchievementProgress>()
            .career
            .ships_defeated;
        let kills = world.resource::<Book>().kills;
        kit::claim(
            kills >= ACE && counted == kills,
            format!("{counted} counted, {kills} confirmed"),
        )
    })
    .check("each unlock was told of once", |world| {
        let book = world.resource::<Book>();
        let mut told = book.heard.clone();
        told.sort();
        let mut earned = book.earned.clone();
        earned.sort();
        let mut posted = book.notices.clone();
        posted.sort();
        let mut due: Vec<String> = earned.iter().map(|one| line_of(*one)).collect();
        due.sort();
        let read = format!(
            "{} deeds paid, {} told of, {} lines on the HUD, {} near misses, {} encores",
            earned.len(),
            told.len(),
            posted.len(),
            book.near_misses,
            book.encores
        );
        kit::claim(
            earned.len() == 29 && told == earned && posted == due && book.encores >= 20,
            read,
        )
    })
    .act("back on the menu", 15.0, |world, beat| {
        if beat.every(0.5) {
            kit::leave_for_the_menu(world);
        }
    })
    .check("the next start has the same record", restart)
    .check("the main menu is back", kit::the_menu_is_back)
    .run()
}

// ---- The list of deeds ----

fn line_of(achievement: AchievementType) -> String {
    format!(
        "ACHIEVEMENT UNLOCKED: {}",
        achievement.title().to_uppercase()
    )
}

fn hear(
    mut unlocked: MessageReader<AchievementUnlocked>,
    mut notices: MessageReader<HudNotice>,
    mut book: ResMut<Book>,
) {
    for AchievementUnlocked(achievement) in unlocked.read() {
        let expected = book.begun
            && book
                .deeds
                .get(book.at)
                .is_some_and(|deed| deed.due.contains(achievement));
        if !expected && !book.won_early(*achievement) {
            let during = book.deeds.get(book.at).map(|deed| deed.name);
            book.faults
                .push(format!("{} came during {during:?}", achievement.id()));
        }
        book.heard.push(*achievement);
    }
    for notice in notices.read() {
        if let HudNoticeLineType::Text { text, .. } = &notice.line {
            if text.starts_with("ACHIEVEMENT UNLOCKED") {
                book.notices.push(text.clone());
            }
        }
    }
}

fn begin(world: &mut World, deeds: Vec<Deed>) {
    let mut book = world.resource_mut::<Book>();
    book.deeds = deeds;
    book.at = 0;
    book.begun = false;
    book.phase = 0;
    book.faults.clear();
}

fn has(world: &World, achievement: AchievementType) -> bool {
    world
        .resource::<AchievementProgress>()
        .is_unlocked(achievement)
}

fn fault(world: &mut World, what: String) {
    mark(world, what.clone());
    world.resource_mut::<Book>().faults.push(what);
}

/// One frame of the list: begin a deed, work on it, watch it, judge it.
fn work_the_list(world: &mut World, beat: Beat) {
    let (at, begun) = {
        let book = world.resource::<Book>();
        (book.at, book.begun)
    };
    let Some(deed) = world.resource::<Book>().deeds.get(at).copied() else {
        encore(world, beat);
        return;
    };
    if !begun {
        for early in deed.due {
            if has(world, *early) && !world.resource::<Book>().won_early(*early) {
                fault(
                    world,
                    format!("{} was open before {}", early.id(), deed.name),
                );
            }
        }
        let mut book = world.resource_mut::<Book>();
        book.begun = true;
        book.since = 0.0;
        book.ticks = 0;
        book.done_at = None;
        book.phase = 0;
    }
    let (now, done_at) = {
        let mut book = world.resource_mut::<Book>();
        book.since += beat.dt;
        let ticks = (book.since / STEP) as u32 + 1;
        let tick = ticks > book.ticks;
        book.ticks = ticks;
        let now = Now {
            t: book.since,
            tick,
            n: ticks - 1,
        };
        (now, book.done_at)
    };
    match done_at {
        None if (deed.work)(world, now) => {
            world.resource_mut::<Book>().done_at = Some(now.t);
            rest(world);
        }
        None if now.t > PATIENCE => {
            fault(world, format!("'{}' came to nothing", deed.name));
            rest(world);
            next_deed(world);
        }
        Some(done_at) if now.t - done_at >= WATCHED => {
            judge(world, deed);
            next_deed(world);
        }
        _ => {}
    }
}

fn next_deed(world: &mut World) {
    let mut book = world.resource_mut::<Book>();
    book.at += 1;
    book.begun = false;
}

/// The record holds what the deeds up to this one ask for, and no more.
fn judge(world: &mut World, deed: Deed) {
    {
        let mut book = world.resource_mut::<Book>();
        book.earned.extend(deed.due);
        book.near_misses += u32::from(deed.due.is_empty());
    }
    let open = world.resource::<AchievementProgress>().unlocked_ids();
    let book = world.resource::<Book>();
    let mut due: std::collections::BTreeSet<String> =
        book.earned.iter().map(|one| one.id().to_string()).collect();
    if book.won_early(A::FirstBlood) {
        due.insert(A::FirstBlood.id().to_string());
    }
    if open != due {
        let missing: Vec<&String> = due.difference(&open).collect();
        let extra: Vec<&String> = open.difference(&due).collect();
        let what = format!("'{}': missing {missing:?}, too many {extra:?}", deed.name);
        fault(world, what);
        return;
    }
    mark(world, format!("'{}': {} open", deed.name, open.len()));
}

/// Real time, no pane, no trigger held.
fn rest(world: &mut World) {
    kit::warp(world, 1.0);
    kit::show(world, PauseStates::Unpaused);
    if kit::playing(world) && the_player(world).is_some() {
        kit::hold_fire(world);
        kit::rest_the_radar(world);
        kit::drive(world, "autopilot_orbit", false);
    }
}

/// The list is done: ask again for what is open. It must not be told twice.
fn encore(world: &mut World, beat: Beat) {
    if !beat.every(1.0) || !kit::playing(world) || the_player(world).is_none() {
        return;
    }
    let done = if has(world, A::AceOfTheBelt) {
        // The one from a second ago; a new one stands a frame later.
        spend_the_computer(world, "encore", the_player(world));
        spawn_a_mark(world, "encore", Meters3::new(0.0, 900.0, 0.0));
        true
    } else {
        kit::sh(world, "credits @player add 1")
    };
    world.resource_mut::<Book>().encores += u32::from(done);
}

fn judged(world: &mut World) -> Result<String, String> {
    let book = world.resource::<Book>();
    let done = book.at == book.deeds.len();
    let open = world.resource::<AchievementProgress>().unlocked_count();
    kit::claim(
        done && !book.deeds.is_empty() && book.faults.is_empty(),
        format!(
            "{} of {} deeds, {open} open in all, faults {:?}",
            book.at,
            book.deeds.len(),
            book.faults
        ),
    )
}

// ---- Money and science ----

fn hold(world: &mut World, now: Now, credits: u32) -> bool {
    if now.at(0) {
        kit::sh(world, "cheats enable");
        kit::sh(world, &format!("credits @player set {credits}"));
    }
    kit::purse(world) == credits
}

fn learn(world: &mut World, now: Now, node: &str) -> bool {
    if now.at(0) {
        kit::sh(world, "cheats enable");
        kit::sh(world, &format!("research unlock {node}"));
    }
    world
        .resource::<PlayerResearch>()
        .holds(&ResearchNodeDesignId(node.to_string()))
}

// ---- Ore, a dock and a repair ----

/// Out in open space, 1.5 km over the last place, a canister floats into the
/// mouth.
fn scoop(world: &mut World, now: Now) -> bool {
    let Some(player) = the_player(world) else {
        return false;
    };
    if now.at(0) {
        kit::chart_the_stations(world);
        if world.resource::<Book>().place.is_none() {
            kit::go_to_open_space(world);
        }
        kit::load_the_hold(world, &[]);
    }
    if now.at(4) {
        let last = world.resource::<Book>().place;
        let here = match last {
            Some(last) => last + Meters3::new(0.0, 1_500.0, 0.0),
            None => kit::player_at(world).unwrap_or(Meters3::ZERO),
        };
        world.resource_mut::<Book>().place = Some(here);
        kit::set_the_mouth(world, player, here, Vec3::Y);
    }
    let Some(place) = world.resource::<Book>().place.filter(|_| now.n >= 4) else {
        return false;
    };
    // The intake takes what the pilot looks at.
    let above = place + Meters3::new(0.0, 60.0, 0.0);
    nova_protocol::nova_debug::harness::aim_screen_centre_at(world, above.to_engine());
    if now.tick && now.n % 16 == 6 {
        kit::set_the_mouth(world, player, place, Vec3::Y);
        float(world, place + Meters3::new(0.0, 100.0, 0.0));
    }
    let held = kit::held(world, &PLATE.into()) > 0;
    if held {
        // One floated after it would be scooped in the middle of the next deed.
        let left: Vec<Entity> = world
            .query_filtered::<Entity, With<CargoCanister>>()
            .iter(world)
            .collect();
        for canister in left {
            world.despawn(canister);
        }
    }
    held
}

fn float(world: &mut World, at: Meters3) {
    let items = world.resource::<GameItems>().clone();
    let canister = CargoCanister::new(&items, &PLATE.into(), 2);
    let id = world.resource_mut::<CargoCanisterIdAllocator>().mint();
    world.spawn((
        cargo_canister(
            canister,
            Transform::from_translation(at.to_engine()),
            Vec3::ZERO,
            AssetRef::from(MINED_CANISTER_MESH),
        ),
        id,
        ScenarioScopedMarker,
    ));
}

/// The ship's own beam on a rock, swung slowly so that each pulse cuts.
fn mine(world: &mut World, now: Now) -> bool {
    let (Some(player), Some(place)) = (the_player(world), world.resource::<Book>().place) else {
        return false;
    };
    let cut: u32 = {
        let id = world
            .get::<EntityId>(player)
            .map_or_else(String::new, |id| id.0.clone());
        let log = world.resource::<kit::MineLog>();
        let mine = log.cut.iter().filter(|((ship, _), _)| *ship == id);
        mine.map(|(_, corners)| corners).sum()
    };
    let done = cut >= 20;
    if now.at(0) {
        let rock = kit::rock(
            world,
            "vein",
            place + Meters3::new(0.0, 0.0, -225.0),
            Meters(25.0),
            MetersPerSecond3::ZERO,
        );
        kit::spawn(world, &rock);
        world.resource_mut::<Book>().before = cut;
    }
    let turn = Quat::from_rotation_y((now.t * 0.5).sin() * 0.2)
        * Quat::from_rotation_x((now.t * 0.5).cos() * 0.15);
    kit::place(world, player, place, turn, MetersPerSecond3::ZERO);
    kit::pull::<MiningSectionMarker, _>(world, &[player], MiningSectionHeld(!done));
    if done {
        if let Some(rock) = kit::body_named(world, "vein") {
            world.despawn(rock);
        }
        mark(world, format!("{cut} corners cut"));
    }
    done
}

/// Wear the hull down and use a kit on it, until one starts.
fn use_a_kit(world: &mut World, now: Now) -> bool {
    let started = world.resource::<kit::RepairLog>().started;
    if world.resource::<Book>().phase == 0 {
        let mut book = world.resource_mut::<Book>();
        book.phase = 1;
        book.before = started;
    }
    if started > world.resource::<Book>().before {
        return true;
    }
    let Some(ship) = the_player(world) else {
        return false;
    };
    // The kit before this one may still run, which refuses a second.
    if now.every(4) {
        kit::sh(world, "cheats enable");
        if kit::held(world, &KIT.into()) == 0 {
            kit::sh(world, &format!("give @player {KIT} 1"));
        }
        for section in live_ship_sections(world, ship) {
            if let Some(mut health) = world.get_mut::<Health>(section) {
                health.current = health.current.min(health.max * 0.7);
            }
        }
        world.write_message(ConsumableUseRequest {
            ship,
            item: KIT.into(),
        });
    }
    false
}

// ---- Contracts ----

fn paid_of(world: &World, kind: &str) -> u32 {
    let book = world.resource::<kit::JobBook>();
    book.paid.get(kind).copied().unwrap_or(0)
}

/// Deliveries until `goal` are paid. The first ones are the role's own.
fn deliver(world: &mut World, now: Now, goal: u32) -> bool {
    let paid = paid_of(world, "Delivery");
    if paid >= goal {
        return true;
    }
    let design = (paid < ROLE_JOBS).then_some(ROLE_JOB);
    work_a_job(world, now, design, "Delivery");
    false
}

/// One step of a job: find one, do it, hand it in where it was posted.
fn work_a_job(world: &mut World, now: Now, design: Option<&str>, kind: &str) {
    if !now.tick {
        return;
    }
    if kit::purse(world) < 10_000 {
        kit::set_credits(world, 50_000);
    }
    let Some(job) = world.resource::<Book>().job.clone() else {
        let taken = take_a_job(world, now.n, design, kind);
        if taken.is_some() {
            kit::load_the_hold(world, &[]);
        }
        world.resource_mut::<Book>().job = taken;
        return;
    };
    if !world.resource::<Jobs>().holds(&job.id) {
        mark(world, format!("{} was lost", job.id));
        world.resource_mut::<Book>().job = None;
        return;
    }
    if !kit::job_is_ready(world, &job) {
        kit::work_on_the_job(world, &job);
        return;
    }
    if kit::go_to_station(world, &job.posted_by().to_string()) && kit::hand_in_the_job(world, &job)
    {
        world.resource_mut::<Book>().job = None;
    }
}

/// An offer off the docked board. With none that fits, another station now
/// and then, and a new offer for the fee the rest of the time.
fn take_a_job(world: &mut World, n: u32, design: Option<&str>, kind: &str) -> Option<Job> {
    let board = kit::docked_at(world)
        .and_then(|(station, _)| world.get::<JobBoard>(station))
        .map(|board| board.0.clone());
    let Some(board) = board.filter(|_| n % 24 != 23) else {
        kit::tour(world);
        return None;
    };
    for job in &board {
        let fits = job.kind.name() == kind
            && design
                .is_none_or(|design| job.job_id.as_ref().is_some_and(|id| id.as_str() == design));
        if fits
            && !world.resource::<Jobs>().holds(&job.id)
            && run_job_operation(world, JobOperationType::Accept, &job.id).is_ok()
        {
            return Some(job.clone());
        }
    }
    if let Some(job) = kit::pick(&board, n, 3) {
        if !world.resource::<Jobs>().holds(&job.id) {
            let _ = run_job_operation(world, JobOperationType::Refresh, &job.id);
        }
    }
    None
}

// ---- Dealings ----

/// Put a hull block on the first socket of the ship that takes one.
fn add_a_section(world: &mut World, now: Now) -> bool {
    if has(world, A::CustomRig) {
        return true;
    }
    if !now.tick {
        return false;
    }
    if now.at(0) {
        kit::know_everything(world);
    }
    if kit::docked_at(world).is_none() {
        kit::tour(world);
        return false;
    }
    let sockets: Vec<(String, String)> = the_player(world)
        .and_then(|player| world.get::<ShipDesignSections>(player))
        .into_iter()
        .flat_map(|design| &design.0)
        .flat_map(|section| {
            let points = section.config.base.link_points.iter();
            points.map(|point| (section.id.clone(), point.id.clone()))
        })
        .collect();
    if sockets.is_empty() || world.resource::<Book>().phase == 1 {
        return false;
    }
    kit::load_the_hold(world, &LOT);
    for tried in 0..12 {
        let (host, socket) = &sockets[(now.n as usize * 12 + tried) % sockets.len()];
        if let Ok(id) = kit::mount_part(world, host, socket, "base/light_hull_section") {
            mark(world, format!("{id} on {host} {socket}"));
            // One is enough; the unlock comes a frame or two later.
            world.resource_mut::<Book>().phase = 1;
            return false;
        }
    }
    false
}

/// Sell one of `item`. With `lawless`, only where the market takes cores.
fn sell(world: &mut World, item: &str, lawless: bool) -> bool {
    let Some((station, _)) = kit::docked_at(world) else {
        kit::tour(world);
        return false;
    };
    if lawless && world.get::<LawfulStationMarker>(station).is_some() {
        kit::tour(world);
        return false;
    }
    // An empty shelf and a full purse on their side.
    let items = world.resource::<GameItems>().clone();
    if let Some(mut shelf) = world.get_mut::<ShipInventory>(station) {
        let capacity = shelf.capacity_g();
        *shelf = ShipInventory::restore(&items, capacity, []);
    }
    if let Some(mut purse) = world.get_mut::<ShipCredits>(station) {
        purse.0 = purse.0.max(PURSE);
    }
    kit::load_the_hold(world, &[(item, 2)]);
    match kit::deal(world, ItemTradeType::Sell, &item.into(), 1) {
        Some(Ok(done)) => {
            mark(world, format!("{item} sold for {} cr", done.price_cr));
            true
        }
        refused => {
            mark(world, format!("{item}: {refused:?}"));
            kit::tour(world);
            false
        }
    }
}

/// Hire a worker of the docked station, or go on to the next station.
fn hire(world: &mut World, now: Now) -> bool {
    if has(world, A::Wingman) {
        return true;
    }
    if !now.every(2) {
        return false;
    }
    let Some((station, _)) = kit::docked_at(world) else {
        kit::tour(world);
        return false;
    };
    stand_the_workers_by(world, station);
    let offered: Vec<Entity> = world
        .run_system_once(move |workers: StationWorkersOnOffer| workers.of(station))
        .unwrap_or_default();
    let Some(worker) = offered.first().copied() else {
        if now.n % 8 == 6 {
            kit::tour(world);
        }
        return false;
    };
    kit::set_credits(world, FAT_PURSE);
    world.write_message(WorkerDealCommand { worker });
    false
}

/// Only a worker that flies no order, with nothing aboard, is for hire.
fn stand_the_workers_by(world: &mut World, station: Entity) {
    let Some(home) = world.get::<GeneratedBodyId>(station).cloned() else {
        return;
    };
    let items = world.resource::<GameItems>().clone();
    let mut workers = Vec::new();
    let mut roster = world.query::<(
        Entity,
        &mut StationAssignment,
        &mut ShipInventory,
        &mut ShipCredits,
    )>();
    for (worker, mut assignment, mut hold, mut purse) in roster.iter_mut(world) {
        if assignment.station != home {
            continue;
        }
        assignment.run = WorkerRunType::Idle;
        let capacity = hold.capacity_g();
        *hold = ShipInventory::restore(&items, capacity, []);
        purse.0 = 0;
        workers.push(worker);
    }
    for worker in workers {
        cancel_ship_order(world, worker);
    }
}

/// War with the docked station's keeper, then the offer to end it.
fn ask_for_a_truce(world: &mut World, now: Now, purse: u32) {
    if now.at(0) {
        let keeper = kit::nearest_station(world)
            .and_then(|(station, _)| kit::civilization_of(world, station));
        let Some(civilization) = keeper else {
            fault(world, "nobody to make peace with".to_string());
            return;
        };
        kit::undock(world);
        // The station opens fire at once, and it is in reach until the truce.
        if let Some(player) = the_player(world) {
            kit::toughen(world, player, 200.0);
        }
        world.trigger(SetRelationRequest {
            civilization,
            relation: RelationType::Enemy,
        });
        world.flush();
        kit::set_credits(world, purse);
        world.write_message(CeasefireCommand { civilization });
    }
}

// ---- A landlord ----

fn buy_a_station(world: &mut World, now: Now) -> bool {
    if !now.every(2) {
        return false;
    }
    let Some((station, id)) = kit::docked_at(world) else {
        kit::tour(world);
        return false;
    };
    if world.get::<OwnedStationMarker>(station).is_some() {
        let body = world.get::<GeneratedBodyId>(station).cloned();
        let ship = the_player(world);
        let mut book = world.resource_mut::<Book>();
        book.station = body;
        book.ship = ship;
        mark(world, format!("{id} is the player's"));
        return true;
    }
    if let Some(civilization) = kit::civilization_of(world, station) {
        if kit::relation_of(world, civilization) != RelationType::Ally {
            kit::set_relation(world, civilization, RelationType::Ally);
            return false;
        }
    }
    kit::set_credits(world, FAT_PURSE);
    world.write_message(StationBuyCommand);
    false
}

/// Put the station's first slot to work. The worker on its books came with
/// it.
fn run_a_slot(world: &mut World, now: Now) -> bool {
    if let (true, Some(station)) = (now.every(4), world.resource::<Book>().station.clone()) {
        let made = run_station_ledger_command(
            world,
            StationLedgerCommand::Make {
                station,
                slot: 0,
                recipe: Some("base/iron_plate".into()),
            },
        );
        world.flush();
        if let Err(why) = made {
            mark(world, format!("no slot runs: {why}"));
        }
    }
    has(world, A::Industrialist)
}

fn switch_to(world: &mut World, now: Now, target: Option<Entity>) -> bool {
    let Some(target) = target else {
        return false;
    };
    if the_player(world) == Some(target) {
        return true;
    }
    if now.every(4) {
        world.write_message(ShipSwitchCommand { target });
    }
    false
}

/// Lose the drives off a station and pay for a rescue.
fn call_for_help(world: &mut World, now: Now) -> bool {
    if has(world, A::Mayday) {
        return true;
    }
    let (true, Some(player)) = (now.tick, the_player(world)) else {
        return false;
    };
    match world.resource::<Book>().phase {
        0 => {
            if world.get::<DockedShip>(player).is_some() {
                kit::undock(world);
                return false;
            }
            let Some((station, _)) = kit::nearest_station(world) else {
                return false;
            };
            // The deals before this may have left the station hostile, and a
            // hostile station answers no call.
            if let Some(civilization) = kit::civilization_of(world, station) {
                kit::set_relation(world, civilization, RelationType::Neutral);
            }
            park_off(world, station, Meters(3_500.0));
            world.resource_mut::<Book>().phase = 1;
        }
        1 => {
            let drives = kit::parts_of::<ThrusterSectionMarker>(world, player);
            let health = |world: &World| -> Vec<Option<f32>> {
                let left = drives.iter().map(|drive| world.get::<Health>(*drive));
                left.map(|health| health.map(|health| health.current))
                    .collect()
            };
            let before = health(world);
            for drive in &drives {
                kit::kill(world, *drive);
            }
            let after = health(world);
            let facts = stranded_facts(world, player);
            mark(
                world,
                format!("drives off {player:?}: {before:?} to {after:?}, {facts:?}"),
            );
            kit::set_credits(world, PURSE);
            world.resource_mut::<Book>().phase = 2;
        }
        2 => {
            if world.get::<ShipRescueCall>(player).is_some() {
                kit::show(world, PauseStates::Unpaused);
                kit::warp(world, 6.0);
                world.resource_mut::<Book>().phase = 3;
            } else {
                kit::open_pane(world, InterfacePaneType::Hull);
                let pressed = kit::press(world, "HullSosCall");
                if now.every(20) {
                    let quote = rescue_quote(world, player);
                    mark(world, format!("SOS pressed: {pressed}, quote {quote:?}"));
                }
            }
        }
        _ => {}
    }
    false
}

/// Into the cell `x` cells out, off its centre.
fn jump(world: &mut World, now: Now, x: i32) -> bool {
    if now.at(0) {
        kit::undock(world);
    }
    if now.at(4) {
        let centre = SectorCoord::new(x, 0, 0).centre(OPEN_WORLD_SECTOR_EDGE);
        park_player(
            world,
            centre + Meters3::new(0.0, 9_000.0, 0.0),
            Vec3::X,
            MetersPerSecond(100.0),
        );
    }
    world.resource::<Book>().entered.contains(&i64::from(x))
}

// ---- The menu ----

/// What a row says of `achievement`, and what its card says.
fn expected(world: &World, achievement: AchievementType) -> (String, &'static str) {
    let record = world.resource::<AchievementProgress>();
    if record.is_unlocked(achievement) {
        return ("UNLOCKED".to_string(), "UNLOCKED");
    }
    let counted = if achievement == A::AllRolesCharter {
        let roles = world.resource::<GameStartRoles>();
        Some(record.roles_chartered(roles.iter().map(|role| role.id.as_str())))
    } else {
        record.counter_progress(achievement)
    };
    match counted {
        Some((have, need)) if have > 0 => (format!("{have} / {need}"), "IN PROGRESS"),
        _ => ("LOCKED".to_string(), "LOCKED"),
    }
}

/// Every text on and under the node called `name`.
fn texts(world: &mut World, name: &str) -> Vec<String> {
    let mut stack: Vec<Entity> = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .filter(|(_, called)| called.as_str() == name)
        .map(|(entity, _)| entity)
        .collect();
    let mut texts = Vec::new();
    while let Some(entity) = stack.pop() {
        texts.extend(world.get::<Text>(entity).map(|text| text.0.clone()));
        if let Some(children) = world.get::<Children>(entity) {
            stack.extend(children.iter());
        }
    }
    texts
}

/// Go to the list, then press a row on one step and read it on the next.
fn read_the_list(world: &mut World) {
    if !kit::on_the_menu(world) {
        kit::leave_for_the_menu(world);
        return;
    }
    let step = {
        let mut book = world.resource_mut::<Book>();
        book.phase += 1;
        book.phase
    };
    // A second to build the menu, and one for the screen.
    if step == 4 {
        kit::press(world, "Achievements Button");
        return;
    }
    let Some(step) = step.checked_sub(8) else {
        return;
    };
    let row = step as usize / 2;
    let Some(achievement) = A::ALL.get(row).copied() else {
        if row == A::ALL.len() && step % 2 == 0 {
            kit::press(world, "Achievements Back Button");
        }
        return;
    };
    let name = format!("Achievement Row: {}", achievement.id());
    if step % 2 == 0 {
        if !kit::press(world, &name) {
            fault(world, format!("{name} is not on the list"));
        }
        return;
    }
    let (state, word) = expected(world, achievement);
    let title = achievement.title().to_string();
    let line = texts(world, &name);
    let card = (
        texts(world, "Achievement Details Title"),
        texts(world, "Achievement Details State"),
    );
    if !line.contains(&title) || !line.contains(&state) {
        fault(world, format!("{name} reads {line:?}, not {state}"));
    }
    if card.0 != [title] || card.1 != [word] {
        fault(
            world,
            format!("the card of {name} reads {card:?}, not {word}"),
        );
    }
    let open = world.resource::<AchievementProgress>().unlocked_count();
    let head = texts(world, "Achievements Count");
    let due = format!("{open} / {} UNLOCKED", A::ALL.len());
    if !head.iter().any(|head| head.starts_with(&due)) {
        fault(world, format!("the head reads {head:?}, not {due}"));
    }
    world.resource_mut::<Book>().rows += 1;
}

// ---- The scene ----

/// A warship whose left mouse button fires its turrets and not its railgun,
/// and a planet far behind it.
fn scene(world: &World) -> ScenarioConfig {
    let design = "base/line_warship";
    let sections = world.resource::<GameSections>();
    let input_mapping = world
        .resource::<GameShipDesigns>()
        .get_design(&design.into())
        .expect("drill: the warship is in the catalog")
        .design
        .sections
        .iter()
        .filter(|section| {
            let config = section.source.resolve(Some(sections));
            config.is_some_and(|config| matches!(config.kind, SectionKind::Turret(_)))
        })
        .map(|section| (section.id.clone(), vec![MouseButton::Left.into()]))
        .collect();
    let player = kit::ship(
        "player",
        design,
        None,
        SpaceshipController::Player(PlayerControllerConfig {
            input_mapping,
            docked_at: None,
        }),
        Meters3::ZERO,
    );
    let well = kit::planet(
        "well",
        WELL,
        PlanetType::Temperate,
        Meters(300.0),
        61,
        WELL_MASS,
    );
    kit::void_scene(world, NAME, vec![player, well])
}

/// From the menu, through the picker, into the scene.
fn play_the_scene(world: &mut World, now: Now) -> bool {
    if kit::playing(world) {
        return the_player(world).is_some() && now.n >= 12;
    }
    if !now.every(3) {
        return false;
    }
    // Play starts whatever is picked, so the row comes first.
    if world.resource::<Book>().phase == 1 {
        kit::press(world, "Scenario Play Button");
        return false;
    }
    if kit::press(world, &format!("Scenario Row: {NAME}")) {
        world.resource_mut::<Book>().phase = 1;
        return false;
    }
    if !kit::press(world, "Achievements Back Button") {
        kit::press(world, "Scenarios Button");
    }
    false
}

/// A flight computer at the end of two plates.
fn spawn_a_mark(world: &mut World, id: &str, at: Meters3) {
    for old in kit::hulls_named(world, id) {
        world.despawn(old);
    }
    let specs = [
        SectionSpec::new("controller", "base/basic_controller_section", Vec3::ZERO),
        SectionSpec::new("near", "base/reinforced_hull_section", Vec3::X),
        SectionSpec::new("far", "base/reinforced_hull_section", Vec3::X * 2.0),
        // A ship with no gun is not beaten by the loss of its computer.
        SectionSpec::new("gun", GUN, Vec3::NEG_X),
    ];
    let hull = kit::built_ship(
        world,
        id,
        Allegiance::Enemy,
        SpaceshipController::None,
        at,
        &specs,
    );
    kit::spawn(world, &hull);
}

/// A hull behind one port, with ore aboard: a derelict anybody may loot, or a
/// ship with a computer.
fn spawn_a_wreck(world: &mut World, id: &str, lootable: bool) {
    let middle = if lootable {
        "base/reinforced_hull_section"
    } else {
        "base/basic_controller_section"
    };
    let spine = [
        "base/docking_port_section",
        "base/cargo_hull_section",
        middle,
    ];
    let mut specs: Vec<SectionSpec> = spine
        .iter()
        .enumerate()
        .map(|(i, part)| SectionSpec::new(format!("spine_{i}"), *part, Vec3::Z * i as f32))
        .collect();
    if !lootable {
        specs.push(SectionSpec::new("gun", GUN, Vec3::new(1.0, 0.0, 2.0)));
    }
    let mut hull = kit::built_ship(
        world,
        id,
        Allegiance::Neutral,
        SpaceshipController::None,
        Meters3::new(700.0, 0.0, -1_500.0),
        &specs,
    );
    if let ScenarioObjectKind::Spaceship(config) = &mut hull.kind {
        config.lootable = lootable;
        config.inventory = ShipInventoryStock::new([(ORE.into(), 5)]);
    }
    kit::spawn(world, &hull);
}

/// Destroy the flight computer of the hull `id`, in the name of `by`.
fn spend_the_computer(world: &mut World, id: &str, by: Option<Entity>) {
    let Some(hull) = kit::hulls_named(world, id).first().copied() else {
        return;
    };
    for entity in kit::parts_of::<ControllerSectionMarker>(world, hull) {
        world.trigger(HealthApplyDamage {
            entity,
            source: by,
            amount: OVERKILL,
        });
    }
    world.flush();
}

fn dock_with(world: &mut World, now: Now, id: &str) -> bool {
    if kit::docked_at(world).is_some_and(|(_, partner)| partner == id) {
        return true;
    }
    if now.tick && now.n % 12 == 4 {
        if let Some(hull) = kit::hulls_named(world, id).first().copied() {
            berth_and_dock(world, hull);
        }
    }
    false
}

/// `Take all` in the Inventory pane.
fn take_everything(world: &mut World, now: Now) -> bool {
    if now.at(0) {
        kit::load_the_hold(world, &[]);
        kit::open_pane(world, InterfacePaneType::Inventory);
    }
    if now.n >= 2 && now.every(2) && kit::held(world, &ORE.into()) == 0 {
        kit::press(world, INVENTORY_TAKE_ALL);
    }
    kit::held(world, &ORE.into()) == 5
}

fn stand(world: &mut World, at: Meters3, velocity: MetersPerSecond3) {
    if let Some(player) = the_player(world) {
        kit::place(world, player, at, Quat::IDENTITY, velocity);
    }
}

/// Once round the planet on the autopilot, from a ring already flown.
fn fly_a_lap(world: &mut World, now: Now) -> bool {
    if now.at(0) {
        kit::undock(world);
    }
    if now.at(2) {
        let speed = circular_orbit_speed(WELL_MASS, Meters(RING).to_engine());
        stand(
            world,
            WELL + Meters3::new(RING, 0.0, 0.0),
            MetersPerSecond3::from_engine(Vec3::NEG_Z * speed),
        );
    }
    if now.tick && now.n >= 4 {
        kit::drive(world, "autopilot_orbit", now.n == 4);
    }
    if now.at(8) {
        kit::warp(world, 3.0);
    }
    has(world, A::StableOrbit)
}

/// The turrets on a ship ahead. One that outlasts them has its computer spent
/// in the player's name.
fn shoot_one_down(world: &mut World, now: Now) -> bool {
    if now.at(0) {
        if let Some(player) = the_player(world) {
            world.entity_mut(player).remove::<Autopilot>();
        }
        stand(world, Meters3::ZERO, MetersPerSecond3::ZERO);
        kit::sh(world, "cheats enable");
        kit::sh(world, "ammo @player infinite on");
        spawn_a_mark(world, "foe", Meters3::new(0.0, 60.0, -350.0));
        let mut book = world.resource_mut::<Book>();
        book.before = book.kills;
    }
    if now.n < 2 {
        return false;
    }
    let foe = kit::hulls_named(world, "foe").first().copied();
    // The gesture ends and begins anew when it brought no lock.
    kit::reach_for(world, foe, true, now.n % 16 > 1 && now.n < 24);
    kit::shoot(world, foe.is_some() && now.t % 1.0 < 0.8);
    if now.at(56) {
        mark(world, "the guns did not bring the foe down");
        spend_the_computer(world, "foe", the_player(world));
    }
    let book = world.resource::<Book>();
    book.kills > book.before && has(world, A::FirstBlood)
}

/// The spinal lance on a computer dead ahead, as often as it takes. The stance
/// is held for it: a gun on safety fires no slug.
fn shoot_the_lance(world: &mut World, now: Now) -> bool {
    let Some(player) = the_player(world) else {
        return false;
    };
    stand(world, Meters3::ZERO, MetersPerSecond3::ZERO);
    if now.every(24) {
        spawn_a_mark(world, "target", Meters3::new(0.0, 0.0, -500.0));
    }
    kit::shoot(world, false);
    let tap = (4..6).contains(&(now.n % 24));
    kit::pull::<RailgunSectionMarker, _>(world, &[player], RailgunSectionInput(tap));
    let done = has(world, A::Railgunner);
    if done {
        kit::hold_fire(world);
    }
    done
}

/// One ship beaten on every second step until `goal` are.
fn beat_ships(world: &mut World, now: Now, goal: u32) -> bool {
    if world.resource::<Book>().kills >= goal {
        return true;
    }
    if now.at(0) {
        kit::undock(world);
    }
    if now.tick {
        if now.n.is_multiple_of(2) {
            let at = kit::shell_point(now.n % 32, 32, Meters(1_200.0));
            spawn_a_mark(world, "bulk", at);
        } else {
            spend_the_computer(world, "bulk", the_player(world));
        }
    }
    false
}

// ---- The next start ----

/// An app that has the store and nothing else, one frame on.
fn next_start() -> App {
    let mut app = App::new();
    app.insert_resource(AchievementStoreRoot::default());
    app.insert_resource(GameMode::NewGame);
    app.add_plugins(AchievementsPlugin {
        access: AchievementStoreAccess::ReadWrite,
    });
    app.update();
    app
}

/// Write the record as the shipped game does on a change, and start again
/// twice: once to read it, once more after a change of its own.
fn restart(world: &mut World) -> Result<String, String> {
    let live = world.resource::<AchievementProgress>().clone();
    save_achievements(
        world.resource::<AchievementStoreRoot>(),
        &PersistedAchievements::from_progress(&live),
    );
    let mut second = next_start();
    let read = second.world().resource::<AchievementProgress>().clone();
    let last = A::AcademyGraduate;
    let fresh = second
        .world_mut()
        .resource_mut::<AchievementProgress>()
        .unlock(last);
    second.update();
    let third = next_start();
    let kept = third.world().resource::<AchievementProgress>();
    let mut due = live.clone();
    due.unlock(last);
    kit::claim(
        live.unlocked_count() == 29 && read == live && fresh && *kept == due,
        format!(
            "{} open and {:?} live, {} after a start, {} after one more and another start",
            live.unlocked_count(),
            live.career,
            read.unlocked_count(),
            kept.unlocked_count()
        ),
    )
}
