//! drill_objective_ladder: forty objectives in a chain, done and failed.
//!
//! Each rung posts one objective, marks its target and starts its own timer:
//! a rock to break, a ring to reach or a ship to scuttle. A rung that is done
//! or run out raises the next one. The first climb misses every fifth rung and
//! wins at the top. The second misses every rung until the script calls the
//! defeat. Then it is climbed again from the retry button. Every frame the
//! posted list has to be the summit and the rung that stands.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{encounter_range::park_player, kit, mark, Beat, Boot, Drill};
use nova_authoring::scenario_helpers::prelude::*;
use nova_protocol::prelude::*;

const SCENE: &str = "drill_ladder";
/// Rungs of the ladder, and the rungs missed that lose it.
const RUNGS: usize = 40;
const LOST_AT: usize = 10;
/// Every rung with this remainder is left to run out on a mixed climb.
const EVERY: usize = 5;
const MISSED: usize = 4;
/// Seconds a rung stands before it runs out.
const LIMIT: f64 = 5.0;
/// Seconds the drill looks at a rung before it climbs it, and at an ending.
const LOOK: f64 = 1.2;
const LOOK_AT_END: f64 = 4.0;

/// How one climb ended.
#[derive(Clone, Debug)]
struct Climb {
    outcome: ScenarioOutcomeKind,
    done: usize,
    failed: usize,
    /// The rungs the drill saw to, and those it left.
    climbed: usize,
    left: usize,
    /// Objectives that still stood after the end.
    open: usize,
}

#[derive(Resource, Default)]
struct Ladder {
    ended: Vec<Climb>,
    /// The rung that stands, since when, and whether it was seen to.
    rung: Option<usize>,
    since: f64,
    acted: bool,
    climbed: usize,
    left: usize,
    /// Since when an ending stands.
    over: Option<f64>,
    /// Frames the list was read, and what was wrong with it.
    read: u32,
    faults: Vec<String>,
    /// Rungs whose text came up on the screen and whose target got a marker.
    lines: usize,
    marks: usize,
    line_seen: bool,
    mark_seen: bool,
}

fn main() -> AppExit {
    Drill::new("drill_objective_ladder", Boot::scene(ladder))
        .setup(|app| {
            app.init_resource::<Ladder>();
        })
        .act("the first climb", 90.0, climb)
        .check("each rung is done or failed once", the_count_agrees)
        .act("up to the top and down again", 100.0, climb)
        .check("the first climb was won", |world| {
            let first = world.resource::<Ladder>().ended.first().cloned();
            let failed = (0..RUNGS).filter(|rung| rung % EVERY == MISSED).count();
            let ok = first.as_ref().is_some_and(|climb| {
                climb.outcome == ScenarioOutcomeKind::Victory
                    && climb.done == RUNGS - failed
                    && climb.failed == failed
                    && climb.climbed == climb.done
                    && climb.left == climb.failed
                    && climb.open == 0
            });
            kit::claim(ok, format!("{first:?}, {failed} rungs were to be missed"))
        })
        .act("lost, and climbed again", 130.0, climb)
        .check("the lazy climb was lost", |world| {
            let second = world.resource::<Ladder>().ended.get(1).cloned();
            let ok = second.as_ref().is_some_and(|climb| {
                climb.outcome == ScenarioOutcomeKind::Defeat
                    && climb.done == 0
                    && climb.failed == LOST_AT
                    && climb.climbed == 0
            });
            kit::claim(ok, format!("{second:?}"))
        })
        .check("a retry starts at the foot", |world| {
            let (done, failed) = (count_of(world, "done"), count_of(world, "failed"));
            let ladder = world.resource::<Ladder>();
            let (ended, rung) = (ladder.ended.len(), ladder.rung);
            // While an ending stands, the tallies are still those of its climb.
            let seen = match ladder.ended.last().filter(|_| ladder.over.is_some()) {
                Some(last) => last.climbed + last.left,
                None => ladder.climbed + ladder.left,
            };
            let ok = ended >= 2 && done + failed <= seen + 1;
            kit::claim(
                ok,
                format!(
                    "{ended} climbs ended, now on rung {rung:?}: {done} done, {failed} failed of \
                     {} seen to and {} left",
                    ladder.climbed, ladder.left
                ),
            )
        })
        .check("the list was never wrong", |world| {
            let ladder = world.resource::<Ladder>();
            kit::claim(
                ladder.faults.is_empty() && ladder.read > 1_000,
                format!(
                    "read {} times, {} faults, first {:?}",
                    ladder.read,
                    ladder.faults.len(),
                    ladder.faults.first()
                ),
            )
        })
        .check("the screen showed the rungs", |world| {
            let ladder = world.resource::<Ladder>();
            let climbs = &ladder.ended;
            let stood: usize = climbs.iter().map(|climb| climb.done + climb.failed).sum();
            // A line holds longer than a quick rung stands, so the next rung's
            // line can miss its turn. Rings carry no marker: only two rungs of
            // three do.
            let ok = ladder.lines * 2 >= stood && ladder.marks * 2 >= stood && stood >= RUNGS;
            kit::claim(
                ok,
                format!(
                    "{stood} rungs stood in ended climbs, {} lines read, {} markers seen",
                    ladder.lines, ladder.marks
                ),
            )
        })
        .run()
}

