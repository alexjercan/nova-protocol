//! The lesson cue card: the lesson on the queue's card, bottom right, over
//! the flight HUD and the TAB interface.
//!
//! The card draws the lesson's title, its body and a live binding row per
//! action, and a `done` tag once the lesson completes. It shows in flight and
//! over the interface, and hides behind the pause menu, the NOVA COMMANDS
//! modal and the cinematic HUD; hidden, it does not age (see
//! [`LessonCueQueue::advance`]). Clicks pass through it to what lies under
//! it, so a card over the interface never takes a press meant for a button.

use bevy::prelude::*;
use nova_gameplay::prelude::*;
use nova_hud::prelude::{HudVisibility, NovaHudAssets};
use nova_input::prelude::InputBindings;
use nova_training::prelude::*;
use nova_ui::{
    layer::LESSON_CUE_Z,
    theme::UiColorType,
    widget::{
        metrics::{GAP, GAP_L},
        panel, tag, text, TextRole, ThemedRadius, ThemedText, UiText,
    },
};

use super::LessonCueSystems;
use crate::training::spawn_binding_row;

/// The card's `Name`: what a walk looks the card up by.
pub const LESSON_CUE_CARD_NAME: &str = "Lesson Cue Card";

/// The `done` tag's `Name`, on the card of a completed lesson.
pub const LESSON_CUE_DONE_NAME: &str = "Lesson Cue Done";

/// The card's width, in logical pixels: the body's 45 words in about eight
/// lines.
const CARD_W: f32 = 340.0;

/// The card's distance from the right edge.
const CARD_RIGHT: f32 = 16.0;

/// The card's distance from the bottom edge: above the save status chip in
/// flight and above the Ship pane's bottom button row.
const CARD_BOTTOM: f32 = 96.0;

/// Marks the card root, with the lesson it draws.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct LessonCueCard {
    /// The lesson on the card.
    pub lesson: LessonId,
    /// Whether it is drawn completed.
    pub done: bool,
}

/// What the card on screen was drawn from, so it is rebuilt only when the
/// lesson or its done state changes.
#[derive(Resource, Default, Debug)]
pub(crate) struct LessonCueDrawn(Option<(LessonId, bool)>);

/// Add the card systems in [`LessonCueSystems::Card`].
pub(crate) fn add_card(app: &mut App) {
    app.add_systems(
        Update,
        (advance_the_card, draw_the_card, pass_clicks_through)
            .chain()
            .in_set(LessonCueSystems::Card),
    );
}

/// Whether the card may show now: in flight or over the interface, with the
/// full HUD.
fn card_visible(pause: Option<&State<PauseStates>>, hud: Option<&HudVisibility>) -> bool {
    let pane_or_flight = pause
        .is_none_or(|pause| matches!(pause.get(), PauseStates::Unpaused | PauseStates::Interface));
    pane_or_flight && hud.is_none_or(|hud| *hud == HudVisibility::On)
}

/// Age the card by the real frame time: the interface stops the game
/// clocks, and a card read over it still ages.
fn advance_the_card(
    time: Res<Time<Real>>,
    pause: Option<Res<State<PauseStates>>>,
    hud: Option<Res<HudVisibility>>,
    mut queue: ResMut<LessonCueQueue>,
    mut progress: ResMut<TrainingProgress>,
) {
    let visible = card_visible(pause.as_deref(), hud.as_deref());
    queue.advance(time.delta_secs(), visible, &mut progress);
}

