//! lesson_level: one practice level of the Lessons, or one scenario of the
//! campaign, to fly by hand or to win.
//!
//! `--level base/practice_stop` starts that level the way the lesson's Practice
//! button does. Without the flag it starts the first level of the plan below.
//!
//! With `NOVA_AUTOPILOT=1` a pilot does the skill of the level through the
//! player's own keys and mouse, and the run fails unless the level ends in a
//! VICTORY. `NOVA_CAPTURE=1` also shoots the screen some seconds into every
//! task, as `<level>-<task>.png`, and once more on the ending. Pass
//! `--hide-message-box` to omit the lesson message box from those stills.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::sync::Arc;

use avian3d::prelude::Rotation;
use bevy::{
    ecs::system::{RunSystemOnce, SystemState},
    prelude::*,
};
use clap::Parser;
use drill::{encounter_range::the_player, kit};
use nova_autopilot::prelude::{
    move_cursor, press_key, press_mouse, release_key, release_mouse, scroll_pixels,
};
use nova_protocol::{
    nova_debug::{
        diagnostics,
        harness::{
            capturing, hide_status_bar, pose_camera, set_look_rotation, shoot, AutopilotPlugin,
            Predicate, LOOP_FPS,
        },
    },
    nova_interface::{
        hull::{design_section_code, hull_ghost_aim, hull_view_window_px},
        map::prelude::MapContacts,
        pane::InterfacePaneType,
    },
    prelude::*,
};

#[derive(Parser)]
#[command(name = "lesson_level")]
#[command(version = "1.0.0")]
#[command(about = "One practice level of the Lessons, by scenario id", long_about = None)]
struct Cli {
    /// The scenario id of the level, for example `base/practice_stop`.
    #[arg(long, default_value = "base/practice_camera")]
    level: String,
    /// Strip a wreck where the pilot would refurbish it.
    #[arg(long)]
    strip: bool,
    /// Undock from the station of the third mission before WICK asks for it, and
    /// leave the weapons down when it asks for them.
    #[arg(long)]
    hasty: bool,
    /// Film two seconds for a lesson: `TASK:SECONDS` starts that long after the
    /// task went up. Only a capture run films.
    #[arg(long, value_parser = film_start)]
    film: Option<Film>,
    /// Film from beside the ship, for a subject that the ship hides from the
    /// player's camera: `EYE:AIM`, each as `RIGHT,UP,BACK` meters from the
    /// ship, in its own axes.
    #[arg(long, requires = "film", value_parser = film_eye, allow_hyphen_values = true)]
    film_eye: Option<FilmEye>,
    /// Record the film as a 30 fps web loop with this output stem.
    #[arg(long, requires = "film", value_parser = web_loop_name)]
    web_loop: Option<String>,
    /// Length of the web loop in seconds (default: 2).
    #[arg(long, requires = "web_loop", value_parser = clap::value_parser!(u32).range(1..=19))]
    web_loop_seconds: Option<u32>,
    /// Hide the lesson message box during an automated capture run.
    #[arg(long)]
    hide_message_box: bool,
    /// The interface theme to play in, for example `base/hardware`.
    #[arg(long)]
    theme: Option<String>,
}

/// The frames of one lesson loop, as `film-00.png` to `film-19.png`. The
/// capture script tiles them.
#[derive(Resource, Clone, Copy)]
struct Film {
    task: usize,
    start: f32,
    /// Frames taken so far.
    taken: u32,
    /// Game seconds since the task went up.
    clock: f32,
}

/// Where the camera of a film stands and the point it looks at, in meters along
/// the ship's own axes.
#[derive(Resource, Clone, Copy)]
struct FilmEye {
    eye: Vec3,
    aim: Vec3,
}

/// Seconds before the first frame at which the film's camera takes over.
const EYE_LEAD: f32 = 0.5;

/// Frames of a lesson loop, and the game time from one to the next.
const FILM_FRAMES: u32 = 20;
const FILM_STEP: f32 = 0.1;

fn film_start(words: &str) -> Result<Film, String> {
    let (task, start) = words.split_once(':').ok_or("write TASK:SECONDS")?;
    Ok(Film {
        task: task.parse().map_err(|error| format!("{task}: {error}"))?,
        start: start.parse().map_err(|error| format!("{start}: {error}"))?,
        taken: 0,
        clock: 0.0,
    })
}

