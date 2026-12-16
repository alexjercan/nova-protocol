//! The RON presentation of a `.nova` section: its art, sounds, effects and
//! turret rig, keyed by the section id.
//!
//! A `.nova` section declares gameplay only. The load composes it with the
//! presentation of the same id into one [`SectionConfig`]. Lint and load
//! refuse a `.nova` section with no presentation, a presentation of another
//! kind, a presentation with no `.nova` section, and a turret rig whose pivot
//! roles or muzzle ids differ from the `.nova` ones.

use bevy::prelude::*;
use bevy_hanabi::prelude::EffectAsset;
use nova_gameplay::prelude::AssetRef;

use crate::prelude::{DamageEffects, RenderMeshTransform, SectionAnimation, ThrusterExhaust};

/// The section presentation format and its kind payloads.
pub mod prelude {
    pub use super::{
        CargoIntakePresentation, DockingPresentation, MeshPresentation, MiningPresentation,
        MuzzlePresentation, RailgunPresentation, SectionPresentation, SectionPresentationType,
        ThrusterPresentation, TorpedoPresentation, TurretPivot, TurretPresentation, TurretRigJoint,
    };
}

/// The presentation of one `.nova` section, RON content kind
/// `SectionPresentation`.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SectionPresentation {
    /// The `.nova` section id this presentation dresses.
    pub id: String,
    /// The sound the section's destruction plays. `None` is silent.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub destroy_sound: Option<AssetRef<AudioSource>>,
    /// Hides the section from the editor sandbox palette.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_false"))]
    pub hide_in_editor: bool,
    /// Damage feedback art, see [`DamageEffects`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "DamageEffects::is_default")
    )]
    pub damage_effects: DamageEffects,
    /// Authored animation tracks over the section's named nodes.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub animations: Vec<SectionAnimation>,
    /// The kind payload. It must match the `.nova` section kind.
    pub kind: SectionPresentationType,
}

#[cfg(feature = "serde")]
fn is_false(value: &bool) -> bool {
    !*value
}

/// The kind payload of a [`SectionPresentation`], one per `.nova` kind.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum SectionPresentationType {
    /// A `hull()` section.
    Hull(MeshPresentation),
    /// A `thruster(...)` section.
    Thruster(ThrusterPresentation),
    /// A `controller(...)` section.
    Controller(MeshPresentation),
    /// A `turret(...)` section.
    Turret(TurretPresentation),
    /// A `torpedo(...)` section.
    Torpedo(TorpedoPresentation),
    /// A `railgun(...)` section.
    Railgun(RailgunPresentation),
    /// A `docking(...)` section.
    Docking(DockingPresentation),
    /// A `cargo_intake(...)` section.
    CargoIntake(CargoIntakePresentation),
    /// A `mining(...)` section.
    Mining(MiningPresentation),
}

impl SectionPresentationType {
    /// The `.nova` section kind keyword this payload dresses.
    pub fn keyword(&self) -> &'static str {
        match self {
            Self::Hull(_) => "hull",
            Self::Thruster(_) => "thruster",
            Self::Controller(_) => "controller",
            Self::Turret(_) => "turret",
            Self::Torpedo(_) => "torpedo",
            Self::Railgun(_) => "railgun",
            Self::Docking(_) => "docking",
            Self::CargoIntake(_) => "cargo_intake",
            Self::Mining(_) => "mining",
        }
    }
}

/// A render mesh and its placement. `None` draws the placeholder art.
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MeshPresentation {
    /// The section's render mesh.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub render_mesh: Option<AssetRef<WorldAsset>>,
    /// The mesh's placement in the section. `None` is the section origin.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub render_mesh_transform: Option<RenderMeshTransform>,
}

/// A thruster's art, loop sound and exhaust cone.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ThrusterPresentation {
    /// The thruster's mesh.
    pub mesh: MeshPresentation,
    /// The burn loop. `None` is silent.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub loop_sound: Option<AssetRef<AudioSource>>,
    /// The exhaust cone. `None` is the procedural default cone.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub exhaust: Option<ThrusterExhaust>,
}

/// A turret's rig, projectile art and sounds.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TurretPresentation {
    /// The joint tree from the mount to the muzzles.
    pub rig: TurretRigJoint,
    /// The round's mesh. `None` is the procedural round.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub projectile_render_mesh: Option<AssetRef<WorldAsset>>,
    /// The shot. `None` is silent.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub fire_sound: Option<AssetRef<AudioSource>>,
    /// The empty-magazine click. `None` is silent.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub dry_fire_sound: Option<AssetRef<AudioSource>>,
    /// The housing opening. `None` is silent.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub stow_open_sound: Option<AssetRef<AudioSource>>,
    /// The housing closing. `None` is silent.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub stow_close_sound: Option<AssetRef<AudioSource>>,
}

