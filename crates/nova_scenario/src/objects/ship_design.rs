//! The SHIP DESIGN content kind: an assembled section list authored once and
//! spawned by id.
//!
//! A [`ShipDesign`] owns what is intrinsic to a build - its placed sections,
//! how far it must be dismantled before it collapses, the look and the voice
//! it wears - and a scenario spawn owns the rest (where it sits, who drives
//! it, which side it is on, what it is PERMITTED to do).
//!
//! Design, not hull: `Hull` is already a section KIND, and a design is made of
//! hull sections among others.
//!
//! Touch this module when changing what a ship IS, apart from any one spawn of
//! it.

use std::collections::BTreeMap;

use bevy::prelude::*;
use nova_gameplay::asset_ref::AssetRef;
use nova_ship::prelude::{
    SectionConfig, SectionKind, SectionPatchError, ShipPaletteConfig, DEFAULT_WARN_HULL_FRACTION,
};

use crate::objects::spaceship::prelude::{
    SectionId, SpaceshipSectionConfig, SpaceshipSectionConfigPatch,
};

/// The ship-design content kind: its id, design, spawn-time source, the
/// resolved form every consumer reads, and the loaded catalog.
pub mod prelude {
    pub use super::{
        resolve_ship_design, section_id_errors, GameShipDesigns, ResolvedSection,
        ResolvedShipDesign, ShipDesign, ShipDesignError, ShipDesignId, ShipDesignPrototype,
        ShipDesignSource, ShipPresentation, ShipPresentationConfig, HULL_SECTION_CARGO_G,
    };
}

/// The id a ship design is referenced by, from a scenario spawn or another mod.
///
/// A `DesignId`: an authored catalog identifier, resolved against
/// [`GameShipDesigns`]. Serialized as the bare id string, so authored RON
/// writes `id: "cargoa"`. An id no loaded design carries is refused; nothing
/// resolves it to another design.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
pub struct ShipDesignId(String);

impl ShipDesignId {
    /// The id as authored.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for ShipDesignId {
    fn from(id: &str) -> Self {
        Self(id.to_string())
    }
}

impl std::fmt::Display for ShipDesignId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// What a ship IS, apart from any one spawn of it: its section list plus the
/// design-wide properties that follow from that structure.
///
/// Everything here is REUSABLE - two scenarios spawning the same design want
/// the same answer. Anything that differs per spawn (position, name, driver,
/// allegiance, capabilities) belongs on the scenario object instead, and
/// anything that differs per spawn but is still about the STRUCTURE is a
/// [`SpaceshipSectionConfigPatch`].
#[derive(Clone, Debug, Default, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ShipDesign {
    /// The design's sections (hull, thrusters, weapons, controller) and their
    /// placement. Empty by default; each is spawned as a child at load.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub sections: Vec<SpaceshipSectionConfig>,
    /// What this design looks like and sounds like.
    #[cfg_attr(feature = "serde", serde(default))]
    pub presentation: ShipPresentationConfig,
}

