//! CRACKS: what damage does to a section's surface.
//!
//! Reads [`DamageLevel`] - the share of a section's own health that is gone -
//! and drives a fracture pattern on that section's material: an untouched
//! section is exactly what the artist painted, a battered one is veined with
//! dark lines, a critical one glows through them, a dead one reads burnt. The
//! cracked material is also what a wreck leaves with: destruction detaches the
//! art rather than re-drawing it.
//!
//! # Shared bucket materials
//!
//! A gltf scene's materials are shared handles across every instance of the
//! same mesh, so writing a damage level into a material in place would crack
//! every section that shares that mesh. Damage is QUANTISED into
//! [`SECTION_CRACK_BUCKETS`] steps and a mesh SWAPS to the shared
//! [`SectionCracksMaterial`] for its `(source material, bucket)` pair. Nothing
//! is ever written into a built material.
//!
//! Quantising is what keeps the material count off the fleet size. Draw calls
//! bin on the material, so a continuous value per section puts every section
//! mesh in a bin of its own - 2,652 bins on an eleven-ship gallery, and roughly
//! half the frame rate.
//!
//! # A pristine section is not swapped at all
//!
//! Bucket 0 keeps its own `MeshMaterial3d<StandardMaterial>`, and its material
//! is never built. A [`SectionCracksMaterial`] is an [`ExtendedMaterial`] - a
//! different pipeline, whose draws cannot batch with anything still drawn as a
//! [`StandardMaterial`] - so one shared bucket-0 material is one bin and still
//! costs the whole fleet: measured by ablation, an idle scene paid 10.4% of
//! mean frame time and 12.7% of p95 for cracks it was not showing. The swap is
//! deferred to the first bucket that draws something and reversed on a heal.
//! Crack width is `damage * damage`, so bucket 0 would render exactly the
//! source material anyway.
//!
//! # Timing
//!
//! Capture keys on `Added<MeshMaterial3d<StandardMaterial>>`, which fires the
//! frame a mesh appears - synchronous cuboid or async gltf node alike - so it
//! needs no scene-ready signal. The handle can exist before its asset does, so
//! the swap is retried until the asset arrives rather than dropped.
use bevy::{
    pbr::{ExtendedMaterial, MaterialExtension},
    platform::collections::HashMap,
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};
use nova_gameplay::prelude::{DamageLevel, SectionMarker};

use crate::sections::fixture::prelude::SectionFixture;

/// `DamageCracks`, `SectionCracks`, the cracks materials and their plugin.
pub mod prelude {
    pub use super::{
        crack_bucket, DamageCracks, SectionCracks, SectionCracksMaterial, SectionCracksMaterialExt,
        SectionCracksMaterials, SectionCracksPlugin, SECTION_CRACK_BUCKETS, SECTION_CRACK_SCALE,
    };
}

/// Fracture lines per unit of a section's own local space.
///
/// A section is one to three units across, so this puts a handful of major
/// fractures on one - enough to read as a broken plate rather than as a texture,
/// and few enough that the finer octaves have room to be seen.
pub const SECTION_CRACK_SCALE: f32 = 2.5;

/// How many steps a section's surface degrades through, pristine included.
///
/// This is the number of material bins a single source material can produce, so
/// it is the whole reason the effect does not cost the frame: bins are capped at
/// source materials times this, whatever the fleet size. Raising it is cheap and
/// lowering it is free; what it buys is how smoothly a surface goes from painted
/// to burnt, and what it costs is bins.
pub const SECTION_CRACK_BUCKETS: usize = 8;

/// The bucket a damage level snaps to: 0 pristine, `SECTION_CRACK_BUCKETS - 1`
/// burnt out.
///
/// Nearest rather than floor, so a section is never drawn a whole step less
/// damaged than it is, and so the pristine bucket is a narrow band around zero
/// rather than a whole step of real damage that draws as untouched.
pub fn crack_bucket(damage: f32) -> usize {
    // The clamp bounds the product to 0..=top, so the cast cannot wrap.
    let top = SECTION_CRACK_BUCKETS - 1;
    (damage.clamp(0.0, 1.0) * top as f32).round() as usize
}