/// One node of a turret rig. The `.nova` section gives each pivot its speed
/// and arc by role and each muzzle its rate by id.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TurretRigJoint {
    /// Offset from the parent joint, in section cells.
    pub offset: Vec3,
    /// The rotation this joint aims about. `None` is a fixed joint.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub pivot: Option<TurretPivot>,
    /// The joint's mesh.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub render_mesh: Option<AssetRef<WorldAsset>>,
    /// The mesh's placement on the joint.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub render_mesh_transform: Option<RenderMeshTransform>,
    /// The fire point on this joint, if any.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub muzzle: Option<MuzzlePresentation>,
    /// The node name animation tracks address.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub name: Option<String>,
    /// Child joints.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub children: Vec<TurretRigJoint>,
}

/// A rotating turret joint: the `.nova` role that tunes it and its axis.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TurretPivot {
    /// The role name a `.nova` `pivot(role = ...)` matches.
    pub role: String,
    /// The local rotation axis.
    pub axis: Vec3,
}

/// A turret fire point. The `.nova` section gives its rate by `id`.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MuzzlePresentation {
    /// The muzzle id a `.nova` `muzzle(id = ...)` matches.
    pub id: String,
    /// The muzzle flash. `None` draws none.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub muzzle_effect: Option<AssetRef<EffectAsset>>,
}

/// A torpedo bay's art, launch geometry, effects and sounds.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TorpedoPresentation {
    /// The bay's mesh.
    pub mesh: MeshPresentation,
    /// The torpedo body mesh. `None` is the procedural body.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub projectile_render_mesh: Option<AssetRef<WorldAsset>>,
    /// Where a torpedo appears in the bay, section-local.
    pub spawn_offset: Vec3,
    /// The torpedo's rotation at launch, section-local.
    pub spawn_rotation: Quat,
    /// How deep in the tube a torpedo waits, in section cells.
    pub spawn_recess: f32,
    /// The torpedo type's display name.
    pub torpedo_name: String,
    /// The torpedo type's tint.
    pub torpedo_tint: Color,
    /// The blast. `None` draws none.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub blast_effect: Option<AssetRef<EffectAsset>>,
    /// The launch flash. `None` draws none.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub launch_effect: Option<AssetRef<EffectAsset>>,
    /// The launch. `None` is silent.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub launch_sound: Option<AssetRef<AudioSource>>,
    /// The bay door. `None` is silent.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub door_sound: Option<AssetRef<AudioSource>>,
    /// The detonation. `None` is silent.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub detonation_sound: Option<AssetRef<AudioSource>>,
    /// An unarmed hit. `None` is silent.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub dud_sound: Option<AssetRef<AudioSource>>,
    /// A torpedo shot down. `None` is silent.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub intercept_sound: Option<AssetRef<AudioSource>>,
    /// The motor lighting. `None` is silent.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub ignition_sound: Option<AssetRef<AudioSource>>,
    /// A reload landing. `None` is silent.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub reload_sound: Option<AssetRef<AudioSource>>,
}

/// A railgun's art, bore and sounds.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RailgunPresentation {
    /// The railgun's mesh.
    pub mesh: MeshPresentation,
    /// Where the slug leaves the bore, section-local.
    pub muzzle_offset: Vec3,
    /// The shot. `None` is silent.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub fire_sound: Option<AssetRef<AudioSource>>,
    /// The charge. `None` is silent.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub charge_sound: Option<AssetRef<AudioSource>>,
    /// A reload landing. `None` is silent.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub reload_sound: Option<AssetRef<AudioSource>>,
    /// A slug hit. `None` is silent.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub impact_sound: Option<AssetRef<AudioSource>>,
}

/// A docking port's art and clamp sounds.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DockingPresentation {
    /// The port's mesh.
    pub mesh: MeshPresentation,
    /// The clamp closing. `None` is silent.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub clamp_sound: Option<AssetRef<AudioSource>>,
    /// The clamp opening. `None` is silent.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub release_sound: Option<AssetRef<AudioSource>>,
}

/// A cargo intake's art and sounds. Every field is required.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CargoIntakePresentation {
    /// The intake's mesh.
    pub render_mesh: AssetRef<WorldAsset>,
    /// The mesh's placement. `None` is the section origin.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub render_mesh_transform: Option<RenderMeshTransform>,
    /// The jettisoned canister's mesh.
    pub canister_mesh: AssetRef<WorldAsset>,
    /// The door.
    pub door_sound: AssetRef<AudioSource>,
    /// A canister ejected.
    pub eject_sound: AssetRef<AudioSource>,
    /// A canister taken in.
    pub take_sound: AssetRef<AudioSource>,
}

/// A mining beam's art and sounds. Every field is required.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MiningPresentation {
    /// The emitter's mesh.
    pub render_mesh: AssetRef<WorldAsset>,
    /// The mesh's placement. `None` is the section origin.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub render_mesh_transform: Option<RenderMeshTransform>,
    /// One pulse.
    pub pulse_sound: AssetRef<AudioSource>,
    /// A pulse the rock refuses.
    pub refusal_sound: AssetRef<AudioSource>,
    /// The emitter door opening.
    pub door_open_sound: AssetRef<AudioSource>,
    /// The emitter door closing.
    pub door_close_sound: AssetRef<AudioSource>,
}