/// What a design LOOKS like and SOUNDS like: the derived skin, and the
/// feedback voice the hull speaks to its pilot with.
///
/// The voice used to live on the controller section, on the theory that the
/// computer is what talks to the pilot. A controller is attitude hardware, and
/// a hull that loses one does not stop being able to warn about its own
/// structure - so the set is the DESIGN's, snapshotted onto the root at spawn.
///
/// AUTHORED-OR-SILENT throughout: a sound nobody names plays nothing, rather
/// than falling back to another ship's.
#[derive(Clone, Debug, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default, deny_unknown_fields))]
pub struct ShipPresentationConfig {
    /// The LOOK the derived skin wears, by style id: the material of each
    /// surface role plus the decoration scattered over it. See
    /// `ShipStyleConfig`.
    ///
    /// `None` (omit the field) is the undressed derivation - built-in plate
    /// colours and no greebles. A style named here must be in the style
    /// catalog: the design lint refuses an unknown id, and `ShipStyle::resolve`
    /// panics on one.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub style: Option<String>,
    /// The faction palette the skin wears over its style: the palette id and
    /// which of its finishes. Written by the world generator from the
    /// civilization that built the hull, so a bought or saved hull keeps it.
    ///
    /// `None` (omit the field) is the style's own palette and greebles, the
    /// look of start hulls, scenario ships and the editor. A palette named
    /// here must be in the palette catalog and needs a style: the design lint
    /// refuses an unknown id and a palette with no style.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub palette: Option<ShipPaletteConfig>,
    /// The sound this design makes when it COLLAPSES - the moment it stops
    /// being a ship and becomes wreckage, which is one event however many
    /// frames the sections then take to peel away.
    ///
    /// Authored on the design rather than derived from its parts because a
    /// hull failing is not a section failing loudly: it is the spine going,
    /// and the only thing that knows how big that is is the ship.
    #[reflect(ignore)]
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub collapse_sound: Option<AssetRef<AudioSource>>,
    /// Lock acquired (once per radar gesture).
    #[reflect(ignore)]
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub lock_on_sound: Option<AssetRef<AudioSource>>,
    /// Lock cleared (tap-clear).
    #[reflect(ignore)]
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub lock_off_sound: Option<AssetRef<AudioSource>>,
    /// Radar hold denied - the ship has no LOCK capability.
    #[reflect(ignore)]
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub radar_deny_sound: Option<AssetRef<AudioSource>>,
    /// Held radar gesture re-designated to a new target.
    #[reflect(ignore)]
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub radar_retarget_sound: Option<AssetRef<AudioSource>>,
    /// Weapons safety re-engaged (hot -> cold edge).
    #[reflect(ignore)]
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub safety_on_sound: Option<AssetRef<AudioSource>>,
    /// A hostile has this ship in its combat lock - the threat alarm.
    #[reflect(ignore)]
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub warn_lock_sound: Option<AssetRef<AudioSource>>,
    /// A magazine ran dry - the cockpit GAUGE, as distinct from the gun's own
    /// dead-trigger click out on the mount.
    #[reflect(ignore)]
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub ammo_dry_sound: Option<AssetRef<AudioSource>>,
    /// The hull is critical - ONE alarm, on the falling edge through
    /// [`warn_hull_fraction`](Self::warn_hull_fraction).
    #[reflect(ignore)]
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub warn_hull_sound: Option<AssetRef<AudioSource>>,
    /// The kill stinger: this ship's torpedo blast reached a hull that was
    /// defeated right after. Played once per defeated hull, for the player's
    /// ship only.
    #[reflect(ignore)]
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub kill_confirm_sound: Option<AssetRef<AudioSource>>,
    /// The closing tone: one tick, repeated faster as this ship's soonest
    /// torpedo on its locked target nears impact, from 8 s out. For the
    /// player's ship only.
    #[reflect(ignore)]
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub torpedo_closing_sound: Option<AssetRef<AudioSource>>,
    /// The hull fraction the alarm above fires at, clamped to `0..=1`.
    ///
    /// A SHIP decision, and the reason it is authored at all: a cheap civilian
    /// build may warn late, or (at `0.0`) never warn until there is nothing
    /// left.
    #[cfg_attr(
        feature = "serde",
        serde(skip_serializing_if = "is_default_warn_hull_fraction")
    )]
    pub warn_hull_fraction: f32,
    /// RCS fine-adjust LOOP: sustained while the ship burns the RCS
    /// primitive, unlike the one-shots above.
    #[reflect(ignore)]
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub rcs_loop_sound: Option<AssetRef<AudioSource>>,
}

impl Default for ShipPresentationConfig {
    fn default() -> Self {
        Self {
            style: None,
            palette: None,
            collapse_sound: None,
            lock_on_sound: None,
            lock_off_sound: None,
            radar_deny_sound: None,
            radar_retarget_sound: None,
            safety_on_sound: None,
            warn_lock_sound: None,
            ammo_dry_sound: None,
            warn_hull_sound: None,
            kill_confirm_sound: None,
            torpedo_closing_sound: None,
            warn_hull_fraction: DEFAULT_WARN_HULL_FRACTION,
            rcs_loop_sound: None,
        }
    }
}

