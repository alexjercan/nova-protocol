//! The section type system shared by every ship part. A ship is a tree of
//! sections, and every section pairs a [`BaseSectionConfig`] (health, collider,
//! sounds - the data every kind carries) with a kind-specific config
//! selected by the [`SectionKind`] enum. [`SectionConfig`] bundles the two, and
//! the loaded set of authorable sections lives in the [`GameSections`] resource.
//!
//! Touch this module when adding a field common to all sections, a new physics
//! [`SectionCollider`] shape, or a new [`SectionKind`] variant; the per-kind
//! configs (hull/thruster/controller/turret/torpedo) live in their own sibling
//! modules. The [`base_section`] / [`preview_section`] bundle factories turn a
//! config into the live (or editor-preview) section entity, snapshotting the
//! authored collider and sounds into runtime components. See the sections wiki
//! page for the authoring model.

use std::fmt::Debug;

use avian3d::prelude::*;
use bevy::prelude::*;
use nova_events::prelude::EntityTypeName;
use nova_gameplay::{
    asset_ref::AssetRef,
    markers::prelude::*,
    prelude::{
        destructible_body, BuildRecipe, ConnectedTo, ExplodableEntity, ImpactSurface, ItemRoleType,
        SectionClass,
    },
};

use super::prelude::*;

/// The section and preview spawners, `SectionConfig` and `GameSections`, and the section markers,
/// collider and render-mesh transforms.
pub mod prelude {
    pub use super::{
        base_section, preview_section, section_body, section_colliders_overlap, BaseSectionConfig,
        DestroySound, GameSections, PlacedSectionCollider, RenderMeshTransform, SectionBuildConfig,
        SectionCollider, SectionConfig, SectionFootprint, SectionKind, SectionRenderMeshTransform,
        SectionRenderOf, SECTION_OVERLAP_EPSILON,
    };
}

/// Authorable physics collider for a section. Content omits it and gets the unit
/// cube every section carried before this was configurable, so existing files
/// stay byte-for-byte unchanged (see [`BaseSectionConfig::collider`]).
///
/// The scalar fields use the exact units avian's constructors take, so what is
/// authored is what avian builds: `Cuboid.size` is the FULL side length on each
/// axis (not half-extents), and `Capsule`/`Cylinder` extend along local Y.
///
/// Physical note: [`base_section`] hands avian the authored
/// [`BaseSectionConfig::density`], so a section's mass is the volume of the
/// shape here times that density ([`BaseSectionConfig::mass`]). A larger
/// collider therefore makes a heavier section - intended, but worth knowing
/// when tuning handling, and the reason the box is authored rather than taken
/// from the render mesh.
#[derive(Component, Clone, Copy, Debug, PartialEq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum SectionCollider {
    /// Axis-aligned box; `size` is the full side length on each axis.
    Cuboid {
        /// Full side length on each axis.
        size: Vec3,
    },
    /// Sphere of the given radius.
    Sphere {
        /// Sphere radius.
        radius: f32,
    },
    /// Capsule (radius + a cylindrical segment of `length`) along local Y.
    Capsule {
        /// Capsule radius.
        radius: f32,
        /// Length of the cylindrical segment along local Y.
        length: f32,
    },
    /// Cylinder of the given radius and height along local Y.
    Cylinder {
        /// Cylinder radius.
        radius: f32,
        /// Cylinder height along local Y.
        height: f32,
    },
}

impl Default for SectionCollider {
    /// The unit cube - the shape every section had before colliders were
    /// authorable, so a `None` collider field resolves to exactly this.
    fn default() -> Self {
        Self::Cuboid { size: Vec3::ONE }
    }
}

impl SectionCollider {
    /// Build the avian [`Collider`] this describes.
    pub fn to_collider(self) -> Collider {
        match self {
            Self::Cuboid { size } => Collider::cuboid(size.x, size.y, size.z),
            Self::Sphere { radius } => Collider::sphere(radius),
            Self::Capsule { radius, length } => Collider::capsule(radius, length),
            Self::Cylinder { radius, height } => Collider::cylinder(radius, height),
        }
    }

    /// The volume of this collider, in cubic cells. Times a density it is the
    /// mass avian gives the section, in tonnes. Closed form, so a caller that
    /// measures many sections builds no avian shape.
    pub fn volume(self) -> f32 {
        use std::f32::consts::PI;
        let volume = match self {
            Self::Cuboid { size } => size.x * size.y * size.z,
            Self::Sphere { radius } => 4.0 / 3.0 * PI * radius.powi(3),
            Self::Capsule { radius, length } => {
                PI * radius * radius * (length + 4.0 / 3.0 * radius)
            }
            Self::Cylinder { radius, height } => PI * radius * radius * height,
        };
        volume
    }

    /// Half-extents of the axis-aligned bounding box in collider-local space.
    pub fn aabb_half_extents(self) -> Vec3 {
        match self {
            Self::Cuboid { size } => size * 0.5,
            Self::Sphere { radius } => Vec3::splat(radius),
            Self::Capsule { radius, length } => Vec3::new(radius, radius + length * 0.5, radius),
            Self::Cylinder { radius, height } => Vec3::new(radius, height * 0.5, radius),
        }
    }

    /// Half-extents of the collider's axis-aligned box after `rotation`.
    pub fn rotated_aabb_half_extents(self, rotation: Quat) -> Vec3 {
        let basis = Mat3::from_quat(rotation);
        Mat3::from_cols(basis.x_axis.abs(), basis.y_axis.abs(), basis.z_axis.abs())
            * self.aabb_half_extents()
    }

