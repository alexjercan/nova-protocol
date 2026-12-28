//! Asteroid surface look presets. The required `kind` selects shading, not
//! ore, durability, natural selection, or impact audio. Mods define new
//! gameplay designs and select a known preset for each design.

use bevy::prelude::*;

/// The kind tag, the shading a kind resolves to, and the ids the base game
/// ships.
pub mod prelude {
    pub use super::{
        asteroid_kind_look, is_asteroid_kind, mix_pick, mix_pick_at, AsteroidKind, AsteroidKindId,
        AsteroidKindLook, ASTEROID_KINDS, ASTEROID_KIND_SUMMARIES, KIND_CARBON, KIND_ICE,
        KIND_METAL, KIND_ROCK,
    };
}

/// The ordinary stone shading preset.
pub const KIND_ROCK: &str = "rock";

/// Nickel-iron: dark, cold-toned, metallic, with a bright seam network.
pub const KIND_METAL: &str = "metal";

/// Water ice: pale, blue-shifted, glossy in patches, crackled through.
pub const KIND_ICE: &str = "ice";

/// Carbonaceous: nearly black, matte, almost featureless.
pub const KIND_CARBON: &str = "carbon";

/// An asteroid surface look id, resolved by [`asteroid_kind_look`]. An
/// unknown preset fails lint and spawn; it does not fall back to another look.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
pub struct AsteroidKindId(String);

impl AsteroidKindId {
    /// The id as authored.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for AsteroidKindId {
    fn from(id: &str) -> Self {
        Self(id.to_string())
    }
}

impl std::fmt::Display for AsteroidKindId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// The resolved kind id this rock was built with, carried on the asteroid root.
///
/// A separate component from
/// [`ImpactSurface`](nova_gameplay::prelude::ImpactSurface), which sits beside
/// it on the same root: that one is closed and says what a round bites into,
/// this one says how the rock is shaded. Mining rewards use the design id.
#[derive(Component, Clone, Debug, Deref, DerefMut, Reflect)]
pub struct AsteroidKind(pub AsteroidKindId);

/// The entry a `draw` in `0.0..1.0` picks out of a WEIGHTED mix.
///
/// A mix is `[(entry, weight)]` and the weights are relative counts, not
/// percentages: `[("rock", 24), ("carbon", 5), ("metal", 1)]` is "mostly rock,
/// some carbon, rare metal" and stays that when a fourth entry is added. That
/// is the whole reason weights beat a plain repeated list - an author says the
/// proportion once instead of writing `rock` twenty-four times - and it is the
/// only complexity a mix carries. There is no normalisation step and no
/// percentage that has to add to a hundred.
///
/// `None` when the mix is empty or every weight is zero, which is the caller's
/// signal to keep whatever the template already authored.
pub fn mix_pick<T>(mix: &[(T, u32)], draw: f32) -> Option<&T> {
    let total: u32 = mix.iter().map(|(_, weight)| *weight).sum();
    if total == 0 {
        return None;
    }
    // Clamped rather than trusted: a draw of exactly 1.0 would land one past
    // the last bucket, and a caller hashing its own numbers is easy to get
    // slightly wrong.
    let mut ticket = (draw.clamp(0.0, 1.0) * total as f32) as u32;
    ticket = ticket.min(total - 1);
    let mut run = 0;
    for (id, weight) in mix {
        run += *weight;
        if ticket < run {
            return Some(id);
        }
    }
    // Unreachable: `run` finishes at `total` and `ticket` is below it.
    None
}

/// The entry the body at `index` in an AUTHORED list gets from `mix`.
///
/// For fixed content - a hand-placed belt - where there is no scatter RNG to
/// draw from. The index is hashed rather than cycled: walking the buckets in
/// order would give a strictly repeating pattern, and an authored list is often
/// written in rough spatial order, so the pattern would land as stripes across
/// the map. The same index always gives the same kind, so the belt is the same
/// belt on every load and in every chapter that spawns it.
///
/// # Not the shared hash, on purpose
///
/// A Weyl-seeded xorshift-multiply on its own multiplier, NOT FNV-1a
/// ([`Fnv32`](nova_gameplay::hash::Fnv32) and its
/// [`SeedStream`](nova_gameplay::hash::SeedStream)) however much the offset
/// basis it starts from looks like it. Both spread an index well enough for a
/// belt, so the only thing a move onto the shared hash would buy is one fewer
/// mixer - and it would cost a re-deal of every kind every authored belt draws.
/// The divergence stays, and stays named, so a later reader does not flatten it
/// by eye.
pub fn mix_pick_at<T>(mix: &[(T, u32)], index: usize) -> Option<&T> {
    let mut hash = 0x811c_9dc5u32 ^ (index as u32).wrapping_mul(0x9e37_79b1);
    for _ in 0..3 {
        hash ^= hash >> 15;
        hash = hash.wrapping_mul(0x2545_f491);
    }
    mix_pick(mix, (hash >> 8) as f32 / 16_777_216.0)
}

