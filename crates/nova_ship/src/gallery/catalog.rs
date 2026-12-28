//! What the gallery shows: the browsable slice of [`GameSections`] (category
//! plus text filter) and the readouts the focus view prints for one prototype.
//!
//! Change this module when a section kind appears, or when a stat belongs on
//! the focus card.

use bevy::prelude::*;
use nova_ui::prelude::*;

use super::GalleryListing;
use crate::prelude::*;

/// The category filter across the top of the gallery. One entry per section
/// kind plus [`GalleryCategory::All`]; the kinds are named for what the part
/// DOES, which is how a builder looks for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum GalleryCategory {
    /// Every browsable prototype.
    #[default]
    All,
    /// Hull sections.
    Structure,
    /// Thruster sections.
    Propulsion,
    /// Controller sections.
    Control,
    /// Turret and railgun sections: anything that aims a gun of its own.
    Weapons,
    /// Torpedo bays.
    Ordnance,
    /// Docking ports.
    Docking,
    /// The parts a host's listing marks as its own. Not in [`Self::ROW`]: the
    /// filter row shows it only when the listing holds one.
    Mod,
}

impl GalleryCategory {
    /// Every category, in the order the filter row shows them.
    pub const ROW: [Self; 7] = [
        Self::All,
        Self::Structure,
        Self::Propulsion,
        Self::Control,
        Self::Weapons,
        Self::Ordnance,
        Self::Docking,
    ];

    /// The button label.
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Structure => "Structure",
            Self::Propulsion => "Propulsion",
            Self::Control => "Control",
            Self::Weapons => "Weapons",
            Self::Ordnance => "Ordnance",
            Self::Docking => "Docking",
            Self::Mod => "Mod",
        }
    }

    /// The category a prototype of this kind lives under.
    pub fn of(kind: &SectionKind) -> Self {
        match kind {
            SectionKind::Hull(_) | SectionKind::CargoIntake(_) | SectionKind::Mining(_) => {
                Self::Structure
            }
            SectionKind::Thruster(_) => Self::Propulsion,
            SectionKind::Controller(_) => Self::Control,
            SectionKind::Turret(_) | SectionKind::Railgun(_) => Self::Weapons,
            SectionKind::Torpedo(_) => Self::Ordnance,
            SectionKind::Docking(_) => Self::Docking,
        }
    }

    /// Whether a prototype of this kind belongs in the category.
    pub fn accepts(self, kind: &SectionKind) -> bool {
        self == Self::All || self == Self::of(kind)
    }
}

/// The catalog indices the gallery lists, in catalog order.
///
/// `hide_in_editor` is honoured exactly as the drawer honours it, so a
/// prototype hidden from one picker is hidden from both. A host's `listing`
/// narrows the list to its parts; a host lists what it offers and marks what
/// it cannot craft.
/// The text filter is a case-insensitive substring of the display name or the
/// catalog id. A mod whose ids carry a ship family (The Ledger's
/// `cargoa_nose`) therefore narrows to one craft by typing the family; base's
/// block prototypes are generic and carry none.
/// `available_only` keeps only the listed parts the host can place now; it
/// drops nothing without a listing, which places everything.
pub fn browsable(
    sections: &GameSections,
    listing: Option<&GalleryListing>,
    category: GalleryCategory,
    filter: &str,
    available_only: bool,
) -> Vec<usize> {
    let needle = filter.trim().to_lowercase();
    sections
        .iter()
        .enumerate()
        .filter(|(_, section)| !section.base.hide_in_editor)
        .filter(|(_, section)| {
            listing.is_none_or(|listing| {
                listing
                    .entry(&section.base.id)
                    .is_some_and(|entry| entry.ready() || !available_only)
            })
        })
        .filter(|(_, section)| {
            if category == GalleryCategory::Mod {
                listing
                    .and_then(|listing| listing.entry(&section.base.id))
                    .is_some_and(|entry| entry.own)
            } else {
                category.accepts(&section.kind)
            }
        })
        .filter(|(_, section)| {
            needle.is_empty()
                || section.base.name.to_lowercase().contains(&needle)
                || section.base.id.to_lowercase().contains(&needle)
        })
        .map(|(index, _)| index)
        .collect()
}

/// The part's authored extent, used to fit its preview into a tile. The
/// collider is the only authored size a section carries; an unset one resolves
/// to the unit cube, exactly as it does in physics.
pub fn extent(section: &SectionConfig) -> Vec3 {
    section
        .base
        .collider
        .unwrap_or_default()
        .aabb_half_extents()
        * 2.0
}

/// The tile's category line: the name of the CHIP this part sits under, so a
/// turret reads "weapons" both in the row that filters to it and on its own
/// tile. Two words for one group made the row look like a different axis from
/// the tiles.
pub fn kind_label(kind: &SectionKind) -> &'static str {
    GalleryCategory::of(kind).label()
}