    /// Distance from `point` to the furthest point of this collider, posed at
    /// `translation` with `rotation` in the frame `point` is given in.
    ///
    /// EXACT per shape rather than the corner of a rotated bounding box. A long
    /// section turned off axis has empty box corners, and a containment radius
    /// taken off them stands a shell metres further out than the hull reaches.
    /// [`HullEnvelopeRadius`](crate::prelude::HullEnvelopeRadius) is the reader,
    /// and a shell that promises to clear the hull by a stated margin has to
    /// measure the hull.
    pub fn furthest_distance(self, translation: Vec3, rotation: Quat, point: Vec3) -> f32 {
        // The query point in the collider's own frame, where each shape's
        // support point has a closed form. Only the offset is transformed: a
        // distance is the same in either frame.
        let local = rotation.inverse() * (point - translation);
        match self {
            Self::Cuboid { size } => (local.abs() + size * 0.5).length(),
            Self::Sphere { radius } => local.length() + radius,
            // The furthest of the two segment ends, then the cap radius: the
            // far end is always the one on the opposite side of local Y.
            Self::Capsule { radius, length } => {
                Vec3::new(local.x, local.y.abs() + length * 0.5, local.z).length() + radius
            }
            // The far rim: the opposite end cap in Y, and the opposite side of
            // the barrel in the XZ plane.
            Self::Cylinder { radius, height } => {
                let radial = local.xz().length() + radius;
                let axial = local.y.abs() + height * 0.5;
                (radial * radial + axial * axial).sqrt()
            }
        }
    }
}

/// One section's authored collider, posed in ship-root space, as the overlap
/// rule reads it.
#[derive(Clone, Copy, Debug)]
pub struct PlacedSectionCollider {
    /// Section origin in ship-root space.
    pub position: Vec3,
    /// Section rotation in ship-root space.
    pub rotation: Quat,
    /// The section's authored collider, in the section's own frame.
    pub collider: SectionCollider,
}

impl PlacedSectionCollider {
    /// Half-extents of this section's axis-aligned box in ship-root space.
    ///
    /// The separation two sections have to reach on some axis to clear
    /// [`section_colliders_overlap`] is the sum of the pair's, which is what a
    /// diagnostic quotes back to the author.
    pub fn half_extents(self) -> Vec3 {
        self.collider.rotated_aabb_half_extents(self.rotation)
    }
}

/// How far two section collider boxes must interpenetrate before it counts as
/// an overlap.
///
/// Mated parts touch EXACTLY, and float error at the seam must not read as a
/// collision.
pub const SECTION_OVERLAP_EPSILON: f32 = 1e-3;

/// Whether two posed section colliders interpenetrate on every axis by more
/// than [`SECTION_OVERLAP_EPSILON`].
///
/// ONE copy, two callers. The ship lint rejects an authored hull whose unmated
/// sections interpenetrate, and the editor refuses the placement that would
/// build one. A builder who can assemble a hull the lint then throws out finds
/// out only after the work is done, so the two cannot hold separate arithmetic
/// or separate tolerances.
///
/// Rotated AABBs, not narrow-phase geometry: this is a broad-phase AUTHORING
/// check. Tight primitive colliders conservatively overlap wherever semantic
/// meshes interlock, so each caller exempts the pairs an authored mate makes
/// intentional and asks this only about the rest; what is left catches
/// accidental duplicate or embedded parts. WHICH pairs are exempt stays the
/// caller's: both ask `candidate_link_point_mates`, because what makes an
/// interface intentional is the authored socket pair, not the derived ship
/// graph - a hull under assembly and a hull that fails to derive both still
/// have authored interfaces.
///
/// Sections stand on quarter turns, where the absolute rotation basis permutes
/// a cuboid's extents exactly instead of conservatively widening them onto the
/// wrong axes, so a turned part is measured at the size it really occupies.
pub fn section_colliders_overlap(a: PlacedSectionCollider, b: PlacedSectionCollider) -> bool {
    let distance = (a.position - b.position).abs();
    let sum = a.half_extents() + b.half_extents();
    distance.x + SECTION_OVERLAP_EPSILON < sum.x
        && distance.y + SECTION_OVERLAP_EPSILON < sum.y
        && distance.z + SECTION_OVERLAP_EPSILON < sum.z
}

/// Cell dimensions occupied by one section in its local frame.
///
/// Exact integral cuboid colliders span that many cells. Other collider shapes
/// remain one-cell sections. Keeping this as a runtime component lets the skin,
/// clearance, editor, and probes share one footprint reading without adding a
/// second authored size that can disagree with physics.
#[derive(Component, Clone, Copy, Debug, Deref, Reflect, PartialEq, Eq)]
#[reflect(Component)]
pub struct SectionFootprint(pub UVec3);

impl SectionFootprint {
    /// Derive the occupied cell box from an authored collider.
    pub fn from_collider(collider: SectionCollider) -> Self {
        let SectionCollider::Cuboid { size } = collider else {
            return Self(UVec3::ONE);
        };
        let rounded = size.round();
        if size.cmplt(Vec3::ONE).any() || (size - rounded).abs().max_element() > 0.001 {
            return Self(UVec3::ONE);
        }
        Self(rounded.as_uvec3())
    }
}

/// Skip serializing a zero translation - the common case for a render-mesh
/// transform that only reorients (or is authored purely for symmetry with a
/// sibling). Keeps `render_mesh_transform` blocks minimal.
#[cfg(feature = "serde")]
fn is_zero_translation(v: &Vec3) -> bool {
    *v == Vec3::ZERO
}

/// Skip serializing an identity rotation - the common case for a render-mesh
/// transform that only translates.
#[cfg(feature = "serde")]
fn is_identity_rotation(q: &Quat) -> bool {
    *q == Quat::IDENTITY
}

/// Skip serializing an unscaled mesh - the common case, since art is normally
/// modelled at the size it is used.
#[cfg(feature = "serde")]
fn is_unit_scale(v: &Vec3) -> bool {
    *v == Vec3::ONE
}

/// A missing `scale` means "as modelled", not "scaled to nothing".
#[cfg(feature = "serde")]
fn unit_scale() -> Vec3 {
    Vec3::ONE
}

