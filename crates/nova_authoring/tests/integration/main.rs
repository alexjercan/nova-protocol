//! Consolidated integration tests for `nova_authoring`.
//! Grouping them into one binary avoids paying 18 separate Bevy+avian links.

mod balance_audit_gate;
mod base_hull_greebles;
#[cfg(unix)]
mod base_nova_load;
mod campaign_membership;
mod content_lint_gate;
mod content_report_gate;
mod content_ron_parity;
mod generated_armament;
mod generated_doctrines;
mod generated_stations;
mod generated_wrecks;
mod ledger_campaign;
mod lesson_media;
mod lesson_wiki_links;
mod menu_waystation_motion;
mod research_tree;
mod start_role_census;
mod station_flight;