impl ShipPresentationConfig {
    /// The base fleet's cockpit voice, for a hull built in Rust rather than
    /// authored in a mod: every cue the catalog ships name, at the base
    /// content's asset paths. `style` stays the default, so a
    /// caller spells its look on top with `..Self::base_voice()`.
    ///
    /// AUTHORED-OR-SILENT is the rule, and this is how an example, a bench
    /// fixture or a generated hull authors it in one line instead of ten -
    /// the ten it forgets are a ship whose radar never beeps and whose RCS
    /// never hisses, which reads as a broken scene rather than a mute hull.
    /// A mod's own designs author their voice in RON and never come through
    /// here.
    pub fn base_voice() -> Self {
        Self {
            collapse_sound: Some(AssetRef::from("base/sounds/destroy_ship.wav")),
            lock_on_sound: Some(AssetRef::from("base/sounds/lock_on.wav")),
            lock_off_sound: Some(AssetRef::from("base/sounds/lock_off.wav")),
            radar_deny_sound: Some(AssetRef::from("base/sounds/radar_deny.wav")),
            radar_retarget_sound: Some(AssetRef::from("base/sounds/radar_retarget.wav")),
            safety_on_sound: Some(AssetRef::from("base/sounds/safety_on.wav")),
            warn_lock_sound: Some(AssetRef::from("base/sounds/warn_lock.wav")),
            ammo_dry_sound: Some(AssetRef::from("base/sounds/ammo_dry.wav")),
            warn_hull_sound: Some(AssetRef::from("base/sounds/warn_hull.wav")),
            kill_confirm_sound: Some(AssetRef::from("base/sounds/kill_confirm.wav")),
            torpedo_closing_sound: Some(AssetRef::from("base/sounds/torpedo_closing.wav")),
            rcs_loop_sound: Some(AssetRef::from("base/sounds/rcs_loop.wav")),
            ..Self::default()
        }
    }
}

/// The RON voice of a `.nova` ship or station, keyed by its id: what the
/// `.nova` hull blueprint leaves out. The projection composes it into the
/// design's [`ShipPresentationConfig`].
///
/// It has no style or palette: the spawn, start role or faction profile names
/// the style. An id that is both a `.nova` ship and a `.nova` station takes
/// one presentation for both. Every sound is AUTHORED-OR-SILENT.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct ShipPresentation {
    /// The `.nova` ship or station id it dresses.
    pub id: String,
    /// The hull fraction the hull alarm fires at; see
    /// [`ShipPresentationConfig::warn_hull_fraction`]. Required.
    pub warn_hull_fraction: f32,
    /// See [`ShipPresentationConfig::collapse_sound`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub collapse_sound: Option<AssetRef<AudioSource>>,
    /// See [`ShipPresentationConfig::lock_on_sound`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub lock_on_sound: Option<AssetRef<AudioSource>>,
    /// See [`ShipPresentationConfig::lock_off_sound`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub lock_off_sound: Option<AssetRef<AudioSource>>,
    /// See [`ShipPresentationConfig::radar_deny_sound`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub radar_deny_sound: Option<AssetRef<AudioSource>>,
    /// See [`ShipPresentationConfig::radar_retarget_sound`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub radar_retarget_sound: Option<AssetRef<AudioSource>>,
    /// See [`ShipPresentationConfig::safety_on_sound`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub safety_on_sound: Option<AssetRef<AudioSource>>,
    /// See [`ShipPresentationConfig::warn_lock_sound`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub warn_lock_sound: Option<AssetRef<AudioSource>>,
    /// See [`ShipPresentationConfig::ammo_dry_sound`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub ammo_dry_sound: Option<AssetRef<AudioSource>>,
    /// See [`ShipPresentationConfig::warn_hull_sound`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub warn_hull_sound: Option<AssetRef<AudioSource>>,
    /// See [`ShipPresentationConfig::kill_confirm_sound`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub kill_confirm_sound: Option<AssetRef<AudioSource>>,
    /// See [`ShipPresentationConfig::torpedo_closing_sound`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub torpedo_closing_sound: Option<AssetRef<AudioSource>>,
    /// See [`ShipPresentationConfig::rcs_loop_sound`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub rcs_loop_sound: Option<AssetRef<AudioSource>>,
}