/// An authored transform (position, rotation and scale) applied to a section's
/// RENDER MESH only, relative to the section's own frame. It never touches the
/// section's physics/kinematic transform, so art can be nudged, reoriented or
/// resized without moving the collider or (for turrets) disturbing the joint
/// tree. Each field is authored independently and defaults out, so a mesh that
/// only needs a small rotation writes just `rotation`. No field can become
/// required: each is `skip_serializing_if`-omitted at its identity value, so
/// `content gen` would write base RON that `content lint` then rejects. Shared
/// by every section kind (turret joints carry it per-joint;
/// hull/thruster/controller/torpedo carry it per-section).
///
/// `scale` resizes the ART, and only the art. A whole ASSEMBLY - a turret's
/// joint tree - is resized by scaling every joint's mesh AND every joint offset
/// by the same factor; scaling the meshes alone leaves the parts spaced for the
/// unscaled size. See `turret_joint_tree` in `nova_authoring` for the shipped
/// example.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RenderMeshTransform {
    /// Local translation of the render mesh, relative to the section origin.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "is_zero_translation")
    )]
    pub position: Vec3,
    /// Local rotation of the render mesh, relative to the section frame.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "is_identity_rotation")
    )]
    pub rotation: Quat,
    /// Local scale of the render mesh. `Vec3::ONE` is the modelled size.
    #[cfg_attr(
        feature = "serde",
        serde(default = "unit_scale", skip_serializing_if = "is_unit_scale")
    )]
    pub scale: Vec3,
}

impl Default for RenderMeshTransform {
    /// The identity: art where it was modelled, at the size it was modelled.
    /// Hand-written because a derived `Default` would scale every mesh to
    /// nothing.
    fn default() -> Self {
        Self {
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        }
    }
}

impl RenderMeshTransform {
    /// The bevy [`Transform`] this describes. Used as the render-mesh child
    /// entity's local transform.
    pub fn to_transform(self) -> Transform {
        Transform {
            translation: self.position,
            rotation: self.rotation,
            scale: self.scale,
        }
    }
}

/// A section's authored render-mesh transform, snapshotted from its config so
/// the kind-specific render observer can apply it to the mesh child without
/// re-reading the config. `None` = identity (unchanged behavior). Hull,
/// thruster and controller sections carry this; turret joints use their own
/// per-joint carrier, and the torpedo body reads it straight off the config.
#[derive(Component, Clone, Copy, Debug, Default, Deref, DerefMut, Reflect)]
pub struct SectionRenderMeshTransform(pub Option<RenderMeshTransform>);

/// Back-reference from a section's render-mesh child to the section entity it
/// draws, so render observers can look up their owning section.
#[derive(Component, Clone, Debug, Deref, DerefMut, Reflect, PartialEq, Eq)]
pub struct SectionRenderOf(pub Entity);

/// The data every section carries regardless of kind: identity, physics and the
/// authored hit/destroy sounds and collider. Authored in the section RON as the
/// `base` of a [`SectionConfig`]; snapshotted into runtime components (collider,
/// [`DestroySound`]) by [`base_section`] / [`preview_section`].
#[derive(Component, Clone, Debug, PartialEq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BaseSectionConfig {
    /// Stable content id used to look the section up in [`GameSections`].
    pub id: String,
    /// Display name shown in the editor palette and HUD.
    pub name: String,
    /// Longer editor/tooltip description.
    pub description: String,
    /// Section hit points; reaching zero destroys the section.
    pub health: f32,
    /// Tonnes per cubic cell of the collider: 1.0 is solid ship plate, so a
    /// 1x1x1 cell weighs 1 t. Required in RON; content lint and the load
    /// merge refuse a value that is not finite and positive, or a collider
    /// whose mass at it is not (`lint_section_config`).
    pub density: f32,
    /// What a station charges to build this section: credits and part items,
    /// and what a strip returns. Required in RON; content lint refuses a
    /// recipe that names an unknown or non-Parts item, a zero count, zero
    /// credits, a `strip_yield` outside `(0, 1]` or a strip worth as much as
    /// the build (`lint_section_recipe`). Content lint and the load gate
    /// refuse a `strip_keep` that is not one of its parts
    /// (`lint_section_config`).
    pub build: BuildRecipe,
    /// The lowest civilization advancement, in `[0, 1]`, that builds this
    /// section as a generated-ship part. Required in RON; content lint and
    /// the open world's part snapshot refuse a value outside the range.
    pub advancement: f32,
    /// How often a generator draws this section against the other known
    /// parts of its family: 1.0 is the common weight, 0.1 is rare. Required
    /// in RON; finite and positive, or content lint and the part snapshot
    /// refuse it.
    pub draw_weight: f32,
    /// The sound this section's destruction plays. Unlike the hit voice this
    /// stays per-target: a section failing is one event with one sound, and
    /// nothing about what killed it changes how the structure lets go.
    /// Authorable asset ref like the meshes; AUTHORED-OR-SILENT, snapshotted
    /// into [`DestroySound`] by [`base_section`].
    #[reflect(ignore)]
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub destroy_sound: Option<AssetRef<AudioSource>>,
    /// Authored physics collider shape/size. Omitted (`None`) means the unit
    /// cube that every section carried before this was configurable, so content
    /// that does not set it stays byte-for-byte unchanged. See
    /// [`SectionCollider`] for the shapes and units. Snapshotted into a real
    /// avian collider by [`base_section`] / [`preview_section`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub collider: Option<SectionCollider>,
    /// Structural sockets in section-local space. Empty means the section has
    /// no structural attachment points; collider geometry never supplies them.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub link_points: Vec<LinkPoint>,
    /// When true this section is hidden from the editor sandbox's section
    /// palette - it can still be authored and spawned, it just does not clutter
    /// the picker. Used for the cut-cube prototypes a modelled craft brings
    /// with it, which are dozens of near-identical hull tiles that only make
    /// sense assembled into a ship, not placed one at a time. Serde-defaulted to
    /// false, so ordinary sections omit it; author a hidden one as
    /// `hide_in_editor: true`.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_false"))]
    pub hide_in_editor: bool,
    /// The damage looks this section wears, fitted into components by
    /// [`DamageEffectsPlugin`](super::damage_effects::DamageEffectsPlugin).
    /// Omitted means `[Cracks]` - what every section wears unless it was
    /// authorable - so unchanged content and third-party sections keep their
    /// behaviour. Author the empty list for a section that should never show
    /// damage.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "DamageEffects::is_default")
    )]
    pub damage_effects: DamageEffects,
    /// Authored animation tracks on this section's render scene: named scene
    /// nodes driven by gameplay cues (the bay's muzzle doors; the railgun
    /// charge and PDC stow to come). Empty - the default, elided from the
    /// RON - means the section's art never moves. See
    /// [`SectionAnimation`](super::section_animation::SectionAnimation).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub animations: Vec<super::section_animation::SectionAnimation>,
}

