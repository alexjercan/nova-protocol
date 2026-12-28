//! The cinematic title card: where you are, when it is, and one line that
//! makes it matter.
//!
//! Data path: a scenario's `CinematicTitle` action posts a card, and the
//! event-world sync (nova_scenario) writes [`CinematicTitle`] here with the
//! card's age on the scenario's own pause-frozen clock. The card fades in,
//! holds for its authored seconds, and fades out. Nothing has to take it down:
//! a scene that is cancelled, deadlined or torn down simply stops posting, and
//! the card that is already up finishes its own hold.
//!
//! Untagged by `HudTier` for the same reason the skip prompt is: not because a
//! scene drops the HUD level (nothing does - that toggle is the player's), but
//! so the player's own toggle cannot delete a shot's title while the shot keeps
//! running. Untagged means not HUD-managed, so the card outlives the level.
//!
//! The CORNER is authored, not chosen here. Every corner of a Nova screen is
//! spoken for by something at some point (the dialogue box stands across the
//! bottom, the status bar across the top), and only the author of a shot knows which one is
//! free while it plays.

use bevy::prelude::*;
use nova_ui::{
    theme::{ActiveUiTheme, UiColorType},
    widget::{metrics, ThemedRadius, UiText},
};

use crate::prelude::HudKeepOutPanel;

/// The `CinematicTitle` resource, its card and the corner it sits in.
pub mod prelude {
    pub use super::{CinematicTitle, ScreenCorner, TitleCard};
}

/// Which corner of the screen a card sits in.
///
/// Mirrors nova_scenario's `ScreenCornerConfig`, the same split `StoryFeed` and
/// `HudReadouts` make: the HUD cannot depend on the scenario crate.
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

impl ScreenCorner {
    /// Whether this corner hangs its content off the LEFT edge, which is also
    /// the side the accent rule sits on.
    fn is_left(self) -> bool {
        matches!(self, ScreenCorner::TopLeft | ScreenCorner::BottomLeft)
    }

    /// Whether this corner hangs its content off the TOP edge.
    fn is_top(self) -> bool {
        matches!(self, ScreenCorner::TopLeft | ScreenCorner::TopRight)
    }
}

/// One posted title card, as the HUD needs it.
#[derive(Clone, Debug, PartialEq)]
pub struct TitleCard {
    /// Where it sits.
    pub corner: ScreenCorner,
    /// The place, drawn largest.
    pub location: String,
    /// The stamp under it.
    pub date: String,
    /// One line of context. Empty draws no line.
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

/// Marker for the card's root.
#[derive(Component, Debug)]
struct CinematicTitleMarker;

/// Marker for the location line.
#[derive(Component, Debug)]
struct TitleLocation;

/// Marker for the date line.
#[derive(Component, Debug)]
struct TitleDate;

/// Marker for the note line.
#[derive(Component, Debug)]
struct TitleNote;

/// How far the card sits off the screen edges it hangs from: the HUD's screen
/// edge inset, which the target inset keeps too.
const CARD_INSET_X_PX: f32 = metrics::GAP_XL;
const CARD_INSET_TOP_PX: f32 = metrics::GAP_XL;
/// A bottom card stands over the bottom edge's own furniture: the keybind dock
/// (two wrapped rows on a narrow window) and the skip prompt riding on it.
const CARD_INSET_BOTTOM_PX: f32 = 96.0;

/// The accent rule down the card's outer edge.
const CARD_RULE_PX: f32 = 2.0;

/// Seconds the card takes to arrive, and to leave. A card whose authored hold
/// is shorter than the two together never reaches full strength, which is the
/// honest reading of "show this for half a second".
const CARD_FADE_IN_SECS: f32 = 0.6;
const CARD_FADE_OUT_SECS: f32 = 0.9;

/// The cinematic title card.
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
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(metrics::GAP_S),
                padding: UiRect::axes(Val::Px(metrics::GAP_L), Val::Px(metrics::GAP)),
                border: UiRect::left(Val::Px(CARD_RULE_PX)),
                ..default()
            },
            // Unpainted: `sync_cinematic_title` fades the whole card in and out
            // every frame, so it owns the border, the fill and the three line
            // tones together. A theme marker here would fight it for the same
            // components.
            BorderColor::all(Color::NONE),
            BackgroundColor(Color::NONE),
            // The card's fill is a box like the HUD chips, so it takes their
            // themed corner.
            ThemedRadius::control(),
        ))
        .with_children(|card| {
            card.spawn((
                TitleLocation,
                Text::new(""),
                TextFont::from_font_size(20.0),
                UiText,
                TextColor(Color::NONE),
            ));
            card.spawn((
                TitleDate,
                Text::new(""),
                TextFont::from_font_size(12.0),
                UiText,
                TextColor(Color::NONE),
            ));
            card.spawn((
                TitleNote,
                Text::new(""),
                TextFont::from_font_size(11.0),
                UiText,
                TextColor(Color::NONE),
            ));
        });
}

