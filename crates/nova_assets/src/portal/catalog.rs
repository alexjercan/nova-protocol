//! The CATALOG half: fetch `catalog.json`, gate it on the portal schema
//! version, and persist the last-good body as the Explore tab's offline
//! fallback.

use bevy::prelude::*;
use nova_mod_format::{PortalCatalog, MAX_CATALOG_BYTES, PORTAL_SCHEMA_VERSION};

use super::{transport::FetchResult, PortalChannel, PortalMsg};
use crate::portal::{config::PortalConfig, transport::PortalClient};

/// Trigger: (re)fetch the portal catalog. Result lands in [`RemoteCatalog`].
#[derive(Event, Clone, Debug)]
pub struct FetchPortalCatalog;

/// The fetched portal catalog: the fetch state machine the Explore UI renders
/// plus the LAST-GOOD catalog (the offline fallback). State transitions never
/// clear `last_good`: a successful fetch refreshes it (and persists the raw
/// body through `last_good_store`), startup loads it back, and every failure
/// leaves it standing for the UI's stale rendering.
#[derive(Resource, Clone, Debug, Default)]
pub struct RemoteCatalog {
    /// The current fetch's state.
    pub state: RemoteCatalogState,
    /// The most recent catalog that passed the schema gate - this session's
    /// or, via the persisted store, a previous run's. `None` until a first
    /// successful fetch ever.
    pub last_good: Option<PortalCatalog>,
}

/// The catalog fetch's state machine - what the Explore UI renders. Entries
/// keep the catalog's own order (sorted by id at generation).
#[derive(Clone, Debug, Default)]
pub enum RemoteCatalogState {
    /// Nothing fetched yet.
    #[default]
    Idle,
    /// A fetch is in flight.
    Fetching,
    /// The catalog arrived and passed the schema gate.
    Ready(PortalCatalog),
    /// The fetch or decode failed (message is user-presentable).
    Error(String),
}

/// Kick a catalog fetch (idempotent while one is in flight).
pub(super) fn on_fetch_portal_catalog(
    _: On<FetchPortalCatalog>,
    config: Res<PortalConfig>,
    client: Res<PortalClient>,
    channel: Res<PortalChannel>,
    mut remote: ResMut<RemoteCatalog>,
) {
    if matches!(remote.state, RemoteCatalogState::Fetching) {
        warn!("portal: a catalog fetch is already in flight; ignoring the re-trigger");
        return;
    }
    remote.state = RemoteCatalogState::Fetching;
    let tx = channel.tx.clone();
    client.0.fetch(
        &config.catalog_url(),
        Box::new(move |result| {
            let _ = tx.send(PortalMsg::Catalog(result));
        }),
    );
}

/// Decode a fetched catalog body. The SCHEMA GATE runs first, on a minimal
/// probe of `schema_version` alone: an unknown version must be reported AS
/// unknown, never as a misparse of a shape this build does not know (and a
/// same-shaped future catalog must not silently half-parse either).
pub(super) fn decode_catalog(result: FetchResult) -> RemoteCatalogState {
    let bytes = match result {
        Ok(bytes) => bytes,
        Err(error) => {
            return RemoteCatalogState::Error(format!("portal catalog fetch failed: {error}"))
        }
    };
    // The size gate runs before EITHER parse. `ehttp` buffers a whole response
    // body before the callback, so this is the earliest point the client
    // controls - bounding the decode, not the socket read.
    if bytes.len() > MAX_CATALOG_BYTES {
        return RemoteCatalogState::Error(format!(
            "portal catalog is {} bytes (max {MAX_CATALOG_BYTES}); refusing to parse it",
            bytes.len()
        ));
    }
    #[derive(serde::Deserialize)]
    struct SchemaProbe {
        schema_version: u32,
    }
    let probe: SchemaProbe = match serde_json::from_slice(&bytes) {
        Ok(probe) => probe,
        Err(error) => {
            return RemoteCatalogState::Error(format!("portal catalog does not parse: {error}"))
        }
    };
    if probe.schema_version != PORTAL_SCHEMA_VERSION {
        return RemoteCatalogState::Error(format!(
            "portal catalog schema_version {} is not supported (this build reads {}); \
             update the game to browse this portal",
            probe.schema_version, PORTAL_SCHEMA_VERSION
        ));
    }
    match serde_json::from_slice::<PortalCatalog>(&bytes) {
        Ok(catalog) => match catalog.check_size() {
            Ok(()) => RemoteCatalogState::Ready(catalog),
            Err(error) => RemoteCatalogState::Error(error),
        },
        Err(error) => RemoteCatalogState::Error(format!("portal catalog does not parse: {error}")),
    }
}

/// Gate a persisted last-good body exactly like a fetched one: only a catalog
/// that (still) passes the schema gate becomes the offline fallback. A store
/// written by a different build, carrying a schema this one does not read,
/// is dropped - never half-trusted.
pub(super) fn decode_last_good(bytes: Vec<u8>) -> Option<PortalCatalog> {
    match decode_catalog(Ok(bytes)) {
        RemoteCatalogState::Ready(catalog) => Some(catalog),
        _ => None,
    }
}

