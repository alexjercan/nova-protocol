//! drill_comms_cinematics: radio lines, title cards, scenes and music cues,
//! one by one, over each other, and cut short.
//!
//! The stage has a ring in space for every cue. A pilot set down in a ring
//! starts what its handlers say, so each beat comes from the scenario's own
//! event language. A script of steps goes round the rings. Each step waits for
//! something to come, or watches that something stays as it is.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use bevy::prelude::*;
use drill::{encounter_range::the_player, kit, mark, Beat, Boot, Drill};
use nova_authoring::scenario_helpers::prelude::{
    cinematic, entity_pair, increment_variable, set_number, step, title,
};
use nova_protocol::{nova_events::engine::GameEvent, prelude::*};

const SKIP: &str = CINEMATIC_SKIP_ACTION;
/// The scenes: one to walk out of, one to sit through, one the scenario ends.
const WALKOUT: &str = "walkout";
const SITDOWN: &str = "sitdown";
const CUTSHORT: &str = "cutshort";
const SCENES: [&str; 3] = [WALKOUT, SITDOWN, CUTSHORT];
/// Lines of a burst, all of which wait their turn, and of a flood, which is
/// more than the panel keeps waiting: the oldest of it never come up.
const BURST: u32 = 8;
const FLOOD: u32 = 30;
const WAITING: u32 = 24;
/// Seconds the short lines stay up, the least the panel takes.
const SHORT: f32 = COMMS_DWELL_MIN_SECS;
/// The cards: corner, place, note and seconds.
const CARDS: [(ScreenCornerConfig, &str, &str, f32); 4] = [
    (
        ScreenCornerConfig::TopLeft,
        "OUTER HOLD",
        "412 aboard.",
        5.0,
    ),
    (ScreenCornerConfig::TopRight, "THE YARD", "", 4.0),
    (
        ScreenCornerConfig::BottomLeft,
        "LANE NINE",
        "No traffic.",
        3.0,
    ),
    (
        ScreenCornerConfig::BottomRight,
        "THE DEEP",
        "Out of range.",
        6.0,
    ),
];
/// The scenario's own songs: one that yields to a fight and one that does not.
const YIELDS: &str = "base/music/unseen.ogg";
const KEEPS: &str = "base/music/hidden_nebula.ogg";
/// Sounds no other rule plays as these categories.
const ALARM: &str = "base/sounds/bay_door.wav";
const BANG: &str = "base/sounds/torpedo_dud.wav";
const RING: Meters = Meters(150.0);
/// Every ring, in the order they stand in.
const RINGS: [&str; 17] = [
    "line", "trio", "burst", "flood", "noise", "card_0", "card_1", "card_2", "card_3", WALKOUT,
    SITDOWN, CUTSHORT, "cut", "yields", "keeps", "hush", "storm",
];

type Work = Arc<dyn Fn(&mut World) + Send + Sync>;
type Test = Arc<dyn Fn(&mut World, f32) -> bool + Send + Sync>;

/// One step of a script: `begin` once, then `test` on every frame. A test
/// that waits passes the first time it holds. One that watches has to hold on
/// every frame for `secs`.
#[derive(Clone)]
struct Step {
    name: &'static str,
    begin: Work,
    test: Test,
    secs: f32,
    watches: bool,
}

fn until(
    name: &'static str,
    secs: f32,
    begin: impl Fn(&mut World) + Send + Sync + 'static,
    test: impl Fn(&mut World, f32) -> bool + Send + Sync + 'static,
) -> Step {
    Step {
        name,
        begin: Arc::new(begin),
        test: Arc::new(test),
        secs,
        watches: false,
    }
}

fn stays(
    name: &'static str,
    secs: f32,
    begin: impl Fn(&mut World) + Send + Sync + 'static,
    test: impl Fn(&mut World, f32) -> bool + Send + Sync + 'static,
) -> Step {
    Step {
        watches: true,
        ..until(name, secs, begin, test)
    }
}