fn film_eye(words: &str) -> Result<FilmEye, String> {
    let point = |words: &str| -> Result<Vec3, String> {
        let parts = words
            .split(',')
            .map(|part| {
                part.parse::<f32>()
                    .map_err(|error| format!("{part}: {error}"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        <[f32; 3]>::try_from(parts)
            .map(Vec3::from)
            .map_err(|_| "write RIGHT,UP,BACK".into())
    };
    let (eye, aim) = words.split_once(':').ok_or("write EYE:AIM")?;
    Ok(FilmEye {
        eye: point(eye)?,
        aim: point(aim)?,
    })
}

/// Hold the camera at the [`FilmEye`] while the film runs. It reads the eased
/// root `Transform`, as every camera on a physics body must.
fn hold_the_film_eye(world: &mut World) {
    let film = *world.resource::<Film>();
    if world.resource::<Flight>().task != film.task || film.clock + EYE_LEAD < film.start {
        return;
    }
    let FilmEye { eye, aim } = *world.resource::<FilmEye>();
    let mut hulls = world
        .query_filtered::<&Transform, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>();
    let Some(hull) = hulls.iter(world).next().copied() else {
        return;
    };
    let from = Meters3::from_engine(hull.translation).0;
    pose_camera(
        world,
        Meters3(from + hull.rotation * eye),
        Meters3(from + hull.rotation * aim),
    );
}

fn web_loop_name(name: &str) -> Result<String, String> {
    if name.is_empty()
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    {
        return Err("use a filename stem with lowercase letters, digits and hyphens".into());
    }
    Ok(name.into())
}

fn web_film(world: &mut World, name: &str, frames: u32) {
    let mut film = *world.resource::<Film>();
    if film.taken == 0 {
        if world.resource::<Flight>().task != film.task {
            return;
        }
        film.clock += world.resource::<Time<Virtual>>().delta_secs();
        if film.clock >= film.start {
            loop_start(world, name);
            film.taken = 1;
        }
    } else if film.taken <= frames {
        if film.taken == frames {
            loop_end(world, name);
            info!(
                "lesson_level: {name} recorded {:.2} s",
                frames as f32 / LOOP_FPS as f32
            );
        }
        film.taken += 1;
    } else {
        return;
    }
    *world.resource_mut::<Film>() = film;
}

/// Take the frames of the film. The words of the instructor stay out of it:
/// the lesson has words of its own.
fn film(world: &mut World) {
    let mut film = *world.resource::<Film>();
    let done = film.taken == FILM_FRAMES;
    if !done && world.resource::<Flight>().task != film.task {
        return;
    }
    film.clock += world.resource::<Time<Virtual>>().delta_secs();
    if !done && film.clock >= film.start + film.taken as f32 * FILM_STEP {
        shoot(world, &format!("film-{:02}.png", film.taken));
        film.taken += 1;
    }
    *world.resource_mut::<Film>() = film;
}

fn hide_the_talk(mut panels: Query<(&Name, &mut Visibility)>) {
    for (_, mut shown) in panels
        .iter_mut()
        .filter(|(name, _)| name.as_str() == "CommsPanelHUD")
    {
        *shown = Visibility::Hidden;
    }
}

/// Seconds into a task at which its pictures are taken: with the first line on
/// screen, then while the pilot works.
const SHOTS_AT: [f32; 4] = [4.0, 9.0, 16.0, 30.0];
/// The same for the opening scene and for the words after a task.
const QUIET_SHOTS_AT: [f32; 2] = [2.5, 6.0];
/// Seconds a player needs to read a message of two lines.
const READ: f32 = 9.0;
/// Seconds a pilot gives the first line before it acts.
const LISTEN: f32 = 5.0;
/// Real seconds a level may take, loading included.
const LEVEL_SECS: f32 = 420.0;
/// Seconds one task of a practice level may take before the play ends as lost.
const STUCK_SECS: f32 = 150.0;
/// The same where the task itself waits longer: a research runs for two minutes.
const SLOW_TASKS: [(&str, f32); 1] = [("base/practice_research", 260.0)];
/// The same for a scenario of the campaign.
const CHAPTER_SECS: f32 = 880.0;
/// Mouse counts in one frame that ask for all the RCS there is.
const SHOVE: f32 = 40.0;

/// How fast the pilot goes through a narrow slot, meters per second.
const SLOT_SPEED: f32 = 35.0;
/// Mouse counts in one frame of a calm look around.
const LOOK_PIXELS: f32 = 30.0;
/// When the pilot of the cutting level stops holding a beam that hits nothing,
/// in seconds into the task. It starts after [`LISTEN`].
const MISS_SECS: f32 = LISTEN + 3.0;
/// How far off the furthest point of a rock the mining pilot stops. The beam
/// reaches 100 m.
const MINING_GAP: f32 = 25.0;
/// Names the nearest station: each open-world level has another one.
const HARBOUR: &str = "@station";
/// The presses that put the part on this card in hand.
fn take_the_part(card: &'static str) -> [Tab; 4] {
    [
        Tab::Pane(InterfacePaneType::Hull),
        Tab::Button("HullView-Catalogue"),
        Tab::Button(card),
        Tab::Button("HullPlace"),
    ]
}
/// How many presses [`take_the_part`] has.
const TAKE_PRESSES: usize = 4;
/// How near the pilot comes to a point of a route before it turns to the next,
/// meters.
const ROUTE_NEAR: f32 = 220.0;
/// Frames between two looks for a button that is not there yet, or not in view.
const LOOK_EVERY: u32 = 20;
/// Frames the pointer rests on one socket.
const AIM_FRAMES: u32 = 6;
/// Sides of a docking port that can hold it: all but its face.
const PART_SIDES: usize = 5;
/// Points of the ship between two tries. A prime, so that every point comes.
const SOCKET_STRIDE: usize = 37;
/// Seconds between two presses in a pane, so that a frame shows each.
const PRESS_EVERY: f32 = 1.2;
/// Seconds a button may stay away before the run ends as lost. Longer than
/// any craft or refurbishment that brings one.
const GIVE_UP: f32 = 90.0;

/// The trigger a weapon hangs on.
#[derive(Clone, Copy, PartialEq)]
enum Trigger {
    /// Left mouse, held in bursts.
    Mouse,
    /// A key, held in bursts.
    Burst(KeyCode),
}

/// One press in a pane.
#[derive(Clone, Copy, Debug)]
enum Tab {
    /// Open this pane.
    Pane(InterfacePaneType),
    /// The button with this name.
    Button(&'static str),
    /// The first button on show whose name starts with this.
    First(&'static str),
    /// The button that reads this.
    Reads(&'static str),
    /// Accept on the offer whose title starts with this.
    Accept(&'static str),
    /// The Hull badge of the own section with the least integrity.
    WorstSection,
    /// The Hull badge of this lost section.
    Lost(&'static str),
    /// Rebuild for this lost section.
    Rebuild(&'static str),
    /// The Map blip of the body with this id.
    Blip(&'static str),
    /// A key of the keyboard.
    Key(KeyCode),
    /// Back to flight.
    Close,
}

/// The way out from the dock of the third mission, clear of the station.
const AWAY_FROM_THE_DEPOT: &[Vec3] = &[
    Vec3::new(1_040.0, 0.0, -6_640.0),
    Vec3::new(900.0, 60.0, -7_600.0),
    Vec3::new(300.0, 200.0, -10_500.0),
];

/// The covered way past the patrol of the third mission.
const COVER_TO_COVER: &[Vec3] = &[
    Vec3::new(40.0, 0.0, 3_450.0),
    Vec3::new(-60.0, 60.0, 1_850.0),
    Vec3::new(60.0, -40.0, 250.0),
    Vec3::new(-20.0, 20.0, -1_450.0),
    Vec3::new(90.0, 0.0, -3_100.0),
    Vec3::new(110.0, 0.0, -4_750.0),
    Vec3::new(230.0, 0.0, -5_300.0),
];
/// The covered way past the sentries of the second mission.
const ROCK_TO_ROCK: &[Vec3] = &[
    Vec3::new(100.0, 0.0, -2_550.0),
    Vec3::new(-140.0, 40.0, -3_650.0),
    Vec3::new(150.0, -40.0, -4_750.0),
    Vec3::new(-80.0, 30.0, -5_850.0),
    Vec3::new(130.0, 0.0, -6_950.0),
];
/// The way out from the supply wreck of the second mission.
const OUT_OF_THE_YARD: &[Vec3] = &[
    Vec3::new(40.0, 0.0, -8_050.0),
    Vec3::new(450.0, 700.0, -25_000.0),
];
/// What must hold before the pilot leaves cover, for each leg: the raider,
/// whether it flies towards the station, and where it is along the way. Past the
/// last leg of the list nobody may be suspicious.
type CrossWhen = &'static [&'static [(&'static str, bool, std::ops::Range<f32>)]];
/// When each leg of [`COVER_TO_COVER`] is safe to start.
const CROSS_WHEN: CrossWhen = &[
    &[("patrol_1", true, 0.0..2_400.0)],
    &[("patrol_1", false, 500.0..2_100.0)],
    &[
        ("patrol_1", false, 200.0..2_450.0),
        ("patrol_2", true, -3_400.0..-1_350.0),
    ],
    &[("patrol_2", true, -3_500.0..-2_050.0)],
    &[("patrol_2", false, -3_700.0..-1_400.0)],
    // Behind the first asteroid of the last leg no raider sees the ship.
    &[],
];
/// The seconds the pilot holds still in cover at least, and at most.
const HIDE_SECS: (f32, f32) = (5.0, 90.0);

/// What the pilot does for one task.
#[derive(Clone, Copy)]
enum Move {
    /// Lock this body with the weapons raised.
    LockRed(&'static str),
    /// Fly at this body with the radar held on it.
    Seek(&'static str),
    /// Turn the wheel, a step at a time, with the weapons raised.
    Scroll,
    /// Shoot what is left of these bodies, one after the other. With `true` a
    /// combat lock comes first.
    Shoot(&'static [&'static str], Trigger, bool),
    /// Lock this ship, turn the wheel until the part lock is on one of these
    /// sections, and shoot only that.
    ShootParts(&'static str, &'static [&'static str]),
    /// The same as `Shoot` with the back of the ship turned to the target first.
    ShootFromTheBack(&'static [&'static str]),
    /// Point the bow at the first of these that is left, then fire this key.
    Snipe(&'static [&'static str], KeyCode),
    /// Lock this ship, bring port to port on the jets, and press DOCK.
    Dock(&'static str),
    /// Stop close to this rock and hold the mining beam on it.
    Mine(&'static str),
    /// Hold the beam for a while from too far away, then the same.
    MissThenMine(&'static str),
    /// Cut this rock, and collect every canister that comes out.
    MineAndScoop(&'static str),
    /// Take the part on this Catalogue card in hand in the Hull pane, then point at the sockets of the ship
    /// one after the other and click where the part fits.
    FitPart(&'static str),
    /// Bring the cargo door to the nearest canister.
    Scoop,
    /// Press these, one after the other.
    Panes(&'static [Tab]),
    /// Fly to this place on the main drive, at this speed, and go through it.
    Reach(Vec3, f32),
    /// Fly from one of these places to the next at this speed.
    Route(&'static [Vec3], f32),
    /// Fly from one of these places to the next at this speed, stop in each, and
    /// leave it when it is safe to cross.
    Sneak(&'static [Vec3], f32, CrossWhen),
    /// A `Route`, but slide to the first place on the jets, clear of what is
    /// beside the ship.
    SlideThenRoute(&'static [Vec3], f32),
    /// Read this many messages to their end, then let go of the port.
    HearAndUndock(u8),
    /// Let go of the port, lock this body, and order a GOTO.
    CastOffAndGoto(&'static str),
    /// Read the message to its end, then press CANCEL.
    Cancel,
    /// Take the speed off with the nose and the main drive.
    Brake,
    /// Thrust ahead until the task is done.
    Burn,
    /// Touch nothing.
    Wait,
    /// Shoot the gun empty, then leave it alone.
    Empty,
    /// Move the mouse from side to side, with this action held down.
    Look(Option<&'static str>),
    /// Fly into the box of this radius around this place and STOP in it.
    Park(Vec3, f32),
    /// Hold radar on the body with this id.
    Lock(&'static str),
    /// Press this action once a second.
    Press(&'static str),
    /// The same with the camera on the body with this id.
    PressFacing(&'static str, &'static str),
    /// Hold this action down.
    Hold(&'static str),
    /// Hold RCS and press STOP.
    Match,
    /// Slide to this place on the jets, the nose kept where it is.
    Slide(Vec3),
    /// Fly at this speed to the first of these bodies that is left, until all
    /// are gone.
    Trail(&'static [&'static str], f32),
    /// Turn the wings this many degrees from level and coast on through the
    /// next gap.
    Wings(f32),
}

/// The moves of each level, in the order of its tasks.
fn plan(level: &str) -> Vec<Move> {
    use Move::*;
    use Tab::*;
    use Trigger::*;
    let at = Vec3::new;
    match level {
        "base/practice_camera" => vec![
            Look(None),
            Look(Some("free_look")),
            Look(Some("combat_stance")),
        ],
        "base/practice_thrusters" => vec![
            Burn,
            Brake,
            Reach(at(760.0, 120.0, -1_000.0), 60.0),
            Reach(at(-420.0, 330.0, -1_900.0), 60.0),
            Reach(at(-1_350.0, -120.0, -700.0), 60.0),
            Reach(at(0.0, -40.0, 420.0), 60.0),
        ],
        "base/practice_stop" => vec![
            Burn,
            Press("autopilot_stop"),
            Park(at(300.0, 60.0, -2_300.0), 320.0),
            Park(at(-900.0, -200.0, -2_900.0), 320.0),
            Park(at(-1_500.0, 260.0, -1_600.0), 320.0),
        ],
        "base/practice_goto" => vec![
            Lock("beacon_1"),
            Press("autopilot_goto"),
            CastOffAndGoto("beacon_2"),
            CastOffAndGoto("station"),
        ],
        "base/practice_orbit" => vec![
            Reach(at(950.0, -100.0, -1_700.0), 80.0),
            PressFacing("autopilot_orbit", "moon"),
            Wait,
        ],
        "base/practice_roll" => vec![Hold("roll_left"), Wings(90.0), Wings(45.0), Wings(-30.0)],
        "base/practice_rcs" => vec![
            Slide(at(240.0, 0.0, 0.0)),
            Slide(at(240.0, 120.0, 0.0)),
            Slide(at(380.0, 120.0, 0.0)),
            Slide(at(380.0, -60.0, 0.0)),
            Slide(at(580.0, -60.0, 0.0)),
        ],
        "base/practice_match" => vec![Lock("outbound"), Match, Lock("inbound"), Match],
        "base/practice_cancel" => vec![Lock("relay"), Press("autopilot_goto"), Cancel],
        "base/practice_dock" => vec![Lock("supply_ship"), Dock("supply_ship"), Press("dock")],
        "base/practice_helm" => vec![
            Dock("stalled_freighter"),
            Press("dock_helm"),
            Reach(at(120.0, 0.0, -1_600.0), 45.0),
        ],
        "base/practice_cut" => vec![MissThenMine("vein"), Mine("vein")],
        "base/practice_pickup" => vec![Scoop, Scoop],
        "base/practice_ores" => vec![MineAndScoop("ice"), MineAndScoop("carbon")],
        "base/practice_heavy" => vec![
            Burn,
            Park(at(-300.0, 0.0, -2_600.0), 360.0),
            Park(at(1_500.0, 150.0, -1_500.0), 360.0),
        ],
        "base/practice_long" => vec![
            Look(None),
            Reach(at(700.0, 0.0, -1_700.0), 190.0),
            Reach(at(-700.0, 200.0, -2_700.0), 190.0),
            Reach(at(600.0, -200.0, -3_800.0), 190.0),
        ],
        "base/practice_test_flight" => vec![Burn, Press("autopilot_stop"), Look(None)],
        "base/practice_map" => vec![
            Panes(&[Pane(InterfacePaneType::Map)]),
            Panes(&[
                Pane(InterfacePaneType::Map),
                Blip("daisy"),
                Button("MapGoto"),
                Close,
            ]),
        ],
        "base/practice_visit" => vec![Lock(HARBOUR), Dock(HARBOUR), Press("dock")],
        "base/practice_delivery" => vec![
            Panes(&[
                Pane(InterfacePaneType::Comms),
                Pane(InterfacePaneType::Jobs),
                Accept("Bring 5 "),
            ]),
            Panes(&[Pane(InterfacePaneType::Jobs), First("JobHandIn-")]),
        ],
        "base/practice_fire" => vec![
            Hold("combat_stance"),
            Shoot(&["plate_ahead"], Mouse, false),
            Shoot(&["plate_left"], Mouse, false),
            Shoot(&["plate_right"], Mouse, false),
        ],
        "base/practice_lock" => vec![LockRed("barge"), Shoot(&["barge"], Mouse, true)],
        "base/practice_radar" => vec![Lock("far_warship"), Seek("spy_buoy")],
        "base/practice_neutral" => vec![Shoot(&["raider_1", "raider_2"], Mouse, true)],
        "base/practice_cover" => vec![
            Park(at(-500.0, 0.0, -900.0), 110.0),
            Park(at(500.0, 0.0, -1_350.0), 110.0),
            Park(at(-500.0, 0.0, -1_650.0), 110.0),
        ],
        "base/practice_parts" => vec![
            LockRed("hijacked"),
            Scroll,
            Shoot(&["hijacked"], Mouse, false),
        ],
        "base/practice_damage" => vec![
            Shoot(&["thin_target"], Mouse, true),
            Shoot(&["deep_target"], Burst(KeyCode::KeyR), true),
        ],
        "base/practice_turrets" => vec![
            ShootFromTheBack(&["above"]),
            ShootFromTheBack(&["beside"]),
            ShootFromTheBack(&["below"]),
        ],
        "base/practice_reload" => vec![
            Shoot(&["first_plate"], Mouse, true),
            Empty,
            Shoot(&["second_plate"], Mouse, true),
        ],
        "base/practice_torpedo" => vec![
            Reach(at(0.0, 0.0, 1_300.0), 90.0),
            LockRed("condemned"),
            Shoot(&["condemned"], Burst(KeyCode::KeyF), true),
        ],
        "base/practice_warheads" => vec![
            Shoot(&["runner"], Burst(KeyCode::KeyR), true),
            Shoot(&["defender"], Burst(KeyCode::KeyF), true),
        ],
        "base/practice_hands_off" => vec![Wait],
        "base/practice_railgun" => vec![
            Snipe(&["plate_ahead"], KeyCode::KeyR),
            Park(at(1_100.0, 0.0, 0.0), 80.0),
            Snipe(&["pair_front", "pair_back"], KeyCode::KeyR),
        ],
        "base/practice_collapse" => vec![
            ShootParts("old_raider", &["pdc", "drive_port", "drive_starboard"]),
            Shoot(&["old_raider"], Mouse, true),
        ],
        "base/practice_duel" => vec![LockRed("rival"), Shoot(&["rival"], Mouse, true)],
        "base/practice_jettison" => vec![
            Panes(&[Pane(InterfacePaneType::Inventory)]),
            Panes(&[
                Pane(InterfacePaneType::Inventory),
                Button("InventoryRowOwnbase/StoneOre"),
                Button("InventoryDraftMax"),
                Button("InventoryDraftConfirm"),
                Close,
            ]),
        ],
        "base/practice_repair" => vec![
            Wait,
            Panes(&[
                Pane(InterfacePaneType::Hull),
                WorstSection,
                Button("HullRepair"),
            ]),
        ],
        "base/practice_loot" => vec![
            Dock("forgotten_sock"),
            Panes(&[
                Pane(InterfacePaneType::Inventory),
                Button("InventoryRowPartnerbase/Circuit"),
                Button("InventoryDraftMax"),
                Button("InventoryDraftConfirm"),
            ]),
            Panes(&[
                Pane(InterfacePaneType::Inventory),
                Button("InventoryRowPartnerbase/Rations"),
                Button("InventoryDraftMax"),
                Button("InventoryDraftConfirm"),
            ]),
        ],
        "base/practice_rebind" => vec![
            Panes(&[
                Pane(InterfacePaneType::Hull),
                Button("HullSection-PDC-1"),
                Button("HullRebind"),
                Key(KeyCode::KeyT),
            ]),
            Shoot(&["scrap_target"], Burst(KeyCode::KeyT), true),
        ],
        "base/practice_strip" => vec![
            Dock("bare_bones"),
            Panes(&[
                Pane(InterfacePaneType::Inventory),
                Button("InventoryStripButton"),
            ]),
        ],
        "base/practice_craft" => vec![Panes(&[
            Pane(InterfacePaneType::Inventory),
            Button("InventoryList-Craft"),
            Button("CraftRow-base/medkit"),
            Button("CraftStart"),
        ])],
        "base/practice_market" => vec![
            Dock(HARBOUR),
            Panes(&[
                Pane(InterfacePaneType::Inventory),
                Button("InventoryRowOwnbase/IronPlate"),
                Button("InventoryDraftMax"),
                Button("InventoryDraftConfirm"),
            ]),
            Panes(&[
                Pane(InterfacePaneType::Inventory),
                First("InventoryRowPartner"),
                Button("InventoryDraftConfirm"),
            ]),
        ],
        "base/practice_hire" => vec![
            Dock(HARBOUR),
            Panes(&[
                Pane(InterfacePaneType::Ships),
                Reads("FOR HIRE"),
                Button("ShipsHire"),
                Button("ShipsHireConfirm"),
                Close,
            ]),
        ],
        "base/practice_orders" => vec![
            Dock(HARBOUR),
            Panes(&[
                Pane(InterfacePaneType::Ships),
                Reads("FOR HIRE"),
                Button("ShipsHire"),
                Button("ShipsHireConfirm"),
                Close,
            ]),
            Press("dock"),
            Panes(&[Pane(InterfacePaneType::Ships), Button("ShipsOrder-Hold")]),
            Panes(&[Button("ShipsOrder-Follow")]),
        ],
        "base/practice_owner" => vec![
            Dock(HARBOUR),
            Panes(&[
                Pane(InterfacePaneType::Stations),
                Button("StationBuy"),
                Button("StationBuy"),
            ]),
        ],
        "base/practice_production" => vec![
            Dock(HARBOUR),
            Panes(&[
                Pane(InterfacePaneType::Stations),
                Button("StationBuy"),
                Button("StationBuy"),
            ]),
            Panes(&[
                Pane(InterfacePaneType::Production),
                First("ProductionRow-"),
                First("ProductionRecipeRow-"),
            ]),
        ],
        "base/practice_peace" => vec![
            Panes(&[
                Pane(InterfacePaneType::Factions),
                Reads("Enemy"),
                Button("FactionsCeasefireButton"),
                Close,
            ]),
            Park(at(-4_000.0, -1_206.0, 3_030.0), 300.0),
        ],
        "base/practice_rescue" => vec![Panes(&[
            Pane(InterfacePaneType::Hull),
            Button("HullSosCall"),
            Close,
        ])],
        "base/practice_research" => vec![
            Panes(&[
                Pane(InterfacePaneType::Research),
                Button("ResearchNode-base/pdc_ammo"),
                Button("ResearchStart"),
                Close,
            ]),
            Park(at(2_147.0, 6_936.8, 2_504.0), 200.0),
            Wait,
        ],
        "base/practice_refurbish" => vec![
            Dock("tired_heron"),
            Panes(&[
                Pane(InterfacePaneType::Inventory),
                Button("InventoryRefurbishButton"),
            ]),
        ],
        "base/practice_refit" => vec![Dock(HARBOUR), FitPart("HullPart-base/docking_port_section")],
        "base/main_01_wake_up" => vec![
            Reach(at(-420.0, 120.0, -850.0), 60.0),
            Press("autopilot_stop"),
            Trail(
                &[
                    "path_1", "path_2", "path_3", "path_4", "path_5", "path_6", "path_7", "path_8",
                    "path_9", "path_10",
                ],
                34.0,
            ),
            CastOffAndGoto("open_space"),
        ],
        "base/main_02_scrapyard" => vec![
            Reach(at(0.0, 0.0, -640.0), 55.0),
            Wait,
            Lock("second_helping"),
            Slide(at(-45.0, 0.0, -1_460.0)),
            Press("autopilot_stop"),
            Dock("second_helping"),
            Panes(&[
                Pane(InterfacePaneType::Inventory),
                Button("InventoryRowPartnerbase/HullPlate"),
                Button("InventoryDraftMax"),
                Button("InventoryDraftConfirm"),
                Button("InventoryRowPartnerbase/PdcRound"),
                Button("InventoryDraftMax"),
                Button("InventoryDraftConfirm"),
            ]),
            Panes(&[
                Pane(InterfacePaneType::Hull),
                WorstSection,
                Button("HullRepair"),
            ]),
            // Undocked already, while WICK still talked.
            Wait,
            Slide(at(40.0, 0.0, -1_500.0)),
            Sneak(ROCK_TO_ROCK, 110.0, &[]),
            Dock("yard_supply_wreck"),
            Panes(&[
                Pane(InterfacePaneType::Inventory),
                Button("InventoryTakeAll"),
            ]),
            Press("dock"),
            SlideThenRoute(OUT_OF_THE_YARD, 90.0),
        ],
        "base/main_03_first_contact" => vec![
            Sneak(COVER_TO_COVER, 110.0, CROSS_WHEN),
            Dock("service_depot_12"),
            Wait,
            Panes(&[
                Pane(InterfacePaneType::Hull),
                Lost("nose_tip"),
                Rebuild("nose_tip"),
                Lost("bow_plate_fore"),
                Rebuild("bow_plate_fore"),
                Lost("bow_plate_aft"),
                Rebuild("bow_plate_aft"),
                Lost("keel_plate_fore"),
                Rebuild("keel_plate_fore"),
                Lost("keel_plate_aft"),
                Rebuild("keel_plate_aft"),
                Lost("flank_plate_upper"),
                Rebuild("flank_plate_upper"),
                Lost("flank_plate_fore"),
                Rebuild("flank_plate_fore"),
                Lost("flank_plate_aft"),
                Rebuild("flank_plate_aft"),
                Lost("quarter_plate"),
                Rebuild("quarter_plate"),
                Lost("drive_port_dorsal"),
                Rebuild("drive_port_dorsal"),
            ]),
            FitPart("HullPart-base/pdc_kinetic_turret_section"),
            HearAndUndock(2),
            Hold("combat_stance"),
            SlideThenRoute(AWAY_FROM_THE_DEPOT, 60.0),
            CastOffAndGoto("open_space"),
        ],
        other => panic!("lesson_level: no pilot knows '{other}'"),
    }
}

/// The level under test and how far the pilot is.
#[derive(Resource)]
struct Flight {
    level: String,
    started: bool,
    /// The task on the board, from one, and the seconds spent on it.
    task: usize,
    on_it: f32,
    frame: u32,
    /// Pictures taken of the task.
    shots: usize,
    /// Seconds without a task, and the pictures taken in them.
    quiet: f32,
    quiet_shots: usize,
    /// Presses made in the panes for the task, and seconds since the last.
    pressed: usize,
    /// Sides the part in hand was turned through at the point under the pointer.
    turned: usize,
    rested: f32,
    /// The click or key stroke that is on its way.
    press: Option<Press>,
    /// The button the game last took a click on.
    landed: Option<Entity>,
    /// Whether the picture of an offered Refurbish or Strip is taken.
    offer_shown: bool,
    /// The pilot strips a wreck in place of refurbishing it.
    strip: bool,
    /// The pilot undocks in the pause after the refit, and leaves the weapons
    /// down.
    hasty: bool,
    /// Seconds since the level ended.
    over: f32,
    /// Seconds since a task took longer than [`STUCK_SECS`].
    stuck: f32,
}

/// A press on its way: a real one takes some frames from down to up.
#[derive(Clone, Copy)]
struct Press {
    what: PressType,
    frame: u32,
}

#[derive(Clone, Copy)]
enum PressType {
    Click(Entity),
    Stroke(KeyCode),
}

fn main() -> bevy::app::AppExit {
    let cli = Cli::parse();

    // This run's own settings: a player's record of lessons is not touched.
    let profile = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
        "target/example-profiles/{}-{}-{}",
        env!("CARGO_CRATE_NAME"),
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("the clock is after 1970")
            .as_nanos(),
    ));
    std::env::set_var(nova_assets::storage::CONFIG_ROOT_ENV, profile);

    let mut app = editor_app(true, None);
    if std::env::var_os(nova_protocol::NORENDER_ENV).is_some() {
        // No window system: a window of its own for the mouse and the keys,
        // and a fixed step, so a level plays as fast as the PC allows.
        app.world_mut().spawn((
            Window {
                resolution: (1920, 1080).into(),
                ..default()
            },
            bevy::window::PrimaryWindow,
        ));
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_secs_f64(1.0 / 60.0),
        ));
    }
    app.insert_resource(Flight {
        level: cli.level.clone(),
        started: false,
        task: 0,
        on_it: 0.0,
        frame: 0,
        shots: 0,
        quiet: 0.0,
        quiet_shots: 0,
        pressed: 0,
        turned: 0,
        rested: 0.0,
        press: None,
        landed: None,
        offer_shown: false,
        strip: cli.strip,
        hasty: cli.hasty,
        over: 0.0,
        stuck: 0.0,
    });
    if cli.web_loop.is_none() && !capturing() {
        app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(
            "One practice level. --level names another.",
        ));
    }
    app.add_systems(
        Update,
        start_the_level.run_if(in_state(GameStates::MainMenu)),
    );
    if std::env::var_os("NOVA_AUTOPILOT").is_some() {
        app.add_systems(
            Startup,
            nova_protocol::nova_debug::harness::force_capture_resolution,
        );
        app.add_plugins(pilot(&cli.level, cli.web_loop.as_deref()));
        if let Some(theme) = cli.theme {
            app.insert_resource(nova_ui::theme::SelectedUiTheme(theme));
        }
        let hide_message_box = (cli.hide_message_box || cli.web_loop.is_some()) && capturing();
        if let Some(start) = cli.film {
            app.insert_resource(start);
            if let Some(eye) = cli.film_eye {
                app.insert_resource(eye);
                app.add_systems(
                    PostUpdate,
                    hold_the_film_eye
                        .run_if(in_state(GameStates::Playing))
                        .in_set(CameraAuthoritySystems::Solve),
                );
            }
            if let Some(name) = cli.web_loop {
                let frames = cli.web_loop_seconds.unwrap_or(2) * LOOP_FPS;
                app.add_plugins(LoopCapturePlugin::default());
                app.add_systems(Startup, hide_dev_overlays);
                app.add_systems(
                    Update,
                    (move |world: &mut World| web_film(world, &name, frames))
                        .run_if(in_state(GameStates::Playing)),
                );
            } else {
                app.add_systems(Update, film.run_if(in_state(GameStates::Playing)));
            }
        }
        if hide_message_box || cli.film.is_some() {
            app.add_systems(
                PostUpdate,
                hide_the_talk
                    .run_if(move |film: Option<Res<Film>>| {
                        hide_message_box
                            || film.is_some_and(|film| {
                                // Capture is asynchronous. Keep the box hidden
                                // for a moment after requesting the last frame.
                                let end = film.start + FILM_FRAMES as f32 * FILM_STEP + 0.5;
                                film.clock + 0.5 > film.start
                                    && (film.taken < FILM_FRAMES || film.clock < end)
                            })
                    })
                    .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
            );
        }
        app.add_observer(
            |click: On<bevy::ui_widgets::Activate>, mut flight: ResMut<Flight>| {
                flight.landed = Some(click.entity);
            },
        );
    }
    app.run()
}

/// Start the level on the first menu frame that knows it.
fn start_the_level(world: &mut World) {
    let level = world.resource::<Flight>().level.clone();
    if world.resource::<Flight>().started || !world.resource::<GameScenarios>().contains_key(&level)
    {
        return;
    }
    world.resource_mut::<Flight>().started = true;
    if std::env::var_os("NOVA_CAPTURE").is_some() {
        hide_status_bar(world);
    }
    kit::play_scenario(world, &level);
}

/// The script: fly the plan until the ending has stood for a moment.
fn pilot(level: &str, web_loop: Option<&str>) -> AutopilotPlugin<GameStates> {
    let moves = plan(level);
    let over: Arc<Predicate> = Arc::new(|world| {
        let flight = world.resource::<Flight>();
        flight.over > 3.0 || flight.stuck > 1.5
    });
    let script = AutopilotPlugin::<GameStates>::new()
        .step(format!("win {level}"))
        .each(move |world: &mut World, _, _| fly(world, &moves))
        .until(over)
        .deadline(if level.starts_with("base/practice_") {
            LEVEL_SECS
        } else {
            CHAPTER_SECS
        })
        .add()
        .step("judge the ending")
        .on_enter(|world: &mut World| {
            let level = world.resource::<Flight>().level.clone();
            let outcome = world
                .resource::<CurrentOutcome>()
                .0
                .as_ref()
                .map(|outcome| outcome.outcome);
            assert_eq!(
                outcome,
                Some(ScenarioOutcomeKind::Victory),
                "lesson_level: '{level}' was not won"
            );
            info!("lesson_level: PASS {level}");
        })
        .add();
    if let Some(name) = web_loop {
        script
            .step(format!("verify recorded loop {name}"))
            .until(loop_written(name))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
    } else {
        script
    }
}

fn picture(world: &mut World, what: &str) {
    // The web recorder uses the primary window's capture slot every frame.
    if world.contains_resource::<LoopProfile>() {
        return;
    }
    // The window gives one screenshot a frame: a picture in the frame of a film
    // frame would leave a gap in the film.
    if world
        .get_resource::<Film>()
        .is_some_and(|film| film.taken < FILM_FRAMES)
    {
        return;
    }
    let stem = world
        .resource::<Flight>()
        .level
        .replace("base/", "")
        .replace("drill_", "");
    shoot(world, &format!("{stem}-{what}.png"));
}

/// The number of the task that is up. The campaign counts its tasks in the
/// variable `beat`; every other level puts them on the board as `task_1`,
/// `task_2`, and the last one is live.
fn the_task(world: &World) -> Option<usize> {
    if world.resource::<Flight>().level.starts_with("base/main_") {
        let Some(VariableLiteral::Number(beat)) =
            world.resource::<NovaEventWorld>().get_variable("beat")
        else {
            return None;
        };
        // Half a number is the quiet before a task, 90 the end.
        return (beat.fract() == 0.0 && (1.0..90.0).contains(beat)).then_some(*beat as usize);
    }
    let board = world.resource::<GameObjectives>();
    match board.objectives.last()?.id.as_str() {
        // The two ranges name their tasks by what they are.
        "target" | "out" => Some(1),
        "orbit" => Some(2),
        "home" => Some(3),
        id => id.strip_prefix("task_")?.parse().ok(),
    }
}

/// One frame of the pilot.
fn fly(world: &mut World, moves: &[Move]) {
    if !kit::playing(world) || world.resource::<ScenarioLoadGate>().is_held() {
        return;
    }
    let dt = world.resource::<Time<Real>>().delta_secs();
    if world.resource::<CurrentOutcome>().0.is_some() {
        let first = world.resource::<Flight>().over == 0.0;
        world.resource_mut::<Flight>().over += dt;
        if first {
            let_go(world, false);
        }
        let mut flight = world.resource_mut::<Flight>();
        if flight.over > 1.5 && flight.shots != usize::MAX {
            flight.shots = usize::MAX;
            picture(world, "won");
        }
        return;
    }
    let Some(player) = the_player(world) else {
        return;
    };
    let task = the_task(world);
    let flight = world.resource::<Flight>();
    let staged: &[(&str, usize)] = match flight.level.as_str() {
        "base/practice_reload" => &[("second_plate", 3)],
        "base/practice_rebind" => &[("scrap_target", 2)],
        "base/practice_turrets" => &[("beside", 2), ("below", 3)],
        "base/practice_railgun" => &[("pair_front", 3), ("pair_back", 3)],
        _ => &[],
    };
    let latest_task = task.unwrap_or(flight.task);
    for &(target, first_task) in staged {
        if latest_task < first_task {
            assert!(
                kit::body_wearing_id(world, target).is_none(),
                "{target} must stay out of reach until task {first_task}"
            );
        }
    }
    let Some(task) = task else {
        // No task is up: the opening scene, or the words after a task.
        let flight = world.resource::<Flight>();
        let waited = flight.quiet;
        if flight.level == "base/main_02_scrapyard" && flight.task == 8 && waited > 1.0 {
            // Undock before the undock task is up: it must still count.
            kit::show(world, PauseStates::Unpaused);
            let docked = world.get::<DockedShip>(player).is_some();
            kit::drive(world, "dock", docked && waited % 1.0 < 0.15);
        } else {
            let_go(world, false);
        }
        let mut flight = world.resource_mut::<Flight>();
        flight.quiet += dt;
        let due = QUIET_SHOTS_AT
            .get(flight.quiet_shots)
            .is_some_and(|at| flight.quiet > *at);
        if due {
            flight.quiet_shots += 1;
            let name = format!("{}-after-{}", flight.task, flight.quiet_shots);
            picture(world, &name);
        }
        let flight = world.resource::<Flight>();
        let (quiet, leaves) = (flight.quiet, flight.hasty && flight.task == 5);
        let (was, last) = (quiet - dt, flight.task == moves.len());
        if last && flight.level == "base/main_03_first_contact" && was.floor() < quiet.floor() {
            log_the_hunters(world, quiet);
        }
        if leaves && world.get::<DockedShip>(player).is_some() {
            kit::show(world, PauseStates::Unpaused);
            kit::drive(world, "dock", quiet % 1.0 < 0.15);
        }
        return;
    };
    if world.resource::<Flight>().task != task {
        // A press can close its task before its key is up again.
        match world.resource::<Flight>().press.map(|press| press.what) {
            Some(PressType::Stroke(key)) => release_key(key)(world),
            Some(PressType::Click(_)) => release_mouse(MouseButton::Left)(world),
            None => {}
        }
    }
    let (on_it, frame, shot) = {
        let mut flight = world.resource_mut::<Flight>();
        if flight.task != task {
            info!(
                "lesson_level: task {task} after {:.1} s on task {}",
                flight.on_it, flight.task
            );
            flight.task = task;
            flight.quiet = 0.0;
            flight.quiet_shots = 0;
            flight.on_it = 0.0;
            flight.frame = 0;
            flight.shots = 0;
            flight.pressed = 0;
            flight.rested = 0.0;
            flight.press = None;
            flight.offer_shown = false;
        }
        flight.on_it += dt;
        flight.rested += dt;
        flight.frame += 1;
        let shot = SHOTS_AT
            .get(flight.shots)
            .is_some_and(|at| flight.on_it > *at);
        flight.shots += usize::from(shot);
        (flight.on_it, flight.frame, shot.then_some(flight.shots))
    };
    let mut step = *moves
        .get(task - 1)
        .unwrap_or_else(|| panic!("lesson_level: the plan has no move for task {task}"));
    if world.resource::<Flight>().hasty && matches!(step, Move::Hold("combat_stance")) {
        step = Move::Wait;
    }
    // A lock that the next task works with goes when the weapons come down.
    let armed = matches!(
        step,
        Move::Scroll | Move::Shoot(..) | Move::LockRed(_) if task > 1
    ) && kit::the_locks(world).0.is_some();
    if frame == 1 {
        let_go(world, armed);
        if !matches!(step, Move::Panes(_) | Move::FitPart(_)) {
            kit::show(world, PauseStates::Unpaused);
        }
    }
    if let Some(shot) = shot {
        picture(world, &format!("{task}-{shot}"));
    }
    let level = world.resource::<Flight>().level.clone();
    if level == "base/main_02_scrapyard" && task < 11 {
        for id in ["yard_sentry", "yard_far_sentry"] {
            let sentry = kit::body_wearing_id(world, id)
                .unwrap_or_else(|| panic!("{id} must stand in the yard from the start"));
            assert_eq!(
                world.get::<Allegiance>(sentry),
                Some(&Allegiance::Neutral),
                "{id} must ignore the ship until it comes into range"
            );
        }
    }
    let watched = match level.as_str() {
        "base/main_02_scrapyard" => task >= 11,
        "base/main_03_first_contact" => true,
        _ => false,
    };
    if watched && (frame == 1 || frame.is_multiple_of(120)) {
        log_the_threats(world, player, task);
    }
    let patience = SLOW_TASKS
        .iter()
        .find(|(slow, _)| *slow == level)
        .map_or(STUCK_SECS, |(_, secs)| *secs);
    if level.starts_with("base/practice_") && on_it > patience {
        if world.resource::<Flight>().stuck == 0.0 {
            picture(world, "stuck");
            log_the_task(world, player, step);
        }
        world.resource_mut::<Flight>().stuck += dt;
        return;
    }
    if on_it < LISTEN {
        return;
    }
    make(world, player, step, on_it, frame);
}

/// Whether a raider has detected the ship and still searches for it.
fn spotted(world: &mut World, player: Entity) -> bool {
    kit::all::<With<AIDetection>>(world)
        .into_iter()
        .filter_map(|raider| world.get::<AIDetection>(raider))
        .any(|detection| detection.alerted_to(player))
}

/// How far the ship is detected, from 0 to 1.
fn suspicion(world: &mut World, player: Entity) -> f32 {
    kit::all::<With<AIDetection>>(world)
        .into_iter()
        .filter_map(|raider| world.get::<AIDetection>(raider))
        .map(|detection| detection.progress_for(player))
        .fold(0.0, f32::max)
}

/// Whether `when` lets the pilot start this leg.
fn leg_is_clear(world: &mut World, player: Entity, when: CrossWhen, leg: usize) -> bool {
    let Some(raiders) = when.get(leg) else {
        return suspicion(world, player) == 0.0;
    };
    raiders.iter().all(|(id, to_station, along)| {
        let Some(raider) = body_of(world, id) else {
            return true;
        };
        let speed = kit::velocity_of(world, raider).z;
        let flies_there = if *to_station {
            speed < -30.0
        } else {
            speed > 30.0
        };
        flies_there && kit::centre_of(world, raider).is_some_and(|at| along.contains(&at.0.z))
    })
}

/// Write down how far the last raiders are while the crew says that it lost
/// them.
fn log_the_hunters(world: &mut World, quiet: f32) {
    let Some(here) = kit::player_at(world) else {
        return;
    };
    for id in ["hunter_1", "hunter_2"] {
        let away = kit::body_wearing_id(world, id)
            .and_then(|body| kit::centre_of(world, body))
            .map(|at| at.0.distance(here.0));
        info!("lesson_level: {quiet:.1} s into the ending, {id} is {away:.0?} m away");
    }
}

/// Write down who has detected the ship and how many torpedoes come at it.
fn log_the_threats(world: &mut World, player: Entity, task: usize) {
    let seen = suspicion(world, player);
    let inbound = kit::all::<With<TorpedoProjectileMarker>>(world).len();
    for raider in kit::all::<With<AIDetection>>(world) {
        let id = world.get::<EntityId>(raider).map(|id| id.0.clone());
        let at = kit::centre_of(world, raider).map(|at| at.0);
        let state = world.get::<AIBehaviorState>(raider).copied();
        let beaten = world.get::<NeutralizedMarker>(raider).is_some();
        info!("lesson_level: {id:?} at {at:?}, {state:?}, beaten {beaten}");
    }
    let sections = kit::section_ids(world).len();
    let rounds: Vec<u32> = kit::parts_of::<SectionAmmo>(world, player)
        .into_iter()
        .filter_map(|gun| world.get::<SectionAmmo>(gun))
        .map(|ammo| ammo.rounds)
        .collect();
    let here = kit::player_at(world).map(|at| at.0);
    info!(
        "lesson_level: task {task}, at {here:?}, detection {:.0} %, {inbound} torpedoes, \
         {sections} sections, {rounds:?} rounds",
        seen * 100.0
    );
}

/// Write down what the task waits for and how things stand, for a lost play.
fn log_the_task(world: &mut World, player: Entity, step: Move) {
    let words = world
        .resource::<GameObjectives>()
        .objectives
        .last()
        .map(|objective| objective.message.clone());
    let speed = kit::velocity_of(world, player).length();
    let here = kit::player_at(world);
    let (red, white) = kit::the_locks(world);
    let named = |lock: Option<Entity>| {
        lock.and_then(|body| world.get::<EntityId>(body))
            .map(|id| id.0.clone())
    };
    let (red, white) = (named(red), named(white));
    let room = world
        .get::<ShipInventory>(player)
        .map(|inventory| inventory.free_g(world.resource::<GameItems>()) / 1_000);
    let canisters = kit::all::<With<CargoCanister>>(world).len();
    let left = match step {
        Move::Shoot(ids, ..) | Move::ShootFromTheBack(ids) | Move::Snipe(ids, _) => ids
            .iter()
            .filter_map(|id| {
                let body = kit::body_wearing_id(world, id)?;
                let beaten = world.get::<NeutralizedMarker>(body).is_some();
                let parts = kit::parts_of::<SectionMarker>(world, body).len();
                Some(format!("{id}: {parts} sections, beaten {beaten}"))
            })
            .collect(),
        _ => Vec::new(),
    };
    error!(
        "lesson_level: STUCK on {words:?}: ship at {here:?}, {speed:.1} m/s, red lock {red:?}, \
         white lock {white:?}, {room:?} kg free, {canisters} canisters, targets {left:?}"
    );
}

/// Let go of every key, and with `armed` keep the weapons raised.
fn let_go(world: &mut World, armed: bool) {
    for key in [
        "main_drive",
        "roll_left",
        "roll_right",
        "rcs_modifier",
        "autopilot_stop",
        "autopilot_goto",
        "autopilot_orbit",
        "autopilot_off",
        "dock",
        "dock_helm",
        "radar_hold",
        "free_look",
        "combat_stance",
    ] {
        kit::release(world, key);
    }
    pull(world, None);
    if !armed {
        kit::rest_the_radar(world);
    }
}

/// Hold this trigger and let go of the others.
fn pull(world: &mut World, trigger: Option<Trigger>) {
    let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
    if trigger == Some(Trigger::Mouse) {
        mouse.press(MouseButton::Left);
    } else {
        mouse.release(MouseButton::Left);
    }
    let down = match trigger {
        Some(Trigger::Burst(key)) => Some(key),
        _ => None,
    };
    let mut keys = world.resource_mut::<ButtonInput<KeyCode>>();
    for key in [KeyCode::KeyR, KeyCode::KeyF, KeyCode::KeyT, KeyCode::KeyV] {
        if down == Some(key) {
            keys.press(key);
        } else {
            keys.release(key);
        }
    }
}

/// The first of `ids` that is not beaten yet, or else the first that still
/// stands: a task can ask for more than a beaten hull.
fn first_left(world: &mut World, ids: &[&str]) -> Option<Entity> {
    let standing: Vec<Entity> = ids
        .iter()
        .filter_map(|id| kit::body_wearing_id(world, id))
        .collect();
    standing
        .iter()
        .find(|body| world.get::<NeutralizedMarker>(**body).is_none())
        .or(standing.first())
        .copied()
}

/// Whether the trigger is down `on_it` seconds into a task.
fn beat_of(on_it: f32) -> bool {
    on_it % 1.6 < 1.2
}

/// The body with this id, or the nearest station for [`HARBOUR`].
fn body_of(world: &mut World, id: &str) -> Option<Entity> {
    if id == HARBOUR {
        kit::nearest_station(world).map(|(station, _)| station)
    } else {
        kit::body_wearing_id(world, id)
    }
}

/// The middle of the port face of `ship` nearest to `from`, and the way it
/// looks, in the world, engine units.
fn port_of(world: &mut World, ship: Entity, from: Vec3) -> Option<(Vec3, Vec3)> {
    kit::parts_of::<DockingSectionMarker>(world, ship)
        .into_iter()
        .filter_map(|port| {
            let pose = world.get::<GlobalTransform>(port)?;
            let way = pose.rotation() * Vec3::NEG_Z;
            Some((pose.translation() + way * 0.5, way))
        })
        .min_by(|one, other| {
            one.0
                .distance_squared(from)
                .total_cmp(&other.0.distance_squared(from))
        })
}

/// Turn the hull until the side that looks along `now` looks along `way`.
/// `side` is that side in the ship's own axes. False while it still turns: the
/// hull keeps its attitude as long as RCS is held, so a turn comes first.
fn point_side(world: &mut World, side: Vec3, way: Vec3, now: Vec3) -> bool {
    if now.dot(way) > 0.985 {
        return true;
    }
    kit::drive(world, "rcs_modifier", false);
    set_look_rotation(world, Quat::from_rotation_arc(side, way));
    false
}

/// Move to `place` on the jets, the hull kept as it stands. The place itself
/// moves at `drift`.
fn slide(world: &mut World, player: Entity, place: Vec3, drift: Vec3, most: f32, frame: u32) {
    kit::drive(world, "rcs_modifier", true);
    let velocity = kit::velocity_of(world, player) - drift;
    let here = kit::player_at(world).map_or(Vec3::ZERO, |at| at.0);
    let turn = world
        .get::<Rotation>(player)
        .map_or(Quat::IDENTITY, |turn| turn.0);
    // Slow enough to stop at the place on every axis at once.
    let wanted = ((place - here) * 0.35).clamp_length_max(most);
    let ask = turn.inverse() * (wanted - velocity);
    let push = |along: f32| {
        if along.abs() > 1.0 {
            along.signum()
        } else {
            0.0
        }
    };
    let mouse = Vec2::new(push(ask.x), push(ask.z)) * SHOVE;
    if mouse != Vec2::ZERO {
        kit::push_the_mouse(world, mouse);
    }
    if push(ask.y) != 0.0 && frame.is_multiple_of(4) {
        kit::turn_the_wheel(world, push(ask.y));
    }
}

/// Say what the hull docked with is, when it gives no refurbishment quote.
fn log_the_partner(world: &mut World, player: Entity) {
    let Some(partner) = world
        .get::<DockedShip>(player)
        .and_then(|docked| world.get::<DockingConnection>(docked.connection))
        .map(|dock| {
            if dock.first_ship == player {
                dock.second_ship
            } else {
                dock.first_ship
            }
        })
    else {
        info!("lesson_level: no quote: not docked");
        return;
    };
    let wears: Vec<String> = world
        .inspect_entity(partner)
        .map(|parts| {
            parts
                .map(|(_, part)| part.name().shortname().to_string())
                .collect()
        })
        .unwrap_or_default();
    let hurt: Vec<String> = kit::parts_of::<SectionMarker>(world, partner)
        .into_iter()
        .filter_map(|part| {
            let health = world.get::<Health>(part)?;
            let id = world.get::<EntityId>(part)?;
            (health.current < health.max)
                .then(|| format!("{} {}/{}", id.0, health.current, health.max))
        })
        .collect();
    info!("lesson_level: no quote: the partner wears {wears:?}; hurt sections {hurt:?}");
}

/// Say what keeps each station worker from being on offer.
fn log_the_workers(world: &mut World) {
    let mut workers = world.query::<(
        &GeneratedBodyId,
        &StationAssignment,
        Option<&ShipHelmOrder>,
        Has<DockedShip>,
        Option<&ShipInventory>,
        Option<&ShipCredits>,
        &GlobalTransform,
        (Has<AISpaceshipMarker>, Has<NeutralizedMarker>),
    )>();
    let mut stations =
        world.query_filtered::<(&GeneratedBodyId, &GlobalTransform), With<StationMarker>>();
    for (id, assignment, order, docked, hold, credits, at, (flown, dead)) in workers.iter(world) {
        let off = stations
            .iter(world)
            .find(|(station, _)| **station == assignment.station)
            .map(|(_, station)| {
                Meters::from_engine(at.translation().distance(station.translation())).0
            });
        info!(
            "lesson_level: worker {id}: {off:?} m off, flown {flown}, dead {dead}, {:?}, order {}, \
             docked {docked}, empty {}, {} cr",
            assignment.run,
            order.is_some(),
            hold.is_none_or(ShipInventory::is_empty),
            credits.map_or(0, |credits| credits.0),
        );
    }
}

/// Whether the verb behind the button `name` would do its work now. The kit
/// presses a button that the page hides too, and these two then do nothing.
fn is_offered(world: &mut World, player: Entity, name: &str) -> bool {
    match name {
        "HullSosCall" => rescue_quote(world, player).is_some_and(|quote| quote.unfixed.is_empty()),
        "InventoryRefurbishButton" => {
            let Some(quote) = refurbishment_quote(world, player) else {
                log_the_partner(world, player);
                return false;
            };
            let short: Vec<_> = quote
                .fit
                .parts
                .iter()
                .filter(|(item, count)| quote.hold.count(item) < **count)
                .collect();
            if !short.is_empty() {
                info!("lesson_level: the cargo is short for the refurbishment: {short:?}");
            }
            info!(
                "lesson_level: the refurbishment asks for {:?}",
                quote.fit.parts
            );
            short.is_empty() && !quote.fleet_full && !quote.stripping
        }
        _ => true,
    }
}

/// One press in the panes, by the mouse or by a key. Called each frame, and
/// true on the frame its effect shows.
fn press_tab(world: &mut World, player: Entity, tab: Tab, frame: u32) -> bool {
    if let Some(press) = world.resource::<Flight>().press {
        return carry_on(world, press) && !matches!(tab, Tab::Pane(_) | Tab::Close);
    }
    let screen = *world.resource::<State<PauseStates>>().get();
    let shown = (screen == PauseStates::Interface).then(|| *world.resource::<InterfacePaneType>());
    match tab {
        Tab::Pane(pane) if shown == Some(pane) => return true,
        Tab::Close if shown.is_none() => return true,
        // A wide window shows the lists side by side and has no switch.
        Tab::Button(name)
            if name.starts_with("InventoryList-")
                && shown.is_some()
                && named_button(world, |called| called == name).is_none() =>
        {
            return true;
        }
        _ => {}
    }
    if !frame.is_multiple_of(LOOK_EVERY) {
        return false;
    }
    let what = match tab {
        Tab::Pane(_) if shown.is_none() => Some(PressType::Stroke(KeyCode::Tab)),
        Tab::Close => Some(PressType::Stroke(KeyCode::Tab)),
        Tab::Key(key) => Some(PressType::Stroke(key)),
        _ => tab_button(world, player, tab).map(PressType::Click),
    };
    let Some(what) = what else {
        if frame.is_multiple_of(LOOK_EVERY * 6) {
            info!("lesson_level: nothing to press yet for {tab:?}");
        }
        assert!(
            world.resource::<Flight>().rested < GIVE_UP,
            "lesson_level: {tab:?} never came, so the level cannot be won this way"
        );
        return false;
    };
    if let PressType::Click(button) = what {
        if !bring_into_view(world, button) {
            return false;
        }
    }
    let mut flight = world.resource_mut::<Flight>();
    flight.landed = None;
    flight.press = Some(Press { what, frame: 0 });
    false
}

/// The next frame of `press`. True when the game took it.
fn carry_on(world: &mut World, press: Press) -> bool {
    let frame = press.frame + 1;
    world.resource_mut::<Flight>().press = Some(Press { frame, ..press });
    match press.what {
        PressType::Stroke(key) => {
            match frame {
                1 => press_key(key)(world),
                5 => release_key(key)(world),
                12 => {
                    world.resource_mut::<Flight>().press = None;
                    return true;
                }
                _ => {}
            }
            false
        }
        PressType::Click(button) => {
            if world.resource::<Flight>().landed == Some(button) {
                world.resource_mut::<Flight>().press = None;
                return true;
            }
            match frame {
                1 => {
                    if let Some(rect) = rect_of(world, button) {
                        move_cursor(rect.center())(world);
                    }
                }
                5 => {
                    log_what_covers(world, button);
                    press_mouse(MouseButton::Left)(world);
                }
                9 => release_mouse(MouseButton::Left)(world),
                16 => {
                    let gone = world.get_entity(button).is_err();
                    warn!("lesson_level: MISSED CLICK on {button}, rebuilt under it: {gone}");
                    world.resource_mut::<Flight>().press = None;
                }
                _ => {}
            }
            false
        }
    }
}

/// The box of a node in the pixels the pointer moves in.
fn rect_of(world: &World, node: Entity) -> Option<Rect> {
    let place = world.get::<bevy::ui::UiGlobalTransform>(node)?;
    let computed = world.get::<ComputedNode>(node)?;
    let scale = computed.inverse_scale_factor() * world.resource::<UiScale>().0;
    let rect = Rect::from_center_size(place.translation * scale, computed.size() * scale);
    (rect.width() > 0.0 && rect.height() > 0.0).then_some(rect)
}

/// Whether the middle of `button` can be pointed at. When its scroll box hides
/// it, turns the wheel over the box and answers false.
fn bring_into_view(world: &mut World, button: Entity) -> bool {
    let Some(rect) = rect_of(world, button) else {
        return false;
    };
    let mut at = world.get::<ChildOf>(button).map(ChildOf::parent);
    while let Some(here) = at {
        let scrolls = world
            .get::<Node>(here)
            .is_some_and(|node| node.overflow.y == OverflowAxis::Scroll);
        if let Some(view) = rect_of(world, here).filter(|_| scrolls) {
            if !view.contains(rect.center()) {
                // The wheel scrolls only what the pointer hovers; anywhere else it
                // zooms the ship view. The hover comes after the move, and not
                // while a message box lies over the scroll box.
                if !is_hovered(world, here) {
                    move_cursor(view.center())(world);
                    return false;
                }
                info!("lesson_level: scrolls {button} into view: {rect:?} in {view:?}");
                scroll_pixels(view.center().y - rect.center().y)(world);
                return false;
            }
        }
        at = world.get::<ChildOf>(here).map(ChildOf::parent);
    }
    let seen = Rect::from_corners(Vec2::ZERO, Vec2::new(1920.0, 1080.0));
    if !seen.contains(rect.center()) {
        warn!("lesson_level: OUT OF REACH of the mouse: {button} at {rect:?}");
        return false;
    }
    true
}

/// What the mouse pointer is over.
fn hovered(world: &World) -> Vec<Entity> {
    world
        .resource::<bevy::picking::hover::HoverMap>()
        .get(&bevy::picking::pointer::PointerId::Mouse)
        .map(|hits| hits.keys().copied().collect())
        .unwrap_or_default()
}

/// Whether the pointer is over `node` or something in it.
fn is_hovered(world: &World, node: Entity) -> bool {
    hovered(world).into_iter().any(|hit| {
        std::iter::successors(Some(hit), |at| {
            world.get::<ChildOf>(*at).map(ChildOf::parent)
        })
        .any(|at| at == node)
    })
}

/// Say what the pointer is over when it is not `button`.
fn log_what_covers(world: &World, button: Entity) {
    if !is_hovered(world, button) {
        let names: Vec<_> = hovered(world)
            .into_iter()
            .map(|hit| world.get::<Name>(hit))
            .collect();
        warn!("lesson_level: the pointer is not over {button} but over {names:?}");
    }
}

/// The button on show with this name.
fn named_button(world: &mut World, wanted: impl Fn(&str) -> bool) -> Option<Entity> {
    let found: Vec<Entity> = world
        .query_filtered::<(Entity, &Name, &InheritedVisibility), (
            With<bevy::ui_widgets::Button>,
            Without<bevy::ui::InteractionDisabled>,
        )>()
        .iter(world)
        .filter(|(_, name, seen)| wanted(name.as_str()) && seen.get())
        .map(|(entity, ..)| entity)
        .collect();
    found
        .into_iter()
        .find(|button| rect_of(world, *button).is_some())
}

/// The button on show that reads `text`.
fn labelled_button(world: &mut World, text: &str) -> Option<Entity> {
    let labels: Vec<Entity> = world
        .query::<(Entity, &Text, &InheritedVisibility)>()
        .iter(world)
        .filter(|(_, reads, seen)| reads.0 == text && seen.get())
        .map(|(entity, ..)| entity)
        .collect();
    labels.into_iter().find_map(|label| {
        std::iter::successors(Some(label), |at| {
            world.get::<ChildOf>(*at).map(ChildOf::parent)
        })
        .find(|at| world.get::<bevy::ui_widgets::Button>(*at).is_some())
        .filter(|button| rect_of(world, *button).is_some())
    })
}

/// The button that `tab` names, once it is there to be clicked.
fn tab_button(world: &mut World, player: Entity, tab: Tab) -> Option<Entity> {
    match tab {
        Tab::Pane(pane) => {
            let name = format!("InterfaceTab{pane:?}");
            named_button(world, |called| called == name)
        }
        Tab::Button(name) => {
            let name = match name {
                "InventoryRefurbishButton" if world.resource::<Flight>().strip => {
                    "InventoryStripButton"
                }
                name => name,
            };
            if !is_offered(world, player, name) {
                return None;
            }
            let button = named_button(world, |called| called == name)?;
            if matches!(name, "InventoryRefurbishButton" | "InventoryStripButton")
                && !std::mem::replace(&mut world.resource_mut::<Flight>().offer_shown, true)
            {
                // The button as the player finds it, before the press.
                picture(world, "offer");
                return None;
            }
            Some(button)
        }
        Tab::First(prefix) => named_button(world, |called| called.starts_with(prefix)),
        Tab::Reads(text) => {
            let button = labelled_button(world, text);
            if text == "FOR HIRE" && button.is_none() {
                log_the_workers(world);
            }
            button
        }
        Tab::Accept(title) => {
            let mut at = world
                .query::<(Entity, &Text)>()
                .iter(world)
                .find(|(_, text)| text.0.starts_with(title))
                .map(|(entity, _)| entity);
            let mut row = None;
            while let (Some(here), None) = (at, &row) {
                row = world
                    .get::<Name>(here)
                    .and_then(|name| name.as_str().strip_prefix("JobsAvailableRow-"))
                    .map(|row| format!("JobAccept-{row}"));
                at = world.get::<ChildOf>(here).map(ChildOf::parent);
            }
            let row = row?;
            named_button(world, |called| called == row)
        }
        Tab::WorstSection => {
            let worst = kit::section_ids(world)
                .into_iter()
                .filter_map(|id| {
                    let (now, full) = kit::own_health(world, &id)?;
                    Some((id, now / full))
                })
                .min_by(|one, other| one.1.total_cmp(&other.1));
            let code = worst.and_then(|(id, _)| {
                design_section_code(world.get::<ShipDesignSections>(player)?, &id)
            })?;
            let name = format!("HullSection-{code}");
            named_button(world, |called| called == name)
        }
        Tab::Lost(id) | Tab::Rebuild(id) => {
            let code = design_section_code(world.get::<ShipDesignSections>(player)?, id)?;
            let name = match tab {
                Tab::Lost(_) => format!("HullLost-{code}"),
                _ => format!("HullRebuild-{code}"),
            };
            named_button(world, |called| called == name)
        }
        Tab::Blip(id) => {
            let body = kit::body_wearing_id(world, id);
            let mut contacts = SystemState::<MapContacts>::new(world);
            let code = contacts
                .get(world)
                .expect("the map contacts are queries only")
                .collect()
                .into_iter()
                .find(|contact| Some(contact.entity) == body)
                .map(|contact| contact.code)?;
            labelled_button(world, &code)
        }
        Tab::Key(_) | Tab::Close => None,
    }
}

fn make(world: &mut World, player: Entity, step: Move, on_it: f32, frame: u32) {
    let velocity = kit::velocity_of(world, player);
    let here = kit::player_at(world).map_or(Vec3::ZERO, |at| at.0);
    match step {
        Move::Wait => {}
        Move::Burn => kit::drive(world, "main_drive", true),
        Move::Look(held) => {
            if let Some(action) = held {
                kit::drive(world, action, true);
            }
            let way = if on_it % 4.0 < 2.0 { 1.0 } else { -1.0 };
            world.write_message(bevy::input::mouse::MouseMotion {
                delta: Vec2::new(LOOK_PIXELS * way, 0.0),
            });
        }
        Move::Park(place, radius) => {
            let gap = place - here;
            if gap.length() > radius * 0.6 {
                let speed = (gap.length() / 10.0).clamp(15.0, 90.0);
                let change = gap.normalize_or_zero() * speed - velocity;
                burn_along(world, player, change, change.length() > 4.0);
            } else {
                kit::drive(world, "main_drive", false);
                make(world, player, Move::Press("autopilot_stop"), on_it, frame);
            }
        }
        Move::Brake => burn_along(world, player, -velocity, velocity.length() > 3.0),
        Move::Reach(place, speed) => {
            let wanted = (place - here).normalize_or_zero() * speed;
            let change = wanted - velocity;
            burn_along(world, player, change, change.length() > 4.0);
        }
        Move::SlideThenRoute(places, speed) => {
            if world.resource::<Flight>().pressed > 0 {
                make(world, player, Move::Route(places, speed), on_it, frame);
            } else if places[0].distance(here) > 20.0 {
                slide(world, player, places[0], Vec3::ZERO, 21.0, frame);
            } else {
                kit::drive(world, "rcs_modifier", false);
                world.resource_mut::<Flight>().pressed = 1;
            }
        }
        Move::Sneak(places, speed, when) => {
            let leg = world.resource::<Flight>().pressed;
            let place = places[leg.min(places.len() - 1)];
            if leg + 1 >= places.len() {
                make(world, player, Move::Reach(place, speed), on_it, frame);
                return;
            }
            let gap = place - here;
            if gap.length() > 60.0 && !spotted(world, player) {
                let wanted = gap.normalize() * (gap.length() / 9.0).clamp(12.0, speed);
                let change = wanted - velocity;
                burn_along(world, player, change, change.length() > 4.0);
                world.resource_mut::<Flight>().rested = 0.0;
                return;
            }
            kit::drive(world, "main_drive", false);
            if velocity.length() > 2.0 && !spotted(world, player) {
                make(world, player, Move::Press("autopilot_stop"), on_it, frame);
                return;
            }
            kit::drive(world, "autopilot_stop", false);
            let found = spotted(world, player);
            if found && gap.length() > ROUTE_NEAR {
                world.resource_mut::<Flight>().rested = 0.0;
                make(world, player, Move::Reach(place, speed), on_it, frame);
                return;
            }
            let hidden = world.resource::<Flight>().rested;
            let (least, most) = HIDE_SECS;
            if found || hidden > most || hidden > least && leg_is_clear(world, player, when, leg) {
                info!("lesson_level: left cover {leg} at {on_it:.1} s after {hidden:.1} s in it");
                let mut flight = world.resource_mut::<Flight>();
                flight.pressed += 1;
                flight.rested = 0.0;
            }
        }
        Move::Route(places, speed) => {
            let leg = world.resource::<Flight>().pressed;
            let Some(place) = places.get(leg).or(places.last()) else {
                return;
            };
            if place.distance(here) < ROUTE_NEAR && leg + 1 < places.len() {
                world.resource_mut::<Flight>().pressed += 1;
                info!("lesson_level: route point {leg} at {on_it:.1} s");
            }
            make(world, player, Move::Reach(*place, speed), on_it, frame);
        }
        Move::Cancel => {
            let flying = world.get::<Autopilot>(player).is_some();
            kit::drive(
                world,
                "autopilot_off",
                flying && on_it > READ && on_it % 1.0 < 0.15,
            );
        }
        Move::HearAndUndock(messages) => {
            if on_it > f32::from(messages) * READ {
                make(world, player, Move::Press("dock"), on_it, frame);
            }
        }
        Move::CastOffAndGoto(id) => {
            if world.get::<DockedShip>(player).is_some() {
                kit::drive(world, "dock", on_it % 1.0 < 0.15);
                return;
            }
            kit::drive(world, "dock", false);
            if kit::the_locks(world).1 != body_of(world, id) {
                make(world, player, Move::Lock(id), on_it, frame);
            } else {
                kit::rest_the_radar(world);
                make(world, player, Move::Press("autopilot_goto"), on_it, frame);
            }
        }
        Move::Lock(id) => {
            let body = body_of(world, id);
            // Looked at first, so the gesture starts with the body in the ring.
            kit::reach_for(world, body, false, on_it > LISTEN + 1.0);
        }
        // The same key again takes a running order back.
        Move::Press(action) => {
            // A held orbit never ends by itself: GOTO takes over from it.
            let flying = world.get::<Autopilot>(player).is_some_and(|order| {
                action != "autopilot_goto" || !matches!(order.action, AutopilotAction::Orbit { .. })
            });
            kit::drive(world, action, on_it % 1.0 < 0.15 && !flying);
        }
        Move::PressFacing(action, id) => {
            let body = body_of(world, id);
            kit::reach_for(world, body, false, false);
            // The camera takes a moment to come round.
            if on_it > 2.0 {
                make(world, player, Move::Press(action), on_it, frame);
            }
        }
        Move::Hold(action) => kit::drive(world, action, true),
        Move::Match => {
            kit::drive(world, "rcs_modifier", true);
            // A second press turns a running MATCH off.
            let flying = world.get::<Autopilot>(player).is_some();
            kit::drive(world, "autopilot_stop", !flying && on_it % 1.0 < 0.15);
        }
        Move::Slide(place) => slide(world, player, place, Vec3::ZERO, 21.0, frame),
        Move::Trail(ids, speed) => {
            let next = ids.iter().find_map(|id| kit::body_wearing_id(world, id));
            if let Some(place) = next.and_then(|body| kit::centre_of(world, body)) {
                make(world, player, Move::Reach(place.0, speed), on_it, frame);
            }
        }
        Move::LockRed(id) => {
            let body = kit::body_wearing_id(world, id);
            let locked = kit::the_locks(world).0;
            let search = locked.is_none() || locked != body;
            kit::reach_for(world, body, true, search && on_it > LISTEN + 1.0);
        }
        Move::Seek(id) => {
            let body = kit::body_wearing_id(world, id);
            kit::reach_for(world, body, false, on_it > LISTEN + 1.0);
            kit::drive(world, "main_drive", velocity.length() < 160.0);
        }
        Move::Scroll => {
            kit::drive(world, "combat_stance", true);
            // One notch a time: this frame is the first of a beat.
            let step = world.resource::<Time>().delta_secs();
            if on_it % 0.7 < step {
                kit::turn_the_wheel(world, 1.0);
            }
        }
        Move::Empty => {
            let shooting = on_it < LISTEN + 5.0;
            kit::drive(world, "combat_stance", shooting);
            pull(
                world,
                (shooting && on_it > LISTEN + 1.0).then_some(Trigger::Mouse),
            );
        }
        Move::Shoot(ids, trigger, lock) => {
            let body = first_left(world, ids);
            let locked = kit::the_locks(world).0;
            let search = lock && (locked.is_none() || locked != body);
            kit::reach_for(world, body, true, search && on_it > LISTEN + 0.6);
            if !lock {
                point_the_crosshair(world, body, here);
            }
            let ready = on_it > LISTEN + 1.5 && !search && beat_of(on_it);
            pull(world, ready.then_some(trigger));
        }
        Move::ShootParts(id, wanted) => {
            let body = kit::body_wearing_id(world, id);
            let search = body.is_none() || kit::the_locks(world).0 != body;
            kit::reach_for(world, body, true, search && on_it > LISTEN + 0.6);
            let part = world
                .get::<ComponentLock>(player)
                .and_then(|lock| lock.section)
                .and_then(|part| world.get::<EntityId>(part));
            let on_part = part.is_some_and(|part| wanted.contains(&part.0.as_str()));
            // One notch a time: this frame is the first of a beat.
            let step = world.resource::<Time>().delta_secs();
            if !search && !on_part && on_it % 0.7 < step {
                kit::turn_the_wheel(world, 1.0);
            }
            let ready = !search && on_part && on_it > LISTEN + 1.5 && beat_of(on_it);
            pull(world, ready.then_some(Trigger::Mouse));
        }
        Move::ShootFromTheBack(ids) => {
            let Some(body) = first_left(world, ids) else {
                return;
            };
            let target = kit::centre_of(world, body).map_or(Vec3::ZERO, |at| at.0);
            // Four seconds to roll with the weapons down, then eight to lock and
            // to shoot.
            if on_it % 12.0 < 4.0 {
                pull(world, None);
                kit::drive(world, "combat_stance", false);
                let back = (target - here).normalize_or(Vec3::Y);
                let bow = back.any_orthonormal_vector();
                set_look_rotation(world, Transform::IDENTITY.looking_to(bow, back).rotation);
            } else {
                let search = kit::the_locks(world).0 != Some(body);
                kit::reach_for(world, Some(body), true, search);
                let ready = !search && on_it % 12.0 > 5.2 && beat_of(on_it);
                pull(world, ready.then_some(Trigger::Mouse));
            }
        }
        Move::Snipe(ids, key) => {
            let Some(body) = first_left(world, ids) else {
                pull(world, None);
                return;
            };
            // A slug keeps the speed of the ship: at rest first.
            if velocity.length() > 3.0 {
                pull(world, None);
                kit::drive(world, "combat_stance", false);
                burn_along(world, player, -velocity, true);
                return;
            }
            // Seven seconds to point the bow, then seven for the charge. A
            // raised weapon takes the mouse off the hull, which holds.
            let into = (on_it - LISTEN) % 14.0;
            if into < 7.0 {
                pull(world, None);
                kit::drive(world, "combat_stance", false);
                let muzzle = kit::parts_of::<RailgunSectionMarker>(world, player)
                    .first()
                    .and_then(|gun| world.get::<GlobalTransform>(*gun))
                    .map(GlobalTransform::translation);
                let target = kit::centre_of(world, body).map(Meters3::to_engine);
                if let (Some(muzzle), Some(target)) = (muzzle, target) {
                    let way = target - muzzle;
                    set_look_rotation(world, Transform::IDENTITY.looking_to(way, Vec3::Y).rotation);
                }
            } else {
                kit::drive(world, "combat_stance", true);
                let down = (8.0..8.4).contains(&into);
                if down && into - world.resource::<Time>().delta_secs() < 8.0 {
                    let left = kit::parts_of::<SectionMarker>(world, body).len();
                    let computers = kit::parts_of::<ControllerSectionMarker>(world, body).len();
                    info!("lesson_level: shot at {left} sections, {computers} computers");
                }
                pull(world, down.then_some(Trigger::Burst(key)));
            }
        }
        Move::Dock(id) => {
            let Some(partner) = body_of(world, id) else {
                return;
            };
            // Still on the port of the last task.
            if world.get::<DockedShip>(player).is_some() {
                kit::drive(world, "dock", on_it % 1.0 < 0.15);
                return;
            }
            if kit::the_locks(world).1 != Some(partner) {
                // The camera does not turn to the partner while RCS is held.
                kit::drive(world, "rcs_modifier", false);
                kit::drive(world, "main_drive", false);
                kit::reach_for(world, Some(partner), false, on_it > LISTEN + 1.0);
                return;
            }
            kit::rest_the_radar(world);
            let drift = kit::velocity_of(world, partner);
            let from = Meters3(here).to_engine();
            let (Some((face, looks)), Some((own, own_way))) =
                (port_of(world, partner, from), port_of(world, player, from))
            else {
                return;
            };
            // From far off, first to a place in front of the port, and round
            // the hull when the port looks the other way.
            let off = own - face;
            // Measured from the middle of the ship: a turn swings the port
            // through many meters and must not bring this leg back.
            let out = from - face;
            if out.length() > 30.0 || out.dot(looks) < 1.0 {
                let aside = if off.dot(looks) < 6.0 {
                    (off - looks * off.dot(looks)).normalize_or(looks.any_orthonormal_vector())
                        * 30.0
                } else {
                    Vec3::ZERO
                };
                let way = Meters3::from_engine(face + looks * 16.0 + aside - own).0;
                let wanted = way.normalize_or_zero() * (way.length() * 0.1).clamp(8.0, 70.0);
                let change = wanted + drift - velocity;
                burn_along(world, player, change, change.length() > 4.0);
                return;
            }
            // Too fast to turn here: brake on the main drives.
            let brake = drift - velocity;
            if brake.length() > 16.0 {
                burn_along(world, player, brake, true);
                return;
            }
            kit::drive(world, "main_drive", false);
            let Some(turn) = world.get::<Rotation>(player).map(|turn| turn.0) else {
                return;
            };
            let ahead = off.dot(looks);
            let beside = (off - looks * ahead).length();
            if frame.is_multiple_of(240) {
                info!(
                    "lesson_level: port {ahead:.2} ahead, {beside:.2} beside, facing {:.3}",
                    own_way.dot(-looks)
                );
            }
            let local = turn.inverse() * own_way;
            if !point_side(world, local, -looks, own_way) {
                return;
            }
            // In line first, seven cells off, then straight in.
            let gap = if beside < 0.6 && own_way.dot(-looks) > 0.98 {
                0.4
            } else {
                7.0
            };
            let shift = Meters3::from_engine(face + looks * gap - own);
            slide(world, player, here + shift.0, drift, 14.0, frame);
            // A recessed port can accept the ship before the hull can move any closer.
            let dock = on_it % 1.0 < 0.15
                && world
                    .run_system_once(move |ports: DockingPorts| {
                        ports.best_candidate(player, partner).is_some()
                    })
                    .expect("lesson_level: query the docking ports");
            kit::drive(world, "dock", dock);
        }
        Move::Mine(id) => {
            if world.get::<DockedShip>(player).is_some() {
                kit::drive(world, "dock", on_it % 1.0 < 0.15);
                return;
            }
            let Some(rock) = kit::body_wearing_id(world, id) else {
                return;
            };
            let to = kit::centre_of(world, rock).map_or(Vec3::ZERO, |at| at.0) - here;
            let reach = world.get::<BodyRadius>(rock).map_or(0.0, |radius| radius.0);
            let far = to.length() - Meters::from_engine(reach).get() - MINING_GAP;
            let wanted = to.normalize_or_zero() * (far * 0.2).clamp(0.0, 40.0);
            let close = far < 12.0;
            if close && velocity.length() > 1.0 && !pulling(world) {
                // STOP brings it to rest: a drifting nose leaves its hole.
                kit::drive(world, "main_drive", false);
                kit::drive(world, "autopilot_stop", on_it % 2.0 < 0.15);
            } else if close || pulling(world) {
                kit::drive(world, "main_drive", false);
                kit::drive(world, "autopilot_stop", false);
                set_look_rotation(world, Transform::IDENTITY.looking_to(to, Vec3::Y).rotation);
                pull(world, Some(Trigger::Burst(KeyCode::KeyV)));
            } else {
                let change = wanted - velocity;
                burn_along(world, player, change, change.length() > 3.0);
            }
        }
        Move::MissThenMine(id) => {
            if on_it < MISS_SECS {
                pull(world, Some(Trigger::Burst(KeyCode::KeyV)));
            } else if on_it < MISS_SECS + 0.5 {
                // A held beam tells `Mine` that the ship is in reach already.
                pull(world, None);
            } else {
                make(world, player, Move::Mine(id), on_it, frame);
            }
        }
        Move::MineAndScoop(id) => {
            if kit::all::<With<CargoCanister>>(world).is_empty() {
                // `Scoop` holds this key, and a ship in RCS does not turn.
                kit::drive(world, "rcs_modifier", false);
                make(world, player, Move::Mine(id), on_it, frame);
            } else {
                pull(world, None);
                make(world, player, Move::Scoop, on_it, frame);
            }
        }
        Move::Scoop => {
            let from = Meters3(here).to_engine();
            let nearest = kit::all::<With<CargoCanister>>(world)
                .into_iter()
                .filter_map(|canister| Some(world.get::<GlobalTransform>(canister)?.translation()))
                .min_by(|one, other| {
                    one.distance_squared(from)
                        .total_cmp(&other.distance_squared(from))
                });
            let (Some(canister), Some((_, looks))) = (nearest, kit::mouth(world, player)) else {
                return;
            };
            let Some(turn) = world.get::<Rotation>(player).map(|turn| turn.0) else {
                return;
            };
            let way = (canister - from).normalize_or(Vec3::NEG_Z);
            if !point_side(world, looks, way, turn * looks) {
                return;
            }
            // The door pulls the canister in from here on: hold still for it.
            let place = if canister.distance(from) < 9.0 {
                here
            } else {
                Meters3::from_engine(canister - way * 5.0).0
            };
            slide(world, player, place, Vec3::ZERO, 30.0, frame);
        }
        Move::FitPart(card) => fit_part(world, player, card, frame),
        Move::Panes(tabs) => {
            let (next, rested) = {
                let flight = world.resource::<Flight>();
                (flight.pressed, flight.rested)
            };
            if rested < PRESS_EVERY {
                return;
            }
            let Some(tab) = tabs.get(next) else {
                return;
            };
            if press_tab(world, player, *tab, frame) {
                info!("lesson_level: pressed {next}: {tab:?}");
                let task = world.resource::<Flight>().task;
                picture(world, &format!("{task}-press{next}"));
                let mut flight = world.resource_mut::<Flight>();
                flight.rested = 0.0;
                flight.pressed += 1;
            }
        }
        Move::Wings(degrees) => {
            // Half a turn of the wings is no turn at all for a gap.
            let off = |up: Vec3| {
                let off = (degrees - up.x.atan2(up.y).to_degrees()).rem_euclid(180.0);
                if off > 90.0 {
                    off - 180.0
                } else {
                    off
                }
            };
            // The keys roll the look, and the hull comes after it. So the keys
            // stop on the look, and the thrust waits for the hull.
            let look = world
                .query_filtered::<&PointRotationOutput, With<SpaceshipRotationInputActiveMarker>>()
                .iter(world)
                .next()
                .map_or(Quat::IDENTITY, |look| look.0);
            let left = off(look * Vec3::Y);
            let there = left.abs() < 4.0;
            // The roll keys do nothing while RCS is held.
            kit::drive(world, "rcs_modifier", false);
            kit::drive(world, "roll_right", !there && left > 0.0);
            kit::drive(world, "roll_left", !there && left < 0.0);
            let hull = world
                .get::<Rotation>(player)
                .map_or(Vec3::Y, |turn| turn.0 * Vec3::Y);
            if !there || off(hull).abs() > 6.0 {
                kit::drive(world, "main_drive", false);
                return;
            }
            // The gaps stand in one line down -Z. The nose goes back to that
            // line, with the wings left as they are.
            let ahead = Vec3::new(-here.x, -here.y, -300.0).normalize();
            let turn = Quat::from_rotation_arc(look * Vec3::NEG_Z, ahead);
            set_look_rotation(world, turn * look);
            let slow = kit::velocity_of(world, player).length() < SLOT_SPEED;
            kit::drive(world, "main_drive", slow);
        }
    }
}

/// Put the gun crosshair on `body`. With no lock the turrets aim along the
/// look from the middle of the ship, which is not the centre of the screen. The
/// aim is the living section nearest to the centre: a body can be hollow there.
fn point_the_crosshair(world: &mut World, body: Option<Entity>, here: Vec3) {
    let Some(body) = body else {
        return;
    };
    let Some(centre) = kit::centre_of(world, body).map(Meters3::to_engine) else {
        return;
    };
    let nearest = kit::parts_of::<SectionMarker>(world, body)
        .into_iter()
        .filter_map(|part| Some(world.get::<GlobalTransform>(part)?.translation()))
        .min_by(|one, other| {
            one.distance_squared(centre)
                .total_cmp(&other.distance_squared(centre))
        });
    let way = Meters3::from_engine(nearest.unwrap_or(centre)).0 - here;
    set_look_rotation(world, Transform::IDENTITY.looking_to(way, Vec3::Y).rotation);
}

/// Take the part in hand, then point at one socket after the other and click
/// at the first where it fits.
fn fit_part(world: &mut World, player: Entity, card: &'static str, frame: u32) {
    let (next, rested) = {
        let flight = world.resource::<Flight>();
        (flight.pressed, flight.rested)
    };
    if let Some(tab) = take_the_part(card).get(next) {
        if rested < PRESS_EVERY {
            return;
        }
        if press_tab(world, player, *tab, frame) {
            info!("lesson_level: pressed {next}: {tab:?}");
            let mut flight = world.resource_mut::<Flight>();
            flight.rested = 0.0;
            flight.pressed += 1;
        }
        return;
    }
    if hull_ghost_aim(world).is_some_and(|(.., fits)| fits) {
        if !world.resource::<Flight>().offer_shown {
            world.resource_mut::<Flight>().offer_shown = true;
            picture(world, "fits");
        }
        // A click over some frames: down, then up.
        match frame % 20 {
            8 => press_mouse(MouseButton::Left)(world),
            12 => release_mouse(MouseButton::Left)(world),
            _ => {}
        }
        return;
    }
    release_mouse(MouseButton::Left)(world);
    if frame % AIM_FRAMES == 2 {
        release_key(KeyCode::KeyF)(world);
    }
    if !frame.is_multiple_of(AIM_FRAMES) {
        return;
    }
    // A part that is refused at a point may fit there on another side.
    if hull_ghost_aim(world).is_some() && world.resource::<Flight>().turned < PART_SIDES {
        press_key(KeyCode::KeyF)(world);
        world.resource_mut::<Flight>().turned += 1;
        return;
    }
    let Some(design) = world.get::<ShipDesignSections>(player) else {
        return;
    };
    let sockets: Vec<Vec3> = design
        .0
        .iter()
        .flat_map(|section| {
            section.config.base.link_points.iter().map(|point| {
                let (socket, _) = link_point_pose(section.position, section.rotation, point);
                // On the face of the section, beside the socket.
                socket.lerp(section.position, 0.15)
            })
        })
        .collect();
    // Neighbours in the list are points of one section, often all refused.
    let aim = sockets[(next - TAKE_PRESSES) * SOCKET_STRIDE % sockets.len()];
    let mut flight = world.resource_mut::<Flight>();
    flight.pressed += 1;
    flight.turned = 0;
    let pixel = hull_view_window_px(world, aim);
    let tried = next - TAKE_PRESSES;
    if tried.is_multiple_of(sockets.len()) {
        info!(
            "lesson_level: aims at {} points of the ship, the first at {pixel:?}; the ghost is at {:?}",
            sockets.len(),
            hull_ghost_aim(world),
        );
    }
    if let Some(pixel) = pixel {
        move_cursor(pixel)(world);
    }
}

/// Turn the nose along `way`, and thrust while it points there and `more`.
///
/// It lets go of RCS first: the hull keeps its attitude as long as RCS is held,
/// so a ship that slid past its port could never turn to brake.
fn burn_along(world: &mut World, player: Entity, way: Vec3, more: bool) {
    kit::drive(world, "rcs_modifier", false);
    let Some(way) = way.try_normalize() else {
        kit::drive(world, "main_drive", false);
        return;
    };
    if more {
        let up = if way.y.abs() > 0.95 { Vec3::X } else { Vec3::Y };
        set_look_rotation(world, Transform::IDENTITY.looking_to(way, up).rotation);
    }
    let aligned = kit::nose_of(world, player).dot(way) > 0.985;
    kit::drive(world, "main_drive", more && aligned);
}

/// Whether the mining key is down.
fn pulling(world: &World) -> bool {
    world
        .resource::<ButtonInput<KeyCode>>()
        .pressed(KeyCode::KeyV)
}