/// What a rung asks.
fn text_of(rung: usize) -> String {
    match kind_of(rung) {
        RungType::Rock => format!("Rung {rung}: break the rock"),
        RungType::Ring => format!("Rung {rung}: reach the ring"),
        RungType::Hulk => format!("Rung {rung}: scuttle the hulk"),
    }
}

fn objective(rung: usize) -> String {
    format!("rung_{rung}")
}

fn target(rung: usize) -> String {
    format!("mark_{rung}")
}

fn limit(rung: usize) -> String {
    format!("limit_{rung}")
}

/// Where the target of `rung` is: a spiral, so that no ring covers another.
fn place_of(rung: usize) -> Meters3 {
    let turn = rung as f32 * 0.7;
    let out = 900.0 + 90.0 * rung as f32;
    Meters3::new(out * turn.cos(), 60.0 * rung as f32, out * turn.sin())
}

/// What stands at the end of a rung.
#[derive(Clone, Copy, PartialEq)]
enum RungType {
    Rock,
    Ring,
    Hulk,
}

fn kind_of(rung: usize) -> RungType {
    [RungType::Rock, RungType::Ring, RungType::Hulk][rung % 3]
}

/// Post `rung`, put its target there and start its timer; past the last rung,
/// win.
fn raise(world: &World, rung: usize) -> Vec<EventActionConfig> {
    if rung == RUNGS {
        return vec![
            set_number("rung", rung as f64),
            complete_objective("summit"),
            EventActionConfig::Outcome(OutcomeActionConfig::new(
                ScenarioOutcomeKind::Victory,
                "The ladder is climbed.",
            )),
            again(),
        ];
    }
    let at = place_of(rung);
    let mut actions = vec![
        set_number("rung", rung as f64),
        post_objective(objective(rung), text_of(rung)),
        start_timer(limit(rung), LIMIT),
    ];
    match kind_of(rung) {
        RungType::Rock => actions.push(spawn_object(kit::rock(
            world,
            &target(rung),
            at,
            Meters(20.0),
            MetersPerSecond3::ZERO,
        ))),
        RungType::Ring => actions.push(EventActionConfig::CreateScenarioArea(ScenarioAreaConfig {
            id: target(rung),
            name: target(rung),
            position: at,
            rotation: Quat::IDENTITY,
            radius: Meters(120.0),
        })),
        RungType::Hulk => actions.push(spawn_object(kit::drifter(
            &target(rung),
            "base/interceptor",
            at,
        ))),
    }
    if kind_of(rung) != RungType::Ring {
        actions.push(attach_objective_marker(
            target(rung),
            format!("RUNG {rung}"),
        ));
    }
    actions
}

/// The same scenario once more, when the player says so.
fn again() -> EventActionConfig {
    EventActionConfig::NextScenario(NextScenarioActionConfig {
        scenario_id: SCENE.to_string(),
        linger: true,
        delay: None,
    })
}

fn on(
    name: EventConfig,
    once: Option<&str>,
    filters: Vec<EventFilterConfig>,
    actions: Vec<EventActionConfig>,
) -> ScenarioEventConfig {
    ScenarioEventConfig {
        label: None,
        position: None,
        name,
        once: once.map(Into::into),
        filters,
        actions,
    }
}

