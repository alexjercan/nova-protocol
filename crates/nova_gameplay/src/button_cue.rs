//! The voice of every button and amount row: the press cue, the hover tick
//! and the amount row's detent tick.
//!
//! One owner, so a new button or amount row is heard without opting in. The cue a press plays
//! is a property of the BUTTON, read off its
//! [`ButtonCueType`](nova_ui::widget::ButtonCueType), not of its label:
//! matching on text would put "Back to Main Menu" in the wrong voice the first
//! time someone renames it.
//!
//! This lives here rather than in `nova_ui` because `nova_ui` has no sound bank:
//! the sounds are the one thing it cannot depend on. It is not in `nova_sound`
//! either, because the engine does not know what a button is.

use bevy::{
    picking::{
        hover::Hovered,
        pointer::{PointerLocation, PointerPressState},
    },
    prelude::*,
    ui::InteractionDisabled,
    ui_widgets::{Activate, Button},
};
use nova_sound::prelude::{PlaySound, SoundBank, SoundCategoryType, UiSfx};
use nova_ui::widget::{AmountDetentCrossed, ButtonCueMute, ButtonCueType};

/// Glob-import surface: `use nova_gameplay::button_cue::prelude::*`.
pub mod prelude {
    pub use super::{
        play_menu_back, play_menu_deny, play_menu_focus, play_menu_select, ButtonCuePlugin,
        ButtonCueSystems,
    };
}

/// The button voice's systems: today the hover tick, the one cue that is not
/// an observer.
///
/// Runs in `Update` with no ordering constraint inside that schedule, and the
/// absence is the statement: the tick reads `Hovered`, which bevy's picking
/// writes back in `PreUpdate`, and it raises a voice the engine's
/// `SoundSystems` pass mixes in `PostUpdate`. Both edges are schedule
/// boundaries, so nothing in `Update` can come between them.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ButtonCueSystems;

/// Plays every button's press cue and hover tick, and every amount row's
/// detent tick.
/// [`NovaGameplayPlugin`](crate::plugin::NovaGameplayPlugin) adds it; a test
/// rig that hears cues without the gameplay layer adds it alone.
pub struct ButtonCuePlugin;

impl Plugin for ButtonCuePlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(on_button_activate);
        app.add_observer(on_amount_detent_crossed);
        app.add_systems(Update, play_button_focus_cue.in_set(ButtonCueSystems));
    }
}

/// Play the interface click, if the sound bank has loaded. For a gesture with
/// no button under it, and for a [`ButtonCueType::Owned`] handler.
pub fn play_menu_select(commands: &mut Commands, bank: Option<&SoundBank<UiSfx>>) {
    if let Some(bank) = bank {
        commands.trigger(PlaySound::ui(
            bank.get(UiSfx::MenuSelect),
            SoundCategoryType::UiClick,
        ));
    }
}

/// Play the panel-pop cue, if the sound bank has loaded. For a back-out key
/// with no button to press.
pub fn play_menu_back(commands: &mut Commands, bank: Option<&SoundBank<UiSfx>>) {
    if let Some(bank) = bank {
        commands.trigger(PlaySound::ui(
            bank.get(UiSfx::MenuBack),
            SoundCategoryType::UiClick,
        ));
    }
}

/// Play the refusal buzz, if the sound bank has loaded. For a
/// [`ButtonCueType::Owned`] handler whose press was refused, in place of the
/// click.
pub fn play_menu_deny(commands: &mut Commands, bank: Option<&SoundBank<UiSfx>>) {
    if let Some(bank) = bank {
        commands.trigger(PlaySound::ui(
            bank.get(UiSfx::EditorDeny),
            SoundCategoryType::UiError,
        ));
    }
}

/// Play the tick of arriving on a button, if the sound bank has loaded. For a
/// list that the arrow keys step through; the pointer has its own.
pub fn play_menu_focus(commands: &mut Commands, bank: Option<&SoundBank<UiSfx>>) {
    if let Some(bank) = bank {
        commands.trigger(PlaySound::ui(
            bank.get(UiSfx::MenuFocus),
            SoundCategoryType::UiTick,
        ));
    }
}

/// Play the press cue of an accepted activation.
///
/// Global, so it runs before the button's own `.observe` handler and a handler
/// that despawns the button cannot lose the cue. The disabled check covers an
/// `Activate` triggered directly: the widget itself never raises one on a
/// disabled button. A missing [`SoundBank`] (assets not loaded) is silence.
fn on_button_activate(
    activate: On<Activate>,
    q_button: Query<
        (Option<&ButtonCueType>, Option<&ButtonCueMute>),
        (With<Button>, Without<InteractionDisabled>),
    >,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    let Ok((cue, mute)) = q_button.get(activate.entity) else {
        return;
    };
    if mute.is_some_and(|mute| mute.0) {
        return;
    }
    match cue.copied().unwrap_or_default() {
        ButtonCueType::Select => play_menu_select(&mut commands, bank.as_deref()),
        ButtonCueType::Back => play_menu_back(&mut commands, bank.as_deref()),
        ButtonCueType::Owned => {}
    }
}

/// Tick when a player move takes an amount row onto a new detent: the field,
/// the slider or the wheel. Global, like the press cue, so a row whose caller
/// plays nothing of its own is still heard. A missing [`SoundBank`] is
/// silence.
fn on_amount_detent_crossed(
    _crossed: On<AmountDetentCrossed>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    if let Some(bank) = bank {
        commands.trigger(PlaySound::ui(
            bank.get(UiSfx::UiTick),
            SoundCategoryType::UiTick,
        ));
    }
}

/// Tick when the cursor ARRIVES on a button.
///
/// A system on `Changed<Hovered>` rather than an observer, because `Hovered` is
/// written over a live component, so there is no `Add` to hang a cue on. Rising
/// edge only - leaving a button is silent, or a sweep across a column would
/// fire twice per button. One tick a frame however many rise: `Hovered` also
/// lights an ancestor, so a chip inside a row rises with its row.
///
/// Only a free pointer that moved this frame arrives. A row rebuilt or scrolled
/// under a still pointer rises too, and an orbit drag sweeps across every blip
/// in its way, and neither gesture is aimed at a button.
///
/// A DISABLED button is silent. It cannot be pressed, so a tick that says
/// "you are on something" would be a lie, and the greyed paint is already the
/// honest answer. A [`ButtonCueMute`] button is silent because its owner says so.
fn play_button_focus_cue(
    q_hovered: Query<
        (&Hovered, Has<InteractionDisabled>, Option<&ButtonCueMute>),
        (With<Button>, Changed<Hovered>),
    >,
    q_pointer: Query<(Ref<PointerLocation>, &PointerPressState)>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    if !q_pointer
        .iter()
        .any(|(location, press)| location.is_changed() && !press.is_any_pressed())
    {
        return;
    }
    if q_hovered.iter().any(|(hovered, disabled, mute)| {
        hovered.get() && !disabled && !mute.is_some_and(|mute| mute.0)
    }) {
        play_menu_focus(&mut commands, bank.as_deref());
    }
}
