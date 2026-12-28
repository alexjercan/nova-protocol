//! Slider tracks: the well, the meter inside it, the system that follows a
//! `SliderValue`, and the reconciler that BUILDS a track's innards from the
//! active theme (a block-meter and a solid fill are structurally different
//! widgets, so a repaint cannot carry a theme change).

use bevy::{
    ecs::relationship::RelatedSpawner,
    platform::collections::HashSet,
    prelude::*,
    ui_widgets::{SliderRange, SliderValue},
};

use super::metrics::SLIDER_TRACK_H;
use crate::theme::{ActiveUiTheme, ResolvedSlider, SliderMeter, BORDER_W};

/// Marks one segment of a block-meter track; the tuple is its index. The
/// value-sync system reads the index + the current fraction through
/// [`slider_meter_color`] to light the bar up to the value.
#[derive(Component)]
pub struct SliderBlock(pub usize);

/// The colour of block `index` for a slider at `fraction`: the theme's lit tone
/// below the value, its unlit tone above.
///
/// Only an empty slider reads empty and only a full one reads full: a plain
/// `round()` lit 24/24 at 98% and 0/24 at 2%, so the meter lied about the two
/// values a player is most likely to check, while a solid fill (a continuous
/// width) showed both correctly.
pub fn slider_meter_color(
    index: usize,
    fraction: f32,
    segments: usize,
    theme: &ResolvedSlider,
) -> Color {
    let fraction = fraction.clamp(0.0, 1.0);
    let count = segments as f32;
    let lit = if fraction <= 0.0 {
        0
    } else if fraction >= 1.0 {
        segments
    } else {
        (fraction * count).round().clamp(1.0, count - 1.0) as usize
    };
    if index < lit {
        theme.lit
    } else {
        theme.unlit
    }
}

/// The narrowest a solid fill draws at `fraction`: the theme's `min_width` for
/// any value above the range's start, so a small value never reads empty, the
/// way [`slider_meter_color`] lights one block for it.
fn fill_min_width(fraction: f32, min_width: f32) -> Val {
    if fraction > 0.0 {
        px(min_width)
    } else {
        Val::Auto
    }
}

/// Marks a solid-fill track's single fill child, so the value-sync system can
/// move it the way it lights the [`SliderBlock`]s. Without the marker the fill
/// kept whatever width it was spawned with and the bar never followed a drag.
#[derive(Component)]
pub struct SliderFill;

/// Marks a [`slider_track`], so the theme reconciler BUILDS it and rebuilds it
/// live. The track is not just repainted: a row of [`SliderBlock`]s and one
/// [`SliderFill`] are different widgets, so its children are respawned.
///
/// It carries the fraction a rebuilt DISPLAY-ONLY track must show - one spawned
/// straight from `slider_track(0.7)` with no slider attached, which the
/// signature invites, and which used to silently empty itself on a flip. It
/// lives HERE, on the surviving track, not on the children the rebuild throws
/// away (lesson `rebuilt-view-writes-go-to-state-not-the-entity`).
///
/// A track that HAS a `SliderValue` is read from that instead, so this stays a
/// cache and never becomes a second source of truth for a real slider.
#[derive(Component)]
pub struct SliderTrack(f32);

impl SliderTrack {
    /// The remembered fraction, `[0, 1]`. Only meaningful for a DISPLAY-ONLY
    /// track - one with no slider at all. A track that HAS a `SliderValue` is
    /// read from that instead, so this is a cache that may lag by a frame.
    ///
    /// A track whose fill re-themes but stays FROZEN at its spawn fraction is
    /// the symptom of a caller that spawned the visual on the wrong entity:
    /// `slider_track` goes ON the slider, not under it, because
    /// `sync_slider_tracks` reads `(&Children, &SliderValue, ..)` off one entity.
    fn seed(&self) -> f32 {
        self.0
    }
}

/// The track's own `Node` under a theme - the single source the reconciler
/// builds from. Its height is the kit's [`SLIDER_TRACK_H`] in every theme; the
/// theme sets the corner and the meter's gap.
fn slider_track_node(paint: &ResolvedSlider) -> Node {
    Node {
        width: percent(100),
        height: px(SLIDER_TRACK_H),
        border: UiRect::all(px(BORDER_W)),
        border_radius: BorderRadius::all(px(paint.surface.radius)),
        align_items: AlignItems::Center,
        // NO padding, in any theme: `slider_track` goes ON the slider entity,
        // and bevy's drag math maps the pointer across that node's FULL width.
        // The block-meter track used to inset its meter by 2px a side, so the
        // lit edge sat ~3px away from the value the click actually committed.
        padding: UiRect::ZERO,
        column_gap: match paint.meter {
            SliderMeter::Blocks { gap, .. } => px(gap),
            SliderMeter::Fill { .. } => px(0),
        },
        ..default()
    }
}