#[derive(Resource, Default)]
struct Script {
    steps: Vec<Step>,
    at: usize,
    begun: bool,
    /// Seconds since the step began and its ring rang.
    t: f32,
    rounds: u32,
    /// The ring the pilot stands in, and how often it had rung before.
    inside: Option<(&'static str, u32)>,
    rung: BTreeMap<&'static str, u32>,
    passed: BTreeMap<&'static str, u32>,
    faults: Vec<String>,
    /// A number and a list a step keeps for the next.
    kept: f32,
    kept_ages: Vec<f32>,
    /// The scene endings that were due and those that came.
    due: Vec<String>,
    came: Vec<String>,
}

/// What the screen and the speakers were given.
#[derive(Resource, Default)]
struct Shown {
    /// Lines that came up, in order, by their place in the story.
    lines: Vec<usize>,
    /// Frames with too many lines, or with a card that does not read them.
    bad_frames: u32,
    /// Sounds the panel played for its lines.
    chirps: usize,
    alarms: u32,
    bangs: u32,
    /// Cards that came up, and the last one's age and place.
    cards: u32,
    card: Option<(String, f32)>,
    overdue: u32,
    /// Catalog songs, by the situation they played in.
    songs: BTreeMap<String, BTreeSet<String>>,
    wrong_songs: Vec<String>,
    reloads: u32,
}

fn main() -> AppExit {
    Drill::new("drill_comms_cinematics", Boot::scene(stage))
        .setup(|app| {
            app.init_resource::<Script>();
            app.init_resource::<Shown>();
            app.add_systems(Last, watch_the_screen);
            app.add_observer(hear_the_endings);
            app.add_observer(hear_the_sounds);
        })
        .act("the stage", 15.0, kit::watch_the_nodes)
        .check("the stage opens in silence", |world| {
            let events = world.resource::<NovaEventWorld>();
            let quiet = events.story_messages().is_empty()
                && events.playing_cinematic().is_none()
                && world.resource::<CinematicTitle>().card.is_none()
                && world.resource::<ScenarioMusic>().song().is_none();
            let context = world.resource::<MusicDirector>().context();
            kit::claim(
                quiet && context == MusicContextType::Cruise,
                format!("nothing said, nothing playing: {quiet}, music for {context:?}"),
            )
        })
        .act("the radio", 75.0, play_the_script)
        .enter(|world| begin(world, radio()))
        .check("the radio keeps its word", |world| judged(world, 2))
        .check("no line is lost but the flood's oldest", the_lines_add_up)
        .check("the scenario's sounds were played", |world| {
            let rung = rung(world, "noise");
            let shown = world.resource::<Shown>();
            kit::claim(
                rung >= 2 && shown.alarms == rung && shown.bangs == rung * 2,
                format!(
                    "{rung} times asked, {} flat, {} at a body",
                    shown.alarms, shown.bangs
                ),
            )
        })
        .act("title cards", 55.0, play_the_script)
        .enter(|world| begin(world, cards()))
        .check("the cards come, hold and go", |world| judged(world, 2))
        .check("each card came up once", |world| {
            let asked: u32 = (0..CARDS.len())
                .map(|card| rung(world, ring_of(card)))
                .sum();
            let shown = world.resource::<Shown>();
            kit::claim(
                asked >= 12 && shown.cards.abs_diff(asked) <= 1 && shown.overdue == 0,
                format!(
                    "{asked} asked, {} shown, {} frames past the hold",
                    shown.cards, shown.overdue
                ),
            )
        })
        .act("scenes left and sat through", 75.0, play_the_script)
        .enter(|world| begin(world, scenes()))
        .check("a scene ends as it was told to", |world| judged(world, 2))
        .check("the endings came in order", |world| {
            let script = world.resource::<Script>();
            let (due, came) = (&script.due, &script.came);
            // The last ones may still be on their way.
            let read = format!("{} due, {} came: {came:?}", due.len(), came.len());
            kit::claim(
                came.len() >= 12 && due.starts_with(came) && due.len() - came.len() <= 3,
                read,
            )
        })
        .check("an unplayed beat never runs", |world| {
            // Every scene plays its first beat. The last one is played only
            // by those that nobody cut short.
            let ends = |key: &str| {
                let came = &world.resource::<Script>().came;
                let of = |what: &str| {
                    let line = format!("{what} {key}");
                    came.iter().filter(|heard| **heard == line).count() as u32
                };
                (of("skipped"), of("finished"))
            };
            let (skipped, finished) = ends(WALKOUT);
            let (_, cut) = ends(CUTSHORT);
            let (_, sat) = ends(SITDOWN);
            let last = |key: &str| number_of(world, &format!("last_{key}"));
            let (walkout, sitdown, cutshort) = (last(WALKOUT), last(SITDOWN), last(CUTSHORT));
            kit::claim(
                skipped >= 2
                    && finished > skipped
                    && cut >= 2
                    && sat >= 2
                    && walkout == finished - skipped
                    && sitdown == sat
                    && cutshort == 0,
                format!(
                    "{walkout} last beats of {finished} walkouts with {skipped} skipped, \
                     {sitdown} of {sat} sat through, {cutshort} of {cut} cut short"
                ),
            )
        })
        .act("music", 80.0, play_the_script)
        .enter(|world| begin(world, music()))
        .check("the music follows its cues", |world| judged(world, 2))
        .check("every song fits its situation", |world| {
            let shown = world.resource::<Shown>();
            let has = |context: MusicContextType| shown.songs.contains_key(&format!("{context:?}"));
            kit::claim(
                has(MusicContextType::Combat)
                    && has(MusicContextType::Threat)
                    && shown.wrong_songs.is_empty(),
                format!("{:?}, wrong: {:?}", shown.songs, shown.wrong_songs),
            )
        })
        .act("all of it at once", 60.0, play_the_script)
        .enter(|world| begin(world, storm()))
        .check("nothing outlives its scenario", |world| {
            let reloads = world.resource::<Shown>().reloads;
            let read = judged(world, 3)?;
            kit::claim(reloads >= 3, format!("{reloads} reloads, {read}"))
        })
        .act("back on the menu", 20.0, |world, beat| {
            if beat.every(0.5) {
                kit::leave_for_the_menu(world);
            }
        })
        .check("the menu is quiet but for its theme", |world| {
            let director = world.resource::<MusicDirector>();
            let context = director.context();
            let song = director.current().cloned();
            let theme = song_fits(world, song.as_ref(), MusicContextType::Menu);
            let lines = world.resource::<StoryFeed>().0.len();
            let card = world.resource::<CinematicTitle>().card.is_some();
            let prompt = world.resource::<CinematicPrompt>().skip_action.is_some();
            kit::claim(
                context == MusicContextType::Menu && theme && lines == 0 && !card && !prompt,
                format!(
                    "music for {context:?}: {song:?}, {lines} lines, card {card}, prompt {prompt}"
                ),
            )
        })
        .check("the main menu is back", kit::the_menu_is_back)
        .run()
}

// ---- The stage ----

fn on(
    name: EventConfig,
    filters: Vec<EventFilterConfig>,
    actions: Vec<EventActionConfig>,
) -> ScenarioEventConfig {
    ScenarioEventConfig {
        label: None,
        position: None,
        name,
        once: None,
        filters,
        actions,
    }
}

fn of_scene(key: &str) -> EventFilterConfig {
    nova_authoring::scenario_helpers::scene(key)
}

fn say(speaker: &str, text: String, dwell: Option<f32>) -> EventActionConfig {
    EventActionConfig::NarrativeCue(NarrativeCueActionConfig {
        speaker: speaker.to_string(),
        text,
        dwell,
        icon: None,
    })
}

fn lines(what: &str, count: u32) -> Vec<EventActionConfig> {
    (1..=count)
        .map(|n| {
            let text = format!("{what} {n} of {count}.");
            say("Traffic", text, Some(SHORT))
        })
        .collect()
}

fn sound(path: &str, category: SoundCategoryType, at: SoundAtConfig) -> EventActionConfig {
    EventActionConfig::PlaySound(PlaySoundActionConfig {
        sound: AssetRef::from(path),
        category,
        at,
    })
}

fn song(path: &str, in_combat: MusicInCombatType) -> EventActionConfig {
    EventActionConfig::PlayMusic(PlayMusicActionConfig {
        sound: AssetRef::from(path),
        fade_in: 1.0,
        then: MusicThenType::Loop,
        in_combat,
    })
}

fn card(of: usize) -> EventActionConfig {
    let (corner, place, note, seconds) = CARDS[of];
    title(corner, place, format!("WATCH {of}"), note, seconds)
}

/// A scene that takes the helm and the camera, says a line, and has a last
/// beat `last` seconds after that.
fn scene_of(key: &str, skippable: bool, last: f64) -> EventActionConfig {
    let first = vec![
        increment_variable(format!("first_{key}")),
        EventActionConfig::SuspendPlayerControl(SuspendPlayerControlActionConfig),
        EventActionConfig::SetCamera(SetCameraActionConfig {
            position: Meters3::new(120.0, 60.0, 160.0),
            look_at: Meters3::ZERO,
            blend: None,
        }),
    ];
    let line = say("Bridge", format!("This is the {key}."), Some(SHORT));
    cinematic(
        key,
        skippable,
        vec![
            step(0.0, first),
            step(0.5, vec![line]),
            step(last, vec![increment_variable(format!("last_{key}"))]),
        ],
    )
}

fn what_a_ring_starts(ring: &str) -> Vec<EventActionConfig> {
    match ring {
        "line" => vec![say("Dock Control", "Berth four is yours.".into(), None)],
        "trio" => vec![
            say("Dock Control", "Hold at the marker.".into(), Some(5.0)),
            say("Mate", "Holding.".into(), Some(5.0)),
            say("Guard", "Unknown hull.".into(), Some(5.0)),
        ],
        "burst" => lines("Burst", BURST),
        "flood" => lines("Flood", FLOOD),
        "noise" => vec![
            sound(ALARM, SoundCategoryType::Alarm, SoundAtConfig::Ui),
            sound(
                BANG,
                SoundCategoryType::Explosion,
                SoundAtConfig::Body("buoy".to_string()),
            ),
            sound(
                BANG,
                SoundCategoryType::Explosion,
                SoundAtConfig::Body("$other_id".to_string()),
            ),
        ],
        "card_0" => vec![card(0)],
        "card_1" => vec![card(1)],
        "card_2" => vec![card(2)],
        "card_3" => vec![card(3)],
        WALKOUT => vec![scene_of(WALKOUT, true, 4.0)],
        SITDOWN => vec![scene_of(SITDOWN, false, 2.0)],
        CUTSHORT => vec![scene_of(CUTSHORT, true, 30.0)],
        "cut" => vec![EventActionConfig::CancelCinematic(
            CancelCinematicActionConfig {
                key: CUTSHORT.to_string(),
            },
        )],
        "yields" => vec![song(YIELDS, MusicInCombatType::Yield)],
        "keeps" => vec![song(KEEPS, MusicInCombatType::Keep)],
        "hush" => vec![EventActionConfig::StopMusic(StopMusicActionConfig {
            fade_out: 1.0,
        })],
        "storm" => {
            let mut all = vec![
                scene_of(CUTSHORT, true, 30.0),
                card(3),
                song(KEEPS, MusicInCombatType::Keep),
                sound(ALARM, SoundCategoryType::Alarm, SoundAtConfig::Ui),
            ];
            all.extend(lines("Storm", BURST));
            all
        }
        ring => panic!("drill: no ring '{ring}'"),
    }
}

fn ring_at(ring: &str) -> Meters3 {
    let place = RINGS.iter().position(|known| *known == ring);
    let place = place.unwrap_or_else(|| panic!("drill: no ring '{ring}'"));
    Meters3::new(3_000.0 + 600.0 * place as f32, 0.0, 0.0)
}

fn stage(world: &World) -> ScenarioConfig {
    let mut scenario = kit::void_scene(
        world,
        "drill_stage",
        vec![
            kit::armed_player(world, "me", "base/interceptor", Meters3::ZERO),
            kit::beacon("buoy", Meters3::new(0.0, 600.0, -900.0)),
        ],
    );
    let numbers = RINGS.map(|ring| format!("rang_{ring}")).into_iter().chain(
        SCENES
            .iter()
            .flat_map(|key| ["first", "last", "skipped"].map(|what| format!("{what}_{key}"))),
    );
    let mut start: Vec<EventActionConfig> = numbers.map(|key| set_number(key, 0.0)).collect();
    start.extend(RINGS.iter().map(|ring| {
        EventActionConfig::CreateScenarioArea(ScenarioAreaConfig {
            id: format!("ring_{ring}"),
            name: format!("Ring {ring}"),
            position: ring_at(ring),
            rotation: Quat::IDENTITY,
            radius: RING,
        })
    }));
    scenario
        .events
        .insert(0, on(EventConfig::OnStart, vec![], start));
    for ring in RINGS {
        let mut actions = vec![increment_variable(format!("rang_{ring}"))];
        actions.extend(what_a_ring_starts(ring));
        scenario.events.push(on(
            EventConfig::OnEnter,
            vec![entity_pair(format!("ring_{ring}"), "me")],
            actions,
        ));
    }
    // Whatever way a scene ends, it gives back what it took.
    for key in SCENES {
        scenario.events.push(on(
            EventConfig::OnCinematicFinished,
            vec![of_scene(key)],
            vec![
                EventActionConfig::ReleaseCamera(ReleaseCameraActionConfig),
                EventActionConfig::ResumePlayerControl(ResumePlayerControlActionConfig),
            ],
        ));
        // The beats write variables, so only a scene with this handler can be
        // skipped.
        scenario.events.push(on(
            EventConfig::OnCinematicSkipped,
            vec![of_scene(key)],
            vec![increment_variable(format!("skipped_{key}"))],
        ));
    }
    scenario
}

// ---- The script ----

fn number_of(world: &World, key: &str) -> u32 {
    match world.resource::<NovaEventWorld>().get_variable(key) {
        Some(VariableLiteral::Number(value)) => *value as u32,
        // A scenario that is on its way in has none yet.
        _ => 0,
    }
}

fn rung(world: &World, ring: &'static str) -> u32 {
    let script = world.resource::<Script>();
    script.rung.get(ring).copied().unwrap_or(0)
}

fn begin(world: &mut World, steps: Vec<Step>) {
    let mut script = world.resource_mut::<Script>();
    script.steps = steps;
    script.at = 0;
    script.begun = false;
    script.rounds = 0;
    script.inside = None;
    script.passed.clear();
    script.faults.clear();
}

fn go_home(world: &mut World) {
    if let Some(player) = the_player(world) {
        kit::place(
            world,
            player,
            Meters3::ZERO,
            Quat::IDENTITY,
            MetersPerSecond3::ZERO,
        );
    }
}

/// Set the pilot down in `ring`. The script takes the ship home once it rang.
fn enter(world: &mut World, ring: &'static str) {
    let before = number_of(world, &format!("rang_{ring}"));
    let Some(player) = the_player(world) else {
        return;
    };
    kit::place(
        world,
        player,
        ring_at(ring),
        Quat::IDENTITY,
        MetersPerSecond3::ZERO,
    );
    world.resource_mut::<Script>().inside = Some((ring, before));
}

fn play_the_script(world: &mut World, beat: Beat) {
    let (step, begun) = {
        let script = world.resource::<Script>();
        (script.steps[script.at].clone(), script.begun)
    };
    if !begun {
        {
            let mut script = world.resource_mut::<Script>();
            script.begun = true;
            script.t = 0.0;
        }
        kit::warp(world, 1.0);
        kit::show(world, PauseStates::Unpaused);
        (step.begin)(world);
        return;
    }
    let t = {
        let mut script = world.resource_mut::<Script>();
        script.t += beat.dt;
        script.t
    };
    if let Some((ring, before)) = world.resource::<Script>().inside {
        let rang = number_of(world, &format!("rang_{ring}"));
        if rang > before {
            go_home(world);
            let mut script = world.resource_mut::<Script>();
            script.inside = None;
            script.t = 0.0;
            *script.rung.entry(ring).or_default() += rang - before;
        } else if t > 4.0 {
            world.resource_mut::<Script>().inside = None;
            end_the_step(world, step.name, Some(format!("ring {ring} never rang")));
        }
        return;
    }
    let holds = (step.test)(world, t);
    match (step.watches, holds) {
        (false, true) => end_the_step(world, step.name, None),
        (false, false) if t > step.secs => {
            end_the_step(world, step.name, Some(format!("not in {:.0} s", step.secs)));
        }
        (true, true) if t > step.secs => end_the_step(world, step.name, None),
        (true, false) => {
            end_the_step(world, step.name, Some(format!("no more after {t:.1} s")));
        }
        _ => {}
    }
}

fn end_the_step(world: &mut World, name: &'static str, fault: Option<String>) {
    kit::release(world, SKIP);
    let mut script = world.resource_mut::<Script>();
    script.at += 1;
    script.begun = false;
    let round_over = script.at == script.steps.len();
    if round_over {
        script.at = 0;
        script.rounds += 1;
    }
    let rounds = script.rounds;
    match fault {
        None => *script.passed.entry(name).or_default() += 1,
        Some(why) => {
            let line = format!("{name}: {why}");
            script.faults.push(line.clone());
            mark(world, line);
        }
    }
    if round_over {
        mark(world, format!("round {rounds}"));
    }
}

fn judged(world: &World, rounds: u32) -> Result<String, String> {
    let script = world.resource::<Script>();
    kit::claim(
        script.rounds >= rounds && script.faults.is_empty(),
        format!(
            "{} rounds, {} steps passed, faults {:?}",
            script.rounds,
            script.passed.values().sum::<u32>(),
            script.faults
        ),
    )
}

// ---- Watching ----

fn hear_the_endings(event: On<GameEvent>, mut script: ResMut<Script>) {
    let what = match event.name() {
        "oncinematicskipped" => "skipped",
        "oncinematicfinished" => "finished",
        _ => return,
    };
    let key = event
        .info()
        .data
        .as_ref()
        .and_then(|data| data.get("cinematic"))
        .and_then(|key| key.as_str())
        .unwrap_or("?");
    script.came.push(format!("{what} {key}"));
}

fn hear_the_sounds(event: On<PlaySound>, mut shown: ResMut<Shown>) {
    let path = event
        .sound
        .path()
        .map(ToString::to_string)
        .unwrap_or_default();
    match event.category {
        SoundCategoryType::Comms => shown.chirps += 1,
        SoundCategoryType::Alarm if path == ALARM => shown.alarms += 1,
        SoundCategoryType::Explosion if path == BANG => shown.bangs += 1,
        _ => {}
    }
}

/// Every text under the node called `name`, if it is on screen.
fn texts(world: &mut World, name: &str) -> Vec<String> {
    let mut stack: Vec<Entity> = world
        .query::<(Entity, &Name, &Visibility)>()
        .iter(world)
        .filter(|(_, called, seen)| called.as_str() == name && **seen != Visibility::Hidden)
        .map(|(entity, ..)| entity)
        .collect();
    let mut texts = Vec::new();
    while let Some(entity) = stack.pop() {
        texts.extend(world.get::<Text>(entity).map(|text| text.0.clone()));
        texts.extend(world.get::<TextSpan>(entity).map(|span| span.0.clone()));
        if let Some(children) = world.get::<Children>(entity) {
            stack.extend(children.iter());
        }
    }
    texts
}

fn watch_the_screen(world: &mut World) {
    note_the_lines(world);
    note_the_card(world);
    note_the_song(world);
}

/// Note the lines that came up, and hold the panel against them.
fn note_the_lines(world: &mut World) {
    let display = capture_comms_display(world);
    if display.visible.is_empty() {
        return;
    }
    let feed = world.resource::<StoryFeed>().0.clone();
    let panel = texts(world, "CommsPanelHUD");
    let mut shown = world.resource_mut::<Shown>();
    let last = shown.lines.last().copied();
    let new = display.visible.iter().map(|card| card.story_index);
    let new: Vec<usize> = new
        .filter(|index| last.is_none_or(|last| *index > last))
        .collect();
    shown.lines.extend(new);
    let read = display.visible.iter().all(|card| {
        feed.get(card.story_index).is_some_and(|line| {
            // The words come typed out, so the box shows the start of them.
            panel.contains(&line.speaker.to_uppercase())
                && panel
                    .iter()
                    .any(|words| !words.is_empty() && line.text.starts_with(words.as_str()))
                || card.age_secs < 0.1
        })
    });
    if !read || display.visible.len() > 1 {
        shown.bad_frames += 1;
    }
}

fn note_the_card(world: &mut World) {
    let card = world.resource::<CinematicTitle>().card.clone();
    let mut shown = world.resource_mut::<Shown>();
    let Some(card) = card else {
        shown.card = None;
        return;
    };
    let new = shown
        .card
        .as_ref()
        .is_none_or(|(place, age)| *place != card.location || card.age < *age);
    shown.cards += u32::from(new);
    shown.overdue += u32::from(card.age >= card.seconds);
    shown.card = Some((card.location, card.age));
}

/// Whether `song` is a catalog track for `context`.
fn song_fits(world: &World, song: Option<&MusicSong>, context: MusicContextType) -> bool {
    let Some(MusicSong::Track(id)) = song else {
        return false;
    };
    let track = world.resource::<GameMusicTracks>().get(id);
    track.is_some_and(|track| track.contexts.contains(&context))
}

fn note_the_song(world: &mut World) {
    let director = world.resource::<MusicDirector>();
    // A song held through a gap belongs to the situation before.
    let context = match director.pending() {
        Some(pending) => pending.held,
        None => director.context(),
    };
    let Some(MusicSong::Track(id)) = director.current().cloned() else {
        return;
    };
    let fits = song_fits(world, Some(&MusicSong::Track(id.clone())), context);
    let mut shown = world.resource_mut::<Shown>();
    let id = id.to_string();
    let wrong = format!("{id} for {context:?}");
    if fits {
        shown
            .songs
            .entry(format!("{context:?}"))
            .or_default()
            .insert(id);
    } else if !shown.wrong_songs.contains(&wrong) {
        shown.wrong_songs.push(wrong);
    }
}

// ---- The radio ----

fn cards_up(world: &World) -> usize {
    capture_comms_display(world).visible.len()
}

fn lines_waiting(world: &World) -> usize {
    capture_comms_display(world).pending.len()
}

fn the_air_is_clear(world: &mut World, _: f32) -> bool {
    let display = capture_comms_display(world);
    display.visible.is_empty() && display.pending.is_empty()
}

fn lines_shown(world: &World) -> usize {
    world.resource::<Shown>().lines.len()
}

fn keep_the_lines(world: &mut World) {
    let lines = lines_shown(world) as f32;
    world.resource_mut::<Script>().kept = lines;
}

/// A ring that says `count` lines: they come up, and `count` of them do.
fn say_and_wait(name: &'static str, ring: &'static str, count: u32) -> Step {
    until(
        name,
        30.0,
        move |world| {
            keep_the_lines(world);
            enter(world, ring);
        },
        move |world, _| {
            kit::warp(world, 5.0);
            let before = world.resource::<Script>().kept as usize;
            lines_shown(world) == before + count as usize && the_air_is_clear(world, 0.0)
        },
    )
}

fn radio() -> Vec<Step> {
    vec![
        until(
            "a line comes up",
            3.0,
            |world| enter(world, "line"),
            |world, _| cards_up(world) == 1,
        ),
        stays("a line holds", 2.0, |_| {}, |world, _| cards_up(world) == 1),
        until(
            "two lines wait behind one",
            12.0,
            |world| enter(world, "trio"),
            |world, _| cards_up(world) == 1 && lines_waiting(world) == 2,
        ),
        stays(
            "a pause holds the lines",
            1.5,
            |world| kit::show(world, PauseStates::Paused),
            |world, t| {
                // The pause takes a frame or two to come.
                let ages: Vec<f32> = capture_comms_display(world)
                    .visible
                    .iter()
                    .map(|card| card.age_secs)
                    .collect();
                if t < 0.4 {
                    world.resource_mut::<Script>().kept_ages = ages;
                    return true;
                }
                ages.len() == 1 && ages == world.resource::<Script>().kept_ages
            },
        ),
        until(
            "the lines go",
            12.0,
            |world| kit::warp(world, 4.0),
            the_air_is_clear,
        ),
        say_and_wait("a burst waits its turn", "burst", BURST),
        until(
            "a sound flat and two in the world",
            3.0,
            |world| {
                let alarms = world.resource::<Shown>().alarms as f32;
                world.resource_mut::<Script>().kept = alarms;
                enter(world, "noise");
            },
            |world, _| world.resource::<Shown>().alarms as f32 > world.resource::<Script>().kept,
        ),
        say_and_wait("a flood keeps the newest", "flood", WAITING),
    ]
}

/// What the rings said against the log, the panel and the speaker.
fn the_lines_add_up(world: &mut World) -> Result<String, String> {
    note_the_lines(world);
    let floods = number_of(world, "rang_flood");
    let said = number_of(world, "rang_line")
        + number_of(world, "rang_trio") * 3
        + number_of(world, "rang_burst") * BURST
        + floods * FLOOD;
    let lost = floods * (FLOOD - WAITING);
    let logged = world.resource::<NovaEventWorld>().story_messages();
    let logged: Vec<String> = logged.iter().map(|line| line.text.clone()).collect();
    let waiting = capture_comms_display(world).pending.len();
    let shown = world.resource::<Shown>();
    // Which ones the floods lost: the first of each.
    let missed: Vec<&String> = logged
        .iter()
        .enumerate()
        .filter(|(index, _)| {
            !shown.lines.contains(index) && shown.lines.last().is_some_and(|last| index < last)
        })
        .map(|(_, text)| text)
        .collect();
    let oldest = (1..=FLOOD - WAITING).map(|n| format!("Flood {n} of {FLOOD}."));
    let oldest: Vec<String> = oldest.collect();
    let only_the_oldest = missed.iter().all(|text| oldest.contains(text));
    kit::claim(
        floods >= 2
            && logged.len() as u32 == said
            && shown.lines.len() as u32 + lost + waiting as u32 == said
            && missed.len() as u32 == lost
            && only_the_oldest
            && shown.chirps == shown.lines.len()
            && shown.bad_frames == 0,
        format!(
            "{said} said, {} logged, {} shown, {lost} due to be lost, {} lost, {} chirps, \
             {} bad frames",
            logged.len(),
            shown.lines.len(),
            missed.len(),
            shown.chirps,
            shown.bad_frames
        ),
    )
}

// ---- Title cards ----

fn ring_of(card: usize) -> &'static str {
    ["card_0", "card_1", "card_2", "card_3"][card]
}

