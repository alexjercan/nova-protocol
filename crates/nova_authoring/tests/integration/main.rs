//! Consolidated integration tests for `nova_authoring`.
//! Grouping them into one binary avoids paying 18 separate Bevy+avian links.

#[cfg(unix)]
mod base_nova_load;
mod content_lint_gate;
mod content_ron_parity;
mod station_flight;
