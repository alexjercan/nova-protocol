//! Play the save of a report.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use bevy::asset::uuid::Uuid;
use flate2::read::GzDecoder;
pub use nova_assets::storage::CONFIG_ROOT_ENV;

/// Unpack the save of a report below a new temporary folder and return that
/// folder. It is a config root: the Load page of a game that has it as
/// [`CONFIG_ROOT_ENV`] shows the world, and the worlds of the user stay as they
/// are.
pub fn unpack_save(archive: &Path) -> io::Result<PathBuf> {
    let file = fs::File::open(archive)?;
    let root = std::env::temp_dir().join(format!("nova-report-{}", Uuid::new_v4()));
    let worlds = root.join("worlds");
    fs::create_dir_all(&worlds)?;
    // `unpack` keeps every entry below its folder.
    tar::Archive::new(GzDecoder::new(file)).unpack(&worlds)?;
    Ok(root)
}
