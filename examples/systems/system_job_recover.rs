//! system_job_recover: Recover a marked stack from a named wreck, from the board to the hand-in.
//!
//! Boots the shipped app (via [`editor_app`]), starts New Game on a pinned
//! seed as the `scavenger` start role, whose boards lean to this kind, and
//! walks the shared located-job range in [`located_jobs`]: find a living
//! station posting a recover job that names its own wreck, dock, accept it
//! off the Jobs tab, read
//! the hand-in refused as not done, undock, do the work in the world, see the
//! job read ready the moment the stack is aboard, dock again and hand it in
//! for the reward.
//!
//! | # | marker | claim |
//! | - | - | - |
//! | 1 | `outcome: a recover job is posted and accepted` | a living station's board posts the kind; after the Accept click the job is held and its own wreck stands under the poster's cell root, a neutral derelict with the stack aboard, the job's leg from the poster |
//! | 2 | `outcome: the hand-in is refused until the recover job is done` | docked at the poster with the job held and picked, its row shows no Hand in claim, and `JobHandInAt-0` shows with the hover `Hand in at <station>` |
//! | 3 | `outcome: the world marks the recover job done` | after the Take, still docked with the wreck, the job reads ready while still held, with no done mark |
//! | 4 | `outcome: the hand-in pays the recover job` | docked again, the Hand in click pays the reward with the station's balance unchanged and lists the job completed |
//!
//! After claim 4 the range closes the interface and waits for the dialogue box
//! in which Station Control logs the world's first delivery and its bonus.
//!
//! Headless smoke test (needs a display, e.g. `Xvfb :99 & DISPLAY=:99`):
//! ```text
//! NOVA_AUTOPILOT=1 NOVA_AUTOPILOT_DEADLINE=1800 \
//!   cargo run --example system_job_recover --features debug
//! # look for: `recover job: PASS the hand-in paid`,
//! #           `autopilot: cycle complete, no panic`
//! ```
//! `NOVA_CAPTURE=1` also writes `job-recover-board.png` of the Jobs tab
//! with the held job's row picked, `job-recover-inspector-done.png` of the
//! done job's row before the hand-in, `job-recover-done.png` after the
//! hand-in, and `job-recover-control.png` of the flight HUD with the Station
//! Control line.

use bevy::prelude::*;
use clap::Parser;

#[cfg(feature = "debug")]
#[path = "shared/located_jobs.rs"]
pub mod located_jobs;

#[derive(Parser)]
#[command(name = "system_job_recover")]
#[command(version = "1.0.0")]
#[command(
    about = "New Game on a pinned seed, dock at a living generated station, accept a recover \
             job off its board, do the work in the world and hand it in. Autopilot-only \
             correctness range",
    long_about = None
)]
struct Cli;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();

    // This run's own settings: no player's saved world may be in the way.
    std::env::set_var(
        nova_assets::storage::CONFIG_ROOT_ENV,
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "target/example-profiles/{}-{}-{}",
            env!("CARGO_CRATE_NAME"),
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("the clock is after 1970")
                .as_nanos(),
        )),
    );

    let mut app = nova_protocol::prelude::editor_app(true, None);

    #[cfg(feature = "debug")]
    {
        use located_jobs::{script, LocatedJobMarkers, LocatedJobWalkPlugin, LocatedKindType};

        // The roster test reads the markers off this file, beside the walk.
        const MARKERS: LocatedJobMarkers = LocatedJobMarkers {
            accepted: "outcome: a recover job is posted and accepted",
            refused: "outcome: the hand-in is refused until the recover job is done",
            done: "outcome: the world marks the recover job done",
            paid: "outcome: the hand-in pays the recover job",
            escort: None,
            short: None,
        };

        if std::env::var_os("NOVA_AUTOPILOT").is_some() {
            app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
                bevy::ecs::error::panic,
            ));
        }
        // No frame-time claim: the range holds the job's path.
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        app.add_plugins(LocatedJobWalkPlugin(LocatedKindType::Recover, MARKERS));
        app.add_plugins(control::after_the_hand_in(script(LocatedKindType::Recover)));
        app.add_systems(
            Startup,
            (
                nova_protocol::nova_debug::harness::force_capture_resolution,
                nova_protocol::nova_debug::harness::hide_dev_overlays,
            ),
        );
    }

    app.run()
}

/// The beat after the hand-in: Station Control logs the first delivery.
#[cfg(feature = "debug")]
mod control {
    use std::sync::Arc;

    use bevy::prelude::*;
    use nova_protocol::{
        nova_debug::harness::{shoot, AutopilotPlugin, Predicate},
        prelude::*,
    };

    use super::located_jobs::{tap, unpaused, BEAT_SECS, FIRST_DELIVERY_BONUS_CR, SETTLE_FRAMES};

    /// Who speaks the line, as the dialogue box prints the speaker.
    const SPEAKER: &str = "STATION CONTROL";
    /// How the line opens.
    const LINE_OPENS: &str = "First delivery logged.";

    /// The PNG the capture path shoots of the flight HUD with the line.
    const SHOT: &str = "job-recover-control.png";

    /// A text on screen satisfies `check`.
    fn a_text(check: impl Fn(&str) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(move |world: &World| {
            world
                .try_query::<&Text>()
                .is_some_and(|mut texts| texts.iter(world).any(|text| check(&text.0)))
        })
    }

    /// Append the beat to a walk that ends docked at the poster with the job
    /// handed in and the Jobs tab open: close the interface, wait for the
    /// dialogue box that names the speaker and the bonus, and shoot it.
    pub(super) fn after_the_hand_in(
        script: AutopilotPlugin<GameStates>,
    ) -> AutopilotPlugin<GameStates> {
        let bonus = format!("{FIRST_DELIVERY_BONUS_CR} cr bonus");
        tap(script, "the interface key", "interface_toggle", unpaused())
            .step("recover job: Station Control logs the first delivery")
            .until(and(
                and(
                    a_text(|text| text.to_uppercase().contains(SPEAKER)),
                    a_text(move |text| text.starts_with(LINE_OPENS) && text.contains(&bonus)),
                ),
                frames(SETTLE_FRAMES),
            ))
            .deadline(BEAT_SECS)
            .add()
            .step("recover job: shoot the Station Control line")
            .on_enter(|world: &mut World| {
                info!("recover job: PASS Station Control logged the first delivery");
                shoot(world, SHOT);
            })
            .until(shot_written(SHOT))
            .deadline(BEAT_SECS)
            .add()
    }
}
