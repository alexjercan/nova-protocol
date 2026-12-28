//! Asteroid shading and the shared rock height field.
//!
//! A stock kind on the stock image key is painted per face: the drawn body
//! ([`AsteroidBody`](super::asteroid_body::AsteroidBody)) and every severed
//! piece carry flat vertex colours, and the material only adds the kind's PBR
//! response. `plain` and custom image keys keep body-space triplanar
//! sampling, with no vertex colours.
//!
//! # The silhouette: a rock is not a sphere with growths on it
//!
//! [`PlanetHeight`](super::asteroid::PlanetHeight) is a planet generator: a
//! twenty-five-permutation-table graph of continents, mountains, badlands and
//! rivers, and its output is NON-NEGATIVE. Displacing a sphere by it can only
//! push material outward, so wherever the noise bottoms out the original unit
//! sphere shows through untouched. That is exactly what a rock built this way
//! looks like - a ball with lumps stuck on it - and no amount of tuning the
//! amplitude fixes it, because the problem is the missing sign.
//!
//! [`RockHeight`] is the replacement: a handful of octaves of plain fBm,
//! SIGNED, so the surface is eaten into as much as it is grown out of, plus a
//! per-rock anisotropic stretch so a rock has a long axis. It is also about
//! twenty times cheaper to sample, which is what makes seeding a carve field
//! affordable enough to do at spawn.

use bevy::{
    asset::AssetPath,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::{AsBindGroup, ShaderType},
    shader::ShaderRef,
};
use noise::{Fbm, MultiFractal, NoiseFn, Perlin};
use nova_gameplay::prelude::{AssetRef, SeedStream};

use super::{
    asteroid_body::prelude::RockStyle,
    asteroid_kind::prelude::{asteroid_kind_look, AsteroidKindId, AsteroidKindLook},
};

/// Asteroid surface material, height field, and stock texture key.
pub mod prelude {
    pub use super::{
        asteroid_painted, asteroid_stock_swatch, rock_geometric_factor, spends_macro_field,
        AsteroidSurfaceMaterial, AsteroidSurfaceMaterialExt, AsteroidSurfaceUniform, RockHeight,
        RockHeightNoise, ASTEROID_TEXTURE_PATH,
    };
}

/// The default-source asset key that selects stock paint for styled kinds.
/// `plain` still samples the image at this key.
pub const ASTEROID_TEXTURE_PATH: &str = "base/textures/asteroid.png";

/// Whether a rock of `kind` wearing `texture` is painted per face: a stock
/// kind on the stock image key. Bundle refs are rewritten before spawning, so
/// the entire resolved key (source, path and label) must match.
pub fn asteroid_painted(kind: &AsteroidKindId, texture: &AssetRef<Image>) -> bool {
    RockStyle::stock(kind).is_some() && is_stock_image(texture)
}

fn is_stock_image(texture: &AssetRef<Image>) -> bool {
    let stock = AssetPath::from(ASTEROID_TEXTURE_PATH);
    match texture {
        AssetRef::Path(path) => AssetPath::parse(path) == stock,
        AssetRef::Handle(handle) => handle.path() == Some(&stock),
    }
}

/// A schematic editor swatch of the stock paint, without its seeded faces.
/// Returns `None` for texture-sampled surfaces and unknown kinds.
pub fn asteroid_stock_swatch(
    kind: &AsteroidKindId,
    texture: &AssetRef<Image>,
) -> Option<StandardMaterial> {
    if !asteroid_painted(kind, texture) {
        return None;
    }
    let style = RockStyle::stock(kind)?;
    Some(StandardMaterial {
        base_color: style.swatch(),
        ..style.surface_material()
    })
}

/// Build the same surface for roots and restored chunks. An unknown kind must
/// be reported by the caller, which owns the entity or save record.
///
/// A painted rock's colour is its mesh's vertex colours, so its material is
/// only the kind's PBR response and the painted flag.
pub(super) fn asteroid_surface_material(
    texture: &AssetRef<Image>,
    kind: &AsteroidKindId,
    seed: u32,
    asset_server: &AssetServer,
) -> Option<AsteroidSurfaceMaterial> {
    let look = asteroid_kind_look(kind)?;
    let painted = asteroid_painted(kind, texture);
    let image = texture.resolve(asset_server);
    let mut extension = AsteroidSurfaceMaterialExt::new(image, &look, seed);
    let base = if painted {
        extension.look.painted = 1;
        extension.texture = None;
        RockStyle::of(kind).surface_material()
    } else {
        StandardMaterial::default()
    };
    Some(AsteroidSurfaceMaterial { base, extension })
}

