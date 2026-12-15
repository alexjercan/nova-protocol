//! `nova_channel`: the process channel - named inputs on stdin, player-view
//! snapshots on stdout, against the real headless app.
//!
//! One JSON object per line, both directions. Five input lanes (`input`,
//! `aim`, `text`, `key`, `pointer`) plus the bare-`tick` step instruction.
//! Back comes one snapshot line, schema 2:
//! `{schema, reason, frame, t_game, applied, input, player, diagnostics?}`.
//! `applied` echoes every consumed line with its tick - an echo, never a
//! verdict: see [`apply::AppliedEntry`]. `input` is what may be pressed THIS
//! tick. `player` is `nova_probe::capture_player_view`: what the HUD, the
//! Map, the target inset and the Sectors chart show, with other hulls named
//! by Map code and no other hull's health, scenario id, allegiance or AI
//! target. While the command modal is up, `player.ui.computer` carries the
//! prompt and the revealed CRT `scrollback`, oldest first, as `{kind, text}`.
//! While the TAB interface is open on a pane the run shows, `player.pane`
//! names it, with its tabs and the inputs that act on it, else it is `null`;
//! Jobs, Inventory (trade, loot, the Craft list, the picked recipe's
//! plan), Hull (the badges on screen, the picked section, the parts
//! table), Ships (the filtered table, the picked ship's verbs, the docked
//! station's offers), Stations (the docked and owned stations, the picked
//! station's hub or its Buy station), Production (the owned stations'
//! slots under the filters, the `+` rows, the picked slot's recipe table or
//! Stop and card), Research (the tree's drawn chips and links, the Queue
//! overlay, the player's research or the picked node's verbs), Factions
//! (the met civilizations under the filter, the picked one's Neighbours and
//! Ceasefire) and Map (the Local or Sectors view and its controls, the
//! player's pick as the detail panel prints it, the GOTO destination, Stop
//! and Go to) carry the rows, verbs, gates, picks and figures the pane
//! draws, each control by its `ui.targets` name
//! (`nova_interface::observe`). It still omits the Hull part in hand.
//! `diagnostics` is `nova_probe::capture_snapshot`, the raw world, present
//! only under `--channel-diagnostics`; without the flag it is never
//! captured. The `command` lane takes one Command-shell line; a leading `;`, the key that opens the prompt in game,
//! is stripped there and never sent as a key. THIS module doc is the wire
//! reference; `docs/keeping-docs-in-sync.md` routes the crate to
//! `docs/architecture.md` for the crate map and to `web/src/wiki/commands.md`
//! for the `command` lane's vocabulary, and deliberately names no second wire
//! reference.
//!
//! ## Where it writes
//!
//! Nothing here interprets the game. The input lane presses what the
//! registry binds ([`nova_input::dispatch`]), the pointer lane drives the
//! autopilot's gestures against the virtual primary window, and the text/key
//! lanes write the keyboard messages the prompt and the fields read - so every
//! condition, modifier and occlusion rule a player faces still runs.
//!
//! ## Wiring
//!
//! The binary installs [`NovaChannelPlugin`] LAST, after `editor_app`, under
//! `--channel <mode>` (debug-only, requires `--norender`): its runner replaces
//! the `ScheduleRunnerPlugin` one the headless builder set, and its writer
//! systems pin to fixed schedule slots.
//!
//! ## Cheats
//!
//! A channel session refuses every cheat command unless it was launched with
//! `--cheats`: the plugin inserts [`CheatsLockedAtLaunch`], which the
//! dispatcher checks before arming, for the `command` lane and the CRT prompt
//! the `text`/`key` lanes can type into alike. `--cheats` arms nothing and
//! marks nothing; `cheats enable` still does both.
//!
//! ## Diagnostics
//!
//! `--channel-diagnostics` sets [`NovaChannelPlugin::diagnostics`]. It is
//! independent of `--cheats`: a referee or a debugger reads `diagnostics`,
//! a driver that plays reads `player`.
//!
//! ## Command scope
//!
//! Every channel session, `--cheats` or not, inserts
//! [`PlayerScopedCommands`]: a ship or station ID resolves only an owned hull,
//! and a miss or Tab completion lists only owned IDs. `variables`,
//! `encounters` and `encounter start` are refused. `contacts` and `lock` use
//! Local map codes, not hull IDs. `lock` refuses a contact out of sensor sight
//! or a code shared by several contacts.
#![warn(missing_docs)]

pub mod apply;
pub mod protocol;
pub mod record;
pub mod runner;

use bevy::{
    ecs::message::MessageUpdateSystems, picking::PickingSystems, prelude::*,
    time::TimeUpdateStrategy, window::PrimaryWindow,
};
use bevy_enhanced_input::prelude::EnhancedInputSystems;
use nova_command::prelude::PlayerScopedCommands;
use nova_gameplay::prelude::CheatsLockedAtLaunch;

