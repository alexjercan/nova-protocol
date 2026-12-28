//! Consolidated integration tests for `nova_core`.
//! Grouping them into one binary avoids paying 5 separate Bevy+avian links.

mod compute_worker_cap;
mod cubemap_meta_app_config;
mod destroyed_station_release;
mod save_continuity;
mod world_resume_refusal;