/// The card `of` is on the screen: its words, its corner, its hold.
fn card_is_up(world: &mut World, of: usize) -> bool {
    let (corner, place, note, seconds) = CARDS[of];
    let Some(card) = world.resource::<CinematicTitle>().card.clone() else {
        return false;
    };
    let left = matches!(
        corner,
        ScreenCornerConfig::TopLeft | ScreenCornerConfig::BottomLeft
    );
    let top = matches!(
        corner,
        ScreenCornerConfig::TopLeft | ScreenCornerConfig::TopRight
    );
    let placed = world
        .query::<(&Name, &Node, &Visibility)>()
        .iter(world)
        .any(|(name, node, seen)| {
            name.as_str() == "CinematicTitleCard"
                && *seen != Visibility::Hidden
                && (node.right == Val::Auto) == left
                && (node.bottom == Val::Auto) == top
        });
    let drawn = texts(world, "CinematicTitleCard");
    card.location == place
        && card.note == note
        && card.seconds == seconds
        && placed
        && drawn.contains(&place.to_string())
        && drawn.contains(&format!("WATCH {of}"))
}

fn no_card(world: &mut World, _: f32) -> bool {
    world.resource::<CinematicTitle>().card.is_none()
        && texts(world, "CinematicTitleCard").is_empty()
}