/// The damage value bucket `bucket` is drawn at.
fn bucket_damage(bucket: usize) -> f32 {
    bucket as f32 / (SECTION_CRACK_BUCKETS - 1) as f32
}

/// The section material: a standard PBR material with fractures cut into it.
pub type SectionCracksMaterial = ExtendedMaterial<StandardMaterial, SectionCracksMaterialExt>;

/// The cracks extension's own bindings.
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone, Default)]
pub struct SectionCracksMaterialExt {
    /// How far gone the section is: 0 pristine, 1 dead.
    #[uniform(100)]
    pub damage: f32,
    /// Fracture lines per unit of the body's own local space.
    #[uniform(100)]
    pub scale: f32,
    #[cfg(target_arch = "wasm32")]
    #[uniform(100)]
    _webgl2_padding_16b1: u32,
    #[cfg(target_arch = "wasm32")]
    #[uniform(100)]
    _webgl2_padding_16b2: u32,
}

impl SectionCracksMaterialExt {
    /// The extension for a section drawn `damage` far gone.
    #[cfg_attr(
        not(target_arch = "wasm32"),
        expect(
            clippy::needless_update,
            reason = "the webgl2 padding fields exist only on wasm32, and there this update is what fills them"
        )
    )]
    pub fn new(damage: f32) -> Self {
        Self {
            damage,
            scale: SECTION_CRACK_SCALE,
            ..default()
        }
    }
}

impl MaterialExtension for SectionCracksMaterialExt {
    fn fragment_shader() -> ShaderRef {
        "shaders/section_cracks.wesl".into()
    }
}

/// Makes a section's surface crack, glow through the cracks and finally burn out
/// as its damage level rises.
///
/// Carried by the SECTION rather than by the meshes drawing it: one section owns
/// one health pool and its whole rendered body cracks together. Fitted from the
/// authored [`DamageEffects`](super::damage_effects::DamageEffects), whose
/// default carries it.
#[derive(Component, Clone, Copy, Debug, Default, Reflect)]
#[reflect(Component)]
pub struct DamageCracks;

/// Records a rendered mesh whose surface is cracked by a section's health.
#[derive(Component, Clone, Debug)]
pub struct SectionCracks {
    /// The section entity whose [`DamageLevel`] drives this mesh.
    pub section: Entity,
    /// The pristine material this mesh was painted with, and the key its bucket
    /// materials are built under.
    ///
    /// Held STRONG: it is the only reference left once the mesh's
    /// `MeshMaterial3d<StandardMaterial>` is swapped away, and a later bucket
    /// has to be built from it. It is also what makes the key sound - a source
    /// that cannot be dropped cannot have its [`AssetId`] handed to something
    /// else.
    pub source: Handle<StandardMaterial>,
    /// Which of the [`SECTION_CRACK_BUCKETS`] steps this mesh is drawn at.
    pub bucket: usize,
    /// The shared material for that bucket, which this mesh draws with, or
    /// `None` at bucket 0 - where the mesh keeps its own [`Self::source`] and
    /// no cracked material exists at all. `None` and `bucket == 0` always agree.
    pub material: Option<Handle<SectionCracksMaterial>>,
}

/// Every cracked material built so far, keyed by the source material it was
/// built from and the bucket it draws.
///
/// The one place a [`SectionCracksMaterial`] is ever created, so it is also the
/// bound on how many exist: source materials times [`SECTION_CRACK_BUCKETS`].
/// Buckets are built ON DEMAND rather than up front, because most sources never
/// reach most buckets - a pristine fleet is one bucket - and a source a mod
/// mints per instance would otherwise cost eight materials it never draws.
#[derive(Resource, Default, Debug)]
pub struct SectionCracksMaterials {
    by_source: HashMap<
        AssetId<StandardMaterial>,
        [Option<Handle<SectionCracksMaterial>>; SECTION_CRACK_BUCKETS],
    >,
}

