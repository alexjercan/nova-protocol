//! Security/integrity refusal tests for the Portal mod installer:
//! a downloaded file with a mismatched size or sha256 fails the install and
//! writes nothing to the local mod cache.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};

use bevy::{
    asset::{AssetPlugin, RecursiveDependencyLoadState, UntypedAssetId},
    prelude::*,
    state::app::StatesPlugin,
};
use nova_assets::{
    mod_cache,
    portal::{
        FetchPortalCatalog, FetchResult, InstallJobs, InstallPortalMod, InstallStatus,
        PortalClient, PortalConfig, PortalPlugin, PortalTransport, RemoteCatalog,
        RemoteCatalogState,
    },
    prelude::*,
};
use nova_gameplay::prelude::GameStates;
use nova_mod_format::{ModMeta, PortalCatalog, PortalEntry, PortalFile, PORTAL_SCHEMA_VERSION};
use nova_modding::prelude::{InstalledCatalog, NovaModdingPlugin};
use sha2::{Digest, Sha256};

static ENV_LOCK: Mutex<()> = Mutex::new(());

/// Serializes env-var mutation across tests and points `NOVA_MODDING_CACHE_ROOT`
/// at a fresh temporary directory.
struct CacheRootGuard {
    _lock: MutexGuard<'static, ()>,
    root: tempfile::TempDir,
}

fn cache_root_guard() -> CacheRootGuard {
    let lock = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let root = tempfile::tempdir().expect("temp cache root");
    std::env::set_var("NOVA_MODDING_CACHE_ROOT", root.path());
    std::env::remove_var("NOVA_MODDING_PORTAL_URL");
    CacheRootGuard { _lock: lock, root }
}

fn portal_app() -> App {
    let mut app = App::new();
    mod_cache::register_mods_source(&mut app);
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin {
            file_path: "../../assets".to_string(),
            ..default()
        },
    ));
    app.add_plugins(NovaModdingPlugin);
    app.add_plugins(StatesPlugin);
    app.init_state::<GameStates>();
    app.init_resource::<EnabledMods>();
    app.init_resource::<DownloadedMods>();
    app.init_resource::<ModCatalog>();
    app.init_resource::<OptionalBundles>();
    app.init_resource::<ModQuarantine>();
    app.add_plugins(PortalPlugin);
    app.add_systems(Update, nova_assets::mark_installed_bundles_loaded);
    app.add_systems(
        Update,
        nova_assets::register_bundles_for_test
            .run_if(resource_exists::<GameAssets>)
            .run_if(nova_assets::installed_set_changed),
    );
    app
}