/// How many texture repeats one world unit of rock gets.
///
/// Tuned so a field rock a few units across shows the grain at roughly the
/// scale the old per-triangle projection did on a mid-sized triangle, which is
/// what keeps this from reading as a different material rather than as the same
/// one stopping being quilted.
pub const ROCK_TEXTURE_TILING: f32 = 0.35;

/// How hard the three triplanar projections cut over to each other.
///
/// High enough that a face pointing between two axes does not read as a
/// cross-fade of two blurs, low enough that the changeover is not a visible
/// line. Nothing here is subtle at this texture scale.
pub const ROCK_TEXTURE_SHARPNESS: f32 = 4.0;

/// The rock material: a standard PBR material with stock paint or triplanar
/// image sampling.
pub type AsteroidSurfaceMaterial = ExtendedMaterial<StandardMaterial, AsteroidSurfaceMaterialExt>;

/// Everything the rock shader reads about ONE body, in one struct.
///
/// Packed as a single [`ShaderType`] rather than as a list of uniform scalars,
/// and led by a `LinearRgba`, which is what settles the layout: a
/// colour aligns to 16 bytes, so the struct aligns to 16 and encase rounds its
/// size to a multiple of 16 as well. That is exactly the constraint the
/// hand-written `_webgl2_padding` fields used to satisfy on wasm32, so those are
/// gone - the layout can no longer be broken by adding a knob.
///
/// Field order here IS the WGSL struct's field order in
/// `assets/shaders/asteroid_surface.wesl`. Keep them in step.
#[derive(ShaderType, Debug, Clone)]
pub struct AsteroidSurfaceUniform {
    /// The dark end of the kind's palette.
    pub shade: LinearRgba,
    /// The light end of the kind's palette.
    pub tint: LinearRgba,
    /// The colour of the cell walls the Worley layer draws.
    pub vein: LinearRgba,
    /// Texture repeats per unit of the body's own local space.
    pub tiling: f32,
    /// How hard the three projections cut over to each other.
    pub sharpness: f32,
    /// Macro-noise cycles per unit of local space.
    pub macro_scale: f32,
    /// How far the macro noise's domain is warped before it is read.
    pub warp: f32,
    /// How hard the macro noise is pushed away from its midpoint.
    pub contrast: f32,
    /// How much of the kind palette replaces the texture's own colour.
    pub kind_mix: f32,
    /// How strongly the texture's brightness modulates the palette.
    pub grain: f32,
    /// The texture's mean linear luminance, which `grain` is measured against.
    pub grain_mid: f32,
    /// How much of the second texture scale is blended in to break the repeat.
    pub break_up: f32,
    /// Worley cell cycles per unit of local space.
    pub vein_scale: f32,
    /// How strongly the cell walls are painted in `vein`.
    pub vein_strength: f32,
    /// Perceptual roughness where the surface is smoothest.
    pub roughness_low: f32,
    /// Perceptual roughness where the surface is roughest.
    pub roughness_high: f32,
    /// Metallic response.
    pub metallic: f32,
    /// This body's own 0..1 draw from its silhouette seed, scaled by the kind's
    /// own [`AsteroidKindLook::jitter`]. Rotates and offsets the whole sampling
    /// frame, so two rocks of the same kind wearing the same texture are not
    /// the same rock. See [`seed_jitter`].
    pub jitter: f32,
    /// 1 when this kind spends the macro field, 0 when it does not. See
    /// [`spends_macro_field`].
    pub detail: f32,
    /// 1 when the mesh carries the face paint as vertex colours, 0 when the
    /// texture is sampled. See [`asteroid_painted`].
    pub painted: u32,
}

impl AsteroidSurfaceUniform {
    /// The uniform a body of this kind, with this silhouette seed, wants.
    pub fn new(look: &AsteroidKindLook, seed: u32) -> Self {
        Self {
            shade: look.shade,
            tint: look.tint,
            vein: look.vein,
            tiling: ROCK_TEXTURE_TILING,
            sharpness: ROCK_TEXTURE_SHARPNESS,
            macro_scale: look.macro_scale,
            warp: look.warp,
            contrast: look.contrast,
            kind_mix: look.kind_mix,
            grain: look.grain,
            grain_mid: look.grain_mid,
            break_up: look.break_up,
            vein_scale: look.vein_scale,
            vein_strength: look.vein_strength,
            roughness_low: look.roughness_low,
            roughness_high: look.roughness_high,
            metallic: look.metallic,
            jitter: look.jitter * seed_jitter(seed),
            detail: f32::from(spends_macro_field(look)),
            painted: 0,
        }
    }
}