fn show_card(of: usize) -> Step {
    const NAMES: [&str; 4] = ["top left", "top right", "bottom left", "bottom right"];
    until(
        NAMES[of],
        2.0,
        move |world| enter(world, ring_of(of)),
        move |world, _| card_is_up(world, of),
    )
}

fn cards() -> Vec<Step> {
    let gone = |name| until(name, 7.0, |_| {}, no_card);
    vec![
        show_card(0),
        // Each takes the place of a card that still stands.
        show_card(1),
        show_card(2),
        stays(
            "the third card holds",
            1.0,
            |_| {},
            |world, _| card_is_up(world, 2),
        ),
        gone("the third card goes by itself"),
        show_card(3),
        stays(
            "a pause holds the card",
            1.5,
            |world| kit::show(world, PauseStates::Paused),
            |world, t| {
                let age = world
                    .resource::<CinematicTitle>()
                    .card
                    .as_ref()
                    .map(|card| card.age);
                let Some(age) = age else {
                    return false;
                };
                if t < 0.4 {
                    world.resource_mut::<Script>().kept = age;
                    return true;
                }
                age == world.resource::<Script>().kept
            },
        ),
        show_card(0),
        gone("the first card goes by itself"),
        // The same card twice: the second starts its hold anew.
        show_card(1),
        stays(
            "a card half way",
            1.5,
            |_| {},
            |world, _| card_is_up(world, 1),
        ),
        until(
            "the same card anew",
            2.0,
            |world| enter(world, ring_of(1)),
            |world, _| {
                let card = world.resource::<CinematicTitle>().card.clone();
                card.is_some_and(|card| card.age < 1.0)
            },
        ),
        gone("the second card goes by itself"),
    ]
}

