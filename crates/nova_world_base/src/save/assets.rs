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

use std::collections::BTreeSet;

use bevy::{
    asset::{io::AssetReaderError, AssetPath},
    prelude::*,
    tasks::block_on,
};
use nova_gameplay::prelude::serialized_asset_paths;
use serde::Serialize;

use super::{
    references::{ReadFault, SavedReferenceType, UnresolvedReference},
    transients::{FrozenTransient, FrozenTransientType},
    WorldSaveState,
};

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
    let (written, refs) = serialized_asset_paths(|| ron::ser::to_writer(Nowhere, state));
    written.map_err(|fault| format!("the state does not serialize: {fault}"))?;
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
        for body in record.each_body() {
            if writes(body.body(), path) {
                return body.id().map_or_else(
                    || format!("a body in sector {coord}"),
                    |id| format!("'{id}'"),
                );
            }
        }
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
    // The whole state wrote before a holder is looked for, so each part of
    // it writes too; a fault would only write fewer paths.
    serialized_asset_paths(|| ron::ser::to_writer(Nowhere, record))
        .1
        .iter()
        .any(|written| written == path)
}

/// A text sink: a read wants the paths a record writes, not its text.
struct Nowhere;

impl std::fmt::Write for Nowhere {
    fn write_str(&mut self, _: &str) -> std::fmt::Result {
        Ok(())
    }
}