/// Whether the macro field is worth computing for a body of this kind.
///
/// The domain warp, the four-octave fBm and the second triplanar read at the
/// top of the fragment shader exist to feed four consumers: the palette
/// ([`AsteroidKindLook::kind_mix`]), the tile break-up
/// ([`AsteroidKindLook::break_up`]), the roughness sweep between
/// `roughness_low` and `roughness_high`, and the vein layer, which reads the
/// WARPED coordinate. A kind that spends none of the four multiplies the whole
/// chain by zero, so the shader branches around it instead - a UNIFORM branch,
/// coherent across the draw, the same idiom the vein layer itself uses.
///
/// Decided here rather than compared in WGSL because the rule is about which
/// knobs consume the field, and a rule is worth a test.
pub fn spends_macro_field(look: &AsteroidKindLook) -> bool {
    look.kind_mix > 0.0
        || look.break_up > 0.0
        || look.vein_strength > 0.0
        || look.roughness_low != look.roughness_high
}

/// The triplanar extension's own bindings.
///
/// Bindless, because every body has a material of its own: with a bind group
/// each, a field of rocks is one draw per rock in the main pass and again in
/// every shadow cascade. Bindless rocks share theirs and draw together. Where
/// the device has no binding arrays, `look` is a uniform at binding 50.
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
#[data(50, AsteroidSurfaceUniform, binding_array(101))]
#[bindless(index_table(range(50..53), binding(100)))]
pub struct AsteroidSurfaceMaterialExt {
    /// The kind shading and the per-body jitter.
    pub look: AsteroidSurfaceUniform,
    /// The rock texture, bound HERE rather than as the standard material's
    /// `base_color_texture`: the standard sampler would read it through the
    /// mesh UVs, which is the thing this exists to stop doing.
    #[texture(51)]
    #[sampler(52)]
    pub texture: Option<Handle<Image>>,
}

impl AsteroidSurfaceMaterialExt {
    /// The extension a rock of this kind, wearing `texture`, with this
    /// silhouette seed, wants.
    pub fn new(texture: Handle<Image>, look: &AsteroidKindLook, seed: u32) -> Self {
        Self {
            look: AsteroidSurfaceUniform::new(look, seed),
            texture: Some(texture),
        }
    }
}

impl From<&AsteroidSurfaceMaterialExt> for AsteroidSurfaceUniform {
    fn from(extension: &AsteroidSurfaceMaterialExt) -> Self {
        extension.look.clone()
    }
}

impl MaterialExtension for AsteroidSurfaceMaterialExt {
    fn fragment_shader() -> ShaderRef {
        "shaders/asteroid_surface.wesl".into()
    }
}

/// How many octaves of noise shape a rock.
///
/// Four, against the planet generator's fourteen-octave continents plus six
/// more graphs layered on them. A rock has no continents: it wants a big lumpy
/// base, a couple of octaves of bite, and nothing else. The cost difference is
/// the point as much as the look - this is what a carve field is seeded from.
const ROCK_OCTAVES: usize = 4;

/// The base frequency of the rock noise, in cycles per unit of DIRECTION.
///
/// About one and a half lobes across the sphere at the base octave, so a rock
/// has a few big masses rather than a uniform crust of bumps.
const ROCK_FREQUENCY: f64 = 1.4;

/// How much each octave shrinks against the one before it.
const ROCK_PERSISTENCE: f64 = 0.55;
/// How much each octave's frequency grows against the one before it.
const ROCK_LACUNARITY: f64 = 2.3;

/// The radius a rock sits at before the noise moves it, in units of the mesh's
/// own unit space.
///
/// NOT 1.0, and that is a compatibility constraint rather than an art choice.
/// The old generator displaced a unit sphere outward by up to 5, so a rock's
/// real extent has always been several times its authored radius - a spread
/// pinned as `ASTEROID_GEOMETRIC_FACTOR_MIN..MAX` (3.5-6.0) and cited by
/// campaign clearances, editor placement refusal and orbit gates. Rebasing the
/// generator at 1.0 would shrink every rock in the game by about four times and
/// invalidate all of it. So the SHAPE changes here and the SIZE does not.
pub(super) const ROCK_BASE: f32 = 4.0;

