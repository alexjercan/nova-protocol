//! `nova_report`: the in-game report tool (dev tools, native only).
//!
//! F10 takes a picture of the screen, stops the clocks and opens a box for a
//! text. Enter makes a report of both, and the report becomes a ticket in the
//! clanker-office of this project: the one whose folder is
//! [`ReportPlugin::project`]. There is no office to choose.
//!
//! - [`folder`] - the reports on disk. A report is written there first and
//!   leaves only when the Office has its ticket, so none is lost while the
//!   Office is closed.
//! - [`office`] - the connection to the Office. `clanker/spec/backend-and-mcp.md`
//!   (2.10 and 2.12) in the clanker-office repository owns the messages.
//! - [`outbox`] - the thread that writes and sends, so no frame waits for
//!   either.
//! - [`speech`] - the text by voice, through the Office.
//! - `open_save` - play the save of a report.
//! - [`marks`] - what the user draws on the picture.
//! - `form` - the box.
//!
//! The report also carries the world state, the last lines of the log and, in
//! an open world, a save of this moment. They are files, so the ticket has only
//! the words of the user.
//!
//! It sits above `nova_core`'s plugins: the game binary adds [`ReportPlugin`]
//! under the `debug` feature, and no shipped build links this crate.

#![warn(missing_docs)]

use std::{path::PathBuf, sync::mpsc::TryRecvError};

use bevy::{
    asset::uuid::Uuid,
    input::InputSystems,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
use nova_debug::{
    bevy_egui::{egui, EguiPlugin, EguiPrimaryContextPass},
    log_tail::LogTail,
    prelude::DebugHud,
};
use nova_gameplay::{
    prelude::{Clocks, FreezeOwner},
    GameStates,
};
use nova_scenario::prelude::CurrentScenario;
use nova_ui::prelude::{ClaimKeyboard, InputMode, InputModeSystems};
use nova_world_base::prelude::{copy_open_world, NovaWorldBaseSystems, WorldSaveSession};
use serde_json::{json, Value};

pub use crate::open_save::{unpack_save, CONFIG_ROOT_ENV};
use crate::{
    marks::{Mark, MarkType},
    outbox::{NewReport, Outbox, OutboxNews, ReportSave},
    speech::Speech,
};

pub mod folder;
mod form;
pub mod marks;
pub mod office;
mod open_save;
pub mod outbox;
pub mod speech;

/// Glob-import surface: the plugin, its key and the state of the tool.
pub mod prelude {
    pub use super::{ReportPlugin, ReportSystems, ReportTool, REPORT_KEYCODE, REPORT_PROJECT_ENV};
}

/// The key that opens the report box. F11 is the Nova Debug window and F12 the
/// screenshot.
pub const REPORT_KEYCODE: KeyCode = KeyCode::F10;

/// Names another project folder than [`ReportPlugin::project`], for a game that
/// runs from a copy of the source tree.
pub const REPORT_PROJECT_ENV: &str = "NOVA_REPORT_PROJECT";

/// How long the line about a finished report stays, in real seconds.
const NOTE_SECS: f32 = 6.0;

/// Where the report tool runs in a frame.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum ReportSystems {
    /// Read F10 and Escape, and keep every key from the game while the box is
    /// open. `PreUpdate`, after bevy's `InputSystems`.
    Keys,
    /// Draw the box and the line about the last report.
    /// `EguiPrimaryContextPass`.
    Ui,
    /// Read the world for a report that goes out. `Last`, after the world's own
    /// save: every writer of the frame is done then.
    Collect,
}

/// Adds the report tool. Add it after `DebugPlugin`: the box draws only when
/// `EguiPlugin` is there.
pub struct ReportPlugin {
    /// The folder of the project whose office gets the tickets.
    pub project: PathBuf,
}

impl Plugin for ReportPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<EguiPlugin>() {
            return;
        }
        let project = std::env::var_os(REPORT_PROJECT_ENV)
            .map_or_else(|| self.project.clone(), PathBuf::from);
        // The Office knows a project by its real path.
        let project = project.canonicalize().unwrap_or(project);
        let (Some(reports), Some(state)) = (folder::reports_root(), office::state_folder()) else {
            warn!("nova_report: this system has no folder for reports; F10 does nothing");
            return;
        };
        app.insert_resource(Outbox::start(reports, state));
        app.insert_resource(ReportTool::new(project));
        app.configure_sets(PreUpdate, ReportSystems::Keys.after(InputSystems));
        app.add_systems(
            PreUpdate,
            (
                claim_keyboard
                    .before(InputModeSystems)
                    .run_if(resource_exists::<InputMode>),
                read_keys.in_set(ReportSystems::Keys),
            ),
        );
        app.add_systems(Update, hear_outbox);
        app.add_systems(
            Last,
            send_draft
                .run_if(|tool: Res<ReportTool>| matches!(tool.phase, Phase::Sending(_)))
                .in_set(ReportSystems::Collect)
                .after(NovaWorldBaseSystems::Checkpoint),
        );
        app.add_systems(
            EguiPrimaryContextPass,
            form::draw_report_tool.in_set(ReportSystems::Ui),
        );
    }
}

