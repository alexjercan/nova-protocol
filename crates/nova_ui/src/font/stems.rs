//! Puts the UI font's vertical stems on pixel columns.
//!
//! Bevy rasterises a glyph once per font size, at a whole-pixel pen origin,
//! and its hinting moves outlines vertically only (swash
//! `HintingMode::Smooth`). Where a vertical stem lands in its pixel column is
//! then the outline's accident. IosevkaTerm Medium at 12 px, the kit's
//! [`TEXT`](crate::widget::metrics::TEXT), puts each of the three stems of `m`
//! across a column edge: every column is half covered and the letter draws as
//! a solid block. Chromium draws the same block at a whole-pixel origin and a
//! clean `m` half a pixel over, because it positions glyphs by subpixel.
//!
//! [`snap_glyph_stems`] gives Bevy's glyph atlas that half pixel. Each new
//! glyph of a static font is rasterised again half a pixel to the right, and
//! the copy with less grey coverage stays. Text already laid out is then asked
//! to fetch its glyphs again.

use bevy::{
    asset::RenderAssetUsages,
    image::Image,
    platform::collections::HashMap,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    text::{
        FontAtlas, FontAtlasKey, FontAtlasSet, FontHinting, FontSmoothing, GlyphCacheKey, TextError,
    },
    ui::UiSystems,
};
use swash::{
    scale::{image::Content, Render, ScaleContext, Scaler, Source, StrikeWith},
    zeno::{Format, Vector},
    FontRef,
};

/// The padding `bevy_text` keeps round each glyph in an atlas
/// (`GLYPH_ATLAS_PADDING`, private there). A new atlas is sized the way Bevy
/// sizes one, so a glyph that fits Bevy's atlas fits this one.
const ATLAS_PADDING: u32 = 2;

/// The smallest atlas `bevy_text` makes.
const MIN_ATLAS: u32 = 512;

/// How far right the second raster is drawn, in physical pixels. Half a
/// pixel moves a stem that straddles a column edge onto a column centre.
const STEM_SHIFT: f32 = 0.5;

/// The raster sources and order `bevy_text` renders with, so the origin raster
/// this module compares against is the one Bevy put in the atlas.
const SOURCES: [Source; 3] = [
    Source::ColorOutline(0),
    Source::ColorBitmap(StrikeWith::BestFit),
    Source::Outline,
];

/// Registers [`snap_glyph_stems`] after Bevy's UI text system fills the atlas.
pub(super) fn build(app: &mut App) {
    app.add_systems(PostUpdate, snap_glyph_stems.after(UiSystems::PostLayout));
}

/// Where a glyph's raster sits: its atlas texture and its index in that atlas.
/// A glyph whose raster moved (an atlas rebuilt after a font reload) is seen
/// again.
type RasterSlot = (AssetId<Image>, usize);

/// Per atlas key, the slot each glyph had when it was last judged.
type Judged = HashMap<FontAtlasKey, HashMap<u16, RasterSlot>>;

/// Re-rasterise every new antialiased glyph of a static font half a pixel to
/// the right when that is crisper, replace it in its [`FontAtlasSet`] entry,
/// and touch every [`FontHinting`] so `bevy_ui`'s text system fetches the new
/// raster on the next frame.
///
/// A variable font is skipped: Bevy keys its atlas by a hash of the
/// variation coordinates, which this module cannot rebuild.
pub(super) fn snap_glyph_stems(
    fonts: Option<Res<Assets<Font>>>,
    atlas_set: Option<ResMut<FontAtlasSet>>,
    images: Option<ResMut<Assets<Image>>>,
    mut hinting: Query<&mut FontHinting>,
    mut judged: Local<Judged>,
    mut scale: Local<ScaleContext>,
) {
    let (Some(fonts), Some(mut atlas_set), Some(mut images)) = (fonts, atlas_set, images) else {
        return;
    };
    if !atlas_set.is_changed() {
        return;
    }
    judged.retain(|key, _| atlas_set.contains_key(key));
    let blobs: HashMap<u32, _> = fonts
        .iter()
        .map(|(_, font)| (font.data.id() as u32, font.data.clone()))
        .collect();

    let mut replaced = false;
    for (key, atlases) in atlas_set.bypass_change_detection().iter_mut() {
        if key.font_smoothing != FontSmoothing::AntiAliased {
            continue;
        }
        let seen = judged.entry(*key).or_default();
        let fresh: Vec<u16> = atlases
            .iter()
            .flat_map(|atlas| {
                atlas
                    .glyph_to_atlas_index
                    .iter()
                    .map(|(glyph, at)| (glyph.glyph_id, (atlas.texture.id(), at.glyph_index)))
            })
            .filter(|(glyph, slot)| seen.get(glyph) != Some(slot))
            .map(|(glyph, _)| glyph)
            .collect();
        if fresh.is_empty() {
            continue;
        }
        let Some(font) = blobs
            .get(&key.id)
            .and_then(|blob| FontRef::from_index(blob.data(), key.index as usize))
            .filter(|font| font.variations().next().is_none())
        else {
            // Not a font this module can raster: judge its glyphs as they are.
            for glyph in fresh {
                seen.extend(slot_of(atlases, glyph).map(|slot| (glyph, slot)));
            }
            continue;
        };
        let mut scaler = scale
            .builder(font)
            .size(f32::from_bits(key.font_size_bits))
            .hint(key.hinting.is_enabled())
            .build();
        for glyph in fresh {
            if let Some(raster) = stem_snapped_raster(&mut scaler, glyph) {
                for atlas in atlases.iter_mut() {
                    atlas
                        .glyph_to_atlas_index
                        .remove(&GlyphCacheKey { glyph_id: glyph });
                }
                match add_raster(atlases, &mut images, key.font_smoothing, glyph, raster) {
                    Ok(()) => replaced = true,
                    Err(error) => warn_once!("stem snap: {error}"),
                }
            }
            seen.extend(slot_of(atlases, glyph).map(|slot| (glyph, slot)));
        }
    }
    if replaced {
        for mut hint in &mut hinting {
            hint.set_changed();
        }
    }
}