use crate::{
    apply::{channel_input_writer, channel_pointer_writer, ChannelAck, ChannelFrame},
    runner::{channel_runner, TICK_DT},
};

/// How the channel gates the clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelMode {
    /// The clock is the schedule: the world advances only to a line's `tick`,
    /// then answers with a snapshot and waits. EOF is an exit.
    Step,
    /// The app runs at its own pace; lines apply on the next frame, a passed
    /// tick is reported `late`, EOF just closes the lane.
    Free,
}

impl std::str::FromStr for ChannelMode {
    type Err = String;

    fn from_str(mode: &str) -> Result<Self, Self::Err> {
        match mode {
            "step" => Ok(Self::Step),
            "free" => Ok(Self::Free),
            other => Err(format!("no channel mode named `{other}` (step, free)")),
        }
    }
}

/// The whole channel: the virtual window, the two lane writers in their pinned
/// slots, and the stdin/stdout runner.
pub struct NovaChannelPlugin {
    /// How the clock is gated.
    pub mode: ChannelMode,
    /// `Some(dir)` arms the frame recorder: every tick is drawn offscreen and
    /// saved as `dir/frame_%06d.png`. Needs the offscreen assembly
    /// (`AppBuilder::offscreen`) - on the plain headless one there is no GPU
    /// and the screenshots have nothing to read.
    pub record: Option<std::path::PathBuf>,
    /// `--cheats`: whether cheat commands may run in this session at all.
    /// `false` locks them for the whole process.
    pub cheats: bool,
    /// `--channel-diagnostics`: add the raw world snapshot to every snapshot
    /// line as `diagnostics`. Independent of [`Self::cheats`].
    pub diagnostics: bool,
}

/// The channel's writer systems, for anything that must order against them.
#[derive(Debug, Clone, PartialEq, Eq, Hash, SystemSet)]
pub struct NovaChannelSystems;

impl Plugin for NovaChannelPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ChannelFrame>();
        app.init_resource::<ChannelAck>();
        app.insert_resource(PlayerScopedCommands);
        if !self.cheats {
            app.insert_resource(CheatsLockedAtLaunch);
        }

        // One virtual window buys the whole pointer: picking walks
        // window -> camera -> UI exactly as if a real one existed. A headless
        // app has none; a windowed one keeps its own.
        let has_window = app
            .world_mut()
            .query_filtered::<Entity, With<PrimaryWindow>>()
            .iter(app.world())
            .next()
            .is_some();
        if !has_window {
            app.world_mut().spawn((
                Window {
                    resolution: (1280, 720).into(),
                    ..default()
                },
                PrimaryWindow,
            ));
        }

        // AFTER the window: the recorder sizes its image to it.
        if let Some(dir) = &self.record {
            record::setup(app, dir.clone());
            let image = app
                .world()
                .resource::<record::ChannelRecorder>()
                .image
                .clone();
            let size = app
                .world()
                .resource::<Assets<Image>>()
                .get(&image)
                .expect("the offscreen recorder target exists")
                .texture_descriptor
                .size;
            nova_autopilot::loops::arm_channel_session(
                app,
                image,
                dir.clone(),
                (size.width, size.height),
            );
        }

        // The pointer lane rides the picking backend's own slot - the one the
        // autopilot's cursor pin holds - so a gesture lands the frame it was
        // scheduled for instead of one later.
        app.add_systems(
            First,
            channel_pointer_writer
                .in_set(NovaChannelSystems)
                .after(MessageUpdateSystems)
                .before(PickingSystems::Input),
        );
        // The key/name lanes land after bevy clears the `just_*` edges and
        // before the enhanced-input rigs prepare, the autopilot's slot.
        app.add_systems(
            PreUpdate,
            channel_input_writer
                .in_set(NovaChannelSystems)
                .after(bevy::input::InputSystems)
                .before(EnhancedInputSystems::Prepare),
        );

        if self.mode == ChannelMode::Step {
            app.insert_resource(TimeUpdateStrategy::ManualDuration(TICK_DT));
        }
        app.set_runner(channel_runner(
            self.mode,
            self.diagnostics
                .then_some(nova_probe::capture_snapshot as runner::RawCapture),
        ));
    }
}

/// Glob-import surface: the plugin, its mode, and the wire types a test or a
/// harness names.
pub mod prelude {
    pub use crate::{
        apply::{AppliedEntry, ChannelAck, ChannelFrame},
        protocol::{parse_line, Envelope, Lane, PointerCmd, PointerTarget},
        record::ChannelRecorder,
        ChannelMode, NovaChannelPlugin, NovaChannelSystems,
    };
}