impl SectionCracksMaterials {
    /// The shared material `source` draws with at `bucket`, building it the
    /// first time. `None` while the source asset itself has not loaded.
    fn material(
        &mut self,
        source: &Handle<StandardMaterial>,
        bucket: usize,
        standard: &Assets<StandardMaterial>,
        cracked: &mut Assets<SectionCracksMaterial>,
    ) -> Option<Handle<SectionCracksMaterial>> {
        if let Some(handle) = self
            .by_source
            .get(&source.id())
            .and_then(|buckets| buckets[bucket].clone())
        {
            return Some(handle);
        }
        // Read the source BEFORE taking an entry: a handle whose asset has not
        // loaded gets no entry, so an unresolved mesh cannot leave one behind.
        let pristine = standard.get(source)?.clone();
        let handle = cracked.add(SectionCracksMaterial {
            base: pristine,
            extension: SectionCracksMaterialExt::new(bucket_damage(bucket)),
        });
        self.by_source.entry(source.id()).or_default()[bucket] = Some(handle.clone());
        Some(handle)
    }

    /// How many source materials have bucket materials built. Test and
    /// instrument surface.
    pub fn sources(&self) -> usize {
        self.by_source.len()
    }
}

/// A section mesh awaiting material capture.
///
/// Its `StandardMaterial` handle may exist before the asset itself resolves
/// (async gltf load), so marking is decoupled from capture: [`mark_section_meshes`]
/// tags the mesh once (doing the `ChildOf` walk), and [`resolve_pending_cracks`]
/// retries the swap every frame until the asset is available - self-re-arming,
/// so a not-yet-loaded material can never silently drop the mesh out of grading.
#[derive(Component, Clone, Copy, Debug)]
struct PendingSectionCracks {
    section: Entity,
}

/// Marks `mesh` as wreck art with no section of its own, so grading burns it
/// to the top bucket on the next pass instead of reading it as pristine.
///
/// `section` is set to [`Entity::PLACEHOLDER`], the same orphan shape
/// [`resolve_pending_cracks`] and [`grade_section_cracks`] already read off a
/// section that despawned out from under a live [`PendingSectionCracks`] or
/// [`SectionCracks`]: a lookup against a missing entity.
pub(crate) fn mark_wreck_cracks(commands: &mut Commands, mesh: Entity) {
    commands.entity(mesh).try_insert(PendingSectionCracks {
        section: Entity::PLACEHOLDER,
    });
}

/// Whether `mesh` wears section cracks, or will on the next grading pass: it
/// draws a cracked material, or it is marked and its section is gone (wreck
/// art burns to the top bucket) or reads past the pristine bucket. A save
/// reads this, so a mesh frozen between a detach and its grading does not
/// come back pristine.
pub(crate) fn mesh_wears_cracks(world: &World, mesh: Entity) -> bool {
    if world
        .get::<MeshMaterial3d<SectionCracksMaterial>>(mesh)
        .is_some()
    {
        return true;
    }
    let section = match (
        world.get::<PendingSectionCracks>(mesh),
        world.get::<SectionCracks>(mesh),
    ) {
        (Some(pending), _) => pending.section,
        (None, Some(cracks)) => cracks.section,
        (None, None) => return false,
    };
    if world.get::<SectionMarker>(section).is_none() {
        return true;
    }
    world
        .get::<DamageLevel>(section)
        .is_some_and(|level| crack_bucket(level.0) > 0)
}

/// Cracks section surfaces by their own integrity. Registered by the section
/// plugin only when rendering is enabled.
#[derive(Default, Clone, Debug)]
pub struct SectionCracksPlugin;

impl Plugin for SectionCracksPlugin {
    fn build(&self, app: &mut App) {
        trace!("SectionCracksPlugin: build");

        app.register_type::<DamageCracks>();
        app.init_resource::<SectionCracksMaterials>();
        app.add_plugins(MaterialPlugin::<SectionCracksMaterial>::default());
        app.add_systems(
            Update,
            (
                forget_dead_sources,
                mark_section_meshes,
                resolve_pending_cracks,
                grade_section_cracks,
            )
                .chain(),
        );
    }
}