/// The atlas slot `glyph` is drawn from now.
fn slot_of(atlases: &[FontAtlas], glyph: u16) -> Option<RasterSlot> {
    atlases.iter().find_map(|atlas| {
        atlas
            .get_glyph_index(GlyphCacheKey { glyph_id: glyph })
            .map(|at| (atlas.texture.id(), at.glyph_index))
    })
}

/// The grey in an alpha mask: how far each pixel is from fully on or off. A
/// stem on a column centre gives full and empty columns; the same stem across
/// a column edge gives two half-covered ones.
fn grey(alpha: &[u8]) -> u32 {
    alpha.iter().map(|&a| u32::from(a.min(255 - a))).sum()
}

/// `glyph` drawn [`STEM_SHIFT`] to the right, when that raster carries less
/// grey than the one at the pen origin. `None` keeps Bevy's raster: the origin
/// is as crisp, or the glyph is not an outline mask (a colour glyph).
fn stem_snapped_raster(scaler: &mut Scaler, glyph: u16) -> Option<swash::scale::image::Image> {
    let mut at = |x: f32| {
        Render::new(&SOURCES)
            .format(Format::Alpha)
            .offset(Vector::new(x, 0.0))
            .render(scaler, glyph)
    };
    let origin = at(0.0)?;
    if origin.content != Content::Mask {
        return None;
    }
    let shifted = at(STEM_SHIFT)?;
    (grey(&shifted.data) < grey(&origin.data)).then_some(shifted)
}

/// Pack `raster` into the first atlas with room, or a new one, as
/// `bevy_text`'s `add_glyph_to_atlas` does.
fn add_raster(
    atlases: &mut Vec<FontAtlas>,
    images: &mut Assets<Image>,
    smoothing: FontSmoothing,
    glyph: u16,
    raster: swash::scale::image::Image,
) -> Result<(), TextError> {
    let placement = raster.placement;
    let rgba: Vec<u8> = raster
        .data
        .iter()
        .flat_map(|&alpha| [255, 255, 255, alpha])
        .collect();
    let texture = Image::new(
        Extent3d {
            width: placement.width,
            height: placement.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD,
    );
    let offset = Vec2::new(placement.left as f32, -placement.top as f32);
    let key = GlyphCacheKey { glyph_id: glyph };
    if atlases
        .iter_mut()
        .any(|atlas| atlas.add_glyph(images, key, &texture, offset, true).is_ok())
    {
        return Ok(());
    }
    let side = (placement.width.max(placement.height) + ATLAS_PADDING * 2)
        .next_power_of_two()
        .max(MIN_ATLAS);
    let mut atlas = FontAtlas::new(images, UVec2::splat(side), smoothing);
    atlas.add_glyph(images, key, &texture, offset, true)?;
    atlases.push(atlas);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shipped UI face, read from the asset tree.
    fn ui_face() -> Vec<u8> {
        std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/fonts/SGr-IosevkaTerm-Medium.ttf"
        ))
        .expect("the UI font ships in assets/fonts")
    }

    /// Owner frame 2026-11-26: at the kit's 12 px body size the `m` of "km"
    /// and "Home" drew as a solid block. Half a pixel over, its three stems
    /// sit on columns, so the grey drops to a fraction of the origin's.
    #[test]
    fn the_twelve_px_m_is_redrawn_half_a_pixel_over_with_its_stems_on_columns() {
        let data = ui_face();
        let font = FontRef::from_index(&data, 0).expect("a font");
        let mut context = ScaleContext::new();
        let mut scaler = context.builder(font).size(12.0).hint(true).build();
        let m = font.charmap().map('m');
        let origin = Render::new(&SOURCES)
            .format(Format::Alpha)
            .render(&mut scaler, m)
            .expect("an outline");
        let snapped = stem_snapped_raster(&mut scaler, m).expect("the shifted m is crisper");
        assert!(
            grey(&snapped.data) * 3 < grey(&origin.data),
            "grey {} at the shift vs {} at the origin",
            grey(&snapped.data),
            grey(&origin.data)
        );
    }
}