// ---- Scenes ----

fn playing_scene(world: &World) -> Option<String> {
    world
        .resource::<NovaEventWorld>()
        .playing_cinematic()
        .map(str::to_string)
}

/// Whether the scene has the helm and the camera.
fn the_scene_holds(world: &mut World) -> bool {
    let camera = kit::count::<With<ScriptedCameraPose>>(world) == 1;
    camera && world.resource::<PlayerControlSuspended>().is_suspended()
}

fn all_given_back(world: &mut World) -> bool {
    let camera = kit::count::<With<ScriptedCameraPose>>(world) == 0;
    camera
        && !world.resource::<PlayerControlSuspended>().is_suspended()
        && playing_scene(world).is_none()
        && texts(world, "CinematicSkipPrompt").is_empty()
}

/// Expect `endings`, in this order.
fn due(world: &mut World, endings: &[&str]) {
    let endings = endings.iter().map(|ending| ending.to_string());
    world.resource_mut::<Script>().due.extend(endings);
}

fn all_came(world: &World) -> bool {
    let script = world.resource::<Script>();
    script.came.len() >= script.due.len()
}

fn start_scene(name: &'static str, key: &'static str) -> Step {
    until(
        name,
        3.0,
        move |world| enter(world, key),
        move |world, _| playing_scene(world).as_deref() == Some(key) && the_scene_holds(world),
    )
}