/// How far the surface moves from [`ROCK_BASE`], in the same units.
///
/// SIGNED: the surface runs from `base - amplitude` to `base + amplitude`, so
/// the noise cuts in as readily as it grows out. That sign is the whole
/// difference between a rock and a ball with lumps on it - the old generator's
/// output was non-negative, so wherever its noise bottomed out the original
/// sphere showed through untouched, and no amount of amplitude tuning could
/// have hidden it.
const ROCK_AMPLITUDE: f32 = 1.6;

/// The narrowest a rock's short axis gets against its long one.
///
/// A real rock is not round, and a generator that only perturbs a sphere makes
/// a field of identical potatoes. The stretch is per-seed, so rocks differ in
/// PROPORTION and not only in surface detail.
///
/// It only ever narrows: the stretch is normalized so the longest axis is the
/// unstretched one, which keeps a rock's furthest reach - the number
/// `ASTEROID_GEOMETRIC_FACTOR_MAX` bounds - where the noise alone put it.
const ROCK_STRETCH_MIN: f32 = 0.62;

/// The least a rock's radius may be, as a fraction of [`ROCK_BASE`]. A guard,
/// not a shape: fBm is not strictly bounded, and a rock may not turn inside
/// out however the noise falls.
const ROCK_RADIUS_FLOOR: f32 = 0.25;

/// How many directions [`RockHeightNoise::reach`] measures a rock's reach over.
///
/// fBm has no closed-form extremes, so the reach is sampled, and a sampled
/// extreme is only as good as the spread is fine. Measured against a 200k
/// spread over 64 seeds, the worst a sampled peak fell short of the real one
/// was 6.4% at 512 directions and 2.3% at 2048; the convergence is slow (about
/// one over the root of the count), so paying for the next step down buys
/// little. 2048 is 6% of what seeding a field costs.
const ROCK_EXTENT_SAMPLES: usize = 2048;

/// How far [`RockHeightNoise::reach`] pushes its sampled floor DOWN.
///
/// The measured worst overshoot at [`ROCK_EXTENT_SAMPLES`] is 6.0%: the near
/// extreme sits in the kink where the axis stretch changes which axis is
/// nearest, and a spread that steps over the kink misses it. Ten per cent is
/// that with margin, and it costs only a slightly smaller sphere of samples the
/// field gets to skip.
const ROCK_REACH_SLACK_NEAR: f32 = 0.10;

/// How far [`RockHeightNoise::reach`] pushes its sampled ceiling UP.
///
/// The measured worst undershoot at [`ROCK_EXTENT_SAMPLES`] is 2.3%. This is
/// the expensive end - it sizes the carve field's whole domain, so every
/// percent here is a percent of coarseness on every rock in the game - and the
/// dangerous one, because a rock reaching past its domain is CLIPPED FLAT
/// against the grid wall. Five per cent is twice the measured worst.
const ROCK_REACH_SLACK_FAR: f32 = 0.05;

/// The parameters one rock's shape is drawn from.
///
/// The asteroid counterpart to [`PlanetHeight`](super::asteroid::PlanetHeight),
/// and deliberately a fraction of it: see the module docs for why a planet
/// generator makes a bad rock.
#[derive(Clone, Copy, Debug)]
pub struct RockHeight {
    /// The noise seed. Rocks with the same seed are the same rock.
    pub seed: u32,
    /// How far the surface moves from the unit sphere, as a fraction of it.
    pub amplitude: f32,
}

impl Default for RockHeight {
    fn default() -> Self {
        Self {
            seed: 0,
            amplitude: ROCK_AMPLITUDE,
        }
    }
}

impl RockHeight {
    /// These parameters with the seed replaced.
    pub fn with_seed(mut self, seed: u32) -> Self {
        self.seed = seed;
        self
    }

    /// Build the sampler these parameters describe.
    ///
    /// Assembled ONCE and then sampled, for the reason
    /// [`PlanetHeight::sampler`](super::asteroid::PlanetHeight::sampler)
    /// documents: `Fbm::new` seeds a permutation table per octave, so building
    /// the graph per sample would cost far more than sampling it.
    pub fn sampler(&self) -> RockHeightNoise {
        RockHeightNoise::new(self)
    }
}