/// Spawn the track's INNARDS for a theme: the block-meter, or the solid fill.
fn spawn_slider_track_children(
    parent: &mut RelatedSpawner<ChildOf>,
    fraction: f32,
    paint: &ResolvedSlider,
) {
    let fraction = fraction.clamp(0.0, 1.0);
    match paint.meter {
        SliderMeter::Blocks { segments, .. } => {
            for i in 0..segments {
                parent.spawn((
                    SliderBlock(i),
                    Node {
                        flex_grow: 1.0,
                        height: percent(100),
                        border_radius: BorderRadius::all(px(paint.surface.radius)),
                        ..default()
                    },
                    BackgroundColor(slider_meter_color(i, fraction, segments, paint)),
                ));
            }
        }
        SliderMeter::Fill { min_width } => {
            parent.spawn((
                SliderFill,
                Node {
                    width: percent(fraction * 100.0),
                    min_width: fill_min_width(fraction, min_width),
                    height: percent(100.0),
                    border_radius: BorderRadius::all(px(paint.surface.radius)),
                    ..default()
                },
                BackgroundColor(paint.lit),
            ));
        }
    }
}

/// The audio Slider's track (the existing `bevy_ui_widgets::Slider` keeps its
/// value/range behaviour; this is the visual): a bordered well showing the
/// value either as a segmented BLOCK-METER or as one solid fill, whichever the
/// theme's `slider_track` role asks for. `fraction` in `[0, 1]`. Spawn ON the
/// slider entity.
///
/// Spawns EMPTY and unpainted: the reconciler below fills it on the frame it
/// appears and rebuilds it when the theme changes, so a track re-themes live
/// and its fill follows the value - neither is the caller's job.
pub fn slider_track(fraction: f32) -> impl Bundle {
    (
        SliderTrack(fraction.clamp(0.0, 1.0)),
        Node {
            width: percent(100),
            height: px(SLIDER_TRACK_H),
            border: UiRect::all(px(BORDER_W)),
            align_items: AlignItems::Center,
            padding: UiRect::ZERO,
            ..default()
        },
        BorderColor::all(Color::NONE),
        BackgroundColor(Color::NONE),
    )
}

/// Where a slider's value sits in its range, as `[0, 1]`. A slider with no
/// `SliderRange` is read as an already-normalized value (the pre-range
/// behaviour), so an existing bare `SliderValue` keeps working. A range of
/// one value reads full: an amount row of `1 / 1` sits at its most, where
/// `thumb_position` would put it half way.
fn slider_fraction(value: &SliderValue, range: Option<&SliderRange>) -> f32 {
    match range {
        Some(range) if range.end() <= range.start() => 1.0,
        Some(range) => range.thumb_position(value.0).clamp(0.0, 1.0),
        None => value.0.clamp(0.0, 1.0),
    }
}

/// Show the current value on any `Slider` wearing a [`slider_track`]: light the
/// [`SliderBlock`] meter, and move the [`SliderFill`]. ONE system owns "the
/// value changed -> the track shows it" for both meter shapes - the solid fill
/// used to have no marker at all, so a drag moved the number and not the bar.
///
/// Registered by [`build`](super::build), so a `bevy_ui_widgets::Slider` +
/// `slider_track` visual gets this for free (settings volume, the widget_zoo).
/// It also runs for a track the theme reconciler just rebuilt (via the
/// `Changed<Children>` arm), which keeps the rebuilt children honest even if
/// the reconciler's own read of the value ever goes stale.
pub(super) fn sync_slider_tracks(
    theme: Res<ActiveUiTheme>,
    mut changed: Query<
        (
            &Children,
            &SliderValue,
            Option<&SliderRange>,
            Option<&mut SliderTrack>,
        ),
        Or<(
            Changed<SliderValue>,
            Changed<SliderRange>,
            Changed<Children>,
        )>,
    >,
    mut blocks: Query<(&SliderBlock, &mut BackgroundColor)>,
    mut fills: Query<&mut Node, With<SliderFill>>,
) {
    let paint = theme.slider_track();
    let (segments, min_width) = match paint.meter {
        SliderMeter::Blocks { segments, .. } => (segments, 0.0),
        SliderMeter::Fill { min_width } => (0, min_width),
    };
    for (kids, value, range, track) in &mut changed {
        let fraction = slider_fraction(value, range);
        // Remember it for the theme reconciler, which rebuilds these children.
        if let Some(mut track) = track {
            if track.0 != fraction {
                track.0 = fraction;
            }
        }
        for &child in kids {
            if let Ok((block, mut bg)) = blocks.get_mut(child) {
                *bg = slider_meter_color(block.0, fraction, segments, paint).into();
            }
            if let Ok(mut node) = fills.get_mut(child) {
                node.width = percent(fraction * 100.0);
                node.min_width = fill_min_width(fraction, min_width);
            }
        }
    }
}

