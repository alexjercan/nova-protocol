//! The one affordance a cutscene owes the player: a way out, and a way to know
//! there is one.
//!
//! Data path: a scenario's `Cinematic` action starts a skippable scene, and the
//! event-world sync (nova_scenario) writes [`CinematicPrompt`] here. The prompt
//! shows the key while the scene will take it and goes when the scene ends.
//!
//! Not tagged with a `HudTier`: the prompt drives its own visibility from the
//! scene and the binding, and it reads [`HudVisibility`] itself. The player's
//! clean screen hides it like the rest of the HUD. The key still skips.
//!
//! Being outside the HUD's management is also why it has to place itself. The
//! bottom of the screen belongs to the keybind dock, and to the letterbox bar of
//! a title card; the prompt measures both every frame and rides above them (see `keep_the_prompt_clear_of_the_bottom`).

use bevy::prelude::*;
use nova_input::prelude::{InputBindings, InputDeviceType};
use nova_ui::{
    hud::{chip_node, chip_paint, ChipText, ChipTone, CHIP_FONT},
    widget::{metrics, ThemedRadius, UiText},
};

use super::{
    cinematic_title::{low_bar_top_px, LaidOutLowBar},
    comms_panel::OutcomeScreen,
    keybind_dock::{dock_top_px, LaidOutDock},
};
use crate::prelude::{HudKeepOutPanel, HudVisibility};

/// The `CinematicPrompt` resource, and how long its key is held.
pub mod prelude {
    pub use super::{CinematicPrompt, CINEMATIC_PROMPT_SECS, CINEMATIC_SKIP_HOLD_SECS};
}

/// How long the skip key is held before the scene ends. A shorter press is the
/// next message, on the same key.
pub const CINEMATIC_SKIP_HOLD_SECS: f32 = 0.7;

/// Whether a scene is playing right now, and the action whose key leaves it.
///
/// Written every frame by nova_scenario's event-world sync. Lives here rather
/// than in the scenario crate because the HUD cannot depend on nova_scenario -
/// the same split `StoryFeed` and `GameObjectives` make.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct CinematicPrompt {
    /// Whether a scene is playing, skippable or not. The flight controls are
    /// the scene's then, so the keybind dock and the flight instruments are
    /// hidden. False for a scene under an outcome screen: the instruments stay
    /// on show there, and the screen itself hides the dock.
    pub playing: bool,
    /// The input action that skips, or `None` when nothing skippable is
    /// playing.
    pub skip_action: Option<String>,
}

/// Marker for the prompt row.
#[derive(Component, Debug)]
pub(crate) struct CinematicPromptMarker;

/// Marker for the text inside it.
#[derive(Component, Debug)]
struct CinematicPromptText;

/// Bottom-centre, when the bottom of the screen is
/// otherwise empty: the HUD's screen edge inset, the dock's own.
const PROMPT_BOTTOM_PX: f32 = metrics::GAP_XL;

/// The clearance left between the prompt and what it rides above.
const PROMPT_CLEARANCE_PX: f32 = metrics::GAP;

/// Seconds the skip prompt stays visible when a skippable intro starts before
/// fading out so it does not linger across the whole scene. Holding the skip
/// key still works after the prompt hides.
const PROMPT_SHOW_SECS: f32 = 4.0;

/// Smooth fade-out duration after [`PROMPT_SHOW_SECS`].
const PROMPT_FADE_SECS: f32 = 0.6;

/// How long the skip prompt is on screen in all, from the moment the scene can
/// be skipped. The message box stands above the prompt, so a line said before
/// the prompt is gone drops when it goes.
pub const CINEMATIC_PROMPT_SECS: f32 = PROMPT_SHOW_SECS + PROMPT_FADE_SECS;

/// The skip prompt.
pub struct CinematicPromptPlugin;

impl Plugin for CinematicPromptPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CinematicPrompt>();
        app.add_systems(Startup, spawn_cinematic_prompt);
        app.add_systems(
            Update,
            (sync_cinematic_prompt, keep_the_prompt_clear_of_the_bottom)
                .in_set(super::NovaHudSystems),
        );
    }
}