impl Default for BaseSectionConfig {
    /// Every field at its type's default except `density`, which is solid
    /// plate (1.0): a fixture built from this keeps a positive mass, so avian
    /// can move it. Content never reaches this; RON must author the density.
    fn default() -> Self {
        Self {
            id: String::default(),
            name: String::default(),
            description: String::default(),
            health: 0.0,
            density: 1.0,
            build: BuildRecipe::default(),
            advancement: 0.0,
            draw_weight: 0.0,
            destroy_sound: None,
            collider: None,
            link_points: Vec::new(),
            hide_in_editor: false,
            damage_effects: DamageEffects::default(),
            animations: Vec::new(),
        }
    }
}

impl BaseSectionConfig {
    /// The mass avian gives this section, in tonnes: the volume of its
    /// collider (the unit cube when omitted) times its [`Self::density`].
    pub fn mass(&self) -> f32 {
        self.collider.unwrap_or_default().volume() * self.density
    }
}

/// `skip_serializing_if` predicate for a `bool` that defaults to false: omit it
/// from the serialized RON when false so unflagged sections stay clean.
#[cfg(feature = "serde")]
fn is_false(b: &bool) -> bool {
    !*b
}

/// A damage target's authored destruction voice, snapshotted UNRESOLVED from
/// its config ([`BaseSectionConfig`] via [`base_section`]; the asteroid bundle
/// and the torpedo projectile snapshot their own). The destroy observer finds
/// it by walking up from the destroyed entity (asteroids keep their Health on a
/// child node), resolves, and plays - authored-or-silent. `pub` because
/// nova_scenario's asteroid bundle constructs it.
///
/// A torpedo never reaches the destroy observer with it: its fuze copies the
/// snapshot onto the blast it spawns, and the detonation cue plays it there.
///
/// It used to carry the HIT voice too. That half is the engine's now
/// ([`nova_gameplay::prelude::ImpactSounds`]), because what a hit sounds like
/// depends on the round as well as the target, and a per-target field can only
/// say one of those.
#[derive(Component, Clone, Debug, Default, Reflect)]
pub struct DestroySound(#[reflect(ignore)] pub Option<AssetRef<AudioSource>>);

/// Which kind of section this is, tagging the matching kind-specific config.
/// The discriminant that selects a section's behavior plugin and the config it
/// reads: hull (structure only), thruster (thrust), controller (attitude PD),
/// turret (guns), torpedo (bay), mining (ore emitter). Add a variant here (plus
/// its config module and plugin) to introduce a new section kind.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum SectionKind {
    /// Passive structural block; see [`HullSectionConfig`].
    Hull(HullSectionConfig),
    /// Directional thrust; see [`ThrusterSectionConfig`].
    Thruster(ThrusterSectionConfig),
    /// Attitude control via a PD controller; see [`ControllerSectionConfig`].
    Controller(ControllerSectionConfig),
    /// Aimed gun; see [`TurretSectionConfig`].
    Turret(TurretSectionConfig),
    /// Guided-torpedo launch bay; see [`TorpedoSectionConfig`].
    Torpedo(TorpedoSectionConfig),
    /// Spinal kinetic lance the HULL aims; see [`RailgunSectionConfig`].
    Railgun(RailgunSectionConfig),
    /// Telescoping docking port; see [`DockingSectionConfig`].
    Docking(DockingSectionConfig),
    /// Accordion-doored hold mouth for cargo canisters; see
    /// [`CargoIntakeSectionConfig`].
    CargoIntake(CargoIntakeSectionConfig),
    /// Retractable ore emitter; see [`MiningSectionConfig`].
    Mining(MiningSectionConfig),
}

impl SectionKind {
    /// Which class of section this config describes.
    ///
    /// The bridge from the AUTHORED kind (which carries a whole per-kind
    /// config) to the discriminant every reader actually wants. The `*_section`
    /// bundles already insert the matching [`SectionClass`] on the spawned
    /// entity; this is the same answer for content that has not been spawned,
    /// which is what the content lint has to work with.
    pub fn class(&self) -> SectionClass {
        match self {
            SectionKind::Hull(_) => SectionClass::Hull,
            SectionKind::Thruster(_) => SectionClass::Thruster,
            SectionKind::Controller(_) => SectionClass::Controller,
            SectionKind::Turret(_) => SectionClass::Turret,
            SectionKind::Torpedo(_) => SectionClass::Torpedo,
            SectionKind::Railgun(_) => SectionClass::Railgun,
            SectionKind::Docking(_) => SectionClass::Docking,
            SectionKind::CargoIntake(_) => SectionClass::CargoIntake,
            SectionKind::Mining(_) => SectionClass::Mining,
        }
    }

    /// The item this section's magazine reloads from its ship's hold, the
    /// weapon config's `RELOAD_ITEM`: `None` for a section that is not a
    /// weapon, an [`AmmoCapacity::Unlimited`] weapon or a
    /// [`ReloadConfig::Disabled`] one, none of which draws on the hold.
    pub fn reload_item(&self) -> Option<ItemRoleType> {
        let (ammunition, reload, item) = match self {
            SectionKind::Turret(turret) => (
                turret.ammunition,
                turret.reload,
                TurretSectionConfig::RELOAD_ITEM,
            ),
            SectionKind::Torpedo(torpedo) => (
                torpedo.ammunition,
                torpedo.reload,
                TorpedoSectionConfig::RELOAD_ITEM,
            ),
            SectionKind::Railgun(railgun) => (
                railgun.ammunition,
                railgun.reload,
                RailgunSectionConfig::RELOAD_ITEM,
            ),
            SectionKind::Hull(_)
            | SectionKind::Thruster(_)
            | SectionKind::Controller(_)
            | SectionKind::Docking(_)
            | SectionKind::CargoIntake(_)
            | SectionKind::Mining(_) => return None,
        };
        (ammunition.rounds().is_some() && reload.batch().is_some()).then_some(item)
    }
}