/// Build LIVE slider tracks on a theme change and on spawn: paint the track's
/// own well and geometry, and spawn its children for the theme (a segmented
/// block-meter and a solid fill are different widgets, so a colour swap cannot
/// carry it). The children are spawned AT the track's current value, so a
/// display-only track (one with no `SliderValue`, spawned straight from
/// `slider_track(fraction)`) survives a flip too; `sync_slider_tracks` runs
/// after this and refines a live slider's fill rather than being the only thing
/// that fills it.
///
/// Value state lives on the SLIDER, never on the rebuilt children, so a rebuild
/// cannot lose it (lesson `rebuilt-view-writes-go-to-state-not-the-entity`).
#[expect(
    clippy::type_complexity,
    reason = "the track's geometry, its paint, its value source and the just-added set"
)]
pub(super) fn reconcile_slider_track_themes(
    theme: Res<ActiveUiTheme>,
    mut commands: Commands,
    mut q: Query<(
        Entity,
        &mut Node,
        &mut BackgroundColor,
        &mut BorderColor,
        &SliderTrack,
        Option<&SliderValue>,
        Option<&SliderRange>,
    )>,
    added: Query<Entity, Added<SliderTrack>>,
) {
    let rebuild_all = theme.is_changed();
    let just_added: HashSet<Entity> = added.iter().collect();
    if !rebuild_all && just_added.is_empty() {
        return;
    }
    let paint = theme.slider_track().clone();
    for (entity, mut node, mut bgc, mut border_color, track, value, range) in &mut q {
        if !rebuild_all && !just_added.contains(&entity) {
            continue;
        }
        *node = slider_track_node(&paint);
        *bgc = paint.surface.fill.base.into();
        border_color.set_all(paint.surface.border);
        // Prefer the live value: the seed is a CACHE for the display-only case,
        // and a cache read here could be a frame stale (a theme flip and a value
        // change landing together). A track with no `SliderValue` has only the
        // seed, which is the whole reason it exists.
        let fraction = value.map_or(track.seed(), |value| slider_fraction(value, range));
        commands
            .entity(entity)
            .queue_silenced(rebuild_slider_track_children(fraction, paint.clone()));
    }
}

/// The track rebuild, as ONE entity command.
///
/// It is one command, and a SILENCED one, on purpose. A caller may despawn a
/// track's subtree on the same theme change (the widget zoo rebuilds its whole
/// body), and whether that lands before or after this is a registration-order
/// accident when no ordering edge forces a flush between them - so neither half
/// may panic on an already-dead entity. Splitting it as
/// `despawn_related().try_insert(..)` does NOT achieve that: `try_insert` is
/// silenced but `despawn_related` still queues through the default handler,
/// which the game escalates to a panic under `NOVA_AUTOPILOT` (see
/// examples/systems/system_menu_boot.rs). Verified directly: queueing
/// `despawn_related::<Children>()` at a despawned entity under
/// `FallbackErrorHandler(panic)` panics in `bevy_ecs`'s error handler.
///
/// Pinned by `rebuild_survives_a_track_despawned_in_the_same_frame`, which makes
/// the ordering accident deterministic by turning the schedule's
/// `auto_insert_apply_deferred` OFF - without that, the `.before` edge inserts a
/// flush, the reconciler stops matching the despawned entity and queues nothing,
/// and the race cannot happen at all. Keep this ONE `queue_silenced` command:
/// splitting it back out turns that test into a panic.
fn rebuild_slider_track_children(fraction: f32, paint: ResolvedSlider) -> impl EntityCommand {
    move |mut entity: EntityWorldMut| {
        entity.despawn_related::<Children>();
        entity.insert(Children::spawn(SpawnWith(
            move |parent: &mut RelatedSpawner<ChildOf>| {
                spawn_slider_track_children(parent, fraction, &paint);
            },
        )));
    }
}
