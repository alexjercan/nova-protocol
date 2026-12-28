//! The asset files a saved world names, checked against the asset sources the
//! running game loads from.
//!
//! A save holds explicit asset paths: every [`AssetRef`] path a saved record
//! serializes (inline designs and their patches, fixtures, rounds, torpedo
//! configs, story icons), the scene and decoration nodes of detached pieces,
//! the world one-shots and sound budget, and the music director's clips. A
//! path names a file of an asset source: the asset folder by default, or the
//! downloaded mods under `mods://`. A read asks the [`AssetServer`]'s own
//! source reader for the file, the read a load makes first, so a path that
//! cannot load here cannot load in play. A file the source does not hold
//! refuses the save as a missing asset file by holder; a path the server
//! refuses to load refuses it as unreadable. Any other read fault is not a
//! known miss and stays a load-time fault. A label (`#Scene0`) is checked by
//! decode, not here.
//!
//! [`AssetRef`]: nova_gameplay::prelude::AssetRef

use std::collections::{BTreeMap, BTreeSet};

use bevy::{
    asset::{
        io::AssetReaderError, AssetPath, LoadState, LoadedUntypedAsset,
        RecursiveDependencyLoadState,
    },
    prelude::*,
    tasks::block_on,
};
use nova_gameplay::prelude::serialized_asset_paths;
use nova_world::prelude::{
    FrozenBody, FrozenSector, SectorCoord, SectorFault, SectorFaults, SectorRoot, SectorThawed,
    WorldConfig,
};
use serde::Serialize;

use super::{
    references::{ReadFault, SavedReferenceType, UnresolvedReference},
    transients::{FrozenTransient, FrozenTransientType},
    WorldSaveState,
};
use crate::NovaLayeredWorld;

/// The asset sources a saved asset path must resolve in: the running game's
/// [`AssetServer`], which holds the default source and `mods://`.
#[derive(Clone)]
pub struct SaveAssetSources(AssetServer);

impl SaveAssetSources {
    /// The sources `server` loads from.
    pub fn new(server: &AssetServer) -> Self {
        Self(server.clone())
    }

    /// Whether the file `text` names exists in its source, by the gate and
    /// the read a load makes. `Err` names why the server refuses the path.
    fn file(&self, text: &str) -> Result<AssetFileType, String> {
        let path = AssetPath::try_parse(text).map_err(|fault| fault.to_string())?;
        if path.path().as_os_str().is_empty() {
            return Err("it names no file".to_string());
        }
        // `assets_plugin` keeps bevy's default `UnapprovedPathMode::Forbid`, so
        // a load refuses such a path whatever the file system holds.
        if path.is_unapproved() {
            return Err("it leaves its asset source".to_string());
        }
        let Ok(source) = self.0.get_source(path.source()) else {
            return Ok(AssetFileType::Missing);
        };
        let found = match block_on(source.reader().read(path.path())) {
            Ok(_) => AssetFileType::Found,
            Err(AssetReaderError::NotFound(_)) => AssetFileType::Missing,
            Err(AssetReaderError::Io(_) | AssetReaderError::HttpError(_)) => AssetFileType::Unread,
        };
        Ok(found)
    }
}

/// What a source read found for a saved asset path.
enum AssetFileType {
    /// The source holds the file.
    Found,
    /// The path names no registered source, or its source lacks the file.
    Missing,
    /// The read failed another way. Not a known miss: the load reports it.
    Unread,
}

/// Every explicit asset path the save names resolves in `sources`. The first
/// missing file refuses as a missing [`SavedReferenceType::AssetFile`] by
/// holder; a path no load accepts refuses as unreadable.
pub(super) fn check_saved_asset_files(
    state: &WorldSaveState,
    sources: &SaveAssetSources,
) -> Result<(), ReadFault> {
    let refs = serialized_asset_paths(state)
        .map_err(|fault| format!("the state does not serialize: {fault}"))?;
    let controls = &state.player.controls;
    let named = refs
        .iter()
        .map(String::as_str)
        .chain(
            controls
                .shown
                .one_shots
                .iter()
                .map(|shot| shot.sound.as_str()),
        )
        .chain(
            controls
                .sound_repeat
                .iter()
                .map(|repeat| repeat.sound.as_str()),
        )
        .chain(state.music.clips())
        .chain(state.transients.iter().flat_map(piece_paths));
    let mut checked = BTreeSet::new();
    for path in named {
        if !checked.insert(path) {
            continue;
        }
        match sources.file(path) {
            Ok(AssetFileType::Found | AssetFileType::Unread) => {}
            Ok(AssetFileType::Missing) => {
                return Err(UnresolvedReference::new(
                    SavedReferenceType::AssetFile,
                    path,
                    asset_holder(state, path),
                )
                .into());
            }
            Err(fault) => {
                return Err(ReadFault::Invalid(format!(
                    "{} names the asset path '{path}', which no load accepts: {fault}",
                    asset_holder(state, path)
                )));
            }
        }
    }
    Ok(())
}