/// A complete authorable section: the shared [`BaseSectionConfig`] plus its
/// kind-specific [`SectionKind`] config. This is the unit stored in
/// [`GameSections`] and placed by the editor.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SectionConfig {
    /// Fields common to every section kind.
    pub base: BaseSectionConfig,
    /// The kind-specific config selected by [`SectionKind`].
    pub kind: SectionKind,
}

impl SectionConfig {
    /// The same section with no magazine: its weapon fires without limit.
    ///
    /// An [`AmmoCapacity::Unlimited`] weapon gets neither `SectionAmmo` nor
    /// `SectionReload`, so nothing counts rounds down. Harnesses whose
    /// subject is not the magazine author their guns this way, on the gun that
    /// wants it, instead of a ship-wide grant.
    ///
    /// The authored reload goes with the capacity: an unlimited weapon never
    /// reloads, and the content lint refuses a reload with nothing to refill.
    pub fn without_magazine(mut self) -> Self {
        match &mut self.kind {
            SectionKind::Turret(turret) => {
                turret.ammunition = AmmoCapacity::Unlimited;
                turret.reload = ReloadConfig::Disabled;
            }
            SectionKind::Torpedo(torpedo) => {
                torpedo.ammunition = AmmoCapacity::Unlimited;
                torpedo.reload = ReloadConfig::Disabled;
            }
            SectionKind::Railgun(railgun) => {
                railgun.ammunition = AmmoCapacity::Unlimited;
                railgun.reload = ReloadConfig::Disabled;
            }
            SectionKind::Hull(_)
            | SectionKind::Thruster(_)
            | SectionKind::Controller(_)
            | SectionKind::Docking(_)
            | SectionKind::CargoIntake(_)
            | SectionKind::Mining(_) => {}
        }
        self
    }
}

/// The resolved [`SectionConfig`] a section was built from, kept on the
/// section entity.
///
/// [`SectionConfig`] is otherwise consumed and discarded at spawn: only the
/// components it resolves into persist. That is fine for a section still
/// hanging off its ship - the owning scenario object's own authored design is
/// the record - but a section a sever re-parents onto a severed wreck
/// fragment leaves that design behind, and a fragment carries no design of
/// its own a sector freeze could read back. This is the record that lets
/// such a section be rebuilt after its sector freezes and thaws.
#[derive(Component, Clone, Debug)]
pub struct SectionBuildConfig(pub SectionConfig);

/// Insert the gameplay components a section built from `config` carries:
/// identity, base stats, build config, exit, an inactive marker when
/// `inactive`, and the kind bundle - exactly what `nova_scenario`'s
/// `insert_spaceship_sections` inserts for a design section, less the
/// `EntityId`, `Name` and `Transform` a caller with its own instance
/// identity and pose sets separately, and less the player-controller input
/// bindings, which stay `nova_scenario`'s because they read the whole ship's
/// controller, not one section.
///
/// A severed wreck fragment's thaw is the second caller this exists for: a
/// fragment carries no ship design `insert_spaceship_sections` could replay,
/// only each section's own [`SectionBuildConfig`].
pub fn section_body(section: &mut EntityCommands, config: &SectionConfig, inactive: bool) {
    section.insert((
        EntityTypeName::new(config.base.id.clone()),
        base_section(config.base.clone()),
        SectionBuildConfig(config.clone()),
    ));
    if let Some(exit) = SectionExit::of(config) {
        section.insert(exit);
    }
    if inactive {
        section.insert(SectionInactiveMarker);
    }
    match &config.kind {
        SectionKind::Hull(hull_config) => {
            section.insert(hull_section(hull_config.clone()));
        }
        SectionKind::Thruster(thruster_config) => {
            section.insert(thruster_section(thruster_config.clone()));
        }
        SectionKind::Controller(controller_config) => {
            section.insert(controller_section(controller_config.clone()));
        }
        SectionKind::Turret(turret_config) => {
            section.insert(turret_section(turret_config.clone()));
        }
        SectionKind::Torpedo(torpedo_config) => {
            section.insert(torpedo_section(torpedo_config.clone()));
        }
        SectionKind::Docking(docking_config) => {
            section.insert(docking_section(docking_config.clone()));
        }
        SectionKind::CargoIntake(intake_config) => {
            section.insert(cargo_intake_section(intake_config.clone()));
        }
        SectionKind::Mining(mining_config) => {
            section.insert(mining_section(mining_config.clone()));
        }
        SectionKind::Railgun(railgun_config) => {
            section.insert(railgun_section(railgun_config.clone()));
        }
    }
}

/// The loaded catalog of authorable sections (the editor palette / lookup
/// table), populated from the section content. Look a section up by its
/// [`BaseSectionConfig::id`] with [`get_section`](GameSections::get_section).
#[derive(Resource, Clone, Debug, Deref, DerefMut, Default)]
pub struct GameSections(pub Vec<SectionConfig>);

impl GameSections {
    /// The section whose [`BaseSectionConfig::id`] matches `id`, if loaded.
    pub fn get_section(&self, id: &str) -> Option<&SectionConfig> {
        self.iter().find(|section| section.base.id == id)
    }
}