fn spawn_cinematic_prompt(mut commands: Commands) {
    let tone = ChipTone::Amber;
    commands
        .spawn((
            Name::new("CinematicSkipPrompt"),
            CinematicPromptMarker,
            HudKeepOutPanel,
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(PROMPT_BOTTOM_PX),
                left: Val::Percent(50.0),
                // No authored width: the pill hugs whatever the live binding
                // label turns out to be. A fixed 180 px box with a half-width
                // margin centred one particular label and clipped the rest -
                // a pad glyph name or a rebound `RIGHT BRACKET` overflowed it.
                ..chip_node()
            },
            ThemedRadius::control(),
            // Centring the measured box on the screen midline, which is what
            // the hand-computed negative margin was trying to be.
            UiTransform::from_translation(Val2::percent(-50.0, 0.0)),
            chip_paint(tone),
        ))
        .with_children(|prompt| {
            prompt.spawn((
                CinematicPromptText,
                Text::new(""),
                TextFont::from_font_size(CHIP_FONT),
                UiText,
                ChipText::value(tone),
                TextColor(Color::NONE),
            ));
        });
}

/// Show the prompt with the live key during an intro skippable scene, then
/// hide it after its initial display window. Never shown when an outcome
/// overlay is active or when the player has cleared the screen.
///
/// The key is read from the registry every frame rather than snapshotted: a
/// player who rebinds Advance mid-run must not be told the old key.
#[expect(
    clippy::too_many_arguments,
    reason = "ECS queries + optional real clock"
)]
fn sync_cinematic_prompt(
    prompt: Res<CinematicPrompt>,
    bindings: Res<InputBindings>,
    device: Res<InputDeviceType>,
    level: Res<HudVisibility>,
    time: Option<Res<Time<Real>>>,
    q_outcome: Query<(), With<OutcomeScreen>>,
    mut shown_elapsed: Local<Option<f32>>,
    mut q_row: Query<&mut Visibility, With<CinematicPromptMarker>>,
    mut q_text: Query<&mut Text, With<CinematicPromptText>>,
) {
    // Never show the skip prompt during outcome cinematics or once an outcome
    // screen is up.
    let active = prompt.skip_action.is_some() && q_outcome.is_empty();
    let elapsed = if active {
        let dt = time.as_ref().map_or(0.0, |clock| clock.delta_secs());
        let secs = shown_elapsed.get_or_insert(0.0);
        *secs += dt;
        *secs
    } else {
        *shown_elapsed = None;
        0.0
    };
    let within_window = active && elapsed < CINEMATIC_PROMPT_SECS;

    let label = within_window
        .then(|| {
            prompt
                .skip_action
                .as_deref()
                .and_then(|action| bindings.get(action))
                .and_then(|action| action.hint_source(*device))
                .map(|source| source.glyph_label())
        })
        .flatten();
    for mut visibility in &mut q_row {
        *visibility = match label {
            Some(_) if level.shows() => Visibility::Inherited,
            _ => Visibility::Hidden,
        };
    }
    let Some(label) = label else {
        return;
    };
    for mut text in &mut q_text {
        let wanted = format!("HOLD {}  SKIP SCENE", label.to_uppercase());
        if text.0 != wanted {
            text.0 = wanted;
        }
    }
}