impl ShipPresentation {
    /// The voice of `config` under `id`. `None` when `config` names a style
    /// or a palette: a presentation carries neither, so a split that kept
    /// only the voice would lose the look.
    pub fn of(id: impl Into<String>, config: &ShipPresentationConfig) -> Option<Self> {
        let ShipPresentationConfig {
            style,
            palette,
            warn_hull_fraction,
            collapse_sound,
            lock_on_sound,
            lock_off_sound,
            radar_deny_sound,
            radar_retarget_sound,
            safety_on_sound,
            warn_lock_sound,
            ammo_dry_sound,
            warn_hull_sound,
            kill_confirm_sound,
            torpedo_closing_sound,
            rcs_loop_sound,
        } = config.clone();
        (style.is_none() && palette.is_none()).then(|| Self {
            id: id.into(),
            warn_hull_fraction,
            collapse_sound,
            lock_on_sound,
            lock_off_sound,
            radar_deny_sound,
            radar_retarget_sound,
            safety_on_sound,
            warn_lock_sound,
            ammo_dry_sound,
            warn_hull_sound,
            kill_confirm_sound,
            torpedo_closing_sound,
            rcs_loop_sound,
        })
    }

    /// The design presentation this voice gives: no style and no palette,
    /// which the spawn sets.
    pub fn config(&self) -> ShipPresentationConfig {
        let Self {
            id: _,
            warn_hull_fraction,
            collapse_sound,
            lock_on_sound,
            lock_off_sound,
            radar_deny_sound,
            radar_retarget_sound,
            safety_on_sound,
            warn_lock_sound,
            ammo_dry_sound,
            warn_hull_sound,
            kill_confirm_sound,
            torpedo_closing_sound,
            rcs_loop_sound,
        } = self.clone();
        ShipPresentationConfig {
            style: None,
            palette: None,
            warn_hull_fraction,
            collapse_sound,
            lock_on_sound,
            lock_off_sound,
            radar_deny_sound,
            radar_retarget_sound,
            safety_on_sound,
            warn_lock_sound,
            ammo_dry_sound,
            warn_hull_sound,
            kill_confirm_sound,
            torpedo_closing_sound,
            rcs_loop_sound,
        }
    }
}

/// `skip_serializing_if` for the hull-alarm threshold, so only a design that
/// actually chose a different one writes it.
#[cfg(feature = "serde")]
fn is_default_warn_hull_fraction(fraction: &f32) -> bool {
    *fraction == DEFAULT_WARN_HULL_FRACTION
}

/// One authored design in the catalog: an id, a name, and the design it is.
///
/// Resolved by [`id`](ShipDesignPrototype::id) out of [`GameShipDesigns`],
/// which the mod merge fills exactly as it fills the section and style
/// catalogs - so a mod's design with the id of a base one REPLACES it, and a
/// new id is a new design.
#[derive(Clone, Debug, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ShipDesignPrototype {
    /// The id a scenario spawns this design by.
    pub id: ShipDesignId,
    /// The name a picker would show. Not used at spawn - a spawned ship is
    /// named by the scenario object that placed it.
    pub name: String,
    /// The design itself.
    pub design: ShipDesign,
}

