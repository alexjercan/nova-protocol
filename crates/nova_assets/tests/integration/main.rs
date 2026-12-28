//! Consolidated integration tests for `nova_assets`.
//! Grouping them into one binary avoids paying 21 separate Bevy+avian links.

mod boot_loading_gate;
mod cubemap_meta;
mod mod_binary_resources;
mod mod_cache_install;
mod neutralized_ships;
mod nova_bundle_loading;
mod nova_namespace_ownership;
mod nova_section_packs;
mod portal_install;
mod scenario_act_machine;
mod scenario_branch_choice;
mod scenario_gate_course;
mod scenario_provocation;
mod section_load_gate;
