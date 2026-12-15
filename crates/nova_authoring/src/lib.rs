//! `nova_authoring` is the OFFLINE half of the content pipeline: the Rust
//! builders that define every built-in scenario and section, the serializer
//! that writes them to the committed `assets/base/**/*.content.ron`, and the
//! lint/balance walk that validates a content tree. None of that runs in the
//! game: the runtime loads the serialized RON instead.
//!
//! Touch this crate to change what built-in content IS (a builder under
//! `base_content`, then `content gen`), or to change what the `content lint`
//! gate accepts.
//!
//! The CLI over all of it is [`cli`], reached as the game binary's `content`
//! subcommand:
//!
//! ```text
//! cargo run content gen
//! cargo run content lint [--target <mod>]
//! ```
#![warn(missing_docs)]

mod base_content;

pub mod balance;
/// Narrow runtime-neutral access to the shipped fleet: the ids a scenario
/// spawns each craft by, and the section ids its weapons answer to.
///
/// The visual benches under `examples/playable/` pose the SHIPPED ships. They
/// reach them through these ids rather than re-authoring the hulls, so a
/// silhouette or a mount that moves in `base_content` moves in the bench too.
pub mod built_in_ships {
    pub use crate::base_content::ships::{
        design, DEBRIS_PLATE_SHIP_ID, FREIGHTER_DERELICT_SHIP_ID, INTERCEPTOR_SHIP_ID,
        LIGHT_FREIGHTER_SHIP_ID, LINE_WARSHIP_SHIP_ID, MINING_TUG_EMITTER_ID, MINING_TUG_SHIP_ID,
        PATROL_PICKET_SHIP_ID, RAIDER_SHIP_ID, SALVAGE_HAULER_SHIP_ID,
    };
}
/// Generic constructors for Rust-authored scenario configuration.
pub mod scenario_helpers;
// The CLI driver is native-only: `gen` writes through
// `nova_assets::storage::write_atomic`, which does not exist on wasm - and the
// wasm game bundle never exposes the subcommand anyway (the root package
// target-gates this whole crate off wasm).
#[cfg(not(target_arch = "wasm32"))]
pub mod cli;
pub mod content_report;
/// Deterministic serialization of the private built-in content inventory.
pub mod generation;
pub mod lint_walk;
#[cfg(not(target_arch = "wasm32"))]
pub mod migrate;

/// Glob-import surface: `use nova_authoring::prelude::*` brings the content
/// report model, the lint/balance walk entry points and the RON generation
/// surface into scope.
pub mod prelude {
    pub use super::{
        balance::prelude::*, built_in_ships::*, content_report::prelude::*, generation::prelude::*,
        lint_walk::prelude::*, scenario_helpers::prelude::*,
    };
}