/// Hold the skip long enough to leave a scene, a while after the step began.
fn hold_once(world: &mut World, t: f32) {
    kit::drive(world, SKIP, (0.5..1.4).contains(&t));
}

fn scenes() -> Vec<Step> {
    let ended = |name| {
        until(
            name,
            6.0,
            |_| {},
            |world, _| all_came(world) && all_given_back(world),
        )
    };
    vec![
        // The key the pilot still holds must not end a scene as it starts.
        until(
            "a press too early",
            3.0,
            |world| enter(world, WALKOUT),
            |world, t| {
                kit::drive(world, SKIP, (0.1..0.3).contains(&t));
                t > 0.4
                    && playing_scene(world).as_deref() == Some(WALKOUT)
                    && !texts(world, "CinematicSkipPrompt").is_empty()
            },
        ),
        stays(
            "a press in a pause",
            1.5,
            |world| kit::show(world, PauseStates::Paused),
            |world, t| {
                hold_once(world, t);
                playing_scene(world).as_deref() == Some(WALKOUT) && the_scene_holds(world)
            },
        ),
        until(
            "the scene is skipped",
            3.0,
            |world| due(world, &["skipped walkout", "finished walkout"]),
            |world, t| {
                hold_once(world, t);
                all_came(world) && all_given_back(world)
            },
        ),
        start_scene("a scene without a way out", SITDOWN),
        until(
            "a press on it does nothing",
            6.0,
            |world| due(world, &["finished sitdown"]),
            |world, t| {
                let playing = playing_scene(world).is_some();
                kit::drive(world, SKIP, playing && ((t * 5.0) as u32).is_multiple_of(2));
                all_came(world) && all_given_back(world)
            },
        ),
        start_scene("a scene to watch", WALKOUT),
        until(
            "it runs to its end",
            8.0,
            |world| due(world, &["finished walkout"]),
            |world, _| all_came(world) && all_given_back(world),
        ),
        start_scene("a scene to cut", CUTSHORT),
        until(
            "the scenario cuts it",
            3.0,
            |world| {
                due(world, &["finished cutshort"]);
                enter(world, "cut");
            },
            |world, _| all_came(world) && all_given_back(world),
        ),
        // A ring rings again only after physics saw the ship leave it.
        stays("out of the ring", 0.3, |_| {}, |_, _| true),
        stays(
            "a cut with no scene is nothing",
            0.7,
            |world| enter(world, "cut"),
            |world, _| {
                let script = world.resource::<Script>();
                script.came.len() == script.due.len()
            },
        ),
        // Two at once: the skip ends the one that may be left.
        start_scene("one scene", WALKOUT),
        until(
            "and another over it",
            3.0,
            |world| {
                due(
                    world,
                    &["skipped walkout", "finished walkout", "finished sitdown"],
                );
                enter(world, SITDOWN);
            },
            |world, t| {
                kit::drive(world, SKIP, (0.8..1.7).contains(&t));
                playing_scene(world).as_deref() == Some(SITDOWN)
            },
        ),
        ended("the other ends by itself"),
    ]
}