fn ladder(world: &World) -> ScenarioConfig {
    let mut scenario = kit::void_scene(
        world,
        SCENE,
        vec![kit::player_ship("me", "base/interceptor", Meters3::ZERO)],
    );
    let mut foot = vec![
        set_number("done", 0.0),
        set_number("failed", 0.0),
        post_objective("summit", "Reach the top of the ladder"),
    ];
    foot.extend(raise(world, 0));
    scenario
        .events
        .push(on(EventConfig::OnStart, None, vec![], foot));
    for rung in 0..RUNGS {
        let here = || number_equals("rung", rung as f64);
        let (event, seen) = match kind_of(rung) {
            RungType::Ring => (EventConfig::OnEnter, entity_pair(target(rung), "me")),
            _ => (EventConfig::OnDestroyed, entity(target(rung))),
        };
        // Two handlers of one event run one after the other, so the filter on
        // the rung alone would let one event climb the whole ladder. The
        // target and the timer have the rung in their names for that.
        let mut done = vec![
            increment_variable("done"),
            EventActionConfig::TimerCancel(TimerCancelActionConfig { key: limit(rung) }),
            complete_objective(objective(rung)),
        ];
        done.extend(raise(world, rung + 1));
        scenario
            .events
            .push(on(event, None, vec![seen, here()], done));

        let mut failed = vec![
            increment_variable("failed"),
            complete_objective(objective(rung)),
        ];
        if kind_of(rung) != RungType::Ring {
            failed.push(despawn_object(target(rung)));
        }
        failed.extend(raise(world, rung + 1));
        scenario.events.push(on(
            EventConfig::OnTimerEnd,
            None,
            vec![
                timer(limit(rung)),
                here(),
                // The last miss belongs to the defeat below.
                number_less_than("failed", (LOST_AT - 1) as f64),
            ],
            failed,
        ));
        scenario.events.push(on(
            EventConfig::OnTimerEnd,
            Some(&format!("lost_{rung}")),
            vec![
                timer(limit(rung)),
                here(),
                number_equals("failed", (LOST_AT - 1) as f64),
            ],
            vec![
                increment_variable("failed"),
                // No rung has this number, so nothing climbs on.
                set_number("rung", -1.0),
                complete_objective(objective(rung)),
                complete_objective("summit"),
                EventActionConfig::Outcome(OutcomeActionConfig::new(
                    ScenarioOutcomeKind::Defeat,
                    "Ten rungs missed.",
                )),
                again(),
            ],
        ));
    }
    scenario
}

fn number(world: &World, key: &str) -> Option<f64> {
    match world.resource::<NovaEventWorld>().get_variable(key) {
        Some(VariableLiteral::Number(value)) => Some(*value),
        _ => None,
    }
}

fn count_of(world: &World, key: &str) -> usize {
    number(world, key).map_or(0, |value| value.max(0.0) as usize)
}

/// Whether the climb under way leaves `rung` to run out.
fn leaves(climb: usize, rung: usize) -> bool {
    climb == 1 || rung % EVERY == MISSED
}

/// One frame on the ladder: watch the list, see to the rung, and take the
/// button of an ending.
fn climb(world: &mut World, beat: Beat) {
    let now = world.resource::<Time<Real>>().elapsed_secs_f64();
    if beat.every(10.0) {
        let (done, failed) = (count_of(world, "done"), count_of(world, "failed"));
        let ladder = world.resource::<Ladder>();
        let line = format!(
            "climb {}: rung {:?}, {done} done, {failed} failed, {} faults",
            ladder.ended.len(),
            ladder.rung,
            ladder.faults.len()
        );
        mark(world, line);
    }
    if let Some(outcome) = world.resource::<CurrentOutcome>().0.clone() {
        end_the_climb(world, outcome.outcome, now);
        return;
    }
    world.resource_mut::<Ladder>().over = None;
    let Some(rung) = number(world, "rung").filter(|rung| (0.0..RUNGS as f64).contains(rung)) else {
        return;
    };
    let rung = rung as usize;
    if world.resource::<Ladder>().rung != Some(rung) {
        let mut ladder = world.resource_mut::<Ladder>();
        ladder.rung = Some(rung);
        ladder.since = now;
        ladder.acted = false;
        ladder.line_seen = false;
        ladder.mark_seen = false;
        return;
    }
    watch_the_list(world, rung);
    let (acted, since, climb) = {
        let ladder = world.resource::<Ladder>();
        (ladder.acted, ladder.since, ladder.ended.len())
    };
    if acted || now - since < LOOK {
        return;
    }
    if leaves(climb, rung) {
        let mut ladder = world.resource_mut::<Ladder>();
        ladder.left += 1;
        ladder.acted = true;
    } else if see_to(world, rung) {
        let mut ladder = world.resource_mut::<Ladder>();
        ladder.climbed += 1;
        ladder.acted = true;
    }
}