/// One rock's assembled shape function.
pub struct RockHeightNoise {
    noise: Fbm<Perlin>,
    amplitude: f32,
    /// The per-rock stretch, applied to the DIRECTION before the noise sees it
    /// and to the radius after: a rock with a long axis, rather than a sphere
    /// wearing a different set of bumps.
    stretch: Vec3,
}

impl RockHeightNoise {
    fn new(params: &RockHeight) -> Self {
        let noise = Fbm::<Perlin>::new(octave_safe_seed(params.seed))
            .set_frequency(ROCK_FREQUENCY)
            .set_persistence(ROCK_PERSISTENCE)
            .set_lacunarity(ROCK_LACUNARITY)
            .set_octaves(ROCK_OCTAVES);
        Self {
            noise,
            amplitude: params.amplitude,
            // The UNCLAMPED seed: the stretch is our own hash and has no such
            // ceiling, so two rocks whose seeds differ only up near it still
            // come out different shapes.
            stretch: seed_stretch(params.seed),
        }
    }

    /// How far the surface stands from the origin along `direction`, in the
    /// mesh's own unit space.
    ///
    /// `direction` is expected normalized. The result is always positive, so
    /// there is no direction in which a rock turns inside out however the noise
    /// falls.
    pub fn radius(&self, direction: Vec3) -> f32 {
        // The noise is sampled on the STRETCHED direction, so a rock's surface
        // detail stretches with its proportions instead of sitting on top of
        // them at a constant scale and giving the stretch away.
        let at = direction * self.stretch;
        let noise = self
            .noise
            .get([f64::from(at.x), f64::from(at.y), f64::from(at.z)]) as f32;
        // How much of the base this direction gets: 1 along the long axis,
        // down to `ROCK_STRETCH_MIN` along the shortest.
        let along = self
            .stretch
            .dot(direction.abs())
            .clamp(ROCK_STRETCH_MIN, 1.0);
        (ROCK_BASE * along + noise * self.amplitude).max(ROCK_BASE * ROCK_RADIUS_FLOOR)
    }

    /// The closest and furthest this rock's surface stands from its own centre.
    ///
    /// Two jobs. The far end sizes a carve field's domain - the grid has to
    /// contain the whole rock, because a surface reaching past the domain would
    /// be clipped flat against it. Both ends then let the field settle a point's
    /// SIGN without paying for the noise: inside the near reach every rock is
    /// solid, outside the far one every rock is empty, and the surface can only
    /// be in the shell between them. That shell is about a third of the grid, so
    /// two thirds of the samples never touch the noise.
    ///
    /// Sampled over [`ROCK_EXTENT_SAMPLES`] directions rather than solved - fBm
    /// has no closed form - and widened at each end by the measured worst the
    /// sampling misses by, so what comes back is a BOUND and not an estimate.
    pub fn reach(&self) -> (f32, f32) {
        let mut nearest = f32::MAX;
        let mut furthest = 0.0f32;
        for direction in sphere_spread(ROCK_EXTENT_SAMPLES) {
            let radius = self.radius(direction);
            nearest = nearest.min(radius);
            furthest = furthest.max(radius);
        }
        (
            nearest * (1.0 - ROCK_REACH_SLACK_NEAR),
            furthest * (1.0 + ROCK_REACH_SLACK_FAR),
        )
    }
}

/// How far a pristine rock with `seed` reaches from its own centre, as a
/// multiple of its authored radius.
///
/// The far half of [`RockHeightNoise::reach`] - the same number
/// `asteroid_carve::pristine_field` sizes its domain from, and therefore what
/// the meshed body and the collider taken off it actually occupy. It falls
/// between
/// [`ASTEROID_GEOMETRIC_FACTOR_MIN`](super::asteroid::ASTEROID_GEOMETRIC_FACTOR_MIN)
/// and
/// [`ASTEROID_GEOMETRIC_FACTOR_MAX`](super::asteroid::ASTEROID_GEOMETRIC_FACTOR_MAX).
///
/// The editor's schematic rock is drawn at THIS rather than at the 3.5 floor:
/// a belt laid flush against the floor by eye has rocks overlapping by up to
/// their own radius again, and the first physics step shoves them apart.
pub fn rock_geometric_factor(seed: u32) -> f32 {
    RockHeight::default().with_seed(seed).sampler().reach().1
}

