//! [`AssetRef`] - an asset reference that authors as a path string and resolves
//! to a live [`Handle`] at spawn time.
//!
//! Config types (ship sections, scenario objects) reference render meshes,
//! particle effects, and images. In code those are `Handle<A>`; in a
//! hand-authored RON modding file they must be a *path*. `AssetRef<A>` is both:
//! it (de)serializes as the asset path, and [`AssetRef::resolve`] turns it into a
//! `Handle<A>` through the [`AssetServer`]. Code-built configs use
//! `AssetRef::from(handle)` and resolve to that same handle.
//!
//! Resolution is non-mutating and idempotent (the `AssetServer` returns the same
//! handle for the same path), so an `AssetRef` keeps its authorable path for its
//! whole life and can be re-serialized (e.g. by the editor's scenario save).

use bevy::{prelude::*, reflect::impl_reflect_opaque};

#[cfg(feature = "serde")]
mod walk;

/// The `AssetRef` handle-or-path asset reference.
pub mod prelude {
    pub use super::AssetRef;
    #[cfg(feature = "serde")]
    pub use super::{serialized_asset_paths, walk::WalkFault};
}

/// A reference to an asset of type `A`: either an authorable path or a resolved
/// handle. See the module docs.
///
/// `Clone`/`Debug`/`PartialEq`/`Eq` are implemented by hand rather than derived:
/// both variants (`String` and `Handle<A>`) satisfy those traits for every asset
/// type, but a `#[derive]` would wrongly add an `A: Clone` (etc.) bound and
/// exclude asset types like `EffectAsset` that are not themselves `Debug`.
pub enum AssetRef<A: Asset> {
    /// An asset path, as written in a data file. Resolved lazily by
    /// [`AssetRef::resolve`].
    Path(String),
    /// An already-resolved handle: code-built configs, or a ref that was
    /// constructed from a live handle.
    Handle(Handle<A>),
}

impl<A: Asset> Clone for AssetRef<A> {
    fn clone(&self) -> Self {
        match self {
            AssetRef::Path(path) => AssetRef::Path(path.clone()),
            AssetRef::Handle(handle) => AssetRef::Handle(handle.clone()),
        }
    }
}

impl<A: Asset> std::fmt::Debug for AssetRef<A> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AssetRef::Path(path) => f.debug_tuple("AssetRef::Path").field(path).finish(),
            AssetRef::Handle(handle) => f.debug_tuple("AssetRef::Handle").field(handle).finish(),
        }
    }
}

impl<A: Asset> PartialEq for AssetRef<A> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (AssetRef::Path(a), AssetRef::Path(b)) => a == b,
            (AssetRef::Handle(a), AssetRef::Handle(b)) => a == b,
            _ => false,
        }
    }
}

impl<A: Asset> Eq for AssetRef<A> {}

// Same reason as the impls above, plus a choice a derive cannot express: the
// default is an empty `Handle`, not an empty `Path`, so a defaulted ref resolves
// to nothing instead of to the asset at "".
impl<A: Asset> Default for AssetRef<A> {
    fn default() -> Self {
        AssetRef::Handle(Handle::default())
    }
}

impl<A: Asset> From<Handle<A>> for AssetRef<A> {
    fn from(handle: Handle<A>) -> Self {
        AssetRef::Handle(handle)
    }
}

impl<A: Asset> From<String> for AssetRef<A> {
    fn from(path: String) -> Self {
        AssetRef::Path(path)
    }
}

impl<A: Asset> From<&str> for AssetRef<A> {
    fn from(path: &str) -> Self {
        AssetRef::Path(path.to_string())
    }
}

impl<A: Asset> AssetRef<A> {
    /// Resolve to a live handle. Paths load through the `AssetServer`
    /// (idempotent - the same path yields the same handle); already-resolved
    /// handles are cloned. Non-mutating, so the ref keeps its authorable path.
    pub fn resolve(&self, asset_server: &AssetServer) -> Handle<A> {
        match self {
            AssetRef::Path(path) => asset_server.load(path),
            AssetRef::Handle(handle) => handle.clone(),
        }
    }

    /// The authored path, if this ref was authored as one (`None` for a
    /// handle-backed ref).
    pub fn path(&self) -> Option<&str> {
        match self {
            AssetRef::Path(path) => Some(path.as_str()),
            AssetRef::Handle(_) => None,
        }
    }
}

// An `AssetRef` serializes as a bare string, so no serializer can tell its
// path from any other string. The serialize impl itself reports each path
// while a `serialized_asset_paths` call runs on this thread. That keeps the
// walk typed and complete: it reaches every field, including those a
// `#[reflect(ignore)]` hides from reflection, with no per-field code.
#[cfg(feature = "serde")]
std::thread_local! {
    static SERIALIZED_PATHS: std::cell::RefCell<Option<Vec<String>>> =
        const { std::cell::RefCell::new(None) };
}

/// Every path the [`AssetRef`]s in `record` serialize, in write order. The
/// fault is a field that does not serialize, such as a handle-backed ref; the
/// paths before it are lost.
///
/// A save is read back as text, so its asset paths are the paths these refs
/// serialize. Nothing is written as text here: the record is only walked.
#[cfg(feature = "serde")]
pub fn serialized_asset_paths(
    record: &(impl serde::Serialize + ?Sized),
) -> Result<Vec<String>, walk::WalkFault> {
    // Ends the collection on unwind too, so a panic in a `serialize` leaves
    // none running on the thread.
    struct Stop;
    impl Drop for Stop {
        fn drop(&mut self) {
            SERIALIZED_PATHS.with(|paths| paths.borrow_mut().take());
        }
    }
    let _stop = Stop;
    SERIALIZED_PATHS.with(|paths| paths.replace(Some(Vec::new())));
    record.serialize(walk::Walk)?;
    Ok(SERIALIZED_PATHS
        .with(|paths| paths.borrow_mut().take())
        .unwrap_or_default())
}