// ---- Music ----

fn music_is(world: &World, context: MusicContextType) -> bool {
    world.resource::<MusicDirector>().context() == context
}

/// The scenario's own song `path` plays.
fn own_song(world: &World, path: &str) -> bool {
    let playing = match world.resource::<MusicDirector>().current() {
        Some(MusicSong::Scenario(song)) => song.path().map(ToString::to_string),
        _ => None,
    };
    music_is(world, MusicContextType::Scenario) && playing.as_deref() == Some(path)
}

/// A situation's own song plays, off the catalog.
fn situation_song(world: &World, context: MusicContextType) -> bool {
    let director = world.resource::<MusicDirector>();
    let song = director.current();
    director.pending().is_none() && music_is(world, context) && song_fits(world, song, context)
}

fn clear_the_field(world: &mut World) {
    for hull in kit::hulls_named(world, "foe") {
        world.despawn(hull);
    }
}

/// A hostile hull with nobody at the helm, dead ahead.
fn set_up_a_foe(world: &mut World) {
    clear_the_field(world);
    go_home(world);
    let foe = kit::ship(
        "foe_dummy",
        "base/raider",
        Some(Allegiance::Enemy),
        SpaceshipController::None,
        Meters3::new(0.0, 15.0, -300.0),
    );
    kit::spawn(world, &foe);
}

