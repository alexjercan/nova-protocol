//! The time-left bar's figure and its in-place moves.

use bevy::prelude::*;

use crate::{
    theme::{config::PHOSPHOR_THEME_ID, UiColorType},
    widget::{
        fixtures::themed_app, time_bar, time_left_text, Bar, BarFill, CellInkType, ThemedFill,
        ThemedMeterTrack, TimeBar, TimeBarFigure,
    },
};

#[test]
fn time_left_reads_seconds_then_minutes_then_hours_rounded_up() {
    assert_eq!(time_left_text(44.2), "45 s");
    assert_eq!(time_left_text(0.0), "0 s");
    assert_eq!(time_left_text(60.0), "1:00");
    assert_eq!(time_left_text(375.0), "6:15");
    assert_eq!(time_left_text(3_725.0), "1:02:05");
}

/// The bar's fraction and tone, its fill's tone, and the figure's text and
/// ink.
fn parts(app: &mut App) -> (f32, UiColorType, UiColorType, String, CellInkType) {
    let world = app.world_mut();
    let (bar, track) = world
        .query::<(&Bar, &ThemedMeterTrack)>()
        .single(world)
        .expect("one bar");
    let (bar, track) = (bar.0, track.0);
    let fill = world
        .query_filtered::<&ThemedFill, With<BarFill>>()
        .single(world)
        .expect("one fill")
        .color;
    let (text, ink) = world
        .query_filtered::<(&Text, &CellInkType), With<TimeBarFigure>>()
        .single(world)
        .expect("one figure");
    (bar, track, fill, text.0.clone(), *ink)
}

#[test]
fn a_time_bar_moves_its_fill_figure_and_tone_in_place_and_reads_a_dash_while_held() {
    let mut app = themed_app(PHOSPHOR_THEME_ID);
    let run = app
        .world_mut()
        .spawn(time_bar(TimeBar {
            progress: 0.25,
            left_secs: Some(45.0),
        }))
        .id();
    app.update();
    assert_eq!(
        parts(&mut app),
        (
            0.25,
            UiColorType::Text,
            UiColorType::Text,
            "45 s".to_string(),
            CellInkType::Body
        )
    );
    *app.world_mut().get_mut::<TimeBar>(run).expect("the run") = TimeBar {
        progress: 0.5,
        left_secs: None,
    };
    app.update();
    assert_eq!(
        parts(&mut app),
        (
            0.5,
            UiColorType::TextMuted,
            UiColorType::TextMuted,
            "-".to_string(),
            CellInkType::Dim
        )
    );
    *app.world_mut().get_mut::<TimeBar>(run).expect("the run") = TimeBar {
        progress: 0.75,
        left_secs: Some(90.0),
    };
    app.update();
    assert_eq!(
        parts(&mut app),
        (
            0.75,
            UiColorType::Text,
            UiColorType::Text,
            "1:30".to_string(),
            CellInkType::Body
        )
    );
}