/// What the tool shows now.
#[derive(Default)]
enum Phase {
    #[default]
    Closed,
    /// The picture is on its way from the renderer.
    Capturing,
    Writing(Draft),
    /// The user is done. The world still stands still for the report.
    Sending(Draft),
}

/// A report that the user still writes.
struct Draft {
    picture: image::RgbaImage,
    /// The picture as egui draws it. Made on the first frame of the box.
    texture: Option<egui::TextureHandle>,
    text: String,
    mark_kind: MarkType,
    /// The finished marks, the newest last.
    marks: Vec<Mark>,
    /// The mark that the user draws or writes now.
    open_mark: Option<Mark>,
    /// The recording, until its last word is in the text.
    speech: Option<Speech>,
    /// Why the last recording failed.
    speech_error: Option<String>,
}

impl Draft {
    fn new(picture: image::RgbaImage) -> Self {
        Self {
            picture,
            texture: None,
            text: String::new(),
            mark_kind: MarkType::default(),
            marks: Vec::new(),
            open_mark: None,
            speech: None,
            speech_error: None,
        }
    }

    /// Put the new words at the end of the text.
    fn hear(&mut self) {
        while let Some(speech) = &self.speech {
            match speech.next() {
                Ok(Ok(words)) => {
                    if !self.text.is_empty() && !self.text.ends_with(char::is_whitespace) {
                        self.text.push(' ');
                    }
                    self.text.push_str(words.trim());
                }
                Ok(Err(error)) => {
                    self.speech_error = Some(error);
                    self.speech = None;
                }
                Err(TryRecvError::Disconnected) => self.speech = None,
                Err(TryRecvError::Empty) => return,
            }
        }
    }

    /// Whether the user writes a text on the picture now.
    fn writes_on_picture(&self) -> bool {
        let open = self.open_mark.as_ref();
        open.is_some_and(|mark| mark.kind == MarkType::Text)
    }

    /// Keep the open mark if it shows anything.
    fn finish_mark(&mut self) {
        self.marks
            .extend(self.open_mark.take().filter(Mark::is_visible));
    }
}

/// The report tool: its box and the news about the last report.
#[derive(Resource)]
pub struct ReportTool {
    project: PathBuf,
    phase: Phase,
    /// The line about the last report, and when it goes away.
    note: Option<(String, Timer)>,
}

impl ReportTool {
    fn new(project: PathBuf) -> Self {
        Self {
            project,
            phase: Phase::Closed,
            note: None,
        }
    }

    /// Whether the box is open or about to open.
    pub fn is_open(&self) -> bool {
        !matches!(self.phase, Phase::Closed)
    }

    /// Whether the box is open and takes a text.
    pub fn is_writing(&self) -> bool {
        matches!(self.phase, Phase::Writing(_))
    }

    /// The line about the last report, while it is on screen.
    pub fn note(&self) -> Option<&str> {
        self.note.as_ref().map(|(text, _)| &**text)
    }

    fn say(&mut self, text: String) {
        self.note = Some((text, Timer::from_seconds(NOTE_SECS, TimerMode::Once)));
    }
}

/// While the box is open, keys are text: no verb of the game reads them.
fn claim_keyboard(tool: Res<ReportTool>, mut claims: MessageWriter<ClaimKeyboard>) {
    if tool.is_open() {
        claims.write(ClaimKeyboard(InputMode::Insert));
    }
}