/// Walk up the `ChildOf` chain from `entity` to the nearest ancestor that is a
/// section WEARING CRACKS, returning that section entity. `None` if the walk
/// reaches a [`SectionFixture`], or leaves the tree without passing through such
/// a section.
///
/// A section that does not wear cracks ends the walk the same way a fixture
/// does. It must not fall through to the section ABOVE it: cracking a turret's
/// meshes by the hull it is bolted to would report the wrong pool, which is
/// worse than reporting nothing.
fn owning_section(
    entity: Entity,
    q_child_of: &Query<&ChildOf>,
    q_is_section: &Query<(), With<SectionMarker>>,
    q_is_fixture: &Query<(), With<SectionFixture>>,
    q_cracks: &Query<(), With<DamageCracks>>,
) -> Option<Entity> {
    let mut current = entity;
    loop {
        // A fixture ENDS the walk, and is not graded by what it hangs on. Its
        // damage read is that it comes off, so it must not crack on the way
        // there - and grading it by the section behind it would be worse than
        // nothing: fresh cladding over a dying hull would read shattered.
        if q_is_fixture.get(current).is_ok() {
            return None;
        }
        if q_is_section.get(current).is_ok() {
            return q_cracks.get(current).is_ok().then_some(current);
        }
        current = q_child_of.get(current).ok()?.0;
    }
}

/// Drop the bucket materials of any source material that is gone.
///
/// Without this the registry is a leak rather than a cache: every source a
/// scene ever drew would keep its bucket materials for the process, so a
/// campaign that loads and drops content would accumulate them. Base sources
/// are all long-lived, so the entries this frees today are a mod's;
/// [`SectionCracks`] holds the only strong reference to a source, so the event
/// fires exactly when the last mesh drawn from it is gone.
fn forget_dead_sources(
    mut registry: ResMut<SectionCracksMaterials>,
    mut events: MessageReader<AssetEvent<StandardMaterial>>,
) {
    for event in events.read() {
        match event {
            AssetEvent::Unused { id } | AssetEvent::Removed { id } => {
                registry.by_source.remove(id);
            }
            _ => {}
        }
    }
}

/// Tag every freshly-spawned section mesh for capture. The `ChildOf` walk
/// happens here, once per mesh; the material swap is deferred to
/// [`resolve_pending_cracks`] so a not-yet-loaded asset does not drop the mesh.
#[expect(
    clippy::type_complexity,
    reason = "the Added filter carries its own Without guards"
)]
fn mark_section_meshes(
    mut commands: Commands,
    q_new: Query<
        Entity,
        (
            Added<MeshMaterial3d<StandardMaterial>>,
            Without<SectionCracks>,
            Without<PendingSectionCracks>,
        ),
    >,
    q_child_of: Query<&ChildOf>,
    q_is_section: Query<(), With<SectionMarker>>,
    q_is_fixture: Query<(), With<SectionFixture>>,
    q_cracks: Query<(), With<DamageCracks>>,
) {
    for entity in &q_new {
        let Some(section) =
            owning_section(entity, &q_child_of, &q_is_section, &q_is_fixture, &q_cracks)
        else {
            continue;
        };

        // `try_insert`, not `insert`: a section mesh can be chain-destroyed the
        // same frame it gains its material (a ship exploding), despawning this
        // entity before the buffer applies - the insert must be a no-op there,
        // not a panic.
        commands
            .entity(entity)
            .try_insert(PendingSectionCracks { section });
    }
}

