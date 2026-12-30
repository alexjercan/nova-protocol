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
//! bottom-centre column belongs to the keybind dock; the prompt measures the
//! dock every frame and rides above it, so the two never print through each
//! other (see `keep_the_prompt_clear_of_the_dock`).

use bevy::prelude::*;
use nova_input::prelude::{InputBindings, InputDeviceType};
use nova_ui::{
    hud::{chip_node, chip_paint, ChipText, ChipTone, CHIP_FONT},
    widget::{metrics, ThemedRadius, UiText},
};

use super::keybind_dock::{dock_top_px, LaidOutDock};
use crate::prelude::{HudKeepOutPanel, HudVisibility};

/// The `CinematicPrompt` resource, and how long its key is held.
pub mod prelude {
    pub use super::{CinematicPrompt, CINEMATIC_SKIP_HOLD_SECS};
}

/// How long the skip key is held before the scene ends. A shorter press is the
/// next message, on the same key.
pub const CINEMATIC_SKIP_HOLD_SECS: f32 = 0.7;

/// Whether a scene the player may leave is playing right now, and the action
/// whose key leaves it.
///
/// Written every frame by nova_scenario's event-world sync. Lives here rather
/// than in the scenario crate because the HUD cannot depend on nova_scenario -
/// the same split `StoryFeed` and `GameObjectives` make.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct CinematicPrompt {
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

/// The clearance left between the keybind dock and the prompt riding above it.
const PROMPT_DOCK_GAP_PX: f32 = metrics::GAP;

/// The skip prompt.
pub struct CinematicPromptPlugin;

impl Plugin for CinematicPromptPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CinematicPrompt>();
        app.add_systems(Startup, spawn_cinematic_prompt);
        app.add_systems(
            Update,
            (sync_cinematic_prompt, keep_the_prompt_clear_of_the_dock)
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

/// Show the prompt with the live key while a skippable scene runs, unless the
/// player has cleared the screen.
///
/// The key is read from the registry every frame rather than snapshotted: a
/// player who rebinds Advance mid-run must not be told the old key.
fn sync_cinematic_prompt(
    prompt: Res<CinematicPrompt>,
    bindings: Res<InputBindings>,
    device: Res<InputDeviceType>,
    level: Res<HudVisibility>,
    mut q_row: Query<&mut Visibility, With<CinematicPromptMarker>>,
    mut q_text: Query<&mut Text, With<CinematicPromptText>>,
) {
    // The source on the device the player pressed last, else the other
    // device's: `cinematic_skip` ships a pad default, and a rebind can empty
    // the keyboard column while leaving the action perfectly reachable.
    // Reading `keyboard` alone told a pad player to press ENTER, and hid the
    // prompt entirely for a keyboardless binding whose skip still fired.
    let label = prompt
        .skip_action
        .as_deref()
        .and_then(|action| bindings.get(action))
        .and_then(|action| action.hint_source(*device))
        .map(|source| source.glyph_label());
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

/// Ride above the keybind dock rather than through it.
///
/// Both surfaces are bottom-centre and the dock is the taller of the two, so a
/// prompt parked on its own floor prints straight over the verb chips. The
/// dock's height is MEASURED, not assumed: the row is as tall as the keycap
/// pictures in it, and a dock that is hidden or has no flight rig measures
/// zero, which drops the prompt back to the floor. A rig with no verb to press
/// keeps its slots laid out, so the prompt stays above them.
///
/// One frame stale by construction - it reads the last layout pass. That is
/// invisible here, because control is suspended for the scene the prompt is
/// offering to leave, so the dock's contents are not changing under it.
fn keep_the_prompt_clear_of_the_dock(
    q_dock: LaidOutDock,
    mut q_row: Query<&mut Node, With<CinematicPromptMarker>>,
) {
    let bottom =
        Val::Px(dock_top_px(&q_dock).map_or(PROMPT_BOTTOM_PX, |top| top + PROMPT_DOCK_GAP_PX));
    for mut node in &mut q_row {
        if node.bottom != bottom {
            node.bottom = bottom;
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;
    use nova_input::prelude::{ActionBinding, InputSource};

    use super::*;

    #[test]
    fn the_players_clean_screen_hides_the_skip_prompt_of_a_running_scene() {
        let mut world = World::new();
        world.init_resource::<InputDeviceType>();
        world.insert_resource(CinematicPrompt {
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
}