/// Cross-platform persistence of the last-good portal catalog (the Explore
/// tab's offline fallback) - the mod_prefs small-store idiom: best-effort, a
/// missing/corrupt store reads as `None`, write failures are logged and never
/// fatal. The stored value is the RAW fetched JSON (not a re-encoding), so
/// the startup load runs the exact decode + schema gate a live fetch does.
///
/// The native file lives under the MOD CACHE's data root, not the config dir:
/// the catalog is cached wire data, not a user preference, and the cache
/// root's `NOVA_MODDING_CACHE_ROOT` override is what keeps the integration rigs
/// (which fetch localhost catalogs through the real plugin) from writing into
/// the developer's real store. Both halves take the store's NAME from
/// [`mod_cache::PORTAL_CATALOG_KEY`](crate::mod_cache::PORTAL_CATALOG_KEY), and
/// the web half namespaces it through `storage::WebStorage`.
pub(super) mod last_good_store {
    /// Store cap - a cap, not a quota: the whole real catalog is a few KiB, and
    /// a body too large to be worth caching (or a hostile one) is simply not
    /// persisted; the in-memory `last_good` still serves the session. Enforced
    /// on BOTH directions: the store file is user-writable input, so the
    /// startup load checks the size before reading a byte, never slurping an
    /// unbounded blob.
    pub const MAX_LAST_GOOD_BYTES: usize = 256 * 1024;

    pub fn load() -> Option<Vec<u8>> {
        backend::load()
    }

    pub fn save(bytes: &[u8]) {
        backend::save(bytes);
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub mod backend {
        use std::path::{Path, PathBuf};

        use bevy::log::warn;

        use super::MAX_LAST_GOOD_BYTES;

        /// `<data_root>/portal_catalog.json` (the mod cache's root resolution,
        /// including its test override).
        fn store_path() -> Option<PathBuf> {
            crate::mod_cache::portal_catalog_store_path()
        }

        pub fn load() -> Option<Vec<u8>> {
            load_from(&store_path()?)
        }

        pub fn save(bytes: &[u8]) {
            let Some(path) = store_path() else {
                warn!("portal: no data dir available; the last-good catalog will not persist");
                return;
            };
            save_to(&path, bytes);
        }

        /// Pure (path in), so the unit tests pin the round-trip. The size cap
        /// gates the READ too: the store is user-writable input, and an
        /// oversized file is dropped before a byte of it is buffered.
        pub fn load_from(path: &Path) -> Option<Vec<u8>> {
            let size = std::fs::metadata(path).ok()?.len();
            if size > MAX_LAST_GOOD_BYTES as u64 {
                warn!(
                    "portal: the last-good store is {size} bytes (cap {MAX_LAST_GOOD_BYTES}); \
                     ignoring it"
                );
                return None;
            }
            std::fs::read(path).ok()
        }

        /// Pure (path in); the size cap is enforced HERE so the unit tests
        /// pin it alongside the round-trip.
        pub fn save_to(path: &Path, bytes: &[u8]) {
            if bytes.len() > MAX_LAST_GOOD_BYTES {
                warn!(
                    "portal: the catalog is {} bytes (cap {MAX_LAST_GOOD_BYTES}); not persisting",
                    bytes.len()
                );
                return;
            }
            if let Err(e) = crate::storage::write_atomic(path, bytes) {
                warn!("portal: could not write {}: {e}", path.display());
            }
        }
    }

    // Reviewed statically like the other wasm store backends (mod_prefs,
    // mod_cache): the wasm target is compiled only by the manual web deploy,
    // so this stays a minimal mirror of the native backend.
    #[cfg(target_arch = "wasm32")]
    pub mod backend {
        use bevy::log::warn;

        use super::MAX_LAST_GOOD_BYTES;
        use crate::{mod_cache::PORTAL_CATALOG_KEY, storage::WebStorage};

        /// The namespaced localStorage key. Derived, never typed: `storage`
        /// owns the namespace and pins what this produces, and `mod_cache`
        /// owns the store's name on both platforms.
        ///
        /// The handle comes from there too, but the calls below stay
        /// hand-written: the `Storage` trait has no size cap, and this store
        /// caps both directions (see [`MAX_LAST_GOOD_BYTES`]).
        fn key() -> String {
            WebStorage::key(PORTAL_CATALOG_KEY)
        }

        pub fn load() -> Option<Vec<u8>> {
            let raw = WebStorage::handle()?.get_item(&key()).ok()??;
            // The read-side cap, mirroring the native load_from: the store
            // is user-writable input (String::len is bytes).
            if raw.len() > MAX_LAST_GOOD_BYTES {
                warn!(
                    "portal: the last-good store is {} bytes (cap {MAX_LAST_GOOD_BYTES}); \
                     ignoring it",
                    raw.len()
                );
                return None;
            }
            Some(raw.into_bytes())
        }

        pub fn save(bytes: &[u8]) {
            // Mirrors the native save_to: cap first, then best-effort.
            if bytes.len() > MAX_LAST_GOOD_BYTES {
                warn!(
                    "portal: the catalog is {} bytes (cap {MAX_LAST_GOOD_BYTES}); not persisting",
                    bytes.len()
                );
                return;
            }
            let Some(storage) = WebStorage::handle() else {
                warn!("portal: no localStorage available; the last-good catalog will not persist");
                return;
            };
            // Only schema-gated (JSON-parsed, hence UTF-8) bodies reach a
            // save; the guard keeps a future misuse loud instead of lossy.
            let Ok(text) = std::str::from_utf8(bytes) else {
                warn!("portal: the catalog body is not UTF-8; not persisting");
                return;
            };
            if storage.set_item(&key(), text).is_err() {
                warn!("portal: localStorage write failed; the last-good catalog was not saved");
            }
        }
    }
}
