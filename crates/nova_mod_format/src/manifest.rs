use std::fmt;

use nova_lang::{
    ast::CallArgValue,
    format::format_record_document,
    parser::{parse_record_document, ParseError},
    value::{from_value, to_value, Surface, ValueError},
};
use serde::{de::DeserializeOwned, Serialize};

use crate::{BundleManifest, CatalogManifest};

/// A .nova manifest has invalid syntax or fails its typed schema.
#[derive(Debug)]
pub enum ManifestError {
    /// The source fails the .nova grammar.
    Syntax(ParseError),
    /// The record does not match the manifest type.
    Schema(ValueError),
}

impl fmt::Display for ManifestError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax(error) => error.fmt(out),
            Self::Schema(error) => error.fmt(out),
        }
    }
}

impl std::error::Error for ManifestError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Syntax(error) => Some(error),
            Self::Schema(error) => Some(error),
        }
    }
}

/// Read a bundle manifest from a .nova document.
pub fn parse_bundle(source: &str) -> Result<BundleManifest, ManifestError> {
    decode(source, "bundle")
}

/// Read the installed mod catalog from a .nova document.
pub fn parse_catalog(source: &str) -> Result<CatalogManifest, ManifestError> {
    decode(source, "catalog")
}

/// Write a bundle manifest in canonical .nova syntax.
pub fn write_bundle(bundle: &BundleManifest) -> Result<String, ValueError> {
    encode(bundle, "bundle")
}

/// Write the installed mod catalog in canonical .nova syntax.
pub fn write_catalog(catalog: &CatalogManifest) -> Result<String, ValueError> {
    encode(catalog, "catalog")
}

fn decode<T: DeserializeOwned>(source: &str, keyword: &str) -> Result<T, ManifestError> {
    let record = parse_record_document(source, keyword).map_err(ManifestError::Syntax)?;
    from_value(&record, &Surface::SERDE).map_err(ManifestError::Schema)
}

fn encode<T: Serialize>(manifest: &T, keyword: &str) -> Result<String, ValueError> {
    let CallArgValue::Record(fields) = to_value(manifest, &Surface::SERDE)? else {
        unreachable!("bundle and catalog manifests are structs");
    };
    Ok(format_record_document(keyword, fields))
}
