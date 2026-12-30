//! The top-third cinematic intro title card: scenario title, eyebrow/date, and
//! optional short tip/subtitle during opening cinematics.
//!
//! Data path: a scenario's `CinematicTitle` action posts a card, and the
//! event-world sync (nova_scenario) writes [`CinematicTitle`] here with the
//! card's age on the scenario's own pause-frozen clock. The card sits at the
//! top third of the screen (never colliding with the bottom dialogue box),
//! fades in, holds for its authored seconds, and clears cleanly.
//!
//! Untagged by `HudTier`, so the player's own HUD toggle cannot delete a shot's
//! title while the shot keeps running.

use bevy::prelude::*;
use nova_sound::prelude::{PlaySound, SoundBank, SoundCategoryType, UiSfx};
use nova_ui::{
    theme::{ActiveUiTheme, UiColorType},
    widget::{metrics, UiText},
};

use crate::prelude::HudKeepOutPanel;

/// The `CinematicTitle` resource, its card and the corner it sits in.
pub mod prelude {
    pub use super::{CinematicTitle, ScreenCorner, TitleCard};
}

/// Which corner of the screen a card is authored for (kept for scenario
/// compatibility; the top-third intro band always anchors to the top third so
/// it never collides with the bottom dialogue box).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScreenCorner {
    /// Under the status bar, above everything else. The default free corner.
    #[default]
    TopLeft,
    /// Opposite the status bar's version stamp.
    TopRight,
    /// Beside the dialogue box - free only in a scene with no dialogue.
    BottomLeft,
    /// Free unless a scene has put something there.
    BottomRight,
}

/// One posted title card, as the HUD needs it.
#[derive(Clone, Debug, PartialEq)]
pub struct TitleCard {
    /// Authored corner (retained on the scenario schema).
    pub corner: ScreenCorner,
    /// The title / place, drawn largest.
    pub location: String,
    /// The eyebrow / subtitle line above or under it.
    pub date: String,
    /// Optional short tip or context line. Empty draws no line.
    pub note: String,
    /// Seconds since the card was posted, on the scenario's pause-frozen
    /// clock: a card holds through a pause rather than bleeding away behind
    /// the menu.
    pub age: f32,
    /// The authored hold, fades included.
    pub seconds: f32,
}

/// The card on screen right now, or `None`.
///
/// Written every frame by nova_scenario's event-world sync. Lives here rather
/// than in the scenario crate because the HUD cannot depend on nova_scenario -
/// the same split `StoryFeed` and `GameObjectives` make.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct CinematicTitle {
    /// The live card.
    pub card: Option<TitleCard>,
}

/// Marker for the top-third intro card's root band.
#[derive(Component, Debug)]
struct CinematicTitleMarker;

/// Marker for the inner accent-bordered text column.
#[derive(Component, Debug)]
struct TitleAccentColumn;

/// Marker for the title / location line.
#[derive(Component, Debug)]
struct TitleLocation;

/// Marker for the eyebrow / date line.
#[derive(Component, Debug)]
struct TitleDate;

/// Marker for the optional tip / note line.
#[derive(Component, Debug)]
struct TitleNote;

/// Left accent rule width on the top-third intro card.
const CARD_RULE_PX: f32 = 4.0;

/// Seconds the card takes to arrive, and to leave. A card whose authored hold
/// is shorter than the two together never reaches full strength.
const CARD_FADE_IN_SECS: f32 = 0.5;
const CARD_FADE_OUT_SECS: f32 = 0.7;

/// The top-third cinematic intro title card.
pub struct CinematicTitlePlugin;

impl Plugin for CinematicTitlePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CinematicTitle>();
        app.add_systems(Startup, spawn_cinematic_title);
        app.add_systems(Update, sync_cinematic_title.in_set(super::NovaHudSystems));
    }
}

fn spawn_cinematic_title(mut commands: Commands) {
    commands
        .spawn((
            Name::new("CinematicTitleCard"),
            CinematicTitleMarker,
            HudKeepOutPanel,
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(0.0),
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                padding: UiRect {
                    left: Val::Px(48.0),
                    right: Val::Px(48.0),
                    top: Val::Px(28.0),
                    bottom: Val::Px(24.0),
                },
                border: UiRect::bottom(Val::Px(1.0)),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexStart,
                ..default()
            },
            BorderColor::all(Color::NONE),
            BackgroundColor(Color::NONE),
        ))
        .with_children(|band| {
            band.spawn((
                Name::new("CinematicTitleContent"),
                TitleAccentColumn,
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(metrics::GAP_S),
                    padding: UiRect::left(Val::Px(18.0)),
                    border: UiRect::left(Val::Px(CARD_RULE_PX)),
                    max_width: Val::Px(840.0),
                    ..default()
                },
                BorderColor::all(Color::NONE),
            ))
            .with_children(|card| {
                card.spawn((
                    TitleDate,
                    Text::new(""),
                    TextFont::from_font_size(13.0),
                    UiText,
                    TextColor(Color::NONE),
                ));
                card.spawn((
                    TitleLocation,
                    Text::new(""),
                    TextFont::from_font_size(38.0),
                    UiText,
                    TextColor(Color::NONE),
                ));
                card.spawn((
                    TitleNote,
                    Text::new(""),
                    TextFont::from_font_size(15.0),
                    UiText,
                    TextColor(Color::NONE),
                ));
            });
        });
}