/// Shoot at it until the mood turns.
fn shoot_the_foe(world: &mut World, t: f32) -> bool {
    let at = Meters3::new(0.0, 15.0, -300.0);
    nova_protocol::nova_debug::harness::aim_screen_centre_at(world, at.to_engine());
    kit::shoot(world, t % 1.0 < 0.8);
    world.resource::<MusicDirector>().mood() == MusicMoodType::Combat
}

fn the_mood_calms(world: &mut World, _: f32) -> bool {
    kit::hold_fire(world);
    kit::warp(world, 8.0);
    world.resource::<MusicDirector>().mood() == MusicMoodType::Calm
}

fn music() -> Vec<Step> {
    use MusicContextType::{Combat, Cruise, Threat};
    vec![
        until(
            "a song of the scenario",
            3.0,
            |world| {
                clear_the_field(world);
                enter(world, "yields");
            },
            |world, _| own_song(world, YIELDS),
        ),
        until(
            "another takes its place",
            3.0,
            |world| enter(world, "keeps"),
            |world, _| own_song(world, KEEPS),
        ),
        stays(
            "a pause keeps the song",
            1.0,
            |world| kit::show(world, PauseStates::Paused),
            |world, _| own_song(world, KEEPS),
        ),
        until("a fight under it", 10.0, set_up_a_foe, shoot_the_foe),
        stays(
            "the song plays through the fight",
            1.0,
            kit::hold_fire,
            |world, _| own_song(world, KEEPS),
        ),
        // The mood is still at war, so the song that yields has no chance.
        until(
            "a fight takes over from a song that yields",
            3.0,
            |world| enter(world, "yields"),
            |world, _| {
                situation_song(world, Combat) && world.resource::<ScenarioMusic>().song().is_none()
            },
        ),
        until("the fight is over", 8.0, clear_the_field, the_mood_calms),
        stays(
            "the song does not come back",
            1.5,
            |_| {},
            |world, _| {
                music_is(world, Cruise) && world.resource::<ScenarioMusic>().song().is_none()
            },
        ),
        until(
            "a song to hush",
            3.0,
            |world| enter(world, "yields"),
            |world, _| own_song(world, YIELDS),
        ),
        until(
            "the hush and its gap",
            3.0,
            |world| enter(world, "hush"),
            |world, _| {
                let director = world.resource::<MusicDirector>();
                // Cruise breathes for 30 to 120 s after a scenario's song.
                music_is(world, Cruise)
                    && director.current().is_none()
                    && director
                        .wait()
                        .is_some_and(|wait| (25.0..=120.0).contains(&wait))
            },
        ),
        until(
            "a hunter turns the mood",
            12.0,
            |world| {
                go_home(world);
                let hunter = kit::ai_ship(
                    "foe_hunter",
                    "base/patrol_picket",
                    Allegiance::Enemy,
                    Meters3::new(0.0, 0.0, -1_200.0),
                );
                kit::spawn(world, &hunter);
            },
            |world, _| {
                if let Some(player) = the_player(world) {
                    kit::heal(world, player);
                }
                situation_song(world, Threat)
            },
        ),
        until("the hunter is gone", 8.0, clear_the_field, the_mood_calms),
    ]
}

// ---- All at once ----

fn storm() -> Vec<Step> {
    vec![
        until(
            "a storm of cues",
            4.0,
            |world| enter(world, "storm"),
            |world, t| {
                t > 0.8
                    && playing_scene(world).as_deref() == Some(CUTSHORT)
                    && the_scene_holds(world)
                    && card_is_up(world, 3)
                    && cards_up(world) == 1
                    && own_song(world, KEEPS)
            },
        ),
        until(
            "the skip takes only the scene",
            3.0,
            |world| due(world, &["skipped cutshort", "finished cutshort"]),
            |world, t| {
                hold_once(world, t);
                all_given_back(world)
                    && card_is_up(world, 3)
                    && cards_up(world) == 1
                    && own_song(world, KEEPS)
            },
        ),
        until(
            "a second storm",
            4.0,
            |world| enter(world, "storm"),
            |world, _| {
                playing_scene(world).as_deref() == Some(CUTSHORT)
                    && the_scene_holds(world)
                    && own_song(world, KEEPS)
            },
        ),
        until(
            "a reload in the middle of it",
            15.0,
            |world| {
                let stage = stage(world);
                world.resource_mut::<Shown>().reloads += 1;
                world.trigger(LoadScenario::strict(stage));
            },
            |world, t| t > 1.0 && the_stage_is_bare(world),
        ),
        stays(
            "the new stage stays quiet",
            2.0,
            |_| {},
            |world, _| the_stage_is_bare(world),
        ),
    ]
}

/// The stage stands, and nothing of the last run is on it.
fn the_stage_is_bare(world: &mut World) -> bool {
    let events = world.resource::<NovaEventWorld>();
    let quiet = events.story_messages().is_empty()
        && events.get_variable("rang_storm") == Some(&VariableLiteral::Number(0.0));
    quiet
        && kit::playing(world)
        && the_player(world).is_some()
        && cards_up(world) == 0
        && world.resource::<StoryFeed>().0.is_empty()
        && no_card(world, 0.0)
        && all_given_back(world)
        && world.resource::<ScenarioMusic>().song().is_none()
        && music_is(world, MusicContextType::Cruise)
}
