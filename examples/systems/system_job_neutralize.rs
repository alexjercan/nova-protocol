//! system_job_neutralize: Neutralize a named hostile hull, from the board to the hand-in.
//!
//! Boots the shipped app (via [`editor_app`]), starts New Game on a pinned
//! seed as the `bounty_hunter` start role, whose boards lean to this kind, and
//! walks the shared located-job range in [`located_jobs`]: find a living
//! station posting a neutralize job that names its own raider (generated
//! hostiles keep to their own civilization, so the board found none in its
//! field), dock, accept it off the Jobs tab, read the hand-in refused as not
//! done, undock, do the work in the world, see the open world mark the job
//! done, dock again and hand it in for the reward. The work is no fight: the
//! range spends the raider's sections as a scripted hit does.
//!
//! | # | marker | claim |
//! | - | - | - |
//! | 1 | `outcome: a neutralize job is posted and accepted` | a living station's board posts the kind; after the Accept click the job is held and its own raider stands under the poster's cell root, Enemy, the job's leg from the poster |
//! | 2 | `outcome: the hand-in is refused until the neutralize job is done` | docked at the poster with the job held and picked, its row shows no Hand in claim, and `JobHandInAt-0` shows with the hover `Hand in at <station>` |
//! | 3 | `outcome: the world marks the neutralize job done` | after the work the job is listed done while still held, and the kill list reads `Bounties handed in` 0 / 3 |
//! | 4 | `outcome: the hand-in pays the neutralize job` | docked again, the Hand in click pays the reward with the station's balance unchanged, lists the job completed, and the kill list reads `Bounties handed in` 1 / 3 |
//!
//! Headless smoke test (needs a display, e.g. `Xvfb :99 & DISPLAY=:99`):
//! ```text
//! NOVA_AUTOPILOT=1 NOVA_AUTOPILOT_DEADLINE=1800 \
//!   cargo run --example system_job_neutralize --features debug
//! # look for: `neutralize job: PASS the hand-in paid`,
//! #           `autopilot: cycle complete, no panic`
//! ```
//! `NOVA_CAPTURE=1` also writes `job-neutralize-board.png` of the Jobs tab
//! with the held job's row picked, `job-neutralize-inspector-done.png` of the
//! done job's row before the hand-in, and `job-neutralize-done.png` after the
//! hand-in.

use bevy::prelude::*;
use clap::Parser;

#[cfg(feature = "debug")]
#[path = "shared/located_jobs.rs"]
pub mod located_jobs;

#[derive(Parser)]
#[command(name = "system_job_neutralize")]
#[command(version = "1.0.0")]
#[command(
    about = "New Game on a pinned seed, dock at a living generated station, accept a neutralize \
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
            accepted: "outcome: a neutralize job is posted and accepted",
            refused: "outcome: the hand-in is refused until the neutralize job is done",
            done: "outcome: the world marks the neutralize job done",
            paid: "outcome: the hand-in pays the neutralize job",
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
        app.add_plugins(LocatedJobWalkPlugin(LocatedKindType::Neutralize, MARKERS));
        app.add_plugins(script(LocatedKindType::Neutralize));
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