/// F10 opens the box over whatever is on screen, F10 and Escape close it
/// without a report. Escape in a text on the picture only drops that text. The clocks stop from the key press on, so the state in the
/// report is the state in the picture.
fn read_keys(
    mut commands: Commands,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut tool: ResMut<ReportTool>,
    mut hud: ResMut<DebugHud>,
    mut clocks: Clocks,
) {
    if keys.just_pressed(REPORT_KEYCODE) {
        if tool.is_open() {
            tool.phase = Phase::Closed;
        } else {
            tool.phase = Phase::Capturing;
            commands
                .spawn(Screenshot::primary_window())
                .observe(take_picture);
        }
    } else if tool.is_open() && keys.just_pressed(KeyCode::Escape) {
        match &mut tool.phase {
            Phase::Writing(draft) if draft.writes_on_picture() => draft.open_mark = None,
            phase => *phase = Phase::Closed,
        }
        keys.clear_just_pressed(KeyCode::Escape);
    }
    if tool.is_open() {
        // egui reads the key messages, not this resource. The surface under the
        // box reads this one, and Enter or Escape must not reach it.
        keys.reset_all();
        clocks.hold(FreezeOwner::Report);
    } else {
        clocks.release(FreezeOwner::Report);
    }
    if hud.is_held() != tool.is_open() {
        hud.hold(tool.is_open());
    }
}

/// Open the box with the picture that the renderer took.
fn take_picture(captured: On<ScreenshotCaptured>, mut tool: ResMut<ReportTool>) {
    if !matches!(tool.phase, Phase::Capturing) {
        return;
    }
    match captured.image.clone().try_into_dynamic() {
        Ok(picture) => {
            tool.phase = Phase::Writing(Draft::new(picture.into_rgba8()));
        }
        Err(error) => {
            tool.phase = Phase::Closed;
            tool.say(format!("No report: the picture failed ({error})"));
        }
    }
}

/// Read the world, close the box and give the report to the [`Outbox`].
fn send_draft(world: &mut World) {
    let scene = scene_of(world);
    let state = nova_probe::capture_snapshot(world, "report");
    let log = world.get_resource::<LogTail>();
    let log = log.map(LogTail::text).unwrap_or_default();
    let save = copy_save(world);
    let mut tool = world.resource_mut::<ReportTool>();
    let Phase::Sending(mut draft) = std::mem::take(&mut tool.phase) else {
        return;
    };
    draft.finish_mark();
    let message = report_message(&tool.project, &draft.text, scene);
    tool.say("Sending the report ...".to_owned());
    world.resource::<Outbox>().send(NewReport {
        message,
        picture: draft.picture,
        marks: draft.marks,
        world: state,
        log,
        save,
    });
}

/// The open world as it is now, or its last save when it cannot freeze on this
/// frame. A scenario without a save has none.
fn copy_save(world: &mut World) -> Option<ReportSave> {
    let copy = copy_open_world(world)?;
    let folder = world.resource::<WorldSaveSession>().folder().clone();
    Some(match copy {
        Ok(world) => ReportSave::Now {
            slug: folder.slug,
            world: Box::new(world),
        },
        Err(error) => {
            info!("nova_report: the report has the last save: {error}");
            ReportSave::Last(folder)
        }
    })
}

/// The ticket header. The [`Outbox`] adds its attachment names and links.
fn report_message(project: &std::path::Path, text: &str, scene: String) -> Value {
    let body = text.trim();
    let mut title: String = body
        .lines()
        .next()
        .unwrap_or_default()
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect();
    title.truncate(title.floor_char_boundary(256));
    json!({
        "type": "ticket.create",
        "nonce": Uuid::new_v4().to_string(),
        "path": project,
        "source": "Game",
        "title": title.trim(),
        "body": body,
        "fields": [["Game", format!("Nova Protocol {}", nova_info::APP_VERSION)], ["Scene", scene]],
    })
}

/// What the player sees, in words: the scenario with its id, or the menu.
fn scene_of(world: &World) -> String {
    let playing = world
        .get_resource::<State<GameStates>>()
        .is_some_and(|state| *state.get() == GameStates::Playing);
    let scenario = world
        .get_resource::<CurrentScenario>()
        .and_then(|current| current.0.as_ref());
    match scenario {
        Some(scenario) if playing => format!("{} ({})", scenario.name, scenario.id),
        None if playing => "Editor".to_owned(),
        _ => "Main menu".to_owned(),
    }
}

/// Say what became of a report, and let the line go away after a time.
fn hear_outbox(mut tool: ResMut<ReportTool>, outbox: Res<Outbox>, time: Res<Time<Real>>) {
    while let Some(news) = outbox.news() {
        if let OutboxNews::Failed(error) = &news {
            warn!("nova_report: {error}");
        } else {
            info!("nova_report: {news}");
        }
        tool.say(news.to_string());
    }
    let ended = tool
        .bypass_change_detection()
        .note
        .as_mut()
        .is_some_and(|(_, timer)| timer.tick(time.delta()).is_finished());
    if ended {
        tool.note = None;
    }
}

#[cfg(test)]
mod tests;