/// Where a spawned ship's [`ShipDesign`] comes from, and what this one spawn
/// changes about it.
///
/// An `Inline` design is COMPLETE and takes no patch: there is no prototype
/// left to inherit from, so anything it would say it can simply say. A
/// `Prototype` is looked up by id and may tune named sections through
/// `section_patches` - which is what stops eleven scenarios carrying eleven
/// copies of the same corvette just to harden one engine.
#[derive(Clone, Debug, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
// Inline carries a whole section list next to Prototype's small id, and boxing
// it cannot compile here because the enum derives Reflect and bevy_reflect 0.19
// has no Reflect impl for Box<T>. Spawn-time config data, not per-frame state -
// the same trade `SectionSource` makes.
#[expect(
    clippy::large_enum_variant,
    reason = "spawn-time config, and bevy_reflect 0.19 cannot box the variant"
)]
pub enum ShipDesignSource {
    /// The design, authored inline. The right shape for a one-off - a scripted
    /// battery that is one torpedo tube, an example's two-section test rig.
    Inline(ShipDesign),
    /// A reference to a catalog design by id, with this spawn's own patches
    /// over named sections of it.
    Prototype {
        /// The catalog id, resolved against [`GameShipDesigns`].
        id: ShipDesignId,
        /// The style this spawn wears over the design's own, or `None` for
        /// the design's own. A `.nova` hull names no style, so a spawn of one
        /// with `None` wears the undressed derivation.
        #[cfg_attr(
            feature = "serde",
            serde(default, skip_serializing_if = "Option::is_none")
        )]
        style: Option<String>,
        /// Per-section patches keyed by the design's own section ids. Empty by
        /// default, which authored files omit; an id no section carries is a
        /// content lint error.
        #[cfg_attr(
            feature = "serde",
            serde(default, skip_serializing_if = "BTreeMap::is_empty")
        )]
        section_patches: BTreeMap<SectionId, SpaceshipSectionConfigPatch>,
    },
}

impl Default for ShipDesignSource {
    fn default() -> Self {
        Self::Inline(ShipDesign::default())
    }
}

impl ShipDesignSource {
    /// A prototype reference with nothing patched - the common authored form.
    pub fn prototype(id: impl Into<ShipDesignId>) -> Self {
        Self::Prototype {
            id: id.into(),
            style: None,
            section_patches: BTreeMap::new(),
        }
    }

    /// A prototype reference with nothing patched that wears `style`.
    pub fn styled_prototype(id: impl Into<ShipDesignId>, style: impl Into<String>) -> Self {
        Self::Prototype {
            id: id.into(),
            style: Some(style.into()),
            section_patches: BTreeMap::new(),
        }
    }

    /// The catalog id this source names, if it is a prototype. What an error
    /// message says, available without a catalog.
    pub fn prototype_id(&self) -> Option<&ShipDesignId> {
        match self {
            ShipDesignSource::Inline(_) => None,
            ShipDesignSource::Prototype { id, .. } => Some(id),
        }
    }
}

/// The loaded ship-design catalog: every [`ShipDesignPrototype`] the enabled
/// mods registered, in merge order. Filled by the mod merge (`nova_assets`'s
/// `register_bundles`) and read through
/// [`get_design`](GameShipDesigns::get_design).
#[derive(Resource, Clone, Debug, Deref, DerefMut, Default)]
pub struct GameShipDesigns(pub Vec<ShipDesignPrototype>);

impl GameShipDesigns {
    /// The design with this id, or `None` if nothing authored it.
    pub fn get_design(&self, id: &ShipDesignId) -> Option<&ShipDesignPrototype> {
        self.0.iter().find(|design| design.id == *id)
    }
}

/// One placed section of a design with every layer already applied: this is
/// what the spawn, the lint, the preload and the editor preview all read.
#[derive(Clone, Debug)]
pub struct ResolvedSection {
    /// The section's design-local id (keys input bindings, scripts, patches).
    pub id: SectionId,
    /// The mount cell relative to the ship root, in build-grid cells.
    pub position: Vec3,
    /// The mount rotation relative to the ship root.
    pub rotation: Quat,
    /// The finished section config: the prototype (or inline config) with the
    /// reference's own patch and then the spawn's patch applied.
    pub config: SectionConfig,
}

