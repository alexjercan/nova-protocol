//! Consolidated integration tests for `nova_core`.
//! Grouping them into one binary avoids paying 5 separate Bevy+avian links.

mod compute_worker_cap;
mod cubemap_meta_app_config;
mod destroyed_station_release;
mod save_continuity;
mod world_resume_refusal;

#[path = "../../../../tests/support/process_profile.rs"]
mod process_profile;

fn test_profile() -> Option<std::path::PathBuf> {
    process_profile::isolated_profile(|child, root| {
        child
            .env(nova_assets::storage::CONFIG_ROOT_ENV, root)
            .env(
                nova_assets::mod_cache::MOD_CACHE_ROOT_ENV,
                root.join("cache"),
            )
            .env(
                "BEVY_ASSET_ROOT",
                std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."),
            )
            .env("NOVA_SEED", "7");
    })
}