/// An even spread of `count` directions over the sphere - a Fibonacci lattice,
/// so no axis or pole is favoured.
fn sphere_spread(count: usize) -> impl Iterator<Item = Vec3> {
    (0..count).map(move |step| {
        let height = 1.0 - 2.0 * (step as f32 + 0.5) / count as f32;
        let ring = (1.0 - height * height).max(0.0).sqrt();
        let turn = step as f32 * 2.399_963_2;
        Vec3::new(ring * turn.cos(), height, ring * turn.sin()).normalize_or(Vec3::Y)
    })
}

/// A seed `Fbm` can safely build this many octaves from.
///
/// `noise`'s fractal generators seed octave `n` with `seed + n` and do it in
/// `u32`, so a seed within `octaves` of the ceiling panics on overflow in any
/// build with overflow checks. An asteroid's seed is an FNV hash of its
/// scenario id ([`asteroid_seed_from_id`](super::asteroid::asteroid_seed_from_id)),
/// which is uniform over the whole `u32` range - so this is reachable by
/// naming an object unluckily, not just by a test poking `u32::MAX`.
///
/// [`PlanetHeight`](super::asteroid::PlanetHeight) has the same exposure and
/// always has.
fn octave_safe_seed(seed: u32) -> u32 {
    seed % (u32::MAX - ROCK_OCTAVES as u32)
}

/// The axis stretch a rock with this seed wears.
///
/// Deterministic (the shared [`SeedStream`], the walk asteroid seeds and planet
/// palettes already draw from), and normalized so the LONGEST axis is always 1:
/// the stretch changes a rock's proportions without changing how big it is,
/// which is what keeps `AsteroidRadius` meaning what it says.
fn seed_stretch(seed: u32) -> Vec3 {
    let mut stream = SeedStream::new(seed);
    let mut next = || ROCK_STRETCH_MIN + stream.unit() * (1.0 - ROCK_STRETCH_MIN);
    let stretch = Vec3::new(next(), next(), next());
    stretch / stretch.max_element()
}

/// The 0..1 surface jitter a rock with this seed wears.
///
/// The shader turns it into a rotation and an offset of the whole sampling
/// frame, so two rocks of the same kind wearing the same texture sit at
/// different places in the noise field and in the tile. Without it a field of
/// one kind is a field of one rock, which is most of what "repetitive" means
/// when the silhouettes already differ.
///
/// The fourth draw of the seed's [`SeedStream`], as it has always been, so a
/// rock keeps the frame it was drawn in before.
fn seed_jitter(seed: u32) -> f32 {
    let mut stream = SeedStream::new(seed);
    for _ in 0..3 {
        stream.next_u32();
    }
    stream.unit()
}

#[cfg(test)]
mod tests {
    use super::{
        super::asteroid_kind::prelude::{asteroid_kind_look, ASTEROID_KINDS, KIND_PLAIN},
        *,
    };

    /// The control has to cost what it claims to cost. `plain` spends no
    /// palette, no break-up, no veins and no roughness range, so the shader
    /// must skip the macro field entirely rather than compute it and multiply
    /// it out - and every kind that is a look must still pay for it.
    #[test]
    fn only_the_control_skips_the_macro_field() {
        for kind in ASTEROID_KINDS {
            let look = asteroid_kind_look(&kind.into()).expect("a shipped kind resolves");
            assert_eq!(
                spends_macro_field(&look),
                kind != KIND_PLAIN,
                "{kind}: the macro-field branch is the wrong way round"
            );
        }
    }

    /// The control is the BEFORE picture, so the frame it samples the texture
    /// in must not move either. Every other kind draws its own frame from its
    /// silhouette seed, or a field of one kind is a field of one rock.
    #[test]
    fn the_control_takes_no_frame_jitter_and_every_other_kind_does() {
        for kind in ASTEROID_KINDS {
            let look = asteroid_kind_look(&kind.into()).expect("a shipped kind resolves");
            let jittered = (1..64u32)
                .map(|seed| AsteroidSurfaceUniform::new(&look, seed).jitter)
                .any(|jitter| jitter > 0.0);
            assert_eq!(jittered, kind != KIND_PLAIN, "{kind}: frame jitter");
        }
    }

