//! Faction palettes set the finishes a civilization puts on its hulls.
//!
//! A style ([`ShipStyleConfig`]) holds the plating colour and the greeble kit of
//! one role. A palette is content beside it: one plate finish per role and one
//! for stations. A generated ship names its style and civilization's palette.
//! The palette supplies the finish. The style supplies all greebles.
//!
//! No palette is a defined look, not a fallback: the style's own palette and
//! greebles. Start hulls, scenario ships and the editor wear that.
//!
//! The palette is picked by the world generator, not here, and is written into
//! the ship design, so a saved ship keeps it with no field of its own.

use std::fmt;

use bevy::{color::Hsla, prelude::*};
use nova_gameplay::prelude::ShipRoleType;

use crate::sections::{
    shell_shape::ShellSurface,
    skin_style::{ShipStyle, ShipStyleConfig, StylePalette, SurfaceFinish},
};

/// The palette content type, its parts, the resolved look of one ship and the
/// palette lint.
pub mod prelude {
    pub use super::{
        FactionPaletteConfig, FactionPaletteDesignId, FactionPaletteFault, PaletteRoleStylesConfig,
        PaletteRoleType, PaletteRolesConfig, ShipPaletteConfig, SkinLook, DECOR_KEY_COLOR,
        MAGENTA_BAND_DEGREES, MIN_FACTION_PALETTES,
    };
}

/// The fewest palettes a merged catalog may hold.
///
/// The world picks a civilization's palette as `order[(x + 2y + 4z) mod N]` on
/// its lattice node. For a neighbour step in `{-1, 0, 1}^3` the index moves by
/// `-7..=7` and never by 0, so with at least eight palettes no two of the 26
/// neighbours of a node share one.
pub const MIN_FACTION_PALETTES: usize = 8;

/// How close, in degrees of hue, a palette colour may come to the greeble key
/// magenta ([`DECOR_KEY_COLOR`]) before lint refuses it: a missed tint must stay
/// visible against every hull.
pub const MAGENTA_BAND_DEGREES: f32 = 20.0;

/// The HSL saturation (sRGB) under which a colour reads as grey, and has no
/// hue to refuse.
const HUE_SATURATION_FLOOR: f32 = 0.15;

/// The key colour a greeble recipe paints a slot with when the slot must follow
/// the hull. At spawn a tinted piece swaps every material of exactly this base
/// colour for the hull's top finish; a piece that misses its tint shows it.
pub const DECOR_KEY_COLOR: Color = Color::LinearRgba(LinearRgba::new(1.0, 0.0, 1.0, 1.0));

/// The id a palette is named by in the catalog and in a ship design.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
pub struct FactionPaletteDesignId(String);

impl FactionPaletteDesignId {
    /// The id as authored.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for FactionPaletteDesignId {
    fn from(id: &str) -> Self {
        Self(id.to_string())
    }
}

impl fmt::Display for FactionPaletteDesignId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// Which finish of a palette a hull wears: one per generated ship role, and one
/// for stations.
///
/// Named on the design and not derived from the style, because a station wears
/// the station finish whatever kit its archetype dresses it in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum PaletteRoleType {
    /// Unarmed traffic: the lightest tone.
    Civilian,
    /// Miners and haulers.
    Industrial,
    /// Rough fighting ships: dark.
    Scavenger,
    /// Equipped fighting ships: the darkest tone.
    Armored,
    /// Stations, of every archetype.
    Station,
}

impl PaletteRoleType {
    /// Every finish, in the order [`PaletteRolesConfig`] lists them.
    pub const ALL: [Self; 5] = [
        Self::Civilian,
        Self::Industrial,
        Self::Scavenger,
        Self::Armored,
        Self::Station,
    ];
}

impl From<ShipRoleType> for PaletteRoleType {
    fn from(role: ShipRoleType) -> Self {
        match role {
            ShipRoleType::Civilian => Self::Civilian,
            ShipRoleType::Industrial => Self::Industrial,
            ShipRoleType::Scavenger => Self::Scavenger,
            ShipRoleType::Armored => Self::Armored,
        }
    }
}