/// Bundle factory for a live (simulated) section from its [`BaseSectionConfig`]:
/// resolves the authored collider and sounds into runtime components and tags it
/// [`SectionMarker`]. See [`preview_section`] for the editor-preview counterpart.
pub fn base_section(config: BaseSectionConfig) -> impl Bundle {
    trace!("base_section: config {:?}", config);

    let collider = config.collider.unwrap_or_default();
    (
        Name::new(config.name.clone()),
        SectionMarker,
        SectionLinkPoints(config.link_points),
        ConnectedTo::default(),
        collider.to_collider(),
        // Keep the authored collider shape ON the section so the Hull pane
        // can build its schematic blocks from exact authored extents
        // (`aabb_half_extents`) without decoding the avian collider.
        collider,
        SectionFootprint::from_collider(collider),
        // The mass is the authored collider's volume times the authored
        // density, exactly: the shape is the authored box, never the render
        // mesh.
        destructible_body(config.health, config.density),
        // destructible_body is the generic Health + density + visibility bundle;
        // ExplodableEntity is what puts the section into the explode pipeline.
        ExplodableEntity,
        // The authored look list. Carried as data rather than fitted here,
        // because the components it names live in the render half and a
        // headless server builds this bundle too.
        config.damage_effects,
        // The authored animation tracks, at rest. Kind systems steer the
        // cues; the SectionAnimationPlugin systems move the scene nodes.
        super::section_animation::SectionAnimations::new(config.animations),
        DestroySound(config.destroy_sound),
        // A section IS ship plate. Not authored, because there is nothing for
        // a section to say here: a hull that claimed to be stone would only be
        // borrowing the asteroid's sample.
        ImpactSurface::Hull,
    )
}