/// The focus card's stat lines: the shared block every part has, then what its
/// kind actually does. Kept as label/value pairs so the card stays a plain
/// two-column list.
///
/// Keys are Title Case, as the inspector's field labels are. `Integrity` is
/// the authored `health`, named as the game's Hull and Catalogue views name it.
pub fn stats(section: &SectionConfig) -> Vec<(String, String)> {
    let size = extent(section);
    let mut lines = vec![
        ("Kind".to_string(), kind_label(&section.kind).to_string()),
        (
            "Size".to_string(),
            format!("{:.2} x {:.2} x {:.2}", size.x, size.y, size.z),
        ),
        (
            "Integrity".to_string(),
            format!("{:.0}", section.base.health),
        ),
        (
            "Sockets".to_string(),
            format!("{}", section.base.link_points.len()),
        ),
    ];
    lines.extend(behaviour(&section.kind));
    lines
}

/// The kind-specific half of the focus card.
fn behaviour(kind: &SectionKind) -> Vec<(String, String)> {
    match kind {
        SectionKind::Hull(_) => vec![("Role".to_string(), "passive structure".to_string())],
        SectionKind::CargoIntake(intake) => vec![
            (
                "Pull".to_string(),
                format!(
                    "{:.0} m at {:.0} m/s",
                    intake.pull_range.0, intake.pull_speed.0
                ),
            ),
            (
                "Capture".to_string(),
                format!("{:.0} m gap", intake.capture_gap.0),
            ),
        ],
        SectionKind::Mining(mining) => vec![
            ("Reach".to_string(), format!("{:.0} m", mining.reach.0)),
            (
                "Pulse".to_string(),
                format!("{:.1} s", mining.pulse_interval_seconds),
            ),
            (
                "Carve".to_string(),
                format!("{:.1} cells", mining.carve_radius_cells),
            ),
        ],
        SectionKind::Docking(docking) => vec![
            (
                "Capture".to_string(),
                format!("{:.0} m gap", docking.capture_distance.0),
            ),
            (
                "Cone".to_string(),
                format!("{:.0} deg", docking.capture_angle),
            ),
            (
                "Closing".to_string(),
                format!("{:.1} m/s", docking.maximum_relative_speed.0),
            ),
        ],
        SectionKind::Thruster(thruster) => {
            vec![("Thrust".to_string(), format!("{:.2}", thruster.magnitude))]
        }
        SectionKind::Controller(controller) => vec![
            // Torque, not turn rate: what this computer twists with is the
            // section's own number, and what a HULL does with it depends on
            // the hull. The rail's attitude readout answers that one, for the
            // ship actually being built.
            (
                "Torque".to_string(),
                format!("{:.0}", controller.max_torque),
            ),
            (
                "Steering Lag".to_string(),
                format!("{:.2} s", controller.steering_lag),
            ),
        ],
        SectionKind::Turret(turret) => vec![
            (
                "Damage".to_string(),
                format!("{:.1} {:?}", turret.bullet_damage, turret.bullet_kind),
            ),
            ("Muzzle".to_string(), units::speed(turret.muzzle_speed)),
            (
                "Ammo".to_string(),
                turret
                    .ammunition
                    .rounds()
                    .map_or_else(|| "unlimited".to_string(), |ammo| format!("{ammo}")),
            ),
            (
                "Reload".to_string(),
                turret.reload.batch().map_or_else(
                    || "none".to_string(),
                    |reload| format!("+{} / {:.1} s idle", reload.amount, reload.delay),
                ),
            ),
        ],
        SectionKind::Torpedo(torpedo) => vec![
            (
                "Blast".to_string(),
                format!(
                    "{:.0} @ {}",
                    torpedo.blast_damage,
                    units::distance(torpedo.blast_radius)
                ),
            ),
            (
                "Motor".to_string(),
                format!(
                    "{:.0} m/s² for {:.1} s",
                    torpedo.torpedo_type.acceleration.get(),
                    torpedo.torpedo_type.burn_time,
                ),
            ),
            (
                "Ammo".to_string(),
                torpedo
                    .ammunition
                    .rounds()
                    .map_or_else(|| "unlimited".to_string(), |ammo| format!("{ammo}")),
            ),
            (
                "Reload".to_string(),
                torpedo.reload.batch().map_or_else(
                    || "none".to_string(),
                    |reload| format!("+{} / {:.1} s idle", reload.amount, reload.delay),
                ),
            ),
        ],
        SectionKind::Railgun(railgun) => vec![
            // Power, not a layer count: a lance is bounded by what it spends,
            // so this number is the whole answer to "how deep".
            (
                "Damage".to_string(),
                format!(
                    "{:.1} pierce @ {:.0} power",
                    railgun.slug_damage, railgun.slug_power
                ),
            ),
            (
                "Charge".to_string(),
                format!("{:.2} s", railgun.charge_seconds),
            ),
            ("Muzzle".to_string(), units::speed(railgun.slug_speed)),
            (
                "Recoil".to_string(),
                format!("{:.0} impulse", railgun.recoil_impulse),
            ),
            (
                "Reload".to_string(),
                railgun.reload.batch().map_or_else(
                    || "none".to_string(),
                    |reload| format!("+{} / {:.1} s idle", reload.amount, reload.delay),
                ),
            ),
        ],
    }
}