/// A palette's plate finish for every role and for stations. Every field is
/// required: a palette has no derived or default finish.
#[derive(Clone, Debug, Default, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct PaletteRolesConfig {
    /// Civilian hulls.
    pub civilian: StylePalette,
    /// Industrial hulls.
    pub industrial: StylePalette,
    /// Scavenger hulls.
    pub scavenger: StylePalette,
    /// Armored hulls.
    pub armored: StylePalette,
    /// Stations.
    pub station: StylePalette,
}

impl PaletteRolesConfig {
    /// The finish `role` wears.
    pub fn get(&self, role: PaletteRoleType) -> &StylePalette {
        match role {
            PaletteRoleType::Civilian => &self.civilian,
            PaletteRoleType::Industrial => &self.industrial,
            PaletteRoleType::Scavenger => &self.scavenger,
            PaletteRoleType::Armored => &self.armored,
            PaletteRoleType::Station => &self.station,
        }
    }
}

/// The cladding style id a palette's generated ships of each role wear, and
/// the one its generated stations wear. Every field is required in RON.
#[derive(Clone, Debug, Default, PartialEq, Eq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct PaletteRoleStylesConfig {
    /// Civilian hulls.
    pub civilian: String,
    /// Industrial hulls.
    pub industrial: String,
    /// Scavenger hulls.
    pub scavenger: String,
    /// Armored hulls.
    pub armored: String,
    /// Generated stations. `None` keeps each station archetype's own style;
    /// a `.nova` `faction_profile` always names one.
    pub station: Option<String>,
}

impl PaletteRoleStylesConfig {
    /// The style id ships of `role` wear.
    pub fn get(&self, role: ShipRoleType) -> &str {
        match role {
            ShipRoleType::Civilian => &self.civilian,
            ShipRoleType::Industrial => &self.industrial,
            ShipRoleType::Scavenger => &self.scavenger,
            ShipRoleType::Armored => &self.armored,
        }
    }
}

/// One civilization look: a plate finish per role and for stations, and the
/// style each ship role wears. Content, merged by id like a style.
#[derive(Clone, Debug, Default, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct FactionPaletteConfig {
    /// The id a design names this palette by.
    pub id: FactionPaletteDesignId,
    /// The name a picker would show.
    pub name: String,
    /// The plate finish of each role.
    pub roles: PaletteRolesConfig,
    /// The style each generated ship role wears.
    pub styles: PaletteRoleStylesConfig,
}

/// Why a palette is refused.
#[derive(Clone, Debug, PartialEq)]
pub enum FactionPaletteFault {
    /// A finish colour sits in the greeble key magenta band.
    KeyHue {
        /// The role whose finish it is.
        role: PaletteRoleType,
        /// `top` or `wall`.
        surface: &'static str,
        /// Its hue, in degrees.
        hue: f32,
    },
}

impl fmt::Display for FactionPaletteFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::KeyHue { role, surface, hue } => write!(
                f,
                "the {role:?} {surface} finish has hue {hue:.0} deg, within \
                 {MAGENTA_BAND_DEGREES} deg of the greeble key magenta"
            ),
        }
    }
}

impl std::error::Error for FactionPaletteFault {}

/// The hue distance, in degrees, between `a` and `b` round the colour wheel.
fn hue_distance(a: f32, b: f32) -> f32 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

/// The hue of `color` in degrees, or `None` when it is too grey to have one.
fn hue_of(color: Color) -> Option<f32> {
    let hsla = Hsla::from(color);
    (hsla.saturation >= HUE_SATURATION_FLOOR && hsla.lightness > 0.0 && hsla.lightness < 1.0)
        .then_some(hsla.hue)
}

