//! The base game's training handbook: the lessons the Lessons screen draws,
//! authored here and shipped as content like everything else.
//!
//! One lesson is one screen - a demonstration, a few lines, the actions it
//! names, a path into the player wiki, and sometimes somewhere to fly. The
//! handbook is the CONDENSED companion: the complete manual is the wiki, and
//! every lesson links into it rather than restating it.
//!
//! Four rules hold this file together:
//!
//! - A lesson never spells a key. It names ACTIONS, and the screen resolves
//!   the player's own binding for each one, so a rebound helm is still
//!   described correctly.
//! - A lesson practises in a RANGE, never in a chapter. `practice` may only
//!   name a `role: Lesson` scenario (`super::scenarios::drills`), which is
//!   what keeps the Practice button from dropping a reader into an hour of
//!   campaign. A lesson with nothing focused to fly carries `practice: None`
//!   rather than the nearest approximation.
//! - A `wiki_path` names a page the manual actually ships, with the anchor of
//!   the heading that carries the claim wherever there is one.
//!   `crates/nova_authoring/tests/lesson_wiki_links.rs` resolves every one of
//!   them against `web/src/`, so a renamed page or a retitled heading fails
//!   there instead of dead-ending a reader.
//! - A claim is written ONCE. A `field_notes` entry is the same fact the
//!   lesson teaches, cut to the two lines the menu card and the loading slot
//!   draw, and it carries its lesson with it so the card can open it.
//!
//! `order` is explicit and spaced by ten, so a lesson can be slipped between
//! two others (or by a mod) without renumbering the file.

use nova_training::prelude::{
    Lesson, LessonCategory, LessonCue, LessonMedia, LessonSignalType, TUTORIAL_SCENARIO_ID,
};

use super::scenarios::drills::{
    DRILL_AUTOPILOT_ID, DRILL_GUNNERY_ID, DRILL_MOMENTUM_ID, DRILL_STOP_ID,
};

/// Where a lesson's demonstration lives inside the base bundle. Listed in
/// `assets/base/base.bundle.ron` like every other base resource, so the
/// content gate can prove each one exists and a mod can reuse one through
/// `dep://base/training/<id>.webp`.
///
/// WEBP, not PNG. The pane draws a demonstration at its own width - about 900
/// logical pixels at a 1920 window - so a cell has to carry that many pixels
/// or the screen shows an upscale. At that size a lossless sheet of captured
/// footage is megabytes; the same sheet as WebP is a tenth of it. `nova_menu`
/// turns the decoder on (`bevy/webp`), and nothing else in the pipeline cares
/// which codec a demonstration arrives in.
fn media_path(id: &str) -> String {
    format!("self://training/{id}.webp")
}

/// A still frame.
fn still(id: &str, alt: &str) -> LessonMedia {
    LessonMedia::Image {
        image: media_path(id).into(),
        alt: alt.to_string(),
    }
}

/// A looping demonstration, as a sprite sheet.
///
/// One grid for every loop in the base handbook: 20 frames in a 4x5 sheet at
/// 10 fps, which is TWO SECONDS of motion. The grid is authored rather than
/// inferred because a sheet is just an image - nothing in the file says where
/// the cells are, and a guess would silently cut the frames wrong.
///
/// Two seconds, not one, because a demonstration has to show a THING HAPPEN.
/// One second is enough for a camera to drift over a pose, and not enough to
/// press a key, watch the lock charge and see the bracket land - which is the
/// only reason the loop is there. 10 fps rather than 12 keeps the sheet inside
/// the texture size every target supports.
///
/// Captured footage fills those cells at 960x540 each, so a 3840x2700 sheet -
/// one screen pixel per cell pixel at a 1920 window. A lesson still on
/// placeholder art carries a smaller sheet on the same grid; the cell size
/// follows the file.
fn looping(id: &str, alt: &str) -> LessonMedia {
    LessonMedia::Loop {
        sheet: media_path(id).into(),
        columns: 4,
        rows: 5,
        frames: 20,
        frames_per_second: 10.0,
        alt: alt.to_string(),
    }
}

/// One lesson. Every field is spelled at every call site on purpose: a missing
/// demonstration or a missing wiki path is visible in the table below rather
/// than defaulted in silence.
#[expect(
    clippy::too_many_arguments,
    reason = "one argument per authored field; a struct literal per lesson would be longer and \
              hide nothing"
)]
fn lesson(
    id: &str,
    category: LessonCategory,
    order: i32,
    title: &str,
    media: LessonMedia,
    body: &str,
    actions: &[&str],
    wiki_path: &str,
    practice: Option<&str>,
    proven_by: &[&str],
    field_notes: &[&str],
) -> Lesson {
    Lesson {
        id: id.to_string(),
        category,
        order,
        title: title.to_string(),
        media,
        body: body.to_string(),
        actions: actions.iter().map(|action| (*action).to_string()).collect(),
        wiki_path: wiki_path.to_string(),
        practice: practice.map(str::to_string),
        proven_by: proven_by.iter().map(|id| (*id).to_string()).collect(),
        cue: None,
        field_notes: field_notes.iter().map(|n| (*n).to_string()).collect(),
    }
}

/// One open-world lesson: a [`lesson`] the game cues in play. It shows the
/// first time `shown_on` fires in a run and completes on `done_on` (see
/// [`LessonCue`]). It has no practice range and no proving scenario: the
/// open world is where it is practised and proven.
#[expect(
    clippy::too_many_arguments,
    reason = "one argument per authored field, the same table as `lesson`"
)]
fn world_lesson(
    id: &str,
    order: i32,
    title: &str,
    media: LessonMedia,
    body: &str,
    actions: &[&str],
    wiki_path: &str,
    (shown_on, done_on): (LessonSignalType, LessonSignalType),
    field_notes: &[&str],
) -> Lesson {
    Lesson {
        cue: Some(LessonCue { shown_on, done_on }),
        ..lesson(
            id,
            LessonCategory::OpenWorld,
            order,
            title,
            media,
            body,
            actions,
            wiki_path,
            None,
            &[],
            field_notes,
        )
    }
}