/// Ride above the keybind dock and the title card's letterbox bar rather than
/// through them.
///
/// All of them are at the bottom of the screen, so a prompt parked on its own
/// floor prints straight over the verb chips or the black bar. Their heights
/// are MEASURED, not assumed: the dock is as tall as the keycap pictures in it,
/// the bar follows the window, and one that is hidden measures zero, which
/// drops the prompt back to the floor. A rig with no verb to press keeps its
/// slots laid out, so the prompt stays above them.
///
/// A prompt that is up never moves down: the bar can leave a moment before it,
/// and the prompt would jump just before it goes.
///
/// One frame stale by construction - it reads the last layout pass.
fn keep_the_prompt_clear_of_the_bottom(
    q_dock: LaidOutDock,
    q_bar: LaidOutLowBar,
    mut q_row: Query<(&mut Node, &InheritedVisibility), With<CinematicPromptMarker>>,
) {
    let floor = [dock_top_px(&q_dock), low_bar_top_px(&q_bar)]
        .into_iter()
        .flatten()
        .map(|top| top + PROMPT_CLEARANCE_PX)
        .fold(PROMPT_BOTTOM_PX, f32::max);
    for (mut node, visible) in &mut q_row {
        let bottom = match node.bottom {
            Val::Px(now) if visible.get() => Val::Px(floor.max(now)),
            _ => Val::Px(floor),
        };
        if node.bottom != bottom {
            node.bottom = bottom;
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;
    use nova_input::prelude::{ActionBinding, InputSource};

    use super::{super::cinematic_title::LowBarStrip, *};

    #[test]
    fn the_prompt_stands_on_the_black_bar_and_drops_when_both_are_gone() {
        let mut world = World::new();
        let bar = world
            .spawn((
                LowBarStrip,
                ComputedNode {
                    size: Vec2::new(1920.0, 78.0),
                    inverse_scale_factor: 0.5,
                    ..ComputedNode::DEFAULT
                },
                InheritedVisibility::VISIBLE,
            ))
            .id();
        let row = world
            .spawn((
                CinematicPromptMarker,
                Node::default(),
                InheritedVisibility::HIDDEN,
            ))
            .id();
        let on_the_bar = px(39.0 + PROMPT_CLEARANCE_PX);
        for (bar_up, prompt_up, bottom) in [
            (true, false, on_the_bar),
            (true, true, on_the_bar),
            // The bar leaves first: the prompt does not jump.
            (false, true, on_the_bar),
            (false, false, px(PROMPT_BOTTOM_PX)),
        ] {
            for (entity, up) in [(bar, bar_up), (row, prompt_up)] {
                world.entity_mut(entity).insert(if up {
                    InheritedVisibility::VISIBLE
                } else {
                    InheritedVisibility::HIDDEN
                });
            }
            world
                .run_system_once(keep_the_prompt_clear_of_the_bottom)
                .unwrap();
            assert_eq!(world.get::<Node>(row).unwrap().bottom, bottom);
        }
    }

    #[test]
    fn the_players_clean_screen_hides_the_skip_prompt_of_a_running_scene() {
        let mut world = World::new();
        world.init_resource::<InputDeviceType>();
        world.insert_resource(CinematicPrompt {
            playing: true,
            skip_action: Some("skip".into()),
        });
        world.insert_resource(InputBindings::from_actions([ActionBinding::new(
            "skip", "SCENARIO", "Skip",
        )
        .keyboard([InputSource::Keyboard(KeyCode::Enter)])]));
        let row = world
            .spawn((CinematicPromptMarker, Visibility::Hidden))
            .id();

        for (level, shown) in [
            (HudVisibility::On, Visibility::Inherited),
            (HudVisibility::Cinematic, Visibility::Hidden),
            (HudVisibility::On, Visibility::Inherited),
        ] {
            world.insert_resource(level);
            world.run_system_once(sync_cinematic_prompt).unwrap();
            assert_eq!(world.get::<Visibility>(row), Some(&shown), "{level:?}");
        }
    }

    #[test]
    fn outcome_screen_suppresses_skip_prompt() {
        let mut world = World::new();
        world.init_resource::<InputDeviceType>();
        world.insert_resource(HudVisibility::On);
        world.insert_resource(CinematicPrompt {
            playing: true,
            skip_action: Some("skip".into()),
        });
        world.insert_resource(InputBindings::from_actions([ActionBinding::new(
            "skip", "SCENARIO", "Skip",
        )
        .keyboard([InputSource::Keyboard(KeyCode::Enter)])]));
        let row = world
            .spawn((CinematicPromptMarker, Visibility::Hidden))
            .id();
        world.spawn(OutcomeScreen);

        world.run_system_once(sync_cinematic_prompt).unwrap();
        assert_eq!(world.get::<Visibility>(row), Some(&Visibility::Hidden));
    }

    #[test]
    fn skip_prompt_hides_after_initial_display_window() {
        let mut app = App::new();
        app.init_resource::<InputDeviceType>();
        app.insert_resource(HudVisibility::On);
        app.insert_resource(CinematicPrompt {
            playing: true,
            skip_action: Some("skip".into()),
        });
        app.insert_resource(InputBindings::from_actions([ActionBinding::new(
            "skip", "SCENARIO", "Skip",
        )
        .keyboard([InputSource::Keyboard(KeyCode::Enter)])]));
        app.insert_resource(Time::<Real>::default());
        app.add_systems(Update, sync_cinematic_prompt);
        let row = app
            .world_mut()
            .spawn((CinematicPromptMarker, Visibility::Hidden))
            .id();

        app.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(std::time::Duration::from_secs_f32(1.0));
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(row),
            Some(&Visibility::Inherited)
        );

        app.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(std::time::Duration::from_secs_f32(CINEMATIC_PROMPT_SECS));
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(row),
            Some(&Visibility::Hidden)
        );
    }
}