impl FactionPaletteConfig {
    /// Finds finishes too close to the key magenta tint.
    pub fn faults(&self) -> Vec<FactionPaletteFault> {
        let mut faults = Vec::new();
        let key = Hsla::from(DECOR_KEY_COLOR).hue;
        for role in PaletteRoleType::ALL {
            let finish = self.roles.get(role);
            for (surface, colour) in [("top", finish.top.color), ("wall", finish.wall.color)] {
                let Some(hue) = hue_of(colour) else {
                    continue;
                };
                if hue_distance(hue, key) < MAGENTA_BAND_DEGREES {
                    faults.push(FactionPaletteFault::KeyHue { role, surface, hue });
                }
            }
        }
        faults
    }
}

/// The palette a hull wears, as its design and its [`ShipStyle`] name it: the
/// palette id and which of its finishes.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct ShipPaletteConfig {
    /// The palette.
    pub id: FactionPaletteDesignId,
    /// Which of its finishes the hull wears.
    pub role: PaletteRoleType,
}

/// What one ship's skin wears: its style, and the palette over it when the
/// ship names one. Resolved from a [`ShipStyle`] by [`ShipStyle::resolve`].
#[derive(Clone, Copy, Debug)]
pub struct SkinLook<'a> {
    /// The style.
    pub style: &'a ShipStyleConfig,
    /// The palette and the finish of it the hull wears, or `None` for the
    /// style's own palette and greebles.
    pub palette: Option<(&'a FactionPaletteConfig, PaletteRoleType)>,
}

impl<'a> SkinLook<'a> {
    /// The plate finish of `surface`: the palette's finish for the role when
    /// there is a palette, the style's own otherwise; `None` for the cell
    /// floor, which keeps the engine's finish.
    pub fn finish(&self, surface: ShellSurface) -> Option<&'a SurfaceFinish> {
        match self.palette {
            Some((palette, role)) => {
                let finish = palette.roles.get(role);
                match surface {
                    ShellSurface::Top => Some(&finish.top),
                    ShellSurface::Wall => Some(&finish.wall),
                    ShellSurface::Floor => None,
                }
            }
            None => self.style.finish(surface),
        }
    }

    /// The key the plate materials of this look are cached by.
    pub fn key(&self) -> ShipStyle {
        ShipStyle {
            style: Some(self.style.id.clone()),
            palette: self.palette.map(|(palette, role)| ShipPaletteConfig {
                id: palette.id.clone(),
                role,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sections::skin_style::block_style;

    fn finish(color: Color) -> StylePalette {
        StylePalette {
            top: SurfaceFinish {
                color,
                roughness: 0.5,
                metallic: 0.0,
            },
            wall: SurfaceFinish {
                color: Color::BLACK,
                roughness: 0.5,
                metallic: 0.0,
            },
        }
    }

    fn palette(color: Color) -> FactionPaletteConfig {
        FactionPaletteConfig {
            id: "test".into(),
            name: "Test".to_string(),
            roles: PaletteRolesConfig {
                civilian: finish(color),
                industrial: finish(color),
                scavenger: finish(color),
                armored: finish(color),
                station: finish(color),
            },
            styles: PaletteRoleStylesConfig::default(),
        }
    }

    /// A palette near the greeble key magenta is refused, so a piece that
    /// missed its tint always shows.
    #[test]
    fn a_palette_in_the_key_magenta_band_is_refused() {
        let faults = palette(Color::hsl(300.0, 0.6, 0.4)).faults();
        assert!(
            faults
                .iter()
                .any(|fault| matches!(fault, FactionPaletteFault::KeyHue { .. })),
            "{faults:?}"
        );
    }

    #[test]
    fn a_palette_supplies_the_finish_for_the_selected_role() {
        let mut palette = palette(Color::hsl(180.0, 0.4, 0.4));
        palette.roles.armored = finish(Color::hsl(120.0, 0.4, 0.2));
        let style = block_style(Vec3::splat(0.2));
        let look = SkinLook {
            style: &style,
            palette: Some((&palette, PaletteRoleType::Armored)),
        };
        assert_eq!(
            look.finish(ShellSurface::Top).map(|finish| finish.color),
            Some(palette.roles.armored.top.color)
        );
    }
}