/// The palette and noise controls for a kind's texture-sampled surface.
///
/// Colours are LINEAR (the shader's own space), authored here through
/// [`Srgba`] so the numbers in this file read the way a colour picker shows
/// them. Every scalar is a plain ratio in 0..1 unless its own doc says
/// otherwise; none of them is a length, so none of them is in meters.
///
/// Rust-side for now. The RON surface this round is the kind ID
/// ([`AsteroidConfig::kind`](super::asteroid::AsteroidConfig::kind)) plus the
/// silhouette seed - a kind is picked, not authored. Making the LOOK authorable
/// is one content kind away: give this struct `serde` and an `id`, register it
/// the way a section is registered, and resolve through the merged registry
/// instead of [`asteroid_kind_look`]. That is the whole remaining step, and
/// nothing else has to move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AsteroidKindLook {
    /// The dark end of the palette: what the low ground of the macro noise is
    /// coloured.
    pub shade: LinearRgba,
    /// The light end of the palette: what the high ground is coloured.
    pub tint: LinearRgba,
    /// The colour of the cell walls the Worley layer draws - metal seams, ice
    /// crackle.
    pub vein: LinearRgba,
    /// Macro-noise cycles per unit of the body's own local space. A rock's
    /// surface sits 3.5 to 6 units out, so 0.5 is a handful of masses across
    /// one body and 1.5 is a mottle.
    pub macro_scale: f32,
    /// How far the macro noise's own domain is warped before it is read, in the
    /// same local units. Warping is what turns fBm's soapy blobs into
    /// stretched, tangled strata.
    pub warp: f32,
    /// How hard the macro noise is pushed away from its midpoint before it
    /// picks a palette colour. 1 is the raw noise; above 1 widens the range the
    /// palette covers and gives the surface visible regions.
    pub contrast: f32,
    /// How much of the kind palette replaces the texture's own colour. 0 is the
    /// texture untouched, 1 is the palette wearing the
    /// texture only as grain.
    pub kind_mix: f32,
    /// How strongly the texture's brightness modulates the palette. The texture
    /// stops being the colour and becomes the crevices.
    pub grain: f32,
    /// The texture's own mean linear luminance, which [`Self::grain`] is
    /// measured against so a bright texture does not simply wash the palette
    /// out. See [`ROCK_TEXTURE_LINEAR_MID`].
    pub grain_mid: f32,
    /// How much of the second, incommensurate texture scale is blended in to
    /// break the tile repeat. 0 samples one scale (and repeats); 1 is a full
    /// noise-masked blend of two.
    pub break_up: f32,
    /// Worley cell cycles per unit of local space: how fine the seam or crackle
    /// network is.
    pub vein_scale: f32,
    /// How strongly the cell walls are painted in [`Self::vein`]. 0 turns the
    /// whole Worley layer off, and the shader then does not evaluate it.
    pub vein_strength: f32,
    /// Perceptual roughness where the surface is smoothest.
    pub roughness_low: f32,
    /// Perceptual roughness where the surface is roughest. The shader runs
    /// between the two off the same noise the palette uses, so colour and
    /// specular agree about where the rock is worn.
    pub roughness_high: f32,
    /// Metallic response. Nonzero only for [`KIND_METAL`]: a metallic
    /// dielectric is what makes rock read as plastic.
    pub metallic: f32,
}

/// The mean linear luminance of `assets/base/textures/asteroid.png`, measured
/// over all 736x736 texels: 0.095, with 5th and 95th percentiles at 0.038 and
/// 0.171.
///
/// That narrow dark band is half of why a rock reads flat, and it is why
/// [`AsteroidKindLook::grain`] is a RATIO against this mid rather than an
/// offset from 0.5 - the texture's brightness becomes relief on the palette
/// instead of dragging the palette down to its own level.
pub const ROCK_TEXTURE_LINEAR_MID: f32 = 0.095;

/// Every kind id the base game ships, in the order a pick list should offer
/// them: the ordinary one first, the control last.
///
/// This is what the scenario lint checks an authored `kind` against and
/// what the editor's kind picker cycles through. A mod adding a kind adds it
/// here today; when the kind table becomes loaded data, this becomes the base
/// bundle's rows and the lint reads the catalog instead.
pub const ASTEROID_KINDS: [&str; 4] = [KIND_ROCK, KIND_METAL, KIND_ICE, KIND_CARBON];

/// The same ids with one line each on what they are, for a picker that has to
/// teach the vocabulary as it offers it.
///
/// A creator meeting an empty box cannot guess `carbon`. Kept beside
/// [`ASTEROID_KINDS`] and pinned to it by a test, so a kind cannot be added to
/// one and not the other.
pub const ASTEROID_KIND_SUMMARIES: [(&str, &str); 4] = [
    (KIND_ROCK, "Ordinary stone: warm tan banded with cool slate"),
    (KIND_METAL, "Nickel-iron: cold, metallic, bright seams"),
    (KIND_ICE, "Water ice: pale blue, glossy, crackled through"),
    (KIND_CARBON, "Carbonaceous: near-black and matte"),
];

