//! The time-left bar: one look for every run that fills on a clock and
//! ends after a time. A caller writes [`TimeBar`] from its own clock;
//! [`sync_time_bars`] moves the fill, the figure and the tone in place.
//!
//! The bar fills upward from 0 to 1. While the clock runs it draws in the
//! Text tone with the time left beside it; while the run holds (blocked,
//! queued or no clock) it draws muted with `-`.

use bevy::prelude::*;

use super::{
    bar,
    metrics::{GAP_S, TEXT},
    Bar, BarFill, CellInkType, ThemedFill, ThemedMeterTrack, UiText,
};
use crate::theme::UiColorType;

/// The width the figure keeps, so the bar does not jump as the time
/// shortens: five glyphs of the body face, `22:48`.
const FIGURE_MIN_PX: f32 = 30.0;

/// A run's place on its clock. The caller writes it each frame; a write
/// that changes nothing repaints nothing.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct TimeBar {
    /// The share of the run done, 0 to 1.
    pub progress: f32,
    /// The clock seconds the run has left while its clock runs; `None`
    /// while it holds.
    pub left_secs: Option<f32>,
}

impl TimeBar {
    /// The bar's tone: Text while the clock runs, muted while it holds.
    fn tone(self) -> UiColorType {
        if self.left_secs.is_some() {
            UiColorType::Text
        } else {
            UiColorType::TextMuted
        }
    }

    /// The figure and its ink: the time left, or a dim `-` while it holds.
    fn figure(self) -> (String, CellInkType) {
        let ink = match self.left_secs {
            Some(_) => CellInkType::Body,
            None => CellInkType::Dim,
        };
        (self.left_text(), ink)
    }

    /// The figure as the bar prints it: the time left, or `-` while it
    /// holds.
    pub fn left_text(self) -> String {
        self.left_secs
            .map_or_else(|| "-".to_string(), time_left_text)
    }
}

/// Marks a [`time_bar`]'s figure.
#[derive(Component)]
pub struct TimeBarFigure;

/// Seconds as a time-left figure, rounded up: `45 s` under a minute, `6:15`
/// from a minute, `1:02:05` past an hour.
pub fn time_left_text(secs: f32) -> String {
    let secs = secs.ceil().max(0.0) as u32;
    if secs < 60 {
        return format!("{secs} s");
    }
    if secs >= 3_600 {
        return format!("{}:{:02}:{:02}", secs / 3_600, secs / 60 % 60, secs % 60);
    }
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// A time-left bar at `run`: the bar in the width left, the figure at its
/// end. Its figure takes its table row's ink, as a cell text does.
pub fn time_bar(run: TimeBar) -> impl Bundle {
    let (figure, ink) = run.figure();
    (
        run,
        Node {
            width: percent(100),
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: px(GAP_S),
            ..default()
        },
        Pickable::IGNORE,
        children![
            (
                Node {
                    flex_grow: 1.0,
                    flex_basis: px(0),
                    min_width: px(0),
                    ..default()
                },
                Pickable::IGNORE,
                children![bar(run.progress, run.tone())],
            ),
            (
                TimeBarFigure,
                ink,
                UiText,
                Text::new(figure),
                TextLayout::new(Justify::Right, LineBreak::NoWrap),
                TextFont {
                    font_size: FontSize::Px(TEXT),
                    ..default()
                },
                TextColor(Color::NONE),
                Node {
                    min_width: px(FIGURE_MIN_PX),
                    flex_shrink: 0.0,
                    ..default()
                },
                Pickable::IGNORE,
            ),
        ],
    )
}

/// A time-left bar with no figure, for a chip with no room for one: the
/// bar alone, in the same tones.
pub fn time_bar_slim(run: TimeBar) -> impl Bundle {
    (run, bar(run.progress, run.tone()))
}

/// Move each changed [`TimeBar`]'s fill, tone and figure, writing each part
/// only on a difference.
pub(super) fn sync_time_bars(
    q_run: Query<(Entity, &TimeBar), Changed<TimeBar>>,
    q_children: Query<&Children>,
    mut q_bar: Query<(&mut Bar, &mut ThemedMeterTrack)>,
    mut q_fill: Query<&mut ThemedFill, With<BarFill>>,
    mut q_figure: Query<(&mut Text, &mut CellInkType), With<TimeBarFigure>>,
) {
    for (entity, run) in &q_run {
        let tone = run.tone();
        let (figure, ink) = run.figure();
        for part in std::iter::once(entity).chain(q_children.iter_descendants(entity)) {
            if let Ok((mut bar, mut track)) = q_bar.get_mut(part) {
                bar.set_if_neq(Bar(run.progress.clamp(0.0, 1.0)));
                track.set_if_neq(ThemedMeterTrack(tone));
            }
            if let Ok(mut fill) = q_fill.get_mut(part) {
                if fill.color != tone {
                    fill.color = tone;
                }
            }
            if let Ok((mut text, mut figure_ink)) = q_figure.get_mut(part) {
                if text.0 != figure {
                    text.0.clone_from(&figure);
                }
                figure_ink.set_if_neq(ink);
            }
        }
    }
}