/// Swap each pending mesh onto the shared material for its section's bucket,
/// once its pristine material is available. Retries until it loads; this query
/// is normally empty.
///
/// The bucket is read here rather than left to [`grade_section_cracks`] so a
/// mesh that appears on an already-battered section - a gltf node that finished
/// loading mid-fight - is drawn right on its first frame.
fn resolve_pending_cracks(
    mut commands: Commands,
    standard: Res<Assets<StandardMaterial>>,
    mut cracked: ResMut<Assets<SectionCracksMaterial>>,
    mut registry: ResMut<SectionCracksMaterials>,
    q_pending: Query<(
        Entity,
        &MeshMaterial3d<StandardMaterial>,
        &PendingSectionCracks,
    )>,
    q_level: Query<&DamageLevel, With<SectionMarker>>,
    q_section: Query<(), With<SectionMarker>>,
) {
    for (entity, material, pending) in &q_pending {
        let (bucket, orphaned) = match q_level.get(pending.section) {
            Ok(level) => (crack_bucket(level.0), false),
            Err(_) if q_section.get(pending.section).is_ok() => {
                // DamageLevel has not been derived for this new section yet.
                continue;
            }
            Err(_) => (SECTION_CRACK_BUCKETS - 1, true),
        };

        // Pristine: capture it, but leave it on its own material. Nothing is
        // built and nothing is swapped, so this does not wait on the source
        // asset either - a pristine mesh is captured the frame it is marked
        // whether or not its gltf material has resolved.
        if bucket == 0 {
            commands
                .entity(entity)
                .try_insert(SectionCracks {
                    section: pending.section,
                    source: material.0.clone(),
                    bucket,
                    material: None,
                })
                .try_remove::<PendingSectionCracks>();
            continue;
        }

        let Some(handle) = registry.material(&material.0, bucket, &standard, &mut cracked) else {
            // Asset not loaded yet; keep the pending marker and retry next frame.
            continue;
        };

        // An orphan is wreck art whose section was destroyed before this async
        // material resolved. Burn it once and leave no dead section reference
        // for the per-frame grader.
        let mut entity = commands.entity(entity);
        entity.try_insert(MeshMaterial3d(handle.clone()));
        if !orphaned {
            entity.try_insert(SectionCracks {
                section: pending.section,
                source: material.0.clone(),
                bucket,
                material: Some(handle),
            });
        }
        entity
            .try_remove::<MeshMaterial3d<StandardMaterial>>()
            .try_remove::<PendingSectionCracks>();
    }
}

/// Swap every captured mesh onto the shared material for its section's current
/// bucket.
///
/// Only on a bucket CHANGE, which is at most [`SECTION_CRACK_BUCKETS`] - 1 times
/// in a mesh's life: an idle ship touches nothing, and a fight writes no
/// material at all.
fn grade_section_cracks(
    mut commands: Commands,
    standard: Res<Assets<StandardMaterial>>,
    mut cracked: ResMut<Assets<SectionCracksMaterial>>,
    mut registry: ResMut<SectionCracksMaterials>,
    mut q_cracks: Query<(Entity, &mut SectionCracks)>,
    q_level: Query<&DamageLevel, With<SectionMarker>>,
    q_section: Query<(), With<SectionMarker>>,
) {
    for (entity, mut cracks) in &mut q_cracks {
        // The SAME level the carve reads, so a section's surface and its shape
        // cannot disagree about how far gone it is. A missing section means
        // this mesh left as wreck art: latch it burnt instead of reading the
        // missing health as pristine.
        let (bucket, orphaned) = match q_level.get(cracks.section) {
            Ok(level) => (crack_bucket(level.0), false),
            Err(_) if q_section.get(cracks.section).is_ok() => continue,
            Err(_) => (SECTION_CRACK_BUCKETS - 1, true),
        };
        if bucket == cracks.bucket {
            if orphaned {
                commands.entity(entity).try_remove::<SectionCracks>();
            }
            continue;
        }

        // Healed back to pristine: hand the mesh its own material back and drop
        // the cracked one, so a repaired section stops paying the extended
        // pipeline the same way an untouched one never starts.
        if bucket == 0 {
            // Same despawn race as `mark_section_meshes`.
            commands
                .entity(entity)
                .try_insert(MeshMaterial3d(cracks.source.clone()))
                .try_remove::<MeshMaterial3d<SectionCracksMaterial>>();
            cracks.bucket = bucket;
            cracks.material = None;
            continue;
        }

        let Some(handle) = registry.material(&cracks.source, bucket, &standard, &mut cracked)
        else {
            continue;
        };

        // Same despawn race as `mark_section_meshes`.
        let mut entity = commands.entity(entity);
        entity.try_insert(MeshMaterial3d(handle.clone()));
        // Leaving pristine for the first time: the source material is still on
        // the mesh and has to come off, or it draws through both pipelines.
        if cracks.bucket == 0 {
            entity.try_remove::<MeshMaterial3d<StandardMaterial>>();
        }
        cracks.bucket = bucket;
        cracks.material = Some(handle);
        if orphaned {
            entity.try_remove::<SectionCracks>();
        }
    }
}