/// Do what `rung` asks. False while its target does not stand yet.
fn see_to(world: &mut World, rung: usize) -> bool {
    let at = place_of(rung);
    match kind_of(rung) {
        RungType::Ring => {
            park_player(world, at, Vec3::NEG_Z, MetersPerSecond(0.0));
            true
        }
        RungType::Hulk => {
            kit::sh(world, "cheats enable");
            kit::sh(world, &format!("ship {} destroy", target(rung)))
        }
        RungType::Rock => {
            let Some((_, node)) = kit::rock_named(world, &target(rung)) else {
                return false;
            };
            apply_damage(
                &mut world.commands(),
                node,
                None,
                2_000_000.0,
                DamageType::Kinetic,
                Some(at.to_engine().into()),
            );
            world.flush();
            true
        }
    }
}

/// The posted list has to be the summit and this rung, and the screen has to
/// show it.
fn watch_the_list(world: &mut World, rung: usize) {
    let posted: Vec<String> = world
        .resource::<GameObjectives>()
        .objectives
        .iter()
        .map(|objective| objective.id.clone())
        .collect();
    let wanted = ["summit".to_string(), objective(rung)];
    let words = text_of(rung);
    let shown = hud_notice_lines(world)
        .first()
        .filter(|line| line.age_secs > 0.0)
        .is_some_and(|line| line.read(world) == words);
    let marked = world
        .query_filtered::<&EntityId, With<ObjectiveMarkerTarget>>()
        .iter(world)
        .any(|id| id.0 == target(rung));
    let mut ladder = world.resource_mut::<Ladder>();
    ladder.read += 1;
    if posted != wanted && ladder.faults.len() < 20 {
        ladder
            .faults
            .push(format!("on rung {rung} the list is {posted:?}"));
    }
    if shown && !ladder.line_seen {
        ladder.line_seen = true;
        ladder.lines += 1;
    }
    if marked && !ladder.mark_seen {
        ladder.mark_seen = true;
        ladder.marks += 1;
    }
}

/// Note the ending once, look at it, then take its button.
fn end_the_climb(world: &mut World, outcome: ScenarioOutcomeKind, now: f64) {
    match world.resource::<Ladder>().over {
        None => {
            let ended = {
                let (done, failed) = (count_of(world, "done"), count_of(world, "failed"));
                let open = world.resource::<GameObjectives>().objectives.len();
                let ladder = world.resource::<Ladder>();
                Climb {
                    outcome,
                    done,
                    failed,
                    climbed: ladder.climbed,
                    left: ladder.left,
                    open,
                }
            };
            mark(world, format!("a climb ended: {ended:?}"));
            let mut ladder = world.resource_mut::<Ladder>();
            ladder.ended.push(ended);
            ladder.over = Some(now);
            ladder.rung = None;
            ladder.climbed = 0;
            ladder.left = 0;
        }
        Some(since) if now - since > LOOK_AT_END => {
            if kit::press(world, "Outcome Primary Button") {
                // Asked again only when nothing came of it.
                world.resource_mut::<Ladder>().over = Some(now);
            }
        }
        Some(_) => {}
    }
}

fn the_count_agrees(world: &mut World) -> Result<String, String> {
    let (done, failed) = (count_of(world, "done"), count_of(world, "failed"));
    let ladder = world.resource::<Ladder>();
    let rung = ladder.rung;
    let won = !ladder.ended.is_empty();
    let ok = won
        || (rung == Some(done + failed)
            && failed >= 3
            && done >= 12
            && ladder.climbed.abs_diff(done) <= 1
            && ladder.left.abs_diff(failed) <= 1);
    kit::claim(
        ok,
        format!(
            "on rung {rung:?}: {done} done, {failed} failed, {} seen to, {} left, won {won}",
            ladder.climbed, ladder.left
        ),
    )
}