/// The base game's open-world lessons: one per verb the open world adds,
/// each cued the first time the player meets it.
fn open_world_lessons() -> Vec<Lesson> {
    use LessonSignalType::*;
    vec![
        world_lesson(
            "world_dock_station",
            10,
            "Docking at a station",
            still(
                "world_dock_station",
                "a station's ring of docking ports, one beacon burning amber where a ship holds \
                 its port",
            ),
            "Lock a station and fly to a free port. A port's beacon burns amber while a ship \
             holds it. Every station keeps one port free for you. Press DOCK when the chip lights.",
            &["radar_hold", "dock"],
            "wiki/sections/docking#who-lets-you-dock",
            (StationLocked, StationDocked),
            &["Every station keeps one docking port free for you."],
        ),
        world_lesson(
            "world_jobs_take",
            20,
            "Taking a job",
            still(
                "world_jobs_take",
                "the Jobs pane docked at a station: three jobs under Available, each with its \
                 reward and Accept",
            ),
            "Docked at a station, the Jobs pane lists its jobs under Available. Select one to \
             read its reward and its mark, then press Accept. It moves to Your jobs.",
            &["interface_toggle", "interface_next_tab"],
            "wiki/interface#jobs",
            (JobBoardDocked, JobAccepted),
            &["Docked at a station, take a job from the Jobs pane."],
        ),
        world_lesson(
            "world_jobs_goto",
            30,
            "Flying to a job",
            still(
                "world_jobs_goto",
                "the Map's chart view on a held job's mark, with GOTO set on it",
            ),
            "Select a held job and press Show on Map: the chart opens on its mark. Set GOTO to \
             fly there. In flight, a gold chip marks where the job sends you.",
            &["map_goto"],
            "wiki/interface#jobs",
            (JobAccepted, JobDone),
            &["Show on Map opens the chart on a held job's mark."],
        ),
        world_lesson(
            "world_jobs_hand_in",
            40,
            "Handing in a job",
            still(
                "world_jobs_hand_in",
                "a done job under Your jobs, tagged HAND IN HERE, with Hand in lit",
            ),
            "A done job hands in at the station that posted it. Dock there: the row reads \
             HAND IN HERE. Press Hand in to take the reward.",
            &["dock", "interface_toggle"],
            "wiki/interface#jobs",
            (JobDone, JobHandedIn),
            &["A done job pays when you hand it in where it was posted."],
        ),
        world_lesson(
            "world_role_goal",
            50,
            "Your role's goal",
            still(
                "world_role_goal",
                "the goal block in the Jobs pane: GOAL-1 met, with Hand in lit, GOAL-2 under it",
            ),
            "Your start role has a goal: a chain of GOAL steps in the Jobs pane. A met step \
             shows Hand in. Press it from anywhere to take its reward.",
            &["interface_toggle"],
            "wiki/interface#jobs",
            (GoalStepMet, GoalStepHandedIn),
            &["A met goal step pays from anywhere: press Hand in in the Jobs pane."],
        ),
        world_lesson(
            "world_station_deals",
            60,
            "Buying ships and stations",
            still(
                "world_station_deals",
                "the Management pane docked at a station: This station, Ships for sale and \
                 Workers, each card with its price and Buy",
            ),
            "Docked at a station, the Management pane shows what it sells: the station, its \
             ships and its workers. Buy a ship to fly it. Buy or Hire a worker to add it to \
             your fleet.",
            &["interface_toggle", "interface_next_tab"],
            "wiki/interface#management",
            (ManagementOpened, StationDeal),
            &["Stations sell ships, workers and themselves in the Management pane."],
        ),
        world_lesson(
            "world_station_books",
            70,
            "Running a station",
            still(
                "world_station_books",
                "an owned station in the Management pane: Credits with In and Out, the Ships \
                 table with Repeat, Production and Stock",
            ),
            "Select your station in the Management pane, from anywhere. In and Out move \
             credits. Repeat keeps a ship on its run. Production runs one recipe. Stock sets a \
             keep target for each item.",
            &["interface_toggle"],
            "wiki/interface#management",
            (StationOwned, StationBooksChanged),
            &["Run a station you own from the Management pane, from anywhere."],
        ),
        world_lesson(
            "world_fleet",
            80,
            "Your fleet",
            still(
                "world_fleet",
                "the Fleet block in the Ship pane: an escort's row with Follow, Hold, Dock at \
                 and Assign to",
            ),
            "The Fleet block in the Ship pane lists your ships. Follow, Hold and Dock at give \
             orders. Assign to puts a ship on a station's run. A hired ship has Repeat and \
             Dismiss.",
            &["interface_toggle"],
            "wiki/interface#the-ship",
            (FleetJoined, FleetOrdered),
            &["Give your fleet orders in the Ship pane's Fleet block."],
        ),
        world_lesson(
            "world_stance",
            90,
            "Civilization stance",
            still(
                "world_stance",
                "the Map's chart view STANCES block: one civilization Enemy with Pay fine beside \
                 it",
            ),
            "Each civilization is Ally, Neutral or Enemy to you. Attacks on its ships drop it a \
             step. Jobs handed in at its stations raise it. Docked at a neighbour's station, Pay \
             fine on the Map settles an Enemy. \
             Rival civilizations fight each other.",
            &["interface_toggle"],
            "wiki/interface#the-map",
            (StanceDropped, StanceRaised),
            &["Jobs handed in at a civilization's stations raise its stance."],
        ),
        world_lesson(
            "world_sos",
            100,
            "Calling SOS",
            still(
                "world_sos",
                "the Distress block in the Ship pane: NO DRIVE, the Fee, Rebuilds and Time, and \
                 Call SOS",
            ),
            "With no working drive, flight computer or free port, your ship is stranded. Press \
             Call SOS in the Ship pane. A station rebuilds what you need to fly and takes the \
             fee.",
            &["interface_toggle"],
            "wiki/interface#the-ship",
            (Stranded, RescueCalled),
            &["Stranded? Call SOS in the Ship pane and a station rebuilds you."],
        ),
        world_lesson(
            "world_craft",
            110,
            "Crafting",
            still(
                "world_craft",
                "the Craft view over the Inventory pane: recipe tiles, one picked, its Batches \
                 and Craft",
            ),
            "Craft in the Inventory pane turns your hold into ammunition, parts and repair kits. \
             Select a recipe, set Batches and press Craft. SHIP recipes run anywhere. STATION \
             recipes need a dock.",
            &["interface_toggle", "interface_next_tab"],
            "wiki/interface#crafting",
            (InventoryOpened, CraftStarted),
            &["Craft in the Inventory pane turns your hold into ammunition."],
        ),
        world_lesson(
            "world_strip",
            120,
            "Stripping a wreck",
            still(
                "world_strip",
                "the strip block over a wreck's column in the Inventory pane: Strip and its four \
                 meters",
            ),
            "Docked with a wreck, the Inventory pane shows Strip. It takes the wreck's hold, \
             then cuts its sections into parts one at a time while you fly.",
            &["dock", "interface_toggle"],
            "wiki/interface#stripping-a-wreck",
            (WreckDocked, StripStarted),
            &["Strip a docked wreck in the Inventory pane to cut it into parts."],
        ),
    ]
}