/// How strongly the card draws at this point in its life: in over
/// [`CARD_FADE_IN_SECS`], out over [`CARD_FADE_OUT_SECS`], full in between.
///
/// The two ramps are taken as a MINIMUM rather than as branches, so a hold too
/// short for both simply peaks lower instead of snapping.
fn card_strength(age: f32, seconds: f32) -> f32 {
    let arriving = age / CARD_FADE_IN_SECS;
    let leaving = (seconds - age) / CARD_FADE_OUT_SECS;
    arriving.min(leaving).clamp(0.0, 1.0)
}

/// Place, fill and fade the card.
#[expect(clippy::type_complexity, reason = "one query per marked text line")]
fn sync_cinematic_title(
    title: Res<CinematicTitle>,
    theme: Res<ActiveUiTheme>,
    mut q_card: Query<
        (
            &mut Visibility,
            &mut Node,
            &mut BorderColor,
            &mut BackgroundColor,
        ),
        With<CinematicTitleMarker>,
    >,
    mut q_location: Query<(&mut Text, &mut TextColor), With<TitleLocation>>,
    mut q_date: Query<(&mut Text, &mut TextColor), (With<TitleDate>, Without<TitleLocation>)>,
    mut q_note: Query<
        (&mut Text, &mut TextColor, &mut Node),
        (
            With<TitleNote>,
            Without<TitleLocation>,
            Without<TitleDate>,
            // The root also writes a `Node`; the markers are disjoint but the
            // access checker needs to be told so.
            Without<CinematicTitleMarker>,
        ),
    >,
) {
    let card = title.card.as_ref();
    let strength = card.map_or(0.0, |card| card_strength(card.age, card.seconds));
    for (mut visibility, mut node, mut border, mut background) in &mut q_card {
        let Some(card) = card.filter(|_| strength > 0.0) else {
            *visibility = Visibility::Hidden;
            continue;
        };
        *visibility = Visibility::Inherited;
        let corner = card.corner;
        let inset = Val::Px(CARD_INSET_X_PX);
        (node.left, node.right) = if corner.is_left() {
            (inset, Val::Auto)
        } else {
            (Val::Auto, inset)
        };
        (node.top, node.bottom) = if corner.is_top() {
            (Val::Px(CARD_INSET_TOP_PX), Val::Auto)
        } else {
            (Val::Auto, Val::Px(CARD_INSET_BOTTOM_PX))
        };
        // The rule stays on the OUTER edge and the lines stack against it, so
        // a right-hand card reads as a mirror of a left-hand one rather than
        // as a left-hand one pushed across the screen.
        node.border = if corner.is_left() {
            UiRect::left(Val::Px(CARD_RULE_PX))
        } else {
            UiRect::right(Val::Px(CARD_RULE_PX))
        };
        node.align_items = if corner.is_left() {
            AlignItems::FlexStart
        } else {
            AlignItems::FlexEnd
        };
        *border = BorderColor::all(theme.color_alpha(UiColorType::Accent, strength));
        background.0 = theme.color_alpha(UiColorType::Background, 0.55 * strength);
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
            theme.color(UiColorType::AccentLight),
        );
    }
    for (mut text, mut color) in &mut q_date {
        line(
            &mut text,
            &mut color,
            &card.date,
            theme.color(UiColorType::Accent),
        );
    }
    for (mut text, mut color, mut node) in &mut q_note {
        line(
            &mut text,
            &mut color,
            &card.note,
            theme.color(UiColorType::AccentDark),
        );
        // An authored empty note is "no third line", not a blank one: a text
        // node with no glyphs still takes its line height in the column.
        node.display = if card.note.is_empty() {
            Display::None
        } else {
            Display::Flex
        };
    }
}