#[cfg(feature = "serde")]
impl<A: Asset> serde::Serialize for AssetRef<A> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            AssetRef::Path(path) => {
                SERIALIZED_PATHS.with(|paths| {
                    if let Some(paths) = paths.borrow_mut().as_mut() {
                        paths.push(path.clone());
                    }
                });
                serializer.serialize_str(path)
            }
            AssetRef::Handle(_) => Err(serde::ser::Error::custom(
                "AssetRef::Handle has no authorable path; only path-authored asset refs serialize",
            )),
        }
    }
}

#[cfg(feature = "serde")]
impl<'de, A: Asset> serde::Deserialize<'de> for AssetRef<A> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let path = <String as serde::Deserialize>::deserialize(deserializer)?;
        Ok(AssetRef::Path(path))
    }
}

// OPAQUE, not a reflected enum: the `Handle` arm holds a type the reflection
// walk has no leaf for, and a config's asset ref is ONE authorable string to
// whoever is looking at it. Opaque keeps that promise - an inspector reads the
// path off the value and writes a new `Path` back, and nothing walks into the
// handle. The editor's `asset_path` leaf is the only reader.
impl_reflect_opaque!((in nova_gameplay::asset_ref) AssetRef<A: Asset>(Clone, Debug, PartialEq, Default));

#[cfg(test)]
mod tests {
    use bevy::reflect::{PartialReflect, ReflectRef};

    use super::*;

    #[test]
    fn a_path_ref_reflects_as_one_opaque_value() {
        let by_path: AssetRef<Image> = "textures/rock.png".into();
        let reflected: &dyn PartialReflect = &by_path;
        assert!(matches!(reflected.reflect_ref(), ReflectRef::Opaque(_)));
        assert_eq!(
            reflected
                .try_downcast_ref::<AssetRef<Image>>()
                .and_then(AssetRef::path),
            Some("textures/rock.png")
        );
    }

    #[test]
    fn from_str_is_a_path_and_from_handle_is_a_handle() {
        let by_path: AssetRef<Image> = "textures/rock.png".into();
        assert_eq!(by_path.path(), Some("textures/rock.png"));

        let by_handle: AssetRef<Image> = Handle::<Image>::default().into();
        assert_eq!(by_handle.path(), None);
    }

    #[cfg(feature = "serde")]
    #[test]
    fn path_ref_round_trips_through_ron_as_a_bare_string() {
        let original: AssetRef<Image> = "scenarios/space.cube.png".into();
        let ron = ron::to_string(&original).expect("serialize");
        assert_eq!(ron, "\"scenarios/space.cube.png\"");
        let back: AssetRef<Image> = ron::from_str(&ron).expect("deserialize");
        assert_eq!(back, original);
    }

    /// Every shape a record can take, a path in each.
    #[cfg(feature = "serde")]
    #[derive(serde::Serialize)]
    enum Shape {
        Newtype(AssetRef<Image>),
        Tuple(u8, AssetRef<Image>),
        Struct { at: [f32; 3], icon: AssetRef<Image> },
        Unit,
    }

    /// The walk reports each path an `AssetRef` writes, in the order a save
    /// writes them, and not a string that only looks like one.
    #[cfg(feature = "serde")]
    #[test]
    fn serialized_asset_paths_reports_only_asset_refs() {
        let record = (
            AssetRef::<Image>::from("sky.png"),
            "not_an_asset.png",
            [("key", AssetRef::<Image>::from("map.png"))]
                .into_iter()
                .collect::<std::collections::BTreeMap<_, _>>(),
            [
                Shape::Newtype("newtype.png".into()),
                Shape::Tuple(3, "tuple.png".into()),
                Shape::Struct {
                    at: [0.5; 3],
                    icon: "struct.png".into(),
                },
                Shape::Unit,
            ],
            Some(vec![
                AssetRef::<AudioSource>::from("a.ogg"),
                AssetRef::<AudioSource>::from("b.ogg"),
            ]),
            None::<AssetRef<Image>>,
        );

        let paths = serialized_asset_paths(&record).expect("every ref holds a path");

        assert_eq!(
            paths,
            [
                "sky.png",
                "map.png",
                "newtype.png",
                "tuple.png",
                "struct.png",
                "a.ogg",
                "b.ogg"
            ]
        );
    }

    /// A fault says why, and leaves nothing for the next call to pick up.
    #[cfg(feature = "serde")]
    #[test]
    fn serialized_asset_paths_refuses_a_handle() {
        let record: [AssetRef<Image>; 2] = ["sky.png".into(), Handle::default().into()];
        let fault = serialized_asset_paths(&record).expect_err("a handle has no path");
        assert!(fault.to_string().contains("no authorable path"), "{fault}");
        assert_eq!(serialized_asset_paths(&record[..1]).unwrap(), ["sky.png"]);
    }

    #[cfg(feature = "serde")]
    #[test]
    fn handle_ref_cannot_serialize() {
        let handle_ref: AssetRef<Image> = Handle::<Image>::default().into();
        assert!(ron::to_string(&handle_ref).is_err());
    }
}