/// A lightweight, pickable stand-in for a section, used by the editor to preview a ship
/// configuration without spawning a live combat ship.
///
/// It renders (via the kind-specific `*_section` bundle inserted alongside it) and can be
/// clicked to place adjacent sections, but unlike [`base_section`] it carries no `Health`,
/// `ColliderDensity` or `ExplodableEntity`, so it never enters the integrity/damage
/// pipeline. Its root uses the editor-only preview marker rather than
/// `SpaceshipRootMarker`, so no integrity graph is built for the preview ship and none of
/// the gameplay/health systems act on it.
pub fn preview_section(config: BaseSectionConfig) -> impl Bundle {
    trace!("preview_section: config {:?}", config);

    let collider = config.collider.unwrap_or_default();
    (
        Name::new(config.name.clone()),
        SectionMarker,
        SectionLinkPoints(config.link_points),
        collider.to_collider(),
        // The authored shape rides along, as it does on a live section: editor
        // placement needs those extents for its overlap refusal, and reading
        // them back out of an avian collider is not the same number.
        collider,
        SectionFootprint::from_collider(collider),
        Visibility::Inherited,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_magazine_clears_every_armed_kind_and_leaves_the_rest() {
        let strip = |kind| {
            SectionConfig {
                base: BaseSectionConfig::default(),
                kind,
            }
            .without_magazine()
            .kind
        };

        let reload = || {
            ReloadConfig::Batch(SectionReloadConfig {
                delay: 2.0,
                amount: 1,
            })
        };
        let armed = [
            SectionKind::Turret(TurretSectionConfig {
                ammunition: AmmoCapacity::Limited(12),
                reload: reload(),
                ..default()
            }),
            SectionKind::Torpedo(TorpedoSectionConfig {
                ammunition: AmmoCapacity::Limited(4),
                reload: reload(),
                ..default()
            }),
            SectionKind::Railgun(RailgunSectionConfig {
                ammunition: AmmoCapacity::Limited(1),
                reload: reload(),
                ..default()
            }),
        ];
        for kind in armed {
            // The reload leaves with the capacity: the content lint refuses a
            // reload with nothing to refill.
            let magazine = match strip(kind) {
                SectionKind::Turret(turret) => (turret.ammunition, turret.reload),
                SectionKind::Torpedo(torpedo) => (torpedo.ammunition, torpedo.reload),
                SectionKind::Railgun(railgun) => (railgun.ammunition, railgun.reload),
                _ => panic!("the kind is preserved"),
            };
            assert_eq!(magazine.0, AmmoCapacity::Unlimited);
            assert_eq!(magazine.1, ReloadConfig::Disabled);
        }

        // An unarmed section has no magazine to take, and must come back whole.
        assert!(matches!(
            strip(SectionKind::Thruster(ThrusterSectionConfig::default())),
            SectionKind::Thruster(_)
        ));
    }

    #[test]
    fn default_collider_is_the_unit_cube() {
        // A section that omits `collider` must resolve to exactly the shape
        // every section had before the field existed, so old content is
        // physically unchanged.
        assert_eq!(
            SectionCollider::default(),
            SectionCollider::Cuboid { size: Vec3::ONE }
        );
        assert_eq!(
            SectionCollider::default().aabb_half_extents(),
            Vec3::splat(0.5)
        );
    }

    #[test]
    fn aabb_half_extents_match_each_shape() {
        assert_eq!(
            SectionCollider::Cuboid {
                size: Vec3::new(2.0, 1.0, 0.5)
            }
            .aabb_half_extents(),
            Vec3::new(1.0, 0.5, 0.25)
        );
        assert_eq!(
            SectionCollider::Sphere { radius: 0.75 }.aabb_half_extents(),
            Vec3::splat(0.75)
        );
        // Capsule/Cylinder extend along local Y; radius bounds X and Z.
        assert_eq!(
            SectionCollider::Capsule {
                radius: 0.5,
                length: 2.0
            }
            .aabb_half_extents(),
            Vec3::new(0.5, 1.5, 0.5)
        );
        assert_eq!(
            SectionCollider::Cylinder {
                radius: 0.5,
                height: 3.0
            }
            .aabb_half_extents(),
            Vec3::new(0.5, 1.5, 0.5)
        );
        assert!(SectionCollider::Cuboid {
            size: Vec3::new(5.0, 5.0, 3.0),
        }
        .rotated_aabb_half_extents(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2,))
        .abs_diff_eq(Vec3::new(2.5, 1.5, 2.5), 1e-5));
    }

    /// The one rule the editor's placement refusal and the ship lint both ask.
    ///
    /// Both halves matter: the tolerance is what keeps a flush seam from
    /// reading as a collision (mated parts touch exactly), and the box a
    /// section occupies is the ROTATED one, so a bar turned onto another axis
    /// is measured at the width it really has.
    #[test]
    fn flush_sections_clear_the_overlap_rule_and_embedded_ones_do_not() {
        let posed = |position: Vec3, rotation: Quat, collider| PlacedSectionCollider {
            position,
            rotation,
            collider,
        };
        let unit = SectionCollider::default();

        // Face to face at exactly one cell: the seam touches, and touching is
        // not interpenetration.
        assert!(!section_colliders_overlap(
            posed(Vec3::ZERO, Quat::IDENTITY, unit),
            posed(Vec3::X, Quat::IDENTITY, unit),
        ));

        // Half a cell in: buried.
        assert!(section_colliders_overlap(
            posed(Vec3::ZERO, Quat::IDENTITY, unit),
            posed(Vec3::X * 0.5, Quat::IDENTITY, unit),
        ));

        // A three-cell bar reaches 1.5 cells along its own X and buries a
        // neighbour one cell away; a quarter turn about Y puts that reach on Z
        // and leaves the same neighbour flush.
        let bar = SectionCollider::Cuboid {
            size: Vec3::new(3.0, 1.0, 1.0),
        };
        let quarter = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        assert!(section_colliders_overlap(
            posed(Vec3::ZERO, Quat::IDENTITY, bar),
            posed(Vec3::X, Quat::IDENTITY, unit),
        ));
        assert!(!section_colliders_overlap(
            posed(Vec3::ZERO, quarter, bar),
            posed(Vec3::X, Quat::IDENTITY, unit),
        ));
    }

    #[test]
    fn integral_cuboids_define_multi_cell_footprints() {
        assert_eq!(
            *SectionFootprint::from_collider(SectionCollider::Cuboid {
                size: Vec3::new(3.0, 3.0, 2.0),
            }),
            UVec3::new(3, 3, 2),
        );
        assert_eq!(
            *SectionFootprint::from_collider(SectionCollider::Cuboid {
                size: Vec3::splat(0.8),
            }),
            UVec3::ONE,
        );
        assert_eq!(
            *SectionFootprint::from_collider(SectionCollider::Sphere { radius: 2.0 }),
            UVec3::ONE,
        );
    }

    /// The mass the Hull page and the thrust floor read is the mass physics
    /// gives the section, for every shape.
    #[test]
    fn a_section_collider_masses_what_avian_gives_it() {
        for collider in [
            SectionCollider::Cuboid {
                size: Vec3::new(3.0, 2.0, 1.0),
            },
            SectionCollider::Sphere { radius: 0.5 },
            SectionCollider::Capsule {
                radius: 0.4,
                length: 1.5,
            },
            SectionCollider::Cylinder {
                radius: 0.5,
                height: 2.0,
            },
        ] {
            let physics = ColliderMassProperties::from_shape(&collider.to_collider(), 1.5).mass;
            let config = BaseSectionConfig {
                density: 1.5,
                collider: Some(collider),
                ..default()
            };
            assert!(
                (config.mass() - physics).abs() <= physics * 1e-4,
                "{collider:?}: {} against avian's {physics}",
                config.mass()
            );
        }
    }

    #[test]
    fn to_collider_builds_every_shape_without_panicking() {
        // avian's constructors are pure; this pins that every variant maps to a
        // real collider (a bad radius/length would panic here).
        let _ = SectionCollider::default().to_collider();
        let _ = SectionCollider::Sphere { radius: 0.5 }.to_collider();
        let _ = SectionCollider::Capsule {
            radius: 0.3,
            length: 1.0,
        }
        .to_collider();
        let _ = SectionCollider::Cylinder {
            radius: 0.3,
            height: 1.0,
        }
        .to_collider();
    }

    #[test]
    fn live_and_preview_sections_snapshot_link_points_but_only_live_has_a_graph_node() {
        let config = BaseSectionConfig {
            name: "section".to_string(),
            health: 10.0,
            link_points: unit_cube_link_points(),
            ..default()
        };
        let mut world = World::new();
        let live = world.spawn(base_section(config.clone())).id();
        let preview = world.spawn(preview_section(config)).id();

        assert_eq!(world.get::<SectionLinkPoints>(live).unwrap().len(), 6);
        assert_eq!(world.get::<SectionLinkPoints>(preview).unwrap().len(), 6);
        assert!(world.get::<ConnectedTo>(live).is_some());
        assert!(world.get::<ConnectedTo>(preview).is_none());
        // Both carry the authored shape: editor placement measures overlap
        // against a preview section exactly as the lint measures a live one.
        assert_eq!(
            world.get::<SectionCollider>(preview).copied(),
            Some(SectionCollider::default())
        );
    }

    /// A section is rebuilt from its recipe and weighed by its density, so a
    /// config that omits either is refused where it is read rather than
    /// spawning a part nothing can rebuild or a mass nobody authored.
    #[cfg(feature = "serde")]
    #[test]
    fn a_section_config_without_a_build_recipe_or_density_is_refused_at_load() {
        let bare = r#"(id: "s", name: "s", description: "", health: 100.0, density: 1.0)"#;
        let err = ron::from_str::<BaseSectionConfig>(bare).expect_err("no build recipe");
        assert!(err.to_string().contains("build"), "{err}");

        let weightless = r#"(id: "s", name: "s", description: "", health: 100.0,
            build: (credits: 80, parts: {"Panel": 2}, strip_yield: 0.5),
            advancement: 0.0, draw_weight: 1.0)"#;
        let err = ron::from_str::<BaseSectionConfig>(weightless).expect_err("no density");
        assert!(err.to_string().contains("density"), "{err}");

        let built = r#"(id: "s", name: "s", description: "", health: 100.0, density: 1.5,
            build: (credits: 80, parts: {"Panel": 2}, strip_yield: 0.5),
            advancement: 0.0, draw_weight: 1.0)"#;
        let config = ron::from_str::<BaseSectionConfig>(built).expect("recipe present");
        assert_eq!(config.build.credits, 80);
        assert_eq!(config.density, 1.5);
    }

    #[cfg(feature = "serde")]
    #[test]
    fn collider_field_round_trips_and_is_omitted_when_unset() {
        // Authored collider survives a RON round-trip.
        let authored = BaseSectionConfig {
            id: "s".to_string(),
            name: "s".to_string(),
            description: String::new(),
            health: 100.0,
            density: 1.0,
            advancement: 0.0,
            draw_weight: 1.0,
            build: BuildRecipe::default(),
            destroy_sound: None,
            collider: Some(SectionCollider::Cuboid {
                size: Vec3::new(0.8, 0.8, 0.8),
            }),
            link_points: Vec::new(),
            hide_in_editor: false,
            damage_effects: DamageEffects::default(),
            animations: Vec::new(),
        };
        let ron = ron::ser::to_string(&authored).expect("serialize");
        let back: BaseSectionConfig = ron::from_str(&ron).expect("deserialize");
        assert_eq!(back.collider, authored.collider);

        // Omitting it keeps existing content byte-identical: the field is not
        // emitted, and it reads back as the unit-cube-resolving `None`.
        let plain = BaseSectionConfig {
            collider: None,
            ..authored.clone()
        };
        let ron = ron::ser::to_string(&plain).expect("serialize");
        assert!(
            !ron.contains("collider"),
            "unset collider must not serialize: {ron}"
        );
        let back: BaseSectionConfig = ron::from_str(&ron).expect("deserialize");
        assert_eq!(back.collider, None);
    }

    #[cfg(feature = "serde")]
    #[test]
    fn hide_in_editor_defaults_false_round_trips_and_is_omitted_when_unset() {
        // Defaults to false and is skipped, so ordinary content stays clean.
        let visible = BaseSectionConfig {
            id: "s".to_string(),
            name: "s".to_string(),
            description: String::new(),
            health: 100.0,
            density: 1.0,
            advancement: 0.0,
            draw_weight: 1.0,
            build: BuildRecipe::default(),
            destroy_sound: None,
            collider: None,
            link_points: Vec::new(),
            hide_in_editor: false,
            damage_effects: DamageEffects::default(),
            animations: Vec::new(),
        };
        let ron = ron::ser::to_string(&visible).expect("serialize");
        assert!(
            !ron.contains("hide_in_editor"),
            "an unset hide_in_editor must not serialize: {ron}"
        );
        let back: BaseSectionConfig = ron::from_str(&ron).expect("deserialize");
        assert!(!back.hide_in_editor);

        // When flagged it survives the round-trip.
        let hidden = BaseSectionConfig {
            hide_in_editor: true,
            ..visible
        };
        let ron = ron::ser::to_string(&hidden).expect("serialize");
        assert!(ron.contains("hide_in_editor:true"), "flagged: {ron}");
        let back: BaseSectionConfig = ron::from_str(&ron).expect("deserialize");
        assert!(back.hide_in_editor);
    }

    /// Every supported shape reports its OWN furthest point, translated and
    /// rotated - the number a containment shell is sized from. Each case is
    /// hand-derived, never re-run through the formula under test.
    #[test]
    fn every_collider_shape_reports_its_exact_furthest_point() {
        let origin = Vec3::ZERO;
        let quarter = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
        let close = |got: f32, want: f32, what: &str| {
            assert!((got - want).abs() < 1e-4, "{what}: got {got}, want {want}");
        };

        // A 2x2x2 box on the origin: the corner is sqrt(3).
        let cube = SectionCollider::Cuboid {
            size: Vec3::splat(2.0),
        };
        close(
            cube.furthest_distance(Vec3::ZERO, Quat::IDENTITY, origin),
            3.0f32.sqrt(),
            "cube corner",
        );
        // Slid 4 along x: the far corner is at x = 5, y = z = 1.
        close(
            cube.furthest_distance(Vec3::new(4.0, 0.0, 0.0), Quat::IDENTITY, origin),
            (25.0f32 + 1.0 + 1.0).sqrt(),
            "cube translated",
        );

        // A sphere is rotation-free: centre distance plus the radius.
        let sphere = SectionCollider::Sphere { radius: 1.5 };
        close(
            sphere.furthest_distance(Vec3::new(0.0, 0.0, 4.0), quarter, origin),
            5.5,
            "sphere",
        );

        // A capsule stands on local Y: a 6-long segment capped at 1 reaches 4
        // from its centre along its own axis. Rotated a quarter turn about Z
        // that axis is world X, so a query point 10 along X is 14 away.
        let capsule = SectionCollider::Capsule {
            radius: 1.0,
            length: 6.0,
        };
        close(
            capsule.furthest_distance(Vec3::ZERO, Quat::IDENTITY, Vec3::new(0.0, 10.0, 0.0)),
            14.0,
            "capsule upright",
        );
        close(
            capsule.furthest_distance(Vec3::ZERO, quarter, Vec3::new(10.0, 0.0, 0.0)),
            14.0,
            "capsule turned onto x",
        );

        // A cylinder's far point is the OPPOSITE rim, so the two legs add
        // before the hypotenuse: from 10 along its axis, 10 + 4 axially and 2
        // radially.
        let cylinder = SectionCollider::Cylinder {
            radius: 2.0,
            height: 8.0,
        };
        close(
            cylinder.furthest_distance(Vec3::ZERO, Quat::IDENTITY, Vec3::new(0.0, 10.0, 0.0)),
            (14.0f32 * 14.0 + 4.0).sqrt(),
            "cylinder along its axis",
        );
        // Turned onto world X and queried from 10 along world Y: the axis now
        // lies along X, so the 10 is radial and the half height is axial.
        close(
            cylinder.furthest_distance(Vec3::ZERO, quarter, Vec3::new(0.0, 10.0, 0.0)),
            (12.0f32 * 12.0 + 16.0).sqrt(),
            "cylinder across its axis",
        );
    }

    /// The exact shapes must not be replaced by a rotated bounding box: a long
    /// section turned off axis has empty box corners, and a shell sized off
    /// them stands further out than the hull reaches.
    #[test]
    fn the_exact_capsule_beats_its_rotated_bounding_box() {
        let capsule = SectionCollider::Capsule {
            radius: 0.5,
            length: 8.0,
        };
        let rotation = Quat::from_rotation_z(std::f32::consts::FRAC_PI_4);
        let exact = capsule.furthest_distance(Vec3::ZERO, rotation, Vec3::ZERO);
        let boxed = capsule.rotated_aabb_half_extents(rotation).length();

        assert!((exact - 4.5).abs() < 1e-4, "half the capsule: {exact}");
        assert!(
            boxed > exact + 0.5,
            "the box corner must be the looser number ({boxed} vs {exact})"
        );
    }
}