/// A whole design with every prototype resolved and every patch applied.
///
/// Resolution happens ONCE, up front, and everything downstream reads this -
/// so the lint, the preview, the balance audit and the live spawn can never
/// disagree about what a ship actually is.
#[derive(Clone, Debug, Default)]
pub struct ResolvedShipDesign {
    /// The placed, finished sections.
    pub sections: Vec<ResolvedSection>,
    /// The design's look and voice.
    pub presentation: ShipPresentationConfig,
}

/// Cargo mass one hull section gives a ship's hold, in grams.
pub const HULL_SECTION_CARGO_G: u32 = 100_000;

impl ResolvedShipDesign {
    /// The mass the ship's hold takes, in grams:
    /// [`HULL_SECTION_CARGO_G`] per hull section.
    ///
    /// # Panics
    ///
    /// When the hull count times [`HULL_SECTION_CARGO_G`] overflows a `u32`.
    pub fn cargo_capacity_g(&self) -> u32 {
        self.cargo_capacity_g_with(HULL_SECTION_CARGO_G)
    }

    /// The mass a hull's hold or station storage takes, in grams:
    /// `hull_section_cargo_g` per hull section.
    ///
    /// # Panics
    ///
    /// When the hull count times `hull_section_cargo_g` overflows a `u32`.
    pub fn cargo_capacity_g_with(&self, hull_section_cargo_g: u32) -> u32 {
        let hulls = self
            .sections
            .iter()
            .filter(|section| matches!(section.config.kind, SectionKind::Hull(_)))
            .count();
        u32::try_from(hulls)
            .ok()
            .and_then(|hulls| hulls.checked_mul(hull_section_cargo_g))
            .unwrap_or_else(|| panic!("{hulls} hull sections overflow a u32 cargo capacity"))
    }
}

/// What went wrong while resolving a design. Reported by the content lint and
/// logged by the spawn, which carries on with whatever DID resolve.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShipDesignError {
    /// The source names a design no mod authored.
    UnknownDesign(ShipDesignId),
    /// A section references a prototype no mod authored. That section is
    /// skipped; the rest of the ship still flies.
    UnknownSectionPrototype {
        /// The design-local section id.
        section: SectionId,
        /// The catalog id it asked for.
        prototype: String,
    },
    /// A spawn patch names a section this design does not carry - the typo
    /// case, which would otherwise silently change nothing.
    UnknownPatchTarget(SectionId),
    /// A patch is not applicable to the section it resolved to.
    Patch {
        /// The design-local section id.
        section: SectionId,
        /// Why the patch was refused.
        error: SectionPatchError,
    },
    /// A section id contains `/`, which is reserved for ids minted at sever
    /// time (D-T7 second amendment).
    ReservedSectionId(SectionId),
    /// A section id is used twice in this design.
    DuplicateSectionId(SectionId),
}

impl std::fmt::Display for ShipDesignError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ShipDesignError::UnknownDesign(id) => {
                write!(f, "unknown ship design '{id}'")
            }
            ShipDesignError::UnknownSectionPrototype { section, prototype } => write!(
                f,
                "section '{section}' references unknown section prototype '{prototype}'"
            ),
            ShipDesignError::UnknownPatchTarget(section) => {
                write!(f, "no section '{section}' to patch in this design")
            }
            ShipDesignError::Patch { section, error } => {
                write!(f, "section '{section}': {error}")
            }
            ShipDesignError::ReservedSectionId(id) => {
                write!(f, "section '{id}': '/' is reserved for minted ids")
            }
            ShipDesignError::DuplicateSectionId(id) => {
                write!(f, "section '{id}' is used twice in this design")
            }
        }
    }
}