/// The first saved record that names `path`, in the order a player can act
/// on: the player ship, an escort, a body of a cell, a transient, the
/// scenario run, a world one-shot, the sound budget, the music director.
fn asset_holder(state: &WorldSaveState, path: &str) -> String {
    if let Some((id, ship)) = state.player.controlled_ship() {
        if writes(ship, path) {
            return format!("the player ship '{id}'");
        }
    }
    if let Some(escort) = state
        .player
        .fleet
        .iter()
        .find(|escort| writes(&escort.ship, path))
    {
        return format!("the escort '{}'", escort.id.0);
    }
    for (coord, record) in state.sectors.iter() {
        if let Some(holder) = record_holder(coord, record, path) {
            return holder;
        }
    }
    outside_sectors_holder(state, path)
}

/// The first body of `record` that names `path`, if one does.
fn record_holder(coord: SectorCoord, record: &FrozenSector, path: &str) -> Option<String> {
    record
        .each_body()
        .find(|body| writes(body.body(), path))
        .map(|body| body_holder(coord, body))
}

/// How a fault names `body` of the cell `coord`.
fn body_holder(coord: SectorCoord, body: &FrozenBody) -> String {
    body.id().map_or_else(
        || format!("a body in sector {coord}"),
        |id| format!("'{id}'"),
    )
}

/// Every asset path `record` names once, with the first body that names it,
/// or the cell. Each body is walked once: a rock's record is large.
fn record_paths(coord: SectorCoord, record: &FrozenSector) -> BTreeMap<String, String> {
    let mut holders = BTreeMap::new();
    for body in record.each_body() {
        for path in paths_of(body.body()) {
            holders
                .entry(path)
                .or_insert_with(|| body_holder(coord, body));
        }
    }
    for path in paths_of(record) {
        holders
            .entry(path)
            .or_insert_with(|| format!("sector {coord}"));
    }
    holders
}

/// [`asset_holder`] past the player's ship, the escorts and the cells.
fn outside_sectors_holder(state: &WorldSaveState, path: &str) -> String {
    if writes(&state.player.controlled, path) {
        return "the player's station".to_string();
    }
    for (index, transient) in state.transients.iter().enumerate() {
        if piece_paths(transient).any(|named| named == path) || writes(&transient.body, path) {
            return format!("transient {index}");
        }
    }
    if writes(&state.scenario, path) {
        return format!("the scenario '{}'", state.scenario.scenario_id);
    }
    let controls = &state.player.controls;
    if controls
        .shown
        .one_shots
        .iter()
        .any(|shot| shot.sound == path)
    {
        return "a world one-shot".to_string();
    }
    if controls
        .sound_repeat
        .iter()
        .any(|repeat| repeat.sound == path)
    {
        return "the world sound budget".to_string();
    }
    if state.music.clips().contains(&path) {
        return "the music director".to_string();
    }
    "the saved world".to_string()
}

/// The scene and decoration paths of a detached piece; none for another
/// transient.
fn piece_paths(transient: &FrozenTransient) -> impl Iterator<Item = &str> {
    match &transient.body {
        FrozenTransientType::DetachedPiece(piece) => Some(piece.asset_paths()),
        FrozenTransientType::Round(_)
        | FrozenTransientType::Torpedo(_)
        | FrozenTransientType::ShedFixture(_)
        | FrozenTransientType::RockChunk(_) => None,
    }
    .into_iter()
    .flatten()
}

/// Whether `record` writes `path` through an asset ref.
fn writes(record: &impl Serialize, path: &str) -> bool {
    paths_of(record).iter().any(|written| written == path)
}

/// The asset paths a part of a saved world names. A part that does not
/// serialize names none and is reported: no save can hold it.
fn paths_of(record: &impl Serialize) -> Vec<String> {
    serialized_asset_paths(record).unwrap_or_else(|fault| {
        error!("nova_world_base: a saved record does not serialize: {fault}");
        Vec::new()
    })
}

/// The asset paths a resumed world shows on its first frame outside its
/// cells' records, each with its holder: the player's ship or station, the
/// escorts, the transients, the scenario run, the world one-shots and the
/// sound budget. A record of the window names its own as it thaws
/// ([`watch_thawed_assets`]); the music director's clips wait on their own
/// measure.
pub(super) fn first_frame_asset_paths(state: &WorldSaveState) -> Vec<(String, String)> {
    let refs = paths_of(&(&state.player, &state.transients, &state.scenario));
    let controls = &state.player.controls;
    let named = refs
        .iter()
        .map(String::as_str)
        .chain(
            controls
                .shown
                .one_shots
                .iter()
                .map(|shot| shot.sound.as_str()),
        )
        .chain(
            controls
                .sound_repeat
                .iter()
                .map(|repeat| repeat.sound.as_str()),
        )
        .chain(state.transients.iter().flat_map(piece_paths));
    let mut checked = BTreeSet::new();
    named
        .filter(|path| checked.insert(*path))
        .map(|path| {
            let holder = match state.player.controlled_ship() {
                Some((id, ship)) if writes(ship, path) => format!("the player ship '{id}'"),
                _ => state
                    .player
                    .fleet
                    .iter()
                    .find(|escort| writes(&escort.ship, path))
                    .map_or_else(
                        || outside_sectors_holder(state, path),
                        |escort| format!("the escort '{}'", escort.id.0),
                    ),
            };
            (path.to_string(), holder)
        })
        .collect()
}