/// The base game's shipped lessons, in the order they are authored. The screen
/// sorts by category, then `order`, then id, so this order is for reading the
/// file and nothing else.
pub(crate) fn lesson_catalog() -> Vec<Lesson> {
    use LessonCategory::{Advanced, Combat, Flight, Interface, Shipbuilding, StartHere};
    let mut lessons = vec![
        lesson(
            "start_welcome",
            StartHere,
            10,
            "How training works",
            still("start_welcome", "the training screen with a lesson open"),
            "Welcome to Lessons! Each lesson is a bite-sized piece of information about the \
             game. Some lessons include a short scenario where you can practice what they teach.",
            &[],
            "wiki/getting-started",
            None,
            &[],
            &[],
        ),
        lesson(
            "start_units",
            StartHere,
            15,
            "Distances and speeds",
            still(
                "start_units",
                "the HUD in a quiet cruise with a target range reading in kilometers beside a \
                 speed chip reading in meters a second",
            ),
            "Distances are shown in meters below one kilometer and in kilometers above it. Speeds \
             are shown in meters per second.",
            &[],
            "wiki/glossary#units",
            None,
            &[],
            &["One cube section is 10 meters on each side."],
        ),
        lesson(
            "start_hud",
            StartHere,
            20,
            "Reading the HUD",
            still(
                "start_hud",
                "the velocity sphere and speed readout drawn around a ship",
            ),
            "The velocity sphere shows the direction your ship is moving.",
            &[],
            "wiki/hud",
            None,
            &[],
            &["The velocity sphere shows the direction your ship is moving."],
        ),
        lesson(
            "start_verbs",
            StartHere,
            25,
            "The keybind dock",
            looping(
                "start_verbs",
                "the verb chips along the bottom of a cruising ship, then STOP engaged: its chip \
                 inverts and a CANCEL chip joins the row",
            ),
            "The chips along the bottom show the keys that apply right now. One joins the row \
             when there is something to act on.",
            &[],
            "wiki/hud#flight-readouts",
            Some(DRILL_AUTOPILOT_ID),
            &[],
            &[
                "The chips along the bottom show the keys that apply right now. One joins the row \
                 when there is something to act on.",
            ],
        ),
        lesson(
            "start_camera",
            StartHere,
            30,
            "Looking around",
            looping("start_camera", "the camera orbiting a stationary ship"),
            "The mouse controls the camera and normally turns the ship with it. Hold free look to \
             turn the camera without turning the ship.",
            &["camera_rotate", "free_look"],
            "wiki/keybinds#targeting-and-camera",
            None,
            &[],
            &["Hold free look to turn the camera without turning the ship."],
        ),
        lesson(
            "start_markers",
            StartHere,
            35,
            "Who is who",
            still(
                "start_markers",
                "four hulls in one row at the same range against black, three of them with \
                 their markers up: a green triangle over a wingman, a red one over a raider, a \
                 grey one over an unaligned hauler, and the nearest hull - the reader's own - \
                 wearing nothing",
            ),
            "A small triangle above a ship shows its allegiance: green for allies, red for \
             hostiles, and grey for neutral ships. Your own ship has no triangle.",
            &[],
            "wiki/hud#allegiance-markers",
            None,
            &[],
            &[
                "Triangles mark allegiance: green for allies, red for hostiles, and grey for \
                 neutral ships.",
            ],
        ),
        lesson(
            "start_cinematic",
            StartHere,
            40,
            "Two HUD levels",
            looping(
                "start_cinematic",
                "a cruising ship with its velocity sphere, speed readout and verb chips drawn, \
                 then the HUD toggle clearing them to a bare view",
            ),
            "The HUD starts On. Toggle it to Cinematic for a clean screen, then toggle it again to \
             restore the HUD.",
            &["hud_cinematic"],
            "wiki/hud#what-is-on-screen-and-when",
            None,
            &[],
            &["Cinematic hides the HUD for a clean view."],
        ),
        lesson(
            "start_pause",
            StartHere,
            45,
            "Pausing and retrying",
            still(
                "start_pause",
                "the pause overlay over a live flight, its Resume, Retry, Settings, Back to Main \
                 Menu and Exit rows stacked on the frozen world",
            ),
            "Pausing freezes the world. From the pause menu, you can resume, retry, change settings, \
             return to the main menu, or exit. Retry restarts the current scenario from the beginning.",
            &[],
            "wiki/getting-started#launch-and-start",
            None,
            &[],
            &[],
        ),
        lesson(
            "start_generated_ships",
            StartHere,
            50,
            "Generated ships",
            still(
                "start_generated_ships",
                "the line warship berthed beside a generated derelict under the travel lock, the \
                 target inset naming it Halurmar derelict, former scavenger, and DOCK offered",
            ),
            "New Game streams generated ships. Each has a civilization and a role: civilian, \
             industrial, scavenger, or armored. Ships of living civilizations are intact; \
             extinct civilizations leave derelict wrecks. Lock a ship or select it on the Map \
             pane to read its name.",
            &["radar_hold", "interface_toggle", "viewer_next"],
            "wiki/ships#generated-ships",
            None,
            &[],
            &["Extinct civilizations leave derelict wrecks you can dock with and loot."],
        ),
        lesson(
            "flight_aim",
            Flight,
            10,
            "Turn, then thrust",
            looping(
                "flight_aim",
                "a ship holding a heading with its main drive lit behind it",
            ),
            "Your main thrusters push your ship forward. Turn toward where you want to go, then \
             thrust. To stop, turn around and thrust against your movement.",
            &["main_drive"],
            "wiki/flight-autopilot#manual-flight",
            Some(DRILL_MOMENTUM_ID),
            &[TUTORIAL_SCENARIO_ID, DRILL_MOMENTUM_ID],
            &["Main thrusters only push your ship forward."],
        ),
        lesson(
            "flight_momentum",
            Flight,
            20,
            "You keep your speed",
            looping(
                "flight_momentum",
                "thrust released; the ship keeps its speed and heading",
            ),
            "Ships conserve momentum. Releasing the thrusters does not slow you down. Your ship \
             keeps moving until another force changes its speed or direction.",
            &["main_drive"],
            "wiki/flight-autopilot#manual-flight",
            Some(DRILL_MOMENTUM_ID),
            &[DRILL_MOMENTUM_ID],
            &["Releasing the thrusters does not slow your ship down."],
        ),
        lesson(
            "flight_stop",
            Flight,
            30,
            "The STOP order",
            looping(
                "flight_stop",
                "the flight computer turning the ship around and slowing it to zero",
            ),
            "STOP calculates the minimum action needed to bring your ship to rest. It uses \
             thrusters that already face the right direction and turns the ship only when needed.",
            &["autopilot_stop"],
            "wiki/flight-autopilot#the-autopilot-flies-the-hull",
            Some(DRILL_STOP_ID),
            &[TUTORIAL_SCENARIO_ID, DRILL_STOP_ID],
            &["STOP calculates the minimum action needed to bring your ship to rest."],
        ),
        lesson(
            "flight_cancel",
            Flight,
            35,
            "Taking the ship back",
            looping(
                "flight_cancel",
                "a braking order running, then the main drive lighting: the AP STOP chip goes \
                 out, the CANCEL chip leaves the dock and the shell turns from nav cyan to blue",
            ),
            "CANCEL ends the current autopilot maneuver and returns control to you. Manual flight \
             input also cancels autopilot. Moving the mouse does not.",
            &["autopilot_off", "main_drive", "rcs_modifier"],
            "wiki/flight-autopilot#the-autopilot-flies-the-hull",
            Some(DRILL_STOP_ID),
            &[],
            &[
                "Moving the mouse does not cancel an autopilot maneuver.",
                "Manual flight input cancels autopilot.",
            ],
        ),
        lesson(
            "flight_rcs",
            Flight,
            40,
            "Using the RCS thrusters",
            looping(
                "flight_rcs",
                "small thruster bursts moving a ship onto a mark",
            ),
            "Hold the RCS modifier and move the mouse to push your ship sideways without turning \
             it. Use the scroll wheel to move up or down. RCS is useful for small corrections.",
            &["rcs_modifier", "rcs_aim"],
            "wiki/flight-autopilot#rcs-fine-docking-thrusters",
            Some(DRILL_STOP_ID),
            &[TUTORIAL_SCENARIO_ID, DRILL_STOP_ID],
            &["RCS moves your ship sideways, up, or down without turning it."],
        ),
        lesson(
            "flight_gravity",
            Flight,
            45,
            "Gravity wells",
            looping(
                "flight_gravity",
                "a hull coasting inside a sphere of influence with its drive out: the yellow pull \
                 shell and the blue velocity shell stand off in different directions while the \
                 speed chip climbs from 122 to 139 m/s",
            ),
            "Gravity pulls your ship toward nearby planets and other large bodies. Heavy and \
             light ships fall at the same rate. The pull ends when you leave the body's sphere of \
             influence.",
            &[],
            "wiki/gravity-wells#sphere-of-influence",
            Some(DRILL_AUTOPILOT_ID),
            &[],
            &["Heavy and light ships fall at the same rate."],
        ),
        lesson(
            "flight_goto",
            Flight,
            50,
            "GOTO a mark",
            looping(
                "flight_goto",
                "a ship turning towards a marked contact and flying to it",
            ),
            "Mark a contact, then use GOTO to fly toward it automatically. Your ship stops 500 \
             meters from the target's surface.",
            &["autopilot_goto"],
            "wiki/flight-autopilot#the-autopilot-flies-the-hull",
            Some(DRILL_AUTOPILOT_ID),
            &[TUTORIAL_SCENARIO_ID, DRILL_AUTOPILOT_ID],
            &["GOTO stops 500 meters from the target's surface."],
        ),
        lesson(
            "flight_arrival",
            Flight,
            55,
            "The arrival envelope",
            looping(
                "flight_arrival",
                "a GOTO leg flipped retrograde on its braking ramp, drives firing up the track \
                 under an amber AP GOTO - BURN chip, swinging once through ALIGN and back as the \
                 speed falls",
            ),
            "GOTO starts braking early enough to stop near the target. Your ship turns around, \
             uses its main thrusters to slow down, then uses RCS to settle into position.",
            &["autopilot_goto"],
            "wiki/flight-autopilot#the-autopilot-flies-the-hull",
            Some(DRILL_AUTOPILOT_ID),
            &[],
            &["GOTO starts braking early enough to stop near its target."],
        ),
        lesson(
            "flight_orbit",
            Flight,
            60,
            "ORBIT a mark",
            looping(
                "flight_orbit",
                "a ship settling into a circle around a planetoid",
            ),
            "ORBIT circles the gravity well your ship is inside, not the contact you marked. It \
             only works inside a sphere of influence and continues until you cancel it.",
            &["autopilot_orbit"],
            "wiki/gravity-wells#the-dominant-well",
            Some(DRILL_AUTOPILOT_ID),
            &[TUTORIAL_SCENARIO_ID, DRILL_AUTOPILOT_ID],
            &["ORBIT circles the gravity well you are inside, not your marked contact."],
        ),
        lesson(
            "flight_dock",
            Flight,
            65,
            "DOCK",
            looping(
                "flight_dock",
                "a tender creeping the last meters onto a moored spar, the last tick going off \
                 the ticked line between the two port crosses, then the dock taken - the sight \
                 goes out and the two hulls hold as one",
            ),
            "DOCK connects your ship to the ship under your travel lock. Both ships need a docking \
             port. When you are close enough, the docking sight helps you align the two ports.",
            &["dock"],
            "wiki/hud#docking-sight",
            None,
            &[],
            &["Both ships need a docking port before they can dock."],
        ),
        lesson(
            "flight_mine",
            Flight,
            70,
            "MINE",
            looping(
                "flight_mine",
                "the mining tug's bow emitter on the rock ahead: the doors part, the tip runs \
                 out, and the beam cuts the rock with a burst of sparks",
            ),
            "MINE cuts ore from the nearest rock straight ahead of its emitter. No lock is \
             needed: aim the ship and hold its key within 100 meters. Ore leaves in canisters. No \
             beam means the rock is out of reach, off the line, or barren.",
            &[],
            "wiki/sections/mining-beam#cutting-ore",
            None,
            &[],
            &["The mining beam fires straight ahead of its emitter: aim the ship, not the beam."],
        ),
        lesson(
            "flight_cargo_pickup",
            Flight,
            75,
            "Picking up canisters",
            looping(
                "flight_cargo_pickup",
                "a line warship rising under a drifting canister, with the cargo intake's door open \
                 below it",
            ),
            "A cargo intake takes each whole item in a canister that your hold has room for. The \
             rest stays in the canister. Turn the door toward a canister within 120 m: the intake \
             pulls it in. Canisters in reach show a tag and a line.",
            &[],
            "wiki/sections/cargo-intake#taking-a-canister-in",
            None,
            &[],
            &["A cargo intake pulls a canister within 120 m of its door into your hold."],
        ),
        lesson(
            "combat_radar",
            Combat,
            10,
            "Using the radar",
            looping(
                "combat_radar",
                "the radar marking a contact ahead of the ship: the lock charges, \
                 then the bracket lands on it",
            ),
            "Hold radar to scan and lock a contact. With weapons lowered, it creates a white travel \
             lock for the autopilot. With weapons raised, it creates a red combat lock for your \
             weapons.",
            &["radar_hold", "radar_clear"],
            "wiki/targeting-radar#holding-to-sweep",
            Some(DRILL_GUNNERY_ID),
            &[TUTORIAL_SCENARIO_ID, DRILL_GUNNERY_ID],
            &[
                "Lowered weapons create a travel lock. Raised weapons create a combat lock.",
            ],
        ),
        lesson(
            "combat_lock_ranges",
            Combat,
            12,
            "How far you can lock",
            still(
                "combat_lock_ranges",
                "the radar reticle on a distant gunship with its range printed under the bracket, \
                 and a second hull further out still unlocked",
            ),
            "Lock range depends on the target's radar signature. Large ships can be locked from \
             farther away than small ships. No target can be locked beyond 200 kilometers.",
            &["radar_hold"],
            "wiki/targeting-radar#lock-ranges",
            None,
            &[],
            &["Larger ships can be locked from farther away than smaller ships."],
        ),
        lesson(
            "combat_allegiance",
            Combat,
            15,
            "Who shoots whom",
            still(
                "combat_allegiance",
                "a gunship holding station in a rock pocket with a green triangle over a friendly \
                 gunship, a red one over a raider and a grey one over an unaligned salvage hull",
            ),
            "Ships can be allied, hostile, or neutral to each other. A projectile keeps its \
             shooter's allegiance after it is fired, so your own weapons cannot damage your ship.",
            &[],
            "wiki/factions#the-relation-model",
            None,
            &[],
            &["A projectile keeps its shooter's allegiance after it is fired."],
        ),
        lesson(
            "combat_stance",
            Combat,
            20,
            "Raising weapons",
            looping(
                "combat_stance",
                "a ship's gun mounts rising out of the deck as the weapons come up",
            ),
            "Hold combat stance to raise your weapons. Radar creates a combat lock, your weapons \
             become active, and the mouse aims your turrets instead of turning the ship.",
            &["combat_stance"],
            "wiki/targeting-radar#stances-and-slots",
            Some(DRILL_GUNNERY_ID),
            &[TUTORIAL_SCENARIO_ID, DRILL_GUNNERY_ID],
            &[
                "Raising weapons moves the mouse from steering the ship to aiming its turrets.",
            ],
        ),
        lesson(
            "combat_cover",
            Combat,
            25,
            "Cover and the firing line",
            looping(
                "combat_cover",
                "a gunship's tracers crossing to a boulder and dying on it while the red-marked \
                 hostile beyond the stone sits untouched",
            ),
            "Asteroids and other obstacles block both weapons and radar. Put one between your ship \
             and a hostile to break its line of fire and radar lock.",
            &[],
            "wiki/combat-weapons#cover-line-of-fire",
            None,
            &[],
            &["Cover blocks both weapons and radar."],
        ),
        lesson(
            "combat_components",
            Combat,
            30,
            "Lock a component",
            looping(
                "combat_components",
                "the fine lock stepping from one section of a marked ship to the next",
            ),
            "Hold a combat lock steady, then select a section of the target. Your turrets aim at \
             that section. Destroying drives removes thrust, while destroying the last flight \
             computer leaves the ship drifting.",
            &["component_next", "component_prev"],
            "wiki/targeting-radar#per-section-fine-lock",
            Some(DRILL_GUNNERY_ID),
            &[DRILL_GUNNERY_ID],
            &["Destroying a ship's drives removes thrust, not its current speed."],
        ),
        lesson(
            "combat_reaches",
            Combat,
            32,
            "How far each weapon reaches",
            still(
                "combat_reaches",
                "a gunship firing its full battery down a long lane, the tracer streams ending in \
                 open space well short of the hostile hull they are laid on, and one of that \
                 hull's torpedoes already past the point the rounds stop",
            ),
            "A weapon's reach comes from its projectile speed and lifetime. PDC rounds reach about \
             2 kilometers, railgun rounds reach 18 kilometers, and torpedoes reach about 30 \
             kilometers.",
            &[],
            "wiki/combat-weapons#three-reaches",
            None,
            &[],
            &["Projectile speed and lifetime determine how far a weapon reaches."],
        ),
        lesson(
            "combat_damage_types",
            Combat,
            35,
            "Kinetic and Pierce",
            looping(
                "combat_damage_types",
                "two identical gun rigs firing down two spaced stacks of hull plates, the \
                 Kinetic lane chipping only the plate it cannot destroy and the Pierce lane \
                 chipping every plate in its stack",
            ),
            "Kinetic and Pierce deal the same damage, but travel through a ship differently. \
             Kinetic continues only after destroying a section. Pierce can damage several sections \
             as it passes through them.",
            &[],
            "wiki/combat-weapons#damage-types",
            None,
            &[],
            &[
                "Kinetic must destroy a section to continue. Pierce can pass through several \
                 sections.",
            ],
        ),
        lesson(
            "combat_turrets",
            Combat,
            40,
            "Turret arcs",
            still(
                "combat_turrets",
                "a ship from above, its turrets swung onto one target and firing",
            ),
            "A turret can rotate all the way around but cannot aim below its mounting surface. Your \
             own hull does not block its rounds.",
            &[],
            "wiki/sections/turret#what-it-can-bear-on",
            None,
            &[TUTORIAL_SCENARIO_ID, DRILL_GUNNERY_ID],
            &["Turrets can rotate all the way around but cannot aim below their mounts."],
        ),
        lesson(
            "combat_barrel_discipline",
            Combat,
            42,
            "Barrel discipline",
            looping(
                "combat_barrel_discipline",
                "a gunship's dorsal mounts pouring rounds at one bearing, the streams cutting out \
                 the instant the aim swings across and the barrels chase it, and coming back the \
                 moment they settle",
            ),
            "A weapon fires only when its barrel is aimed closely enough at the target. It stops \
             firing while the mount turns, preventing shots that would miss.",
            &[],
            "wiki/sections/turret#barrel-discipline",
            None,
            &[],
            &["Weapons stop firing while their mounts turn toward the target."],
        ),
        lesson(
            "combat_magazines",
            Combat,
            45,
            "Reloading magazines",
            looping(
                "combat_magazines",
                "a gunship's dorsal mounts firing, the ammo ring beside each one losing pips \
                 through the burst and coming back one batch from the ship's reserve a few \
                 frames after the trigger comes up",
            ),
            "Weapons refill their magazines after a short time without firing. Firing again \
             restarts the wait. Each refill takes matching ammunition from your inventory: PDC \
             rounds, rail slugs, or torpedoes. With no matching ammunition left, an empty \
             magazine stays empty.",
            &[],
            "wiki/combat-weapons#magazines",
            Some(DRILL_GUNNERY_ID),
            &[],
            &["Weapon magazines refill from inventory ammunition after a short time without firing."],
        ),
        lesson(
            "combat_torpedoes",
            Combat,
            50,
            "Torpedoes",
            looping(
                "combat_torpedoes",
                "a torpedo dropping clear of a ship, then homing on a locked target",
            ),
            "Torpedoes require a combat lock. After launch, they drift clear before their engines \
             start and only arm at a safe distance. A torpedo that hits too close to its launcher \
             is a dud.",
            &[],
            "wiki/sections/torpedo-bay",
            None,
            &[],
            &["Torpedoes only arm after moving a safe distance from their launcher."],
        ),
        lesson(
            "combat_torpedo_types",
            Combat,
            55,
            "Serpent and Lance",
            looping(
                "combat_torpedo_types",
                "two torpedoes on the same run, filmed from beside the straight one: the pale \
                 Lance holds its guidance line dead still in frame while the orange Serpent swings \
                 down and away from it on the corkscrew and drops further behind every frame",
            ),
            "Serpent torpedoes weave, making them harder for point defense to hit. Lance torpedoes \
             fly straight and faster, making them easier to hit but giving defenders less time.",
            &[],
            "wiki/sections/torpedo-bay#the-two-run-ins",
            None,
            &[],
            &["Serpents weave. Lances fly straight and faster."],
        ),
        lesson(
            "combat_point_defense",
            Combat,
            60,
            "Your battery defends itself",
            still(
                "combat_point_defense",
                "a gunship with its weapons lowered working its own mounts against an inbound \
                 salvo, a thin line running from each engaged mount out to the torpedo it picked \
                 and its rounds streaming along that line",
            ),
            "With weapons lowered and no combat lock, idle turrets automatically fire at incoming \
             torpedoes. Raise your weapons or take a combat lock to control every turret yourself.",
            &["combat_stance"],
            "wiki/combat-weapons#your-own-battery",
            None,
            &[],
            &["Idle turrets automatically defend your ship from incoming torpedoes."],
        ),
        lesson(
            "combat_railgun",
            Combat,
            70,
            "The hull is the aim",
            looping(
                "combat_railgun",
                "a gunboat committing its spinal railgun on a patrol gunship a hundred and fifty \
                 meters off, the bore sight thread thickening across the gap as the charge runs, \
                 and then the shell opening the target hull into tumbling plates",
            ),
            "A railgun cannot turn. It fires along the direction of the hull face where you mounted \
             it, so you aim by turning the entire ship. Lowering your weapons cancels a charging \
             shot.",
            &[],
            "wiki/sections/railgun#committing-the-shot",
            None,
            &[],
            &["A railgun fires in the direction of the hull face where it is mounted."],
        ),
        lesson(
            "combat_bore_sight",
            Combat,
            80,
            "The bore sight",
            looping(
                "combat_bore_sight",
                "a railgun's sight line arriving over the frame edge and crossing a patrol \
                 gunship, with a blue ring on a section the shot would destroy, and the ring \
                 walking the length of the hull as the gun is aimed off the spine and back",
            ),
            "The bore sight shows the railgun's path through its target. A ring marks each section \
             the shot would destroy, and the line becomes thicker while the railgun charges.",
            &[],
            "wiki/sections/railgun#the-bore-sight",
            None,
            &[],
            &["The bore sight marks every section the railgun shot would destroy."],
        ),
        lesson(
            "combat_collapse",
            Combat,
            90,
            "When a ship comes apart",
            looping(
                "combat_collapse",
                "one siege railgun shell boring a corridor through a block of reinforced hull, and \
                 the block then letting go of every section it has left and opening into a \
                 drifting cloud of plates",
            ),
            "A ship collapses when less than one twentieth of its original structure remains. A \
             ship is neutralized when it loses every weapon or its last flight computer.",
            &[],
            "wiki/ships#taking-a-ship-apart",
            Some(DRILL_GUNNERY_ID),
            &[],
            &[
                "A ship collapses when less than one twentieth of its original structure remains.",
            ],
        ),
        lesson(
            "build_sections",
            Shipbuilding,
            10,
            "Ships are built from sections",
            still(
                "build_sections",
                "the editor with one section selected on the hull it mates to",
            ),
            "Ships are built from sections connected socket to socket. These sockets are the only \
             structural links between sections. The build grid uses cells that are 10 meters on \
             each side.",
            &[],
            "wiki/sections#what-every-section-shares",
            None,
            &[],
            &["Sections connect socket to socket."],
        ),
        lesson(
            "build_mass",
            Shipbuilding,
            20,
            "Mass and thrust",
            still(
                "build_mass",
                "the same hull with a heavier loadout, its numbers beside it",
            ),
            "Every section adds mass that your thrusters must move and stop. With the same \
             thrusters, a heavier ship accelerates more slowly. Adding more thrusters can increase \
             its acceleration.",
            &[],
            "wiki/sections/thruster",
            None,
            &[],
            &["Heavier ships need more thrust to accelerate at the same rate."],
        ),
        lesson(
            "build_readout",
            Shipbuilding,
            25,
            "The build readout",
            still(
                "build_readout",
                "the Hierarchy panel's stat block on a half-built hull: Turn, Mass, Thrust, HP and \
                 Parts down one column with the limit note under them",
            ),
            "The editor shows your ship's turn rate, mass, thrust, health, and section count. A \
             note below these values explains what currently limits its turn rate.",
            &[],
            "wiki/keybinds#the-build-readout",
            None,
            &[],
            &["The build readout shows what limits your ship's turn rate."],
        ),
        lesson(
            "build_balance",
            Shipbuilding,
            30,
            "Thruster placement",
            still(
                "build_balance",
                "two thrusters on a lopsided hull in the editor, with the ship's turn and \
                 thrust figures beside it",
            ),
            "The flight computer balances your thrusters to prevent them from spinning the ship. A \
             lopsided or damaged ship can still fly straight, but it may have less available thrust.",
            &[],
            "wiki/sections/thruster",
            None,
            &[],
            &[
                "The flight computer balances thrusters to keep your ship flying straight.",
            ],
        ),
        lesson(
            "build_turning",
            Shipbuilding,
            35,
            "What decides your turn rate",
            still(
                "build_turning",
                "a long spine in the editor, the build readout printing its turn ceiling with \
                 the structure-limited note under it",
            ),
            "Turn rate is limited by your flight computers, the ship's mass, and the distance of \
             its outermost sections. Long or heavy ships usually turn more slowly.",
            &[],
            "wiki/sections/controller#what-sets-how-hard-a-ship-turns",
            None,
            &[],
            &["Long or heavy ships usually turn more slowly."],
        ),
        lesson(
            "build_flight_test",
            Shipbuilding,
            40,
            "Fly what you built",
            looping(
                "build_flight_test",
                "a newly built four-block ship running past a rock under its own drive",
            ),
            "Test a new ship before using it in a scenario. Accelerate to speed, then use STOP. \
             This shows how quickly the ship accelerates and how much room it needs to slow down.",
            &[],
            "wiki/flight-autopilot#the-hull-decides-the-handling",
            None,
            &[],
            &["Test a new ship to learn how quickly it accelerates and stops."],
        ),
        lesson(
            "build_stacking",
            Shipbuilding,
            50,
            "A second flight computer",
            still(
                "build_stacking",
                "two flight computers on one spine in the editor, both of them listed in the \
                 Hierarchy, and the build readout naming the structure as what holds the turn \
                 rate down",
            ),
            "Most ships are already limited by their structure, so another flight computer does \
             not make them turn faster. It improves turning precision and keeps the ship \
             controllable if another computer is destroyed.",
            &[],
            "wiki/sections/controller#stacking-controllers",
            None,
            &[],
            &["Extra flight computers improve precision and provide a backup."],
        ),
        lesson(
            "build_weapon_mounts",
            Shipbuilding,
            60,
            "Where a weapon can point",
            still(
                "build_weapon_mounts",
                "a turret bolted on a hull's top face and a railgun on its nose, the turret's \
                 card open in the inspector",
            ),
            "A turret can aim in most directions but cannot aim below its mount. A railgun cannot \
             turn and only fires outward from the hull face where it is mounted.",
            &[],
            "wiki/sections/turret#what-it-can-bear-on",
            None,
            &[],
            &["Weapon placement determines where the weapon can fire."],
        ),
        lesson(
            "build_docking_port",
            Shipbuilding,
            70,
            "Bolting on a docking port",
            still(
                "build_docking_port",
                "a docking port seated on a hull face in the editor, its capture envelope open \
                 in the inspector",
            ),
            "Only some base ships carry a docking port. Add one to any other ship before it can \
             dock. Keep the port's hatch facing outward and clear of other sections.",
            &[],
            "wiki/sections/docking#variants",
            None,
            &[],
            &["A ship needs a docking port before it can dock."],
        ),
        lesson(
            "build_dock_envelope",
            Shipbuilding,
            75,
            "Making a dock",
            looping(
                "build_dock_envelope",
                "a tender lining up on a moored spar: the docking sight's face plates square up \
                 and go green, then the gap line as the hull brakes inside the capture distance, \
                 and a DOCK chip joins the verb row",
            ),
            "To dock, bring the ports within 10 meters, face them toward each other, and reduce \
             relative movement and spin. A dock starts neutral: you do not steer or thrust. Take the \
             helm to fly both ships as one. Hand it back without undocking.",
            &["dock", "dock_helm"],
            "wiki/sections/docking#flying-the-approach",
            None,
            &[],
            &["Docking requires two aligned ports and very little relative movement."],
        ),
        lesson(
            "build_skin",
            Shipbuilding,
            80,
            "Ship skin",
            looping(
                "build_skin",
                "a hull standing bare on the editor stage, and Ship Skin switched on: plating \
                 closes over the structure it was derived from, cell by cell",
            ),
            "Ship Skin previews the plating generated from your ship's structure. It updates \
             automatically while you build and does not place additional sections. The setting \
             remains active when you enter Play.",
            &[],
            "wiki/keybinds#the-inspector",
            None,
            &[],
            &["Ship Skin is generated automatically from your ship's structure."],
        ),
        lesson(
            "build_generate",
            Shipbuilding,
            90,
            "Generate a hull",
            looping(
                "build_generate",
                "a three-part stub in the editor with seed 2026 typed in the Generate block, then \
                 the hull Generate rolls in its place",
            ),
            "Generate replaces the current ship with a hull built from a seed and the section types \
             you selected. The result uses ordinary sections that you can continue editing.",
            &[],
            "wiki/keybinds#generate-a-hull",
            None,
            &[],
            &[
                "Generate replaces the current ship with a hull built from your selected seed.",
            ],
        ),
        lesson(
            "interface_open",
            Interface,
            10,
            "Opening the interface",
            looping(
                "interface_open",
                "the interface coming up over the cockpit on its Map pane, then closing back to \
                 flight",
            ),
            "TAB opens the interface and freezes the game. Combat, physics, and projectiles stop \
             while it is open. Press TAB or Escape to return to flight.",
            &["interface_toggle"],
            "wiki/interface#opening-and-closing",
            None,
            &[],
            &["Opening the interface freezes the game until you close it."],
        ),
        lesson(
            "interface_map",
            Interface,
            15,
            "The Map pane",
            looping(
                "interface_map",
                "the Map pane turning over local space, one hostile picked with its range and \
                 bearing in the panel beside it, then GOTO set on it",
            ),
            "The Map pane plots nearby contacts. Select a contact to see its name, type, range, \
             and bearing. GOTO engages the autopilot without creating a radar lock. Switch panes \
             with the top buttons or the next-pane key.",
            &["interface_next_tab", "viewer_next", "viewer_prev", "map_goto"],
            "wiki/interface#the-map",
            None,
            &[],
            &["The Map pane can send your ship toward a contact without a radar lock."],
        ),
        lesson(
            "interface_ship_service",
            Interface,
            20,
            "Repair a section",
            looping(
                "interface_ship_service",
                "the Ship pane's inspector on PDC-1 after its repair job ran in flight: the \
                 integrity meter is full again",
            ),
            "The Ship pane shows your hull. Sections use short codes such as `THR-1` and `PDC-1`. \
             Select a damaged section to repair it with hull plates from your inventory: one \
             plate fits every 4 s in flight, up to 20 HP.",
            &["viewer_next", "viewer_prev", "ship_repair"],
            "wiki/interface#the-ship",
            None,
            &[],
            &["Select a section in the Ship pane to repair it with hull plates."],
        ),
        lesson(
            "interface_wreck_take",
            Interface,
            22,
            "Looting a wreck",
            looping(
                "interface_wreck_take",
                "the Inventory pane docked to a generated derelict: its hull plate row opens a \
                 Take form, and Confirm moves one plate, x8 to x7 on the wreck and x12 to x13 \
                 in the line warship",
            ),
            "Lock a derelict wreck, line up a docking port with one of its ports, and dock. In \
             the Inventory pane, click its hull plates to Take them, or your items to Give. \
             Wrecks and their stock regenerate when their sector streams back in.",
            &["radar_hold", "dock", "interface_toggle", "interface_next_tab"],
            "wiki/interface#take-and-give",
            None,
            &[],
            &["Dock with a derelict wreck to Take its hull plates in the Inventory pane."],
        ),
        lesson(
            "interface_rebind_section",
            Interface,
            25,
            "Rebinding a section",
            looping(
                "interface_rebind_section",
                "the Ship pane's inspector on PDC-1: arming the rebind asks for a key, and the \
                 next key takes the trigger",
            ),
            "Thrusters, turrets, and torpedo bays have per-ship controls that do not appear in \
             Settings. Select a section and start rebind, then press the new key or mouse button. \
             Reserved flight controls cannot be used.",
            &["ship_rebind", "viewer_next", "viewer_prev"],
            "wiki/interface#rebinding-a-section",
            None,
            &[],
            &["Section controls are set per ship in the Ship pane."],
        ),
        lesson(
            "interface_cargo_transfer",
            Interface,
            27,
            "Take and give",
            looping(
                "interface_cargo_transfer",
                "the Inventory pane docked to a derelict: the Take form for its hull plates set to \
                 all and confirmed, and the plates move into your column",
            ),
            "Docked, the Inventory pane shows both holds. Select an item on your side to give it \
             to the other ship. Select an item on a derelict or a neutralized ship to take it. \
             Confirm moves the full quantity at once, or nothing.",
            &["dock", "interface_toggle", "interface_next_tab"],
            "wiki/interface#take-and-give",
            None,
            &[],
            &["Dock with a derelict to take its cargo in the Inventory pane."],
        ),
        lesson(
            "interface_jettison",
            Interface,
            28,
            "Jettisoning cargo",
            looping(
                "interface_jettison",
                "a line warship's cargo intake folding its door open and dropping a canister of \
                 hull plates clear of the hull",
            ),
            "Undocked, select an item in the Inventory pane to jettison it. Confirm packs it into \
             canisters on your cargo intake. When you close the interface, the intake's door opens \
             and drops them one at a time. You can pick them up again.",
            &["interface_toggle", "interface_next_tab"],
            "wiki/interface#jettison-and-pickup",
            None,
            &[],
            &["Jettisoned cargo leaves through your cargo intake after you close the interface."],
        ),
        lesson(
            "command_open",
            Interface,
            30,
            "Opening NOVA COMMANDS",
            looping(
                "command_open",
                "`;` bringing the NOVA COMMANDS monitor up over flight, then Escape returning to \
                 the same flight",
            ),
            "Type `;` to open NOVA COMMANDS over flight, the interface, the pause menu, the main \
             menu, or the editor. In a run the game stays frozen while it is open. Escape returns \
             you to where you were.",
            &[],
            "wiki/commands#getting-in-and-out",
            None,
            &[],
            &["Escape closes NOVA COMMANDS and returns you to where you were."],
        ),
        lesson(
            "command_prompt",
            Interface,
            35,
            "The prompt",
            looping(
                "command_prompt",
                "half a ship id typed at the `cmd>` prompt, Tab completing it from the live world, \
                 and the answer printing under it",
            ),
            "Type commands at the `cmd>` prompt. Tab completes commands, ship IDs, and section IDs \
             from the current game. `help` lists every command, and `log` shows comms, objective \
             updates, and dropped locks. Cheat commands must be armed first, which permanently \
             marks the run.",
            &[],
            "wiki/commands#the-commands",
            None,
            &[],
            &["Type `help` at the `cmd>` prompt to list every command."],
        ),
        lesson(
            "advanced_scenarios",
            Advanced,
            10,
            "Scenarios and campaigns",
            still(
                "advanced_scenarios",
                "the scenario picker with a scenario chosen and its briefing \
                 beside it",
            ),
            "A scenario creates one flight with its own world and objectives. A campaign is a group \
             of scenarios played in order. Mods can add new scenarios and campaigns or replace \
             existing ones.",
            &[],
            "wiki/scenarios#what-a-scenario-places",
            None,
            &[],
            &[
                "A scenario is one flight. A campaign is a group of scenarios played in order.",
            ],
        ),
        lesson(
            "advanced_mods",
            Advanced,
            20,
            "Mods",
            still(
                "advanced_mods",
                "the mods screen with one enabled mod selected",
            ),
            "Ships, weapons, scenarios, and other game content come from files that mods can add or \
             replace. The base game is also a mod, so you can inspect its files and learn from \
             them.",
            &[],
            "create/mod-files",
            None,
            &[],
            &["The base game is a mod, and you can inspect all of its content files."],
        ),
        lesson(
            "advanced_ai_flight",
            Advanced,
            25,
            "How an enemy flies",
            looping(
                "advanced_ai_flight",
                "a raider running in on a parked gunship across a rock field, nose already on it, \
                 closing across the frame from one cell to the next",
            ),
            "Enemy ships use the same flight system as your ship. They approach until reaching \
             their preferred distance, then circle while keeping their weapons pointed toward you.",
            &[],
            "wiki/factions#what-allegiance-drives",
            None,
            &[TUTORIAL_SCENARIO_ID],
            &["Enemy ships use the same flight system as your ship."],
        ),
        lesson(
            "advanced_bindings",
            Advanced,
            30,
            "Rebinding controls",
            still(
                "advanced_bindings",
                "the settings screen on its bindings tab",
            ),
            "Settings lets you rebind flight, targeting, camera, and interface controls. Section \
             controls are set separately for each ship. Lessons always show your current bindings.",
            &["main_drive"],
            "wiki/settings#controls",
            None,
            &[],
            &[
                "Lessons show your current bindings, including any changes made in Settings.",
            ],
        ),
        lesson(
            "advanced_mouse",
            Advanced,
            35,
            "Mouse sensitivity",
            looping(
                "advanced_mouse",
                "the settings screen on its MOUSE group: three sensitivity sliders and no \
                 bindings, with the Look handle dragged up to 300% and down to 100% as its \
                 readout counts",
            ),
            "Settings has separate sensitivity sliders for Look, RCS, and Free Camera. Look affects \
             steering, free look, and turret aim. RCS affects mouse translation. These settings do \
             not change gamepad sensitivity.",
            &[],
            "wiki/settings#mouse",
            None,
            &[],
            &["Look, RCS, and Free Camera have separate mouse sensitivity settings."],
        ),
        lesson(
            "advanced_graphics",
            Advanced,
            40,
            "Graphics presets",
            still(
                "advanced_graphics",
                "the settings screen on its graphics row with the Low, Medium and High preset \
                 picked out",
            ),
            "Low, Medium, and High presets trade visual detail for performance. High includes \
             camera shake and hit flashes. Medium removes camera shake. Low also removes hit \
             flashes and particles and renders the world at a lower resolution.",
            &[],
            "wiki/settings#graphics-quality",
            None,
            &[],
            &["Lower graphics presets remove visual effects to improve performance."],
        ),
        lesson(
            "advanced_audio",
            Advanced,
            45,
            "Audio mix",
            still(
                "advanced_audio",
                "the settings screen on its audio tab: the Master, Interface, World and Music \
                 sliders with their levels as whole percents",
            ),
            "Master, Interface, World, and Music have separate volume controls. Interface covers \
             menus, the HUD, and the flight computer. World covers sounds in the game world. Master \
             changes the final volume of every channel.",
            &[],
            "wiki/settings#audio",
            None,
            &[],
            &[
                "Master volume changes every channel while preserving their individual levels.",
            ],
        ),
    ];
    lessons.extend(open_world_lessons());
    lessons
}