    /// THE fix: the surface has to be cut INTO the sphere as well as grown out
    /// of it. A generator that only ever adds leaves the base sphere showing
    /// wherever the noise bottoms out, which is what made every rock read as a
    /// ball with lumps on it.
    #[test]
    fn a_rock_is_carved_into_as_well_as_grown_out_of() {
        let rock = RockHeight::default().with_seed(99).sampler();

        let mut inside = 0;
        let mut outside = 0;
        for direction in sphere_spread(400) {
            match rock.radius(direction) < ROCK_BASE {
                true => inside += 1,
                false => outside += 1,
            }
        }

        assert!(
            inside > 40 && outside > 40,
            "a rock has to go both ways: {inside} in, {outside} out"
        );
    }

    /// The SIZE contract, which is not this change's to break: campaign
    /// clearances, editor placement refusal and orbit gates all size rocks off
    /// `ASTEROID_GEOMETRIC_FACTOR_MIN..MAX`, so a rock's furthest reach has to
    /// stay inside those bounds however its shape moved.
    ///
    /// Pinned HERE as well as against the real mesh path, because this is
    /// where the numbers that decide it live.
    #[test]
    fn every_rock_reaches_inside_the_pinned_geometric_bounds() {
        use super::super::asteroid::{
            ASTEROID_GEOMETRIC_FACTOR_MAX, ASTEROID_GEOMETRIC_FACTOR_MIN,
        };

        for seed in [0u32, 1, 7, 99, 4242, 20260817, u32::MAX] {
            let rock = RockHeight::default().with_seed(seed).sampler();
            let furthest = sphere_spread(2000)
                .map(|direction| rock.radius(direction))
                .fold(0.0f32, f32::max);
            assert!(
                (ASTEROID_GEOMETRIC_FACTOR_MIN..=ASTEROID_GEOMETRIC_FACTOR_MAX).contains(&furthest),
                "seed {seed} reaches {furthest}, outside the pinned bounds"
            );
        }
    }

    /// The carve field settles a point's sign from [`RockHeightNoise::reach`]
    /// without asking the noise, so `reach` has to BOUND the surface rather
    /// than approximate it. A rock reaching past the far end would be clipped
    /// flat against the grid wall; one dipping inside the near end would be
    /// solid where it should be hollow.
    ///
    /// Checked against a spread forty times finer than the one `reach` samples,
    /// and a different lattice, so it is not being asked about its own points.
    #[test]
    fn reach_bounds_the_surface_in_every_direction() {
        for seed in [0u32, 1, 7, 99, 4242, 20260817, u32::MAX] {
            let rock = RockHeight::default().with_seed(seed).sampler();
            let (nearest, furthest) = rock.reach();
            for direction in sphere_spread(ROCK_EXTENT_SAMPLES * 40) {
                let radius = rock.radius(direction);
                assert!(
                    (nearest..=furthest).contains(&radius),
                    "seed {seed} reaches {radius} at {direction}, outside [{nearest}, {furthest}]"
                );
            }
        }
    }

    /// A rock may never turn inside out, however the noise falls.
    #[test]
    fn a_rock_always_has_a_positive_radius() {
        for seed in [0, 1, 7, 4242, u32::MAX] {
            let rock = RockHeight::default().with_seed(seed).sampler();
            for direction in [Vec3::X, -Vec3::X, Vec3::Y, -Vec3::Y, Vec3::Z, -Vec3::Z] {
                assert!(rock.radius(direction) > 0.0, "seed {seed} at {direction}");
            }
        }
    }

    /// Rocks differ in PROPORTION and not only in surface detail, which is what
    /// stops a field reading as a bag of identical potatoes.
    #[test]
    fn rocks_of_different_seeds_have_different_proportions() {
        let one = seed_stretch(1);
        let another = seed_stretch(20260817);

        assert_ne!(one, another);
        for stretch in [one, another] {
            assert!(
                (stretch.max_element() - 1.0).abs() < 1e-5,
                "the longest axis is the unit one: {stretch}"
            );
            assert!(
                stretch.min_element() >= ROCK_STRETCH_MIN - 1e-5,
                "a rock is not a needle: {stretch}"
            );
        }
    }

    /// The same seed is the same rock, on every load and in every process. A
    /// field whose rocks reshuffled would move every clearance authored around
    /// them.
    #[test]
    fn the_same_seed_is_the_same_rock() {
        let once = RockHeight::default().with_seed(31).sampler();
        let again = RockHeight::default().with_seed(31).sampler();
        for direction in [Vec3::X, Vec3::Y, Vec3::new(1.0, 2.0, 3.0).normalize()] {
            assert_eq!(once.radius(direction), again.radius(direction));
        }
    }
}