/// Every section id error in this design: a `/` in an id (reserved for ids
/// minted at sever time), and an id used more than once.
///
/// Pure, so the lint, the bundle gate and the spawn-time guard all read the
/// same answer.
pub fn section_id_errors(design: &ShipDesign) -> Vec<ShipDesignError> {
    let mut errors = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for section in &design.sections {
        if section.id.contains('/') {
            errors.push(ShipDesignError::ReservedSectionId(section.id.clone()));
        }
        if !seen.insert(&section.id) {
            errors.push(ShipDesignError::DuplicateSectionId(section.id.clone()));
        }
    }
    errors
}

/// Resolve a design source into finished sections: look the design up, resolve
/// each section's own source, apply that reference's patch, then apply this
/// spawn's patch for the section.
///
/// The ONE resolver. The spawn, the content lint, the preload walk, the
/// balance audit and the editor's preview all call it, so a new layer or a new
/// lookup rule lands on all of them at once.
///
/// Returns what resolved AND what did not: a bad section is skipped rather
/// than fatal, because a hull missing one engine is still a ship worth
/// spawning and a scenario should not die at load over a mod overlay that
/// dropped a part. The lint turns the same list into authoring errors.
///
/// A design with a reserved (`/`) or duplicate section id resolves to nothing
/// at all - [`section_id_errors`] runs first, and any hit returns the empty
/// design with those errors, so no caller ever gets a partial ship built on
/// an id the sever mint could collide with.
pub fn resolve_ship_design(
    source: &ShipDesignSource,
    designs: &GameShipDesigns,
    sections: &nova_ship::prelude::GameSections,
) -> (ResolvedShipDesign, Vec<ShipDesignError>) {
    let mut errors = Vec::new();
    let empty = BTreeMap::new();
    let (design, style, patches) = match source {
        ShipDesignSource::Inline(design) => (Some(design), None, &empty),
        ShipDesignSource::Prototype {
            id,
            style,
            section_patches,
        } => match designs.get_design(id) {
            Some(prototype) => (Some(&prototype.design), style.as_ref(), section_patches),
            None => {
                errors.push(ShipDesignError::UnknownDesign(id.clone()));
                (None, style.as_ref(), section_patches)
            }
        },
    };
    let Some(design) = design else {
        return (ResolvedShipDesign::default(), errors);
    };

    let id_errors = section_id_errors(design);
    if !id_errors.is_empty() {
        errors.extend(id_errors);
        return (ResolvedShipDesign::default(), errors);
    }

    let mut resolved = ResolvedShipDesign {
        sections: Vec::with_capacity(design.sections.len()),
        presentation: design.presentation.clone(),
    };
    if let Some(style) = style {
        resolved.presentation.style = Some(style.clone());
    }

    for section in &design.sections {
        let Some(mut config) = section.source.resolve(Some(sections)).cloned() else {
            errors.push(ShipDesignError::UnknownSectionPrototype {
                section: section.id.clone(),
                prototype: section.source.prototype_id().to_string(),
            });
            continue;
        };
        // The reference's own patch first, then the spawn's: the outer layer
        // runs last and wins field by field.
        if let Err(error) = section.source.patch().apply(&mut config) {
            errors.push(ShipDesignError::Patch {
                section: section.id.clone(),
                error,
            });
        }
        let mut position = section.position;
        let mut rotation = section.rotation;
        if let Some(patch) = patches.get(&section.id) {
            if let Some(patched) = patch.position {
                position = patched;
            }
            if let Some(patched) = patch.rotation {
                rotation = patched;
            }
            if let Err(error) = patch.config.apply(&mut config) {
                errors.push(ShipDesignError::Patch {
                    section: section.id.clone(),
                    error,
                });
            }
        }
        resolved.sections.push(ResolvedSection {
            id: section.id.clone(),
            position,
            rotation,
            config,
        });
    }

    // A patch aimed at a section that is not there changes nothing, silently,
    // which is exactly the typo this reports.
    for id in patches.keys() {
        if !design.sections.iter().any(|section| &section.id == id) {
            errors.push(ShipDesignError::UnknownPatchTarget(id.clone()));
        }
    }

    (resolved, errors)
}

#[cfg(test)]
mod tests;
