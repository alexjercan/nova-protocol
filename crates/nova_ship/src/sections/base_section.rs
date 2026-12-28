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
        destructible_body, ConnectedTo, ExplodableEntity, ImpactSurface, ItemDesignId, SectionClass,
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
        match self {
            Self::Cuboid { size } => size.x * size.y * size.z,
            Self::Sphere { radius } => 4.0 / 3.0 * PI * radius.powi(3),
            Self::Capsule { radius, length } => {
                PI * radius * radius * (length + 4.0 / 3.0 * radius)
            }
            Self::Cylinder { radius, height } => PI * radius * radius * height,
        }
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
/// Shared by content lint and editor placement through
/// [`unmated_overlaps`](crate::sections::hull_overlap::unmated_overlaps).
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
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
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
    /// Fraction of assembly inputs returned by a strip before health and rounding.
    /// `None` uses the world's default strip yield.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub strip_yield: Option<f32>,
    /// Assembly input that yields at least one unit before health and rounding.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub strip_keep: Option<ItemDesignId>,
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
            strip_yield: None,
            strip_keep: None,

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

    /// The ammo item authored by a weapon, even if its reload is disabled.
    pub fn reload_item(&self) -> Option<&ItemDesignId> {
        match self {
            Self::Turret(config) => Some(&config.ammo),
            Self::Torpedo(config) => Some(&config.ammo),
            Self::Railgun(config) => Some(&config.ammo),
            _ => None,
        }
    }

    /// The ammo item drawn from stock by a finite magazine with a reload batch.
    pub fn stock_ammo(&self) -> Option<&ItemDesignId> {
        let (ammo, reload) = match self {
            Self::Turret(config) => (config.ammunition, config.reload),
            Self::Torpedo(config) => (config.ammunition, config.reload),
            Self::Railgun(config) => (config.ammunition, config.reload),
            _ => return None,
        };
        if ammo.rounds().is_some() && reload.batch().is_some() {
            self.reload_item()
        } else {
            None
        }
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
    /// Visible prototypes of the requested kind, in catalog order.
    pub fn by_class(&self, class: SectionClass) -> impl Iterator<Item = &SectionConfig> {
        self.iter()
            .filter(move |section| !section.base.hide_in_editor && section.kind.class() == class)
    }

    /// Visible structural blocks with a unit footprint and sockets on all six faces.
    pub fn unit_hull_blocks(&self) -> impl Iterator<Item = &SectionConfig> {
        self.by_class(SectionClass::Hull).filter(|section| {
            matches!(section.base.collider.unwrap_or_default(), SectionCollider::Cuboid { size } if size == Vec3::ONE)
                && [Vec3::X, Vec3::Y, Vec3::Z, Vec3::NEG_X, Vec3::NEG_Y, Vec3::NEG_Z].into_iter()
                    .all(|normal| section.base.link_points.iter().any(|point| point.normal == normal))
        })
    }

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