/// How strongly the card draws at this point in its life: in over
/// [`CARD_FADE_IN_SECS`], out over [`CARD_FADE_OUT_SECS`], full in between.
fn card_strength(age: f32, seconds: f32) -> f32 {
    let arriving = age / CARD_FADE_IN_SECS;
    let leaving = (seconds - age) / CARD_FADE_OUT_SECS;
    arriving.min(leaving).clamp(0.0, 1.0)
}

/// Place, fill, fade, and voice the top-third intro title card.
#[expect(clippy::type_complexity, reason = "one query per marked text line")]
#[expect(clippy::too_many_arguments, reason = "ECS system queries + audio bank")]
fn sync_cinematic_title(
    mut commands: Commands,
    title: Res<CinematicTitle>,
    theme: Res<ActiveUiTheme>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut last_voiced: Local<Option<(String, String)>>,
    mut q_card: Query<
        (&mut Visibility, &mut BorderColor, &mut BackgroundColor),
        With<CinematicTitleMarker>,
    >,
    mut q_accent: Query<&mut BorderColor, (With<TitleAccentColumn>, Without<CinematicTitleMarker>)>,
    mut q_location: Query<(&mut Text, &mut TextColor), With<TitleLocation>>,
    mut q_date: Query<
        (&mut Text, &mut TextColor, &mut Node),
        (
            With<TitleDate>,
            Without<TitleLocation>,
            Without<CinematicTitleMarker>,
        ),
    >,
    mut q_note: Query<
        (&mut Text, &mut TextColor, &mut Node),
        (
            With<TitleNote>,
            Without<TitleLocation>,
            Without<TitleDate>,
            Without<CinematicTitleMarker>,
        ),
    >,
) {
    let card = title.card.as_ref();
    let strength = card.map_or(0.0, |card| card_strength(card.age, card.seconds));

    // Voice a newly posted intro card once; clear the latch when the card ends.
    match card {
        Some(card) => {
            let key = (card.location.clone(), card.date.clone());
            if last_voiced.as_ref() != Some(&key) {
                *last_voiced = Some(key);
                if let Some(bank) = bank.as_ref() {
                    commands.trigger(PlaySound::ui(
                        bank.get(UiSfx::ScenarioIntro),
                        SoundCategoryType::Objective,
                    ));
                }
            }
        }
        None => {
            *last_voiced = None;
        }
    }

    for (mut visibility, mut border, mut background) in &mut q_card {
        if card.is_none() || strength <= 0.0 {
            *visibility = Visibility::Hidden;
            continue;
        }
        *visibility = Visibility::Inherited;
        *border = BorderColor::all(theme.color_alpha(UiColorType::Accent, 0.25 * strength));
        background.0 = Color::srgba(0.0, 0.0, 0.0, 0.84 * strength);
    }
    for mut rule in &mut q_accent {
        *rule = BorderColor::all(theme.color_alpha(UiColorType::Accent, strength));
    }

    let Some(card) = card else {
        return;
    };
    let line = |text: &mut Text, color: &mut TextColor, wanted: &str, base: Color| {
        if text.0 != wanted {
            text.0 = wanted.to_string();
        }
        color.0 = base.with_alpha(strength);
    };
    for (mut text, mut color) in &mut q_location {
        line(
            &mut text,
            &mut color,
            &card.location,
            theme.color(UiColorType::Text),
        );
    }
    for (mut text, mut color, mut node) in &mut q_date {
        line(
            &mut text,
            &mut color,
            &card.date,
            theme.color(UiColorType::Accent),
        );
        node.display = if card.date.is_empty() {
            Display::None
        } else {
            Display::Flex
        };
    }
    for (mut text, mut color, mut node) in &mut q_note {
        line(
            &mut text,
            &mut color,
            &card.note,
            theme.color(UiColorType::TextBody),
        );
        node.display = if card.note.is_empty() {
            Display::None
        } else {
            Display::Flex
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_strength_fades_in_holds_and_fades_out() {
        assert_eq!(card_strength(0.0, 4.0), 0.0);
        assert!((card_strength(0.25, 4.0) - 0.5).abs() < 1e-4);
        assert_eq!(card_strength(1.5, 4.0), 1.0);
        assert!(card_strength(3.65, 4.0) < 1.0);
        assert_eq!(card_strength(4.0, 4.0), 0.0);
    }
}