/// One saved asset path a Load or a thaw started loading, with what it
/// reports by.
#[derive(Debug)]
pub(crate) struct WatchedAsset {
    /// The path, as the save wrote it.
    pub(crate) path: String,
    /// The saved record that names it.
    pub(crate) holder: String,
    /// The load. Held until it ends, so the asset stays loaded meanwhile.
    pub(crate) handle: Handle<LoadedUntypedAsset>,
}

/// How far one [`WatchedAsset`] load got.
pub(crate) enum WatchedLoadType {
    /// The asset and everything it depends on loaded.
    Loaded,
    /// The load, or one of its dependencies, is still running.
    Loading,
    /// The load, or one of its dependencies, failed, with the cause.
    Failed(String),
}

impl WatchedAsset {
    /// Start loading `path` for `holder`. Untyped, so one load covers every
    /// asset kind a save names: a scene label, a sound, an image.
    pub(crate) fn load(server: &AssetServer, path: String, holder: String) -> Self {
        let handle = server.load_builder().load_untyped(path.clone());
        Self {
            path,
            holder,
            handle,
        }
    }

    /// How far the load got. A load the server has no record of waits: the
    /// server keeps a path's record while a handle to it lives.
    pub(crate) fn state(&self, server: &AssetServer) -> WatchedLoadType {
        match server.get_load_states(&self.handle) {
            Some((LoadState::Failed(fault), ..))
            | Some((_, _, RecursiveDependencyLoadState::Failed(fault))) => {
                WatchedLoadType::Failed(fault.to_string())
            }
            Some((LoadState::Loaded, _, RecursiveDependencyLoadState::Loaded)) => {
                WatchedLoadType::Loaded
            }
            _ => WatchedLoadType::Loading,
        }
    }

    /// The refusal text for a failed load.
    pub(crate) fn fault(&self, cause: &str) -> String {
        format!(
            "the saved asset file '{}' of {} did not load: {cause}",
            self.path, self.holder
        )
    }
}

/// The asset loads of the records that thawed in a save-backed world, by
/// cell, until each one ends.
#[derive(Resource, Default)]
pub(crate) struct ThawedAssets(Vec<(SectorCoord, WatchedAsset)>);

impl ThawedAssets {
    /// How many loads of the cells in `window` still run.
    pub(crate) fn loading_in(&self, window: &BTreeSet<SectorCoord>) -> usize {
        self.0
            .iter()
            .filter(|(coord, _)| window.contains(coord))
            .count()
    }
}

/// Start loading every asset path a thawed record names, and report a load
/// that fails as [`SectorFault::AssetFile`] of its cell. Under a Load's cover
/// the fault refuses the Load; after handback it stops the world
/// ([`super::transients::stop_on_sector_fault`]). A load that is still running
/// holds nothing: the cell is live already.
///
/// A load is dropped when it ends, when its cell retires (the next thaw loads
/// the record's paths again), and when the world is re-armed or the session
/// ends. A rig with no asset server loads nothing, so it watches nothing.
pub(crate) fn watch_thawed_assets(
    mut thawed: MessageReader<SectorThawed>,
    mut watched: ResMut<ThawedAssets>,
    server: Option<Res<AssetServer>>,
    session: Option<Res<super::WorldSaveSession>>,
    config: Option<Res<WorldConfig<NovaLayeredWorld>>>,
    roots: Query<&SectorRoot>,
    mut faults: ResMut<SectorFaults>,
) {
    if session.is_none() || config.as_ref().is_none_or(|config| config.is_changed()) {
        watched.0.clear();
    }
    let (Some(server), Some(_)) = (server, session) else {
        thawed.clear();
        return;
    };
    for SectorThawed { coord, record } in thawed.read() {
        for (path, holder) in record_paths(*coord, record) {
            watched
                .0
                .push((*coord, WatchedAsset::load(&server, path, holder)));
        }
    }
    if watched.0.is_empty() {
        return;
    }
    let live: BTreeSet<SectorCoord> = roots.iter().map(|root| root.0).collect();
    let mut failed = Vec::new();
    watched.0.retain(|(coord, asset)| {
        if !live.contains(coord) {
            return false;
        }
        match asset.state(&server) {
            WatchedLoadType::Loading => true,
            WatchedLoadType::Loaded => false,
            WatchedLoadType::Failed(cause) => {
                failed.push((
                    *coord,
                    SectorFault::AssetFile {
                        path: asset.path.clone(),
                        holder: asset.holder.clone(),
                        cause,
                    },
                ));
                false
            }
        }
    });
    for (coord, fault) in failed {
        error!("nova_world_base: the cell {coord} faulted: {fault}");
        faults.0.entry(coord).or_insert(fault);
    }
}