fn pump_until<T>(app: &mut App, what: &str, mut f: impl FnMut(&mut App) -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        app.update();
        if let Some(value) = f(app) {
            return value;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn wait_recursive_loaded(
    app: &mut App,
    asset_server: &AssetServer,
    handle: UntypedAssetId,
    what: &str,
) {
    let server = asset_server.clone();
    let what_owned = what.to_string();
    pump_until(app, what, move |_| {
        match server.get_recursive_dependency_load_state(handle) {
            Some(RecursiveDependencyLoadState::Loaded) => Some(()),
            Some(RecursiveDependencyLoadState::Failed(err)) => {
                panic!("{what_owned} failed to load: {err}")
            }
            _ => None,
        }
    });
}

fn game_assets_with_catalog(catalog: Handle<InstalledCatalog>) -> GameAssets {
    GameAssets {
        cubemap: Handle::default(),
        asteroid_texture: Handle::default(),
        hull_01: Handle::default(),
        turret_yaw_01: Handle::default(),
        turret_pitch_01: Handle::default(),
        turret_barrel_01: Handle::default(),
        torpedo_bay_01: Handle::default(),
        fps_icon: Handle::default(),
        target_sprite: Handle::default(),
        nova_crt_mark: Handle::default(),
        ui_sfx: Default::default(),
        key_glyphs: Default::default(),
        catalog,
    }
}

fn ready_shipped_catalog(app: &mut App) {
    let asset_server = app.world().resource::<AssetServer>().clone();
    let catalog: Handle<InstalledCatalog> = asset_server.load("mods.catalog.nova");
    wait_recursive_loaded(
        app,
        &asset_server,
        catalog.id().untyped(),
        "the mods catalog",
    );
    app.world_mut()
        .insert_resource(game_assets_with_catalog(catalog));
    app.world_mut()
        .insert_resource(EnabledMods(["base".to_string()].into_iter().collect()));
    app.update();
}

fn pump_install_failure(app: &mut App, id: &str) -> String {
    let id = id.to_string();
    pump_until(app, "the install to fail", move |app| {
        match app.world().resource::<InstallJobs>().0.get(&id) {
            Some(InstallStatus::Failed(reason)) => Some(reason.clone()),
            _ => None,
        }
    })
}

fn assert_nothing_committed(app: &App, guard: &CacheRootGuard, id: &str, paths: &[String]) {
    assert!(
        !mod_cache::read_index()
            .unwrap_or_default()
            .iter()
            .any(|r| r.id == id),
        "a failed install must not leave an index record for '{id}'"
    );
    for path in paths {
        assert_eq!(
            mod_cache::read_mod_file(id, path),
            None,
            "a failed install must not leave cached bytes for '{id}/{path}'"
        );
    }
    assert!(
        !guard.root.path().join("mods").join(id).exists(),
        "a failed install must not leave a cache directory for '{id}'"
    );
    assert!(
        !app.world()
            .resource::<DownloadedMods>()
            .0
            .iter()
            .any(|m| m.record.id == id),
        "a failed install must not reach DownloadedMods"
    );
}

struct MockTransport(HashMap<String, FetchResult>);

impl PortalTransport for MockTransport {
    fn fetch(&self, url: &str, on_done: Box<dyn FnOnce(FetchResult) + Send>) {
        on_done(
            self.0
                .get(url)
                .cloned()
                .unwrap_or_else(|| Err(format!("HTTP 404 Not Found ({url})"))),
        );
    }
}

const MOCK_BASE: &str = "http://portal.test/mods";

fn mock_files() -> Vec<(String, Vec<u8>)> {
    vec![
        (
            "mockmod.bundle.nova".to_string(),
            b"bundle {\n    name \"Mock Mod\"\n    version \"1.0.0\"\n    content [\"scenarios/mock.nova\"]\n}\n"
                .to_vec(),
        ),
        ("scenarios/mock.nova".to_string(), b"// mock\n".to_vec()),
    ]
}

fn entry_for(id: &str, files: &[(String, Vec<u8>)]) -> PortalEntry {
    PortalEntry {
        id: id.to_string(),
        version: "1.0.0".to_string(),
        bundle: files[0].0.clone(),
        meta: ModMeta {
            name: "Mock Mod".to_string(),
            version: "1.0.0".to_string(),
            ..Default::default()
        },
        files: files
            .iter()
            .map(|(path, bytes)| PortalFile {
                path: path.clone(),
                size: bytes.len() as u64,
                sha256: format!("{:x}", Sha256::digest(bytes)),
            })
            .collect(),
        total_size: files.iter().map(|(_, b)| b.len() as u64).sum(),
    }
}

fn catalog_bytes(entries: Vec<PortalEntry>) -> Vec<u8> {
    serde_json::to_vec(&PortalCatalog {
        schema_version: PORTAL_SCHEMA_VERSION,
        entries,
    })
    .expect("serialize the mock catalog")
}

fn mock_routes(
    entry: &PortalEntry,
    served: &[(String, FetchResult)],
) -> HashMap<String, FetchResult> {
    let mut routes = HashMap::new();
    routes.insert(
        format!("{MOCK_BASE}/catalog.json"),
        Ok(catalog_bytes(vec![entry.clone()])),
    );
    for (path, result) in served {
        routes.insert(
            format!("{MOCK_BASE}/{}/{}/{path}", entry.id, entry.version),
            result.clone(),
        );
    }
    routes
}

fn mock_app(routes: HashMap<String, FetchResult>) -> App {
    let mut app = portal_app();
    app.insert_resource(PortalClient(Arc::new(MockTransport(routes))));
    app.insert_resource(PortalConfig {
        base_url: MOCK_BASE.to_string(),
    });
    ready_shipped_catalog(&mut app);
    app.world_mut().trigger(FetchPortalCatalog);
    pump_until(&mut app, "the mock catalog", |app| {
        match &app.world().resource::<RemoteCatalog>().state {
            RemoteCatalogState::Ready(_) => Some(()),
            RemoteCatalogState::Error(error) => panic!("mock catalog fetch failed: {error}"),
            _ => None,
        }
    });
    app
}

fn paths_of(files: &[(String, Vec<u8>)]) -> Vec<String> {
    files.iter().map(|(p, _)| p.clone()).collect()
}

/// A corrupted body (same length, one byte flipped) fails the sha256 check
/// and commits nothing to disk.
#[test]
fn sha_mismatch_fails_the_install_and_commits_nothing() {
    let guard = cache_root_guard();
    let files = mock_files();
    let entry = entry_for("mockmod", &files);

    let mut corrupted = files[1].1.clone();
    corrupted[0] ^= 0xff;
    let served = vec![
        (files[0].0.clone(), Ok(files[0].1.clone())),
        (files[1].0.clone(), Ok(corrupted)),
    ];
    let mut app = mock_app(mock_routes(&entry, &served));

    app.world_mut().trigger(InstallPortalMod {
        id: "mockmod".to_string(),
    });
    let reason = pump_install_failure(&mut app, "mockmod");
    assert!(
        reason.contains("sha256"),
        "the failure names the integrity check: {reason}"
    );
    assert_nothing_committed(&app, &guard, "mockmod", &paths_of(&files));
}

/// A truncated body (catalog size not met) fails the size check and commits
/// nothing to disk.
#[test]
fn size_mismatch_fails_the_install_and_commits_nothing() {
    let guard = cache_root_guard();
    let files = mock_files();
    let entry = entry_for("mockmod", &files);

    let truncated = files[1].1[..files[1].1.len() - 1].to_vec();
    let served = vec![
        (files[0].0.clone(), Ok(files[0].1.clone())),
        (files[1].0.clone(), Ok(truncated)),
    ];
    let mut app = mock_app(mock_routes(&entry, &served));

    app.world_mut().trigger(InstallPortalMod {
        id: "mockmod".to_string(),
    });
    let reason = pump_install_failure(&mut app, "mockmod");
    assert!(
        reason.contains("size mismatch"),
        "the failure names the size check: {reason}"
    );
    assert_nothing_committed(&app, &guard, "mockmod", &paths_of(&files));
}