/// Rebuild the card when its lesson or its done state changes, and show it
/// only while [`card_visible`] holds.
#[expect(
    clippy::too_many_arguments,
    reason = "one Bevy system parameter per resource the card reads"
)]
fn draw_the_card(
    mut commands: Commands,
    queue: Res<LessonCueQueue>,
    catalog: Option<Res<TrainingCatalog>>,
    bindings: Option<Res<InputBindings>>,
    hud_assets: Option<Res<NovaHudAssets>>,
    pause: Option<Res<State<PauseStates>>>,
    hud: Option<Res<HudVisibility>>,
    mut drawn: ResMut<LessonCueDrawn>,
    mut cards: Query<(Entity, &mut Visibility), With<LessonCueCard>>,
) {
    let wanted = queue
        .showing()
        .map(|cue| (cue.lesson.clone(), cue.done_secs.is_some()));
    if wanted != drawn.0 || (wanted.is_some() && cards.is_empty()) {
        for (card, _) in &cards {
            commands.entity(card).despawn();
        }
        let lesson = wanted
            .as_ref()
            .and_then(|(id, _)| catalog.as_deref().and_then(|catalog| catalog.get(id)));
        if let (Some((_, done)), Some(lesson)) = (&wanted, lesson) {
            let glyphs = hud_assets.as_deref().map(|assets| &assets.key_glyphs);
            spawn_card(&mut commands, lesson, *done, bindings.as_deref(), glyphs);
        }
        drawn.0 = wanted;
        return;
    }
    let shown = if card_visible(pause.as_deref(), hud.as_deref()) {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for (_, mut visibility) in &mut cards {
        visibility.set_if_neq(shown);
    }
}

/// Spawn the card for `lesson`, hidden until [`draw_the_card`] shows it.
fn spawn_card(
    commands: &mut Commands,
    lesson: &Lesson,
    done: bool,
    bindings: Option<&InputBindings>,
    glyphs: Option<&nova_hud::prelude::KeyGlyphs>,
) {
    commands
        .spawn((
            Name::new(LESSON_CUE_CARD_NAME),
            LessonCueCard {
                lesson: lesson.id.clone(),
                done,
            },
            Node {
                position_type: PositionType::Absolute,
                right: px(CARD_RIGHT),
                bottom: px(CARD_BOTTOM),
                width: px(CARD_W),
                max_width: percent(40),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(px(GAP_L)),
                row_gap: px(GAP),
                border: UiRect::all(px(nova_ui::theme::BORDER_W)),
                ..default()
            },
            panel(),
            ThemedRadius::panel(),
            GlobalZIndex(LESSON_CUE_Z),
            Pickable::IGNORE,
            Visibility::Hidden,
            DespawnOnExit(GameStates::Playing),
        ))
        .with_children(|card| {
            card.spawn((
                Name::new("Lesson Cue Head"),
                Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::SpaceBetween,
                    column_gap: px(GAP),
                    ..default()
                },
            ))
            .with_children(|head| {
                head.spawn((
                    Name::new(format!("Lesson Cue: {}", lesson.id)),
                    text(&lesson.title, TextRole::Heading),
                ));
                if done {
                    head.spawn((
                        Name::new(LESSON_CUE_DONE_NAME),
                        tag("done", UiColorType::Nominal),
                    ));
                }
            });
            card.spawn((
                Name::new("Lesson Cue Body"),
                UiText,
                Text::new(lesson.body.clone()),
                TextFont {
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
                TextColor(Color::NONE),
                ThemedText::new(UiColorType::TextBody),
            ));
            for action in &lesson.actions {
                spawn_binding_row(card, action, bindings, glyphs);
            }
        });
}

/// Every node of the card lets clicks through, not only its root: a text
/// or a chip under the pointer would otherwise take the press.
fn pass_clicks_through(
    mut commands: Commands,
    cards: Query<Entity, With<LessonCueCard>>,
    children: Query<&Children>,
    pickable: Query<&Pickable>,
) {
    for card in &cards {
        for node in children.iter_descendants(card) {
            let passes = pickable
                .get(node)
                .is_ok_and(|pickable| !pickable.should_block_lower && !pickable.is_hoverable);
            if !passes {
                commands.entity(node).insert(Pickable::IGNORE);
            }
        }
    }
}