/// Whether `kind` names a kind that exists. The lint's question.
pub fn is_asteroid_kind(kind: &AsteroidKindId) -> bool {
    ASTEROID_KINDS.contains(&kind.as_str())
}

/// Texture-sampled shading for a kind, or `None` when the ID is unknown.
///
/// `None` is a REFUSAL, not a default: there is deliberately no house look for
/// an unrecognised id, because a rock that quietly became stone is how a typo
/// ships. Callers say which body and which id and then stop.
pub fn asteroid_kind_look(kind: &AsteroidKindId) -> Option<AsteroidKindLook> {
    match kind.as_str() {
        KIND_ROCK => Some(rock()),
        KIND_METAL => Some(metal()),
        KIND_ICE => Some(ice()),
        KIND_CARBON => Some(carbon()),
        _ => None,
    }
}

/// Linear colour from the sRGB numbers a picker shows.
fn srgb(red: f32, green: f32, blue: f32) -> LinearRgba {
    Srgba::rgb(red, green, blue).into()
}

/// Ordinary stone. Deliberately the least changed of the kinds: it is what
/// almost every authored rock already is, so it has to read as the shipped rock
/// stopping being repetitive rather than as a new material.
fn rock() -> AsteroidKindLook {
    AsteroidKindLook {
        shade: srgb(0.28, 0.30, 0.34),
        tint: srgb(0.52, 0.45, 0.34),
        vein: srgb(0.60, 0.56, 0.50),
        macro_scale: 0.9,
        warp: 0.5,
        contrast: 2.2,
        kind_mix: 0.8,
        grain: 1.0,
        grain_mid: ROCK_TEXTURE_LINEAR_MID,
        break_up: 1.0,
        vein_scale: 1.1,
        vein_strength: 0.06,
        roughness_low: 0.70,
        roughness_high: 0.96,
        metallic: 0.0,
    }
}

/// Nickel-iron. The metallic response and the bright Worley seams do the work;
/// the palette is barely coloured at all, because metal takes its colour from
/// what it reflects.
fn metal() -> AsteroidKindLook {
    AsteroidKindLook {
        shade: srgb(0.21, 0.24, 0.30),
        tint: srgb(0.50, 0.48, 0.44),
        vein: srgb(0.76, 0.72, 0.64),
        macro_scale: 1.0,
        warp: 0.45,
        contrast: 2.0,
        kind_mix: 0.85,
        grain: 0.9,
        grain_mid: ROCK_TEXTURE_LINEAR_MID,
        break_up: 1.0,
        vein_scale: 1.0,
        // Low, and it took a capture to learn how low. At 0.45 the cell walls
        // drew a honeycomb over the whole body - a new repeating pattern in
        // place of the old one. Metal reads as metal from its METALLIC
        // response; the seams only have to be findable.
        vein_strength: 0.16,
        roughness_low: 0.28,
        roughness_high: 0.70,
        metallic: 0.85,
    }
}

/// Water ice. The only kind with a glossy end to its roughness range, which is
/// what makes a rotating ice body flash at the light rig instead of sitting
/// there.
fn ice() -> AsteroidKindLook {
    AsteroidKindLook {
        shade: srgb(0.42, 0.56, 0.72),
        tint: srgb(0.84, 0.88, 0.91),
        vein: srgb(0.93, 0.97, 1.0),
        macro_scale: 0.6,
        warp: 0.70,
        contrast: 1.8,
        kind_mix: 0.95,
        grain: 0.6,
        grain_mid: ROCK_TEXTURE_LINEAR_MID,
        break_up: 1.0,
        vein_scale: 1.8,
        vein_strength: 0.24,
        roughness_low: 0.08,
        roughness_high: 0.55,
        metallic: 0.0,
    }
}

/// Carbonaceous. Nearly black and nearly featureless by design: the point of it
/// is the silhouette a C-type cuts against a lit field, so the grain is turned
/// UP and the palette is turned down.
fn carbon() -> AsteroidKindLook {
    AsteroidKindLook {
        shade: srgb(0.055, 0.062, 0.075),
        tint: srgb(0.14, 0.13, 0.115),
        vein: srgb(0.19, 0.18, 0.16),
        macro_scale: 0.85,
        warp: 0.55,
        contrast: 2.0,
        kind_mix: 0.95,
        grain: 0.7,
        grain_mid: ROCK_TEXTURE_LINEAR_MID,
        break_up: 1.0,
        vein_scale: 0.9,
        vein_strength: 0.06,
        roughness_low: 0.88,
        roughness_high: 1.0,
        metallic: 0.0,
    }
}
