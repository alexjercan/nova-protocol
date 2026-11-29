//! The Settings panel: the tab bar and body spawned by both the main menu and
//! the pause overlay, the rebind capture, and the persistence systems.
//!
//! The body is RECONCILED, not built once. Four tabs share one container and
//! [`refresh_settings_tab`] fills it from the live resources, so a rebind, a
//! tab press or a loaded store all reach the screen through the same path.

use bevy::{
    prelude::*,
    ui::InteractionDisabled,
    ui_widgets::{
        observe, Activate, Slider, SliderRange, SliderStep, SliderValue, TrackClick, ValueChange,
    },
};
use nova_events::prelude::EntityId;
use nova_gameplay::prelude::*;
use nova_hud::prelude::{KeyGlyphs, NovaHudAssets, RibbonModeType};
use nova_input::prelude::*;
use nova_ship::prelude::{
    SpaceshipMiningInputBinding, SpaceshipRailgunInputBinding, SpaceshipThrusterInputBinding,
    SpaceshipTorpedoInputBinding, SpaceshipTurretInputBinding,
};
use nova_sound::prelude::*;
use nova_ui::{
    screen::{footer_back_slot, scroll_bar, scroll_column, scroll_viewport},
    theme::{GameUiThemes, SelectedUiTheme, UiColorType, UiThemeDiagnostic},
    widget::{
        action_row, button_stack, divider, group_stack,
        metrics::{GAP, GAP_L, GAP_S},
        segmented_container, segmented_container_wrapping, segmented_option, segmented_option_fit,
        slider_track, text, ButtonCueType, ButtonSpec, ButtonValue, ButtonVariant, Selected,
        TextRole, ThemedImageTint, ThemedText, UiText,
    },
};
use serde::{Deserialize, Serialize};

use crate::widgets::{button_slot, close_screen, MAIN_SLOT_W, SIDE_SLOT_W};

/// How wide the Settings panel grows, as a percentage of the window.
///
/// The panel is the same layout from both entry points, and both are read at
/// whatever size the player has. A fixed width did not overflow a narrower
/// window - the panel is a flex ITEM, so at 500 px the 620 px panel measured
/// 500, squeezed edge to edge with no gutter and with the keybind rows' label
/// column paying for it. A width nobody chose is not a layout, and a squeeze
/// that runs out of label to give is a real overflow one window narrower, so
/// the panel asks for a share of the window and caps it at
/// [`SETTINGS_PANEL_MAX_W`].
///
/// A percentage rather than the native floor alone (`nova_core`'s
/// `MIN_WINDOW_WIDTH`), because a canvas in a narrow page column obeys no
/// resize constraint of ours.
pub const SETTINGS_PANEL_WIDTH_PCT: f32 = 92.0;

/// The widest the Settings panel is allowed to become, in logical pixels.
///
/// Wide enough for the Controls groups, [`MOUSE_GROUP`] among them, to sit on
/// one line of compact chips, and for a keybind label plus its two chip
/// columns. A cap rather than a target: on a desk monitor
/// [`SETTINGS_PANEL_WIDTH_PCT`] of the window would be a settings panel most
/// of a screen wide.
pub const SETTINGS_PANEL_MAX_W: f32 = 720.0;

/// The label column every row on every tab shares, so the controls down a tab
/// start on one vertical line.
pub(crate) const SETTING_LABEL_W: f32 = 140.0;

/// How tall the Settings panel is, in logical pixels.
///
/// FIXED, so the panel does not resize under the pointer when a tab with fewer
/// rows opens; the body scrolls instead. [`SETTINGS_PANEL_MAX_H_PCT`] is what
/// keeps it on a short display.
pub const SETTINGS_PANEL_H: f32 = 560.0;

/// The share of the window height the Settings panel may take.
pub const SETTINGS_PANEL_MAX_H_PCT: f32 = 92.0;

/// Marker for the main-menu Settings panel, toggled by the Settings button.
#[derive(Component)]
pub(crate) struct SettingsPanel;

/// Marker for the pause-menu Settings panel (the same modal reached from the
/// pause overlay, user note 2026-07-16), toggled by the pause Settings button.
#[derive(Component)]
pub(crate) struct PauseSettingsPanel;

pub(crate) fn on_settings(
    _activate: On<Activate>,
    mut panel: Single<&mut Visibility, With<SettingsPanel>>,
) {
    **panel = match **panel {
        Visibility::Hidden => Visibility::Visible,
        _ => Visibility::Hidden,
    };
}

pub(crate) fn on_settings_back(
    _activate: On<Activate>,
    mut panel: Single<&mut Visibility, With<SettingsPanel>>,
) {
    close_screen(&mut panel);
}

/// One row of the Audio tab: which mixer track its slider moves.
///
/// The tab is four of these, so adding a track is a variant plus its resource
/// rather than another hand-wired slider.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum VolumeChannel {
    /// Everything, through bevy's `GlobalVolume`.
    Master,
    /// UI chrome.
    Interface,
    /// Every sound in the world - the ship, the guns, the explosions. Labelled
    /// "Effects"; it moves `WorldVolume`, the name the store keeps.
    World,
    /// Background music, the music deck's bus.
    Music,
}

impl VolumeChannel {
    /// The rows, top to bottom. Master first: it is the one every player
    /// reaches for.
    pub(crate) const ALL: [Self; 4] = [Self::Master, Self::Interface, Self::World, Self::Music];

    /// What the row reads.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Master => "Master",
            Self::Interface => "Interface",
            Self::World => "Effects",
            Self::Music => "Music",
        }
    }
}

/// One track's live level, `0.0..=1.0`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AudioLevels {
    master: f32,
    interface: f32,
    world: f32,
    music: f32,
}

impl AudioLevels {
    fn of(self, channel: VolumeChannel) -> f32 {
        match channel {
            VolumeChannel::Master => self.master,
            VolumeChannel::Interface => self.interface,
            VolumeChannel::World => self.world,
            VolumeChannel::Music => self.music,
        }
    }
}

/// A volume [`Slider`] entity (bevy's headless slider widget), tagged with the
/// track it moves so the change observer and the label sync can find it.
#[derive(Component)]
pub(crate) struct VolumeSlider(pub(crate) VolumeChannel);

/// The "72%" readout beside one volume slider.
#[derive(Component)]
pub(crate) struct VolumeLabel(pub(crate) VolumeChannel);

/// A mouse-sensitivity [`Slider`], tagged with the path it moves. Its value is
/// the PERCENTAGE; the raw engine gain behind it is what
/// [`on_sensitivity_slider_change`] writes.
#[derive(Component)]
pub(crate) struct SensitivitySlider(pub(crate) MousePath);

/// The "200%" readout beside one sensitivity slider.
#[derive(Component)]
pub(crate) struct SensitivityLabel(pub(crate) MousePath);

/// Format a whole percentage as its readout.
pub(crate) fn percent_label(percent: f32) -> String {
    format!("{}%", percent.round() as i32)
}

/// Format a linear volume factor as a whole-percent label.
pub(crate) fn volume_label(value: f32) -> String {
    percent_label(value.clamp(0.0, 1.0) * 100.0)
}

/// One page of the settings panel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SettingsTabKind {
    /// Master volume.
    #[default]
    Audio,
    /// The quality preset, the window mode and the focus pause.
    Graphics,
    /// Every rebindable action, plus the fixed system chords.
    Controls,
    /// The UI theme and the two optional menu cards.
    Interface,
}

impl SettingsTabKind {
    /// The tabs, in bar order.
    pub(crate) const ALL: [Self; 4] =
        [Self::Audio, Self::Graphics, Self::Controls, Self::Interface];

    /// What the tab button reads.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Audio => "Audio",
            Self::Graphics => "Graphics",
            Self::Controls => "Controls",
            Self::Interface => "Interface",
        }
    }
}

/// The open tab. Deliberately NOT reset when the panel opens: a player who
/// came back to move one more keybind lands where they left off.
#[derive(Resource, Default, PartialEq, Eq)]
pub(crate) struct SettingsActiveTab(pub(crate) SettingsTabKind);

/// A tab-bar button: the tab it opens.
#[derive(Component)]
pub(crate) struct SettingsTab(pub(crate) SettingsTabKind);

/// Which binding GROUP the Controls tab is showing.
///
/// The registry has eight groups and a panel has room for a dozen rows, so the
/// tab shows one group at a time behind its own bar rather than one scroll of
/// everything. Empty means "whichever group comes first", which is what a
/// fresh install and a group that was removed both resolve to.
#[derive(Resource, Default, PartialEq, Eq)]
pub(crate) struct SettingsControlsGroup(pub(crate) &'static str);

/// A Controls group-bar button: the group it opens.
#[derive(Component)]
pub(crate) struct ControlsGroupTab(pub(crate) &'static str);

/// The container [`refresh_settings_tab`] owns the children of. Both entry
/// points put it on their scrolling body, so one reconciler fills both.
#[derive(Component)]
pub(crate) struct SettingsTabBody;

/// The fixed strip between the tab bar and the scrolling body.
///
/// The Controls group bar and the rebind refusal live here rather than in the
/// body because the body SCROLLS: with both inside it, the group tabs left the
/// screen exactly when a long group gave a player the most rows to read, and
/// the refusal - the whole answer to "why did nothing happen when I pressed
/// that key" - was rendered below the fold, eight rows from the chip that
/// raised it.
#[derive(Component)]
pub(crate) struct SettingsControlsHeader;

/// Which half of a settings row a rebind is capturing for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RebindDevice {
    /// Keyboard and mouse buttons - one column, because they are one hand.
    Desk,
    /// Gamepad buttons.
    Pad,
}

/// A rebind chip: which action and which half of it a click arms.
#[derive(Component, Clone, Copy)]
pub(crate) struct RebindChip {
    /// The registry action name.
    pub(crate) action: &'static str,
    /// The column this chip owns.
    pub(crate) device: RebindDevice,
}

/// The Reset Defaults button at the foot of the Controls tab. Its second press,
/// drawn as Confirm, does the reset.
#[derive(Component)]
pub(crate) struct ResetBindings;

/// Whether Reset Defaults has been pressed once and waits for its Confirm.
///
/// The reset wipes every binding at once, so the first press arms the button
/// and only a second press on it resets. Any other button press, and Escape,
/// disarms it ([`disarm_reset_on_other_press`]).
#[derive(Resource, Default, Debug, PartialEq, Eq)]
pub(crate) enum ResetBindingsStep {
    /// Nothing is asked for.
    #[default]
    Idle,
    /// Reset Defaults was pressed once; its Confirm is on screen.
    Confirm,
}

/// The armed rebind and the last refusal.
///
/// The capture is a resource rather than a component on the chip because it is
/// exclusive: one chip is armed at a time, and every device surface answers to
/// it whether or not the pointer is still over the row.
#[derive(Resource, Default)]
pub(crate) struct PendingRebind {
    armed: Option<ArmedRebind>,
    /// The last refused capture. The tab marks its holder in danger paint -
    /// the holder's chip, or its group tab when the holder is in another
    /// group - until the next chip is armed or the capture lands.
    refusal: Option<RebindRefusalType<RebindHolder>>,
}

/// What already answers on a refused source, as the Controls tab marks it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RebindHolder {
    /// A registry action, by the name of the row that draws it: a shadow
    /// action has no row, so it is named by the action it follows.
    Action(&'static str),
    /// A live ship section's trigger, by section id. It has no row here, so
    /// the armed chip itself takes the mark.
    Section(String),
}

impl std::fmt::Display for RebindHolder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Action(name) => f.write_str(name),
            Self::Section(id) => write!(f, "section {id}"),
        }
    }
}

/// The chip waiting for a press.
struct ArmedRebind {
    action: &'static str,
    device: RebindDevice,
    /// The click that armed this is still down. Capturing now would take the
    /// arming press itself, so the capture waits for a clean frame.
    awaiting_release: bool,
}

impl PendingRebind {
    /// Whether any chip is waiting for a press.
    ///
    /// Read by `toggle_pause`, which must let an armed chip answer Escape first.
    pub(crate) fn is_armed(&self) -> bool {
        self.armed.is_some()
    }

    /// Whether this exact chip is the armed one.
    fn armed_on(&self, action: &str, device: RebindDevice) -> bool {
        self.armed
            .as_ref()
            .is_some_and(|armed| armed.action == action && armed.device == device)
    }

    /// The row whose chip in the armed column holds the last refused source.
    fn refused_by(&self) -> Option<(&'static str, RebindDevice)> {
        let Some(RebindRefusalType::HeldBy {
            holder: RebindHolder::Action(row),
            ..
        }) = &self.refusal
        else {
            return None;
        };
        Some((*row, self.armed.as_ref()?.device))
    }

    /// Whether the last refusal has no row to mark: the pointer, or a ship
    /// section. The armed chip takes the mark instead.
    fn refused_without_row(&self) -> bool {
        matches!(
            &self.refusal,
            Some(RebindRefusalType::Pointer)
                | Some(RebindRefusalType::HeldBy {
                    holder: RebindHolder::Section(_),
                    ..
                })
        )
    }
}

/// Whether the main menu shows the corner prompt.
///
/// One switch for what will become a small notice corner; today the training
/// prompt is the only thing that lands there, so the setting says exactly that
/// and no more.
///
/// `Shown` is the default, so a fresh install meets the prompt once. Starting
/// Basic Training or answering `Not now` writes `Hidden` - the prompt is a
/// first-launch offer, not menu furniture - and this row is how a player gets
/// it back.
///
/// `Resource`-only on purpose: on Bevy 0.19 a `#[derive(Resource)]` type is
/// component-backed, so this doubles as the `Component` that
/// `button_on_setting::<TrainingPromptSetting>` needs, and deriving
/// `Component` too would conflict.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrainingPromptSetting {
    /// The corner prompt is up on the main menu.
    #[default]
    Shown,
    /// The player has answered it, or switched it off here.
    Hidden,
}

impl TrainingPromptSetting {
    /// The options, in row order.
    const ALL: [Self; 2] = [Self::Shown, Self::Hidden];

    /// What the option reads.
    fn label(self) -> &'static str {
        match self {
            Self::Shown => "On",
            Self::Hidden => "Off",
        }
    }

    /// Whether the corner prompt draws.
    pub(crate) fn shown(self) -> bool {
        matches!(self, Self::Shown)
    }
}

/// Whether the main menu shows its FIELD NOTE.
///
/// Separate from [`TrainingPromptSetting`] because the two cards in the corner
/// are different promises. The training prompt is a first-launch OFFER: it is
/// answered once and then gone. A field note is a standing hint - a fact from
/// the handbook, a new one each time the menu comes up - and a player who does
/// not want hints is not answering anything, they are turning a feature off.
/// One switch could not mean both.
///
/// `Shown` is the default: the hint is the point of the corner. `Don't show
/// again` on the card and Settings > Interface write the same setting, so the
/// card can be dismissed where it stands and brought back where every other
/// preference lives.
///
/// Only the MENU corner. The same notes also fill the loading screens' slot,
/// where they are furniture on a screen with nothing else to read, and no
/// switch here touches those.
///
/// `Resource`-only on purpose, like its neighbours: on Bevy 0.19 a
/// `#[derive(Resource)]` type is component-backed, so this doubles as the
/// `Component` that `button_on_setting::<FieldNoteSetting>` needs.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FieldNoteSetting {
    /// The note card is up on the main menu.
    #[default]
    Shown,
    /// The player switched the hints off.
    Hidden,
}

impl FieldNoteSetting {
    /// The options, in row order.
    const ALL: [Self; 2] = [Self::Shown, Self::Hidden];

    /// What the option reads.
    fn label(self) -> &'static str {
        match self {
            Self::Shown => "On",
            Self::Hidden => "Off",
        }
    }

    /// Whether the note card draws.
    pub(crate) fn shown(self) -> bool {
        matches!(self, Self::Shown)
    }
}

/// Whether the window fills the screen. Native only: the web build already
/// fits its canvas, and a browser cannot go fullscreen without a user gesture
/// the settings row does not carry.
///
/// `Resource`-only on purpose: on Bevy 0.19 a `#[derive(Resource)]` type is
/// component-backed, so this doubles as the `Component` that
/// `button_on_setting::<WindowModeSetting>` needs, and deriving `Component`
/// too would conflict.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowModeSetting {
    /// A window, at the size the platform gives it.
    Windowed,
    /// Borderless, filling the monitor the window is on.
    ///
    /// The DEFAULT, and what a fresh install opens in: a game bought from a
    /// store is started to be played, not arranged, and a 1024x768 window in
    /// the corner of a 4K monitor is a first impression nobody chose. The row
    /// is one click away for a player who wants the desk back.
    ///
    /// Only an install that never chose gets this. The store's field carries
    /// `#[serde(default)]`, so a player who explicitly saved Windowed keeps it
    /// and an older store with no field at all takes the new default.
    #[default]
    Borderless,
}

impl WindowModeSetting {
    /// The modes, in row order.
    #[cfg_attr(
        target_arch = "wasm32",
        expect(
            dead_code,
            reason = "the row is native-only; the value still persists on the web"
        )
    )]
    const ALL: [Self; 2] = [Self::Windowed, Self::Borderless];

    /// What the option reads.
    #[cfg_attr(
        target_arch = "wasm32",
        expect(
            dead_code,
            reason = "the row is native-only; the value still persists on the web"
        )
    )]
    fn label(self) -> &'static str {
        match self {
            Self::Windowed => "Windowed",
            Self::Borderless => "Borderless",
        }
    }
}

/// Whether losing the window pauses interactive play.
///
/// `KeepRunning` is the default: a player who alt-tabs to a guide, a chat or
/// a second monitor comes back to the game they left running, and a player
/// who wants the pause opts in here. The live policy is [`FocusPause`], which
/// this setting drives and a scripted run never turns on.
///
/// An older store with no field takes the default, so a player upgrading from
/// a build that always paused now keeps running until they switch this on.
///
/// `Resource`-only on purpose, like its neighbours: on Bevy 0.19 a
/// `#[derive(Resource)]` type is component-backed, so this doubles as the
/// `Component` that `button_on_setting::<FocusPauseSetting>` needs.
///
/// [`FocusPause`]: crate::pause::FocusPause
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FocusPauseSetting {
    /// Losing the window opens the ordinary pause menu.
    Pause,
    /// Losing the window leaves the run going.
    #[default]
    KeepRunning,
}

impl FocusPauseSetting {
    /// The options, in row order.
    const ALL: [Self; 2] = [Self::Pause, Self::KeepRunning];

    /// What the option reads.
    fn label(self) -> &'static str {
        match self {
            Self::Pause => "On",
            Self::KeepRunning => "Off",
        }
    }

    /// Whether the player asked for a focus pause.
    pub(crate) fn pauses(self) -> bool {
        matches!(self, Self::Pause)
    }
}

/// Whether presentation waits for the display's refresh. Native only, like
/// [`WindowModeSetting`]: a browser presents on its own schedule.
///
/// `On` is the default, and bevy's own (`PresentMode::AutoVsync`): a torn
/// frame is the worse first impression. Off is for a player measuring frame
/// times or chasing input latency.
///
/// `Resource`-only on purpose, like its neighbours: on Bevy 0.19 a
/// `#[derive(Resource)]` type is component-backed, so this doubles as the
/// `Component` that `button_on_setting::<VsyncSetting>` needs.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum VsyncSetting {
    /// Present as soon as a frame is drawn.
    Off,
    /// Present on the display's refresh.
    #[default]
    On,
}

impl VsyncSetting {
    /// The options, in row order.
    #[cfg_attr(
        target_arch = "wasm32",
        expect(
            dead_code,
            reason = "the row is native-only; the value still persists on the web"
        )
    )]
    const ALL: [Self; 2] = [Self::Off, Self::On];

    /// What the option reads.
    #[cfg_attr(
        target_arch = "wasm32",
        expect(
            dead_code,
            reason = "the row is native-only; the value still persists on the web"
        )
    )]
    fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::On => "On",
        }
    }

    /// The present mode this setting asks the window for.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn present_mode(self) -> bevy::window::PresentMode {
        match self {
            Self::Off => bevy::window::PresentMode::AutoNoVsync,
            Self::On => bevy::window::PresentMode::AutoVsync,
        }
    }
}

/// How large the interface draws: a factor on bevy's `UiScale`. Every panel
/// is laid out in logical pixels and capped at a share of the window, so one
/// factor grows all of them and they still stay on screen.
///
/// `Resource`-only on purpose, like its neighbours: on Bevy 0.19 a
/// `#[derive(Resource)]` type is component-backed, so this doubles as the
/// `Component` that `button_on_setting::<UiScaleSetting>` needs.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum UiScaleSetting {
    /// Three quarters.
    Small,
    /// As designed.
    #[default]
    Normal,
    /// A quarter larger.
    Large,
    /// Half again.
    Huge,
}

impl UiScaleSetting {
    /// The options, in row order.
    const ALL: [Self; 4] = [Self::Small, Self::Normal, Self::Large, Self::Huge];

    /// What the option reads.
    fn label(self) -> &'static str {
        match self {
            Self::Small => "75%",
            Self::Normal => "100%",
            Self::Large => "125%",
            Self::Huge => "150%",
        }
    }

    /// The `UiScale` factor.
    pub(crate) fn factor(self) -> f32 {
        match self {
            Self::Small => 0.75,
            Self::Normal => 1.0,
            Self::Large => 1.25,
            Self::Huge => 1.5,
        }
    }
}

/// One graphics lever the Graphics tab moves on its own. Moving one is what
/// takes the [`GraphicsBudget`] off its preset: the preset row then reads
/// Custom, because no tier matches any more.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(crate) enum GraphicsField {
    /// [`GraphicsBudget::particles`].
    Particles(bool),
    /// [`GraphicsBudget::render_scale`].
    RenderScale(f32),
    /// [`GraphicsBudget::transient_lights`].
    TransientLights(usize),
    /// [`GraphicsBudget::shake`].
    Shake(bool),
}

impl GraphicsField {
    /// The Off/On pair a boolean lever offers, in row order.
    const SWITCH: [(bool, &'static str); 2] = [(false, "Off"), (true, "On")];

    /// The render-scale steps, in row order. `0.7` is the Low preset's value,
    /// so Low is reachable lever by lever as well as by name.
    const RENDER_SCALES: [(f32, &'static str); 4] =
        [(0.5, "50%"), (0.7, "70%"), (0.85, "85%"), (1.0, "100%")];

    /// The flash-light budgets, in row order: none, Medium's, High's.
    const TRANSIENT_LIGHTS: [(usize, &'static str); 3] = [(0, "Off"), (3, "3"), (6, "6")];

    /// Whether `budget` already holds this value.
    fn is_set(self, budget: GraphicsBudget) -> bool {
        match self {
            Self::Particles(on) => budget.particles == on,
            Self::RenderScale(scale) => budget.render_scale == scale,
            Self::TransientLights(count) => budget.transient_lights == count,
            Self::Shake(on) => budget.shake == on,
        }
    }

    /// Put this value on `budget`.
    fn write(self, budget: &mut GraphicsBudget) {
        match self {
            Self::Particles(on) => budget.particles = on,
            Self::RenderScale(scale) => budget.render_scale = scale,
            Self::TransientLights(count) => budget.transient_lights = count,
            Self::Shake(on) => budget.shake = on,
        }
    }
}

/// A preset button puts its whole budget on.
pub(crate) fn on_graphics_preset(
    activate: On<Activate>,
    buttons: Query<&ButtonValue<GraphicsQuality>>,
    mut budget: ResMut<GraphicsBudget>,
) {
    let Ok(tier) = buttons.get(activate.entity) else {
        return;
    };
    budget.set_if_neq(GraphicsBudget::for_quality(tier.0));
}

/// A lever button moves its one field. The tab rebuilds from the budget
/// ([`settings_tab_dirty`]), which is what moves the preset row to Custom, or
/// back onto a tier, as the levers land on one.
pub(crate) fn on_graphics_field(
    activate: On<Activate>,
    buttons: Query<&ButtonValue<GraphicsField>>,
    mut budget: ResMut<GraphicsBudget>,
) {
    let Ok(field) = buttons.get(activate.entity) else {
        return;
    };
    if !field.0.is_set(*budget) {
        field.0.write(&mut budget);
    }
}

/// A Settings window under its head: the tab bar and the Controls strip
/// [`GAP`] over the scrolling body, and `back` in the footer [`GAP_L`] under
/// them. Both entry points build theirs here, so the two windows keep one
/// layout. `prefix` heads the `Name` of the body row, the body, the scroll bar
/// and the footer: `Settings` on the main menu, `Pause Settings` in play.
pub(crate) fn build_settings_window(
    parent: &mut ChildSpawnerCommands,
    prefix: &str,
    active: SettingsTabKind,
    back: impl Bundle,
) {
    parent
        .spawn((
            Name::new(format!("{prefix} Content")),
            Node {
                // Takes the panel's leftover height, so the scroll viewport
                // clips instead of the fixed panel overflowing past the Back
                // button.
                flex_grow: 1.0,
                min_height: px(0),
                ..group_stack()
            },
        ))
        .with_children(|content| {
            content
                .spawn((
                    Name::new(format!("{prefix} Pages")),
                    Node {
                        flex_grow: 1.0,
                        min_height: px(0),
                        ..button_stack()
                    },
                ))
                .with_children(|pages| {
                    build_settings_tabs(pages, active);
                    pages
                        .spawn((
                            Name::new(format!("{prefix} Body Row")),
                            Node {
                                flex_direction: FlexDirection::Row,
                                align_items: AlignItems::Stretch,
                                flex_grow: 1.0,
                                min_height: px(0),
                                ..default()
                            },
                        ))
                        .with_children(|row| {
                            // Spawned EMPTY: `refresh_settings_tab` fills it on
                            // the first Update after it exists, the same path a
                            // tab press and a rebind take.
                            row.spawn((
                                Name::new(format!("{prefix} Body")),
                                SettingsTabBody,
                                // A column of setting rows and group heads,
                                // not a list: the control gap takes the place
                                // of the scroll column's row gap.
                                Node {
                                    row_gap: px(GAP),
                                    ..scroll_column()
                                },
                                scroll_viewport(),
                            ));
                            row.spawn((Name::new(format!("{prefix} Scroll Bar")), scroll_bar()));
                        });
                });
            content.spawn((
                Name::new(format!("{prefix} Footer")),
                footer_back_slot(back),
            ));
        });
}

/// The tab bar: one segmented row above the scrolling body, and under it the
/// strip the Controls tab fills. Spawned beside each [`SettingsTabBody`], so a
/// tab press reaches both windows.
fn build_settings_tabs(parent: &mut ChildSpawnerCommands, active: SettingsTabKind) {
    parent
        .spawn((Name::new("Settings Tab Bar"), Node::default()))
        .with_children(|bar| {
            bar.spawn((Name::new("Settings Tabs"), segmented_container()))
                .with_children(|row| {
                    for tab in SettingsTabKind::ALL {
                        let mut button = row.spawn((
                            Name::new(format!("Settings Tab: {}", tab.label())),
                            segmented_option(tab.label()),
                            SettingsTab(tab),
                            observe(on_settings_tab),
                        ));
                        if tab == active {
                            button.insert(Selected);
                        }
                    }
                });
        });
    parent.spawn((
        Name::new("Settings Controls Header"),
        SettingsControlsHeader,
        Node {
            // Out of the layout until the Controls tab fills it: an empty
            // strip would still take a gap of the column it stands in.
            display: Display::None,
            ..button_stack()
        },
    ));
}

/// Open the clicked tab and move the `Selected` highlight onto it.
pub(crate) fn on_settings_tab(
    activate: On<Activate>,
    tabs: Query<(Entity, &SettingsTab)>,
    mut active: ResMut<SettingsActiveTab>,
    mut rebind: ResMut<PendingRebind>,
    mut commands: Commands,
) {
    let Ok((entity, tab)) = tabs.get(activate.entity) else {
        return;
    };
    if active.0 == tab.0 {
        return;
    }
    active.0 = tab.0;
    // Leaving Controls with a chip armed would leave the next key press
    // captured by a row nothing is showing.
    disarm(&mut rebind);
    for (other, _) in &tabs {
        commands.entity(other).remove::<Selected>();
    }
    commands.entity(entity).insert(Selected);
}

/// Open the clicked Controls group. The body is rebuilt from the resource, so
/// the `Selected` highlight moves with it rather than being placed by hand.
pub(crate) fn on_controls_group_tab(
    activate: On<Activate>,
    tabs: Query<&ControlsGroupTab>,
    mut open: ResMut<SettingsControlsGroup>,
    mut rebind: ResMut<PendingRebind>,
) {
    let Ok(tab) = tabs.get(activate.entity) else {
        return;
    };
    if open.0 == tab.0 {
        return;
    }
    open.0 = tab.0;
    // Leaving a group with a chip armed would leave the next key press
    // captured by a row nothing is showing.
    disarm(&mut rebind);
}

/// Whether [`refresh_settings_tab`] has anything to redraw.
///
/// Deliberately NOT armed by `MasterVolume`: the slider mutates it every frame
/// of a drag, and rebuilding the body under the pointer would drop the drag.
/// The other settings move their own `Selected` highlight through
/// `button_on_setting`, so they need no rebuild either. The graphics budget
/// IS here: its preset row depends on every lever row, so one click redraws
/// them all from the resource.
pub(crate) fn settings_tab_dirty(
    active: Res<SettingsActiveTab>,
    group: Res<SettingsControlsGroup>,
    bindings: Res<InputBindings>,
    rebind: Res<PendingRebind>,
    reset: Res<ResetBindingsStep>,
    budget: Res<GraphicsBudget>,
    // The theme ROW is rebuilt from the registry, and the sentence under it
    // from the diagnostic; neither moves under the pointer the way a slider
    // does. The SELECTION is not here - `button_on_setting` moves `Selected`
    // itself, so a theme press repaints without a rebuild.
    themes: Res<GameUiThemes>,
    diagnostic: Res<UiThemeDiagnostic>,
    spawned: Query<(), Added<SettingsTabBody>>,
) -> bool {
    active.is_changed()
        || group.is_changed()
        || bindings.is_changed()
        || rebind.is_changed()
        || reset.is_changed()
        || budget.is_changed()
        || themes.is_changed()
        || diagnostic.is_changed()
        || !spawned.is_empty()
}

/// Every setting the panel DRAWS, in one param.
///
/// One struct rather than a dozen `Res` arguments: the reconciler already sat
/// at bevy's system-parameter ceiling, and the next setting added to the panel
/// would have pushed it over.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct SettingsValues<'w> {
    volume: Res<'w, MasterVolume>,
    interface_volume: Res<'w, InterfaceVolume>,
    world_volume: Res<'w, WorldVolume>,
    music_volume: Res<'w, MusicVolume>,
    sensitivity: Res<'w, MouseSensitivity>,
    invert_y: Res<'w, MouseInvertY>,
    budget: Res<'w, GraphicsBudget>,
    themes: Res<'w, GameUiThemes>,
    theme_selection: Res<'w, SelectedUiTheme>,
    theme_diagnostic: Res<'w, UiThemeDiagnostic>,
    window_mode: Res<'w, WindowModeSetting>,
    vsync: Res<'w, VsyncSetting>,
    focus_pause: Res<'w, FocusPauseSetting>,
    interface: InterfaceValues<'w>,
}

/// The Interface tab's choice rows in [`SettingsValues`], nested to keep that
/// parameter under bevy's cap of sixteen.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct InterfaceValues<'w> {
    ui_scale: Res<'w, UiScaleSetting>,
    prompt: Res<'w, TrainingPromptSetting>,
    field_note: Res<'w, FieldNoteSetting>,
    ribbon: Res<'w, RibbonModeType>,
}

/// Fill every [`SettingsTabBody`] with the open tab.
pub(crate) fn refresh_settings_tab(
    mut commands: Commands,
    bodies: Query<Entity, With<SettingsTabBody>>,
    mut headers: Query<(Entity, &mut Node), With<SettingsControlsHeader>>,
    active: Res<SettingsActiveTab>,
    group: Res<SettingsControlsGroup>,
    values: SettingsValues,
    bindings: Res<InputBindings>,
    rebind: Res<PendingRebind>,
    reset: Res<ResetBindingsStep>,
    // Absent on a bare menu rig that never ran asset loading, which is exactly
    // the text-chip fallback the keycap table is designed to degrade to.
    hud_assets: Option<Res<NovaHudAssets>>,
) {
    let glyphs = hud_assets.as_deref().map(|assets| &assets.key_glyphs);
    let levels = AudioLevels {
        master: values.volume.factor(),
        interface: values.interface_volume.factor(),
        world: values.world_volume.factor(),
        music: values.music_volume.factor(),
    };
    // The fixed strip above the body. Emptied on every tab so a group bar left
    // over from Controls cannot sit above the Audio page.
    for (strip, mut node) in &mut headers {
        commands.entity(strip).despawn_related::<Children>();
        let display = if active.0 == SettingsTabKind::Controls {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        if active.0 == SettingsTabKind::Controls {
            commands.entity(strip).with_children(|strip| {
                build_controls_header(strip, &bindings, &rebind, group.0);
            });
        }
    }
    for body in &bodies {
        commands.entity(body).despawn_related::<Children>();
        commands.entity(body).with_children(|list| match active.0 {
            SettingsTabKind::Audio => build_audio_tab(list, levels),
            SettingsTabKind::Graphics => {
                build_graphics_tab(
                    list,
                    *values.budget,
                    *values.window_mode,
                    *values.vsync,
                    *values.focus_pause,
                );
            }
            SettingsTabKind::Controls => {
                build_controls_tab(
                    list,
                    &bindings,
                    &rebind,
                    *reset == ResetBindingsStep::Confirm,
                    group.0,
                    glyphs,
                    *values.sensitivity,
                    *values.invert_y,
                );
            }
            SettingsTabKind::Interface => {
                build_interface_tab(
                    list,
                    &values.themes,
                    &values.theme_selection,
                    &values.theme_diagnostic,
                    &values.interface,
                );
            }
        });
    }
}

/// AUDIO - one draggable slider per mixer track (bevy's headless `Slider`; drag
/// handling comes from `UiWidgetsPlugins` in DefaultPlugins, the value is
/// committed by `slider_self_update` and mirrored to its resource by
/// `on_volume_slider_change`, both registered in the plugin).
///
/// Master scales everything through bevy's `GlobalVolume`; Interface, Effects
/// and Music are the engine's three buses. Every slider fades through the engine's
/// dB taper, so equal travel is an equal step in loudness.
fn build_audio_tab(list: &mut ChildSpawnerCommands, levels: AudioLevels) {
    for channel in VolumeChannel::ALL {
        build_volume_row(list, channel, levels.of(channel));
    }
}

/// One track's row: its name, its slider, and its percent readout.
fn build_volume_row(list: &mut ChildSpawnerCommands, channel: VolumeChannel, value: f32) {
    build_slider_row(
        list,
        SliderRow {
            name: format!("{} Volume", channel.label()),
            label: channel.label().to_string(),
            value,
            range: (0.0, 1.0),
            step: VOLUME_STEP,
            readout: volume_label(value),
        },
        VolumeSlider(channel),
        VolumeLabel(channel),
    );
}

/// One settings slider row, independent of what it moves.
///
/// The audio tracks and the MOUSE sensitivities are the SAME widget over
/// different numbers - a ticked track and a live whole-percent readout - so
/// they are built from one description rather than two hand-kept copies that
/// can drift apart.
struct SliderRow {
    /// The `Name` prefix every entity in the row carries, e.g. `Master Volume`.
    name: String,
    /// The text down the left of the row.
    label: String,
    /// Where the handle sits, in the slider's own units.
    value: f32,
    /// The slider's two ends, in the same units.
    range: (f32, f32),
    /// One detent: the arrow-key step, and the spacing the drag cue ticks at.
    step: f32,
    /// The percent readout beside the track.
    readout: String,
}

/// Spawn one [`SliderRow`], carrying the markers that say which setting it
/// moves - one on the slider (read by the change observer) and one on the
/// readout (read by the label sync).
fn build_slider_row(
    list: &mut ChildSpawnerCommands,
    row: SliderRow,
    slider: impl Bundle,
    readout: impl Bundle,
) {
    let name = row.name;
    list.spawn((
        Name::new(format!("{name} Row")),
        Node {
            width: percent(100),
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: px(GAP_L),
            ..default()
        },
    ))
    .with_children(|parent| {
        parent.spawn(setting_label(format!("{name} Label"), &row.label));
        // The slider: a `bevy_ui_widgets::Slider` wearing the shared
        // `slider_track` (shown by nova_ui's `sync_slider_tracks`, which lights
        // the phosphor block-meter and moves the hardware fill).
        // Wrapped in a flex-grow cell so the 100%-wide track fills the row's
        // middle. `Snap` so a click on the track jumps to that spot.
        parent
            .spawn(Node {
                flex_grow: 1.0,
                ..default()
            })
            .with_children(|cell| {
                cell.spawn((
                    Name::new(format!("{name} Slider Track")),
                    slider,
                    Slider {
                        track_click: TrackClick::Snap,
                        ..default()
                    },
                    SliderValue(row.value),
                    SliderRange::new(row.range.0, row.range.1),
                    SliderStep(row.step),
                    slider_track(row.value),
                ));
            });
        parent.spawn((
            Name::new(format!("{name} Readout")),
            readout,
            UiText,
            Text::new(row.readout),
            TextFont {
                font_size: FontSize::Px(13.0),
                ..default()
            },
            TextColor(Color::NONE),
            ThemedText::new(UiColorType::Text),
            Node {
                min_width: px(44),
                ..default()
            },
        ));
    });
}

/// One row's label: the same type and colour on every tab, in the shared
/// [`SETTING_LABEL_W`] column.
fn setting_label(name: String, text: &str) -> impl Bundle {
    (
        Name::new(name),
        UiText,
        Text::new(text),
        TextFont {
            font_size: FontSize::Px(13.0),
            ..default()
        },
        TextColor(Color::NONE),
        ThemedText::new(UiColorType::TextBody),
        // Without this a two-word label measures as two lines and sits above
        // the row's centre, although it renders on one.
        TextLayout::no_wrap(),
        Node {
            width: px(SETTING_LABEL_W),
            flex_shrink: 0.0,
            ..default()
        },
    )
}

/// One option of a settings row.
fn option(label: &str) -> impl Bundle {
    segmented_option(label)
}

/// One settings row: its label down the left column, then `options` inside
/// `container`. Named `{name} Row`, `{name} Label` and `{name} Options`.
fn build_option_row(
    list: &mut ChildSpawnerCommands,
    name: &str,
    label: &str,
    container: impl Bundle,
    options: impl FnOnce(&mut ChildSpawnerCommands),
) {
    list.spawn((
        Name::new(format!("{name} Row")),
        Node {
            width: percent(100),
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: px(GAP_L),
            ..default()
        },
    ))
    .with_children(|row| {
        row.spawn(setting_label(format!("{name} Label"), label));
        row.spawn((Name::new(format!("{name} Options")), container))
            .with_children(options);
    });
}

/// One row of choices: a [`build_option_row`] with one `ButtonValue` option
/// per `(value, label, selected)`, named `{name} {label}`.
fn build_choice_row<T: Send + Sync + 'static>(
    list: &mut ChildSpawnerCommands,
    name: &str,
    label: &str,
    choices: impl IntoIterator<Item = (T, &'static str, bool)>,
) {
    build_option_row(list, name, label, segmented_container(), |row| {
        for (value, text, selected) in choices {
            let mut button = row.spawn((
                Name::new(format!("{name} {text}")),
                option(text),
                ButtonValue(value),
            ));
            if selected {
                button.insert(Selected);
            }
        }
    });
}

/// The head of one group of settings rows: the kit's block-title style. The
/// body column owns the gap under it.
fn group_head(title: &'static str) -> impl Bundle {
    (
        Name::new(format!("Settings Group: {title}")),
        text(title, TextRole::Heading),
    )
}

/// GRAPHICS - the budget as a preset row over its four levers (a lever moved
/// off a tier turns the preset row to Custom), on native the window mode and
/// VSync, and whether losing the window pauses play.
fn build_graphics_tab(
    list: &mut ChildSpawnerCommands,
    budget: GraphicsBudget,
    window_mode: WindowModeSetting,
    vsync: VsyncSetting,
    focus_pause: FocusPauseSetting,
) {
    list.spawn(group_head("Quality"));
    let preset = budget.preset();
    build_option_row(list, "Graphics", "Preset", segmented_container(), |row| {
        for tier in GraphicsQuality::ALL {
            let mut button = row.spawn((
                Name::new(format!("Graphics {}", tier.label())),
                option(tier.label()),
                ButtonValue(tier),
            ));
            if preset == Some(tier) {
                button.insert(Selected);
            }
        }
        // Not a choice: a budget becomes Custom by moving a lever below, so
        // off Custom this option cannot be pressed. On Custom it stays live,
        // because disabled paint outranks Selected and would unlight the only
        // mark that the row is off every tier; a press there is a re-press.
        let mut custom = row.spawn((Name::new("Graphics Custom"), segmented_option("Custom")));
        if preset.is_none() {
            custom.insert(Selected);
        } else {
            custom.insert(InteractionDisabled);
        }
    });
    let switch = |lever: fn(bool) -> GraphicsField| {
        GraphicsField::SWITCH.map(|(on, text)| (lever(on), text, lever(on).is_set(budget)))
    };
    build_choice_row(
        list,
        "Particles",
        "Particles",
        switch(GraphicsField::Particles),
    );
    build_choice_row(
        list,
        "Render Scale",
        "Resolution",
        GraphicsField::RENDER_SCALES.map(|(scale, text)| {
            let lever = GraphicsField::RenderScale(scale);
            (lever, text, lever.is_set(budget))
        }),
    );
    build_choice_row(
        list,
        "Flash Lights",
        "Flash lights",
        GraphicsField::TRANSIENT_LIGHTS.map(|(count, text)| {
            let lever = GraphicsField::TransientLights(count);
            (lever, text, lever.is_set(budget))
        }),
    );
    build_choice_row(
        list,
        "Camera Shake",
        "Camera shake",
        switch(GraphicsField::Shake),
    );

    // The web build fits its canvas already, and a browser will not go
    // fullscreen without a user gesture this row cannot supply - so the rows
    // are absent there rather than present and inert.
    #[cfg(not(target_arch = "wasm32"))]
    {
        list.spawn(divider());
        list.spawn(group_head("Window"));
        build_choice_row(
            list,
            "Window",
            "Mode",
            WindowModeSetting::ALL.map(|mode| (mode, mode.label(), mode == window_mode)),
        );
        build_choice_row(
            list,
            "Vsync",
            "VSync",
            VsyncSetting::ALL.map(|choice| (choice, choice.label(), choice == vsync)),
        );
    }
    #[cfg(target_arch = "wasm32")]
    let _ = (window_mode, vsync);

    // Beside the window rows because it answers what alt-tab does to the
    // window. Not native-only: a browser tab losing focus is the same gesture.
    list.spawn(divider());
    list.spawn(group_head("Focus"));
    build_choice_row(
        list,
        "Focus Pause",
        "Pause when unfocused",
        FocusPauseSetting::ALL.map(|choice| (choice, choice.label(), choice == focus_pause)),
    );
}

/// INTERFACE - the UI theme choice, the interface scale, when the flight
/// HUD's keybind ribbon shows, and the two cards the menu's corner can carry.
/// All of them are segmented controls wired through
/// `ButtonValue<T>` + the app-global `button_on_setting::<T>` observer.
///
/// The theme row is built from [`GameUiThemes`], not from a list this crate
/// knows: the two base looks and every theme an enabled mod declares are the
/// same kind of thing, and a picker that named them would be the closed enum
/// this format replaced. The row WRAPS, because that list has no length.
fn build_interface_tab(
    list: &mut ChildSpawnerCommands,
    themes: &GameUiThemes,
    selected: &SelectedUiTheme,
    diagnostic: &UiThemeDiagnostic,
    values: &InterfaceValues,
) {
    let ui_scale = *values.ui_scale;
    let ribbon = *values.ribbon;
    let prompt = *values.prompt;
    let field_note = *values.field_note;
    list.spawn(group_head("Theme"));
    build_option_row(
        list,
        "UI Theme",
        "Theme",
        segmented_container_wrapping(),
        |row| {
            // A selected theme that did not resolve - a broken one, or one
            // whose mod is gone - stays in the row as a dead danger segment:
            // the player sees which choice failed and that another look is
            // showing. The reason is in the log (`resolve_active_theme`).
            let failed = diagnostic.0.as_ref().map(|issue| issue.theme.as_str());
            let mut listed = themes.listed();
            if let Some(failed) = failed {
                if !listed.iter().any(|(id, _)| *id == failed) {
                    listed.push((failed, failed));
                }
            }
            for (id, name) in listed {
                let mut button = row.spawn((
                    Name::new(format!("UI Theme {id}")),
                    segmented_option_fit(name),
                    ButtonValue(SelectedUiTheme(id.to_string())),
                ));
                if failed == Some(id) {
                    button.insert((ButtonVariant::Danger, InteractionDisabled));
                } else if id == selected.0 {
                    button.insert(Selected);
                }
            }
        },
    );

    list.spawn(divider());
    list.spawn(group_head("Display"));
    build_choice_row(
        list,
        "UI Scale",
        "UI scale",
        UiScaleSetting::ALL.map(|choice| (choice, choice.label(), choice == ui_scale)),
    );

    list.spawn(divider());
    list.spawn(group_head("HUD"));
    build_choice_row(
        list,
        "Keybind Ribbon",
        "Keybind ribbon",
        RibbonModeType::ALL.map(|choice| (choice, choice.label(), choice == ribbon)),
    );

    list.spawn(divider());
    list.spawn(group_head("Menu"));
    build_choice_row(
        list,
        "Training Prompt",
        "Training prompt",
        TrainingPromptSetting::ALL.map(|choice| (choice, choice.label(), choice == prompt)),
    );
    build_choice_row(
        list,
        "Field Notes",
        "Field notes",
        FieldNoteSetting::ALL.map(|choice| (choice, choice.label(), choice == field_note)),
    );
}

/// The group bar, in the strip that does NOT scroll.
///
/// Split out of [`build_controls_tab`] so the group a player is on stays on
/// screen however far down the rows they are. A refused press whose holder is
/// in ANOTHER group marks that group's tab, because its chip is not drawn.
fn build_controls_header(
    strip: &mut ChildSpawnerCommands,
    bindings: &InputBindings,
    rebind: &PendingRebind,
    open_group: &str,
) {
    let groups = controls_groups(bindings);
    let Some(open) = open_group_of(&groups, open_group) else {
        return;
    };
    let refused_group = rebind
        .refused_by()
        .and_then(|(row, _)| bindings.get(row))
        .map(|holder| holder.group);
    strip
        .spawn((
            Name::new("Controls Group Bar"),
            segmented_container_wrapping(),
        ))
        .with_children(|bar| {
            for group in &groups {
                let mut button = bar.spawn((
                    Name::new(format!("Controls Group: {group}")),
                    segmented_option_fit(group),
                    ControlsGroupTab(group),
                    observe(on_controls_group_tab),
                ));
                if *group == open {
                    button.insert(Selected);
                } else if refused_group == Some(*group) {
                    button.insert(ButtonVariant::Danger);
                }
            }
        });
}

/// Every group the Controls tab can open: the table's own, plus the groups that
/// are not bindings at all - the mouse sensitivities and the fixed chords.
fn controls_groups(bindings: &InputBindings) -> Vec<&'static str> {
    let mut groups = bindings.groups();
    for group in [MOUSE_GROUP]
        .into_iter()
        .chain(FIXED_ROWS.iter().map(|(g, ..)| *g))
    {
        if !groups.contains(&group) {
            groups.push(group);
        }
    }
    groups
}

/// The Controls group that holds the mouse sensitivities.
///
/// Not a registry group: nothing in it is a binding, so no action carries the
/// name and the tab has to know it the way it knows [`FIXED_ROWS`]'s `SYSTEM`.
pub(crate) const MOUSE_GROUP: &str = "MOUSE";

/// A group the table no longer carries falls back to the first, so a store
/// written before a group was renamed opens on something rather than blank.
fn open_group_of(groups: &[&'static str], open_group: &str) -> Option<&'static str> {
    groups
        .iter()
        .copied()
        .find(|group| *group == open_group)
        .or_else(|| groups.first().copied())
}

/// CONTROLS - one GROUP at a time: the binding rows off the LIVE table, then
/// the chords in that group that are not actions at all.
///
/// A shadow row (`radar_clear`) is absent: it moves with the action it
/// follows, so showing it would offer a second way to break one gesture.
///
/// [`MOUSE_GROUP`] is the one page with no bindings on it: three sensitivity
/// sliders and the Invert Y switch, and NO reset button. Reset Defaults is a
/// keybinding operation, and a page with nothing to rebind must not offer it -
/// it would read as "put the sensitivities back", which is not what it does.
fn build_controls_tab(
    list: &mut ChildSpawnerCommands,
    bindings: &InputBindings,
    rebind: &PendingRebind,
    reset_armed: bool,
    open_group: &str,
    glyphs: Option<&KeyGlyphs>,
    sensitivity: MouseSensitivity,
    invert_y: MouseInvertY,
) {
    let groups = controls_groups(bindings);
    let Some(open) = open_group_of(&groups, open_group) else {
        return;
    };

    if open == MOUSE_GROUP {
        for path in MousePath::ALL {
            build_sensitivity_row(list, path, sensitivity.percent(path));
        }
        list.spawn(divider());
        build_choice_row(
            list,
            "Invert Y",
            "Invert Y",
            MouseInvertY::ALL.map(|choice| (choice, choice.label(), choice == invert_y)),
        );
        return;
    }

    // The rows are a list, so they stand the list-row gap apart, closer than
    // the body's own rows.
    list.spawn((
        Name::new("Keybind Rows"),
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(GAP_S),
            flex_shrink: 0.0,
            ..default()
        },
    ))
    .with_children(|rows| {
        for action in bindings.rows().filter(|action| action.group == open) {
            spawn_rebind_row(rows, action, rebind, glyphs);
        }
        for (_, label, keyboard, gamepad) in FIXED_ROWS.iter().filter(|(group, ..)| *group == open)
        {
            spawn_keybind_row(rows, label, keyboard, gamepad, glyphs);
        }
    });

    list.spawn(divider());
    // One row in both states, so arming never grows the list: a Confirm on a
    // row of its own under the last row of a scrolled page was below the fold.
    // The count of moved rows is the whole statement: idle Reset Defaults is
    // dead at none, and the armed Confirm reads how many it puts back.
    let moved = bindings.overrides().len();
    list.spawn((
        Name::new("Reset Bindings Row"),
        Node {
            flex_wrap: FlexWrap::NoWrap,
            flex_shrink: 0.0,
            ..action_row(JustifyContent::FlexStart)
        },
    ))
    .with_children(|row| {
        if !reset_armed {
            row.spawn(button_slot("Reset Bindings Slot", MAIN_SLOT_W))
                .with_children(|slot| {
                    let mut reset = slot.spawn((
                        Name::new("Reset Bindings"),
                        nova_ui::widget::button(
                            ButtonSpec::control("Reset Defaults").ghost().fill(),
                        ),
                        ResetBindings,
                        observe(on_reset_bindings),
                    ));
                    if moved == 0 {
                        reset.insert(InteractionDisabled);
                    }
                });
            return;
        }
        // Cancel takes the whole box Reset Defaults had, so the second press
        // of a double click lands on it, not on Confirm. Any button but the
        // reset disarms, so it needs no handler of its own. All three are
        // control height: a shorter one would move when Confirm grows the row.
        row.spawn(button_slot("Reset Bindings Slot", MAIN_SLOT_W))
            .with_children(|slot| {
                slot.spawn((
                    Name::new("Reset Bindings Cancel"),
                    nova_ui::widget::button(ButtonSpec::control("Cancel").ghost().fill()),
                    ButtonCueType::Back,
                ));
            });
        row.spawn(button_slot("Reset Bindings Confirm Slot", SIDE_SLOT_W))
            .with_children(|slot| {
                slot.spawn((
                    Name::new("Reset Bindings"),
                    nova_ui::widget::button(
                        ButtonSpec::control(format!("Reset {moved}"))
                            .danger()
                            .fill(),
                    ),
                    ResetBindings,
                    observe(on_reset_bindings),
                ));
            });
    });
}

/// One mouse path's row, in the Audio slider's own presentation. The slider
/// speaks PERCENTAGES - each path's own `100%` baseline - because that is the
/// only reading of three gains two orders of magnitude apart a player can
/// compare; the raw engine value is what the observer stores.
fn build_sensitivity_row(list: &mut ChildSpawnerCommands, path: MousePath, percent: f32) {
    let range = path.range();
    build_slider_row(
        list,
        SliderRow {
            name: format!("{} Sensitivity", path.label()),
            label: path.label().to_string(),
            value: percent,
            range: (MouseSensitivityRange::MIN_PERCENT, range.max_percent),
            step: range.percent_step(),
            readout: percent_label(percent),
        },
        SensitivitySlider(path),
        SensitivityLabel(path),
    );
}

/// Put every action back on what it shipped with. The only way out of a remap
/// a player cannot undo by hand - a row rebound onto a key they can no longer
/// find is otherwise permanent.
///
/// The first press only arms the button; the press on its Confirm resets.
pub(crate) fn on_reset_bindings(
    _activate: On<Activate>,
    mut step: ResMut<ResetBindingsStep>,
    mut bindings: ResMut<InputBindings>,
    mut rebind: ResMut<PendingRebind>,
) {
    if *step == ResetBindingsStep::Idle {
        *step = ResetBindingsStep::Confirm;
        return;
    }
    *step = ResetBindingsStep::Idle;
    let names: Vec<&'static str> = bindings.names().collect();
    for name in names {
        bindings.reset(name);
    }
    disarm(&mut rebind);
}

/// Disarm Reset Defaults when any button but its own is pressed: a tab, a
/// group, a row, Back. The armed prompt belongs to one decision, and moving on
/// from it is a no.
pub(crate) fn disarm_reset_on_other_press(
    activate: On<Activate>,
    resets: Query<(), With<ResetBindings>>,
    mut step: ResMut<ResetBindingsStep>,
) {
    if !resets.contains(activate.entity) && *step == ResetBindingsStep::Confirm {
        *step = ResetBindingsStep::Idle;
    }
}

/// Arm the clicked chip. The click itself is still down, so the capture waits
/// for a clean frame before reading a press.
pub(crate) fn on_rebind_chip(
    activate: On<Activate>,
    chips: Query<&RebindChip>,
    mut rebind: ResMut<PendingRebind>,
) {
    let Ok(chip) = chips.get(activate.entity) else {
        return;
    };
    rebind.armed = Some(ArmedRebind {
        action: chip.action,
        device: chip.device,
        awaiting_release: true,
    });
    rebind.refusal = None;
}

/// Take the next press for the armed chip.
///
/// Escape cancels - it is the back-out on every capture surface in the game,
/// which is why no row can bind it. A press something else already holds in
/// the same live set is REFUSED: the deny cue plays, the tab marks the holder,
/// and the chip stays armed so the next press is still the rebind.
pub(crate) fn apply_settings_rebind(
    mut commands: Commands,
    bank: Option<Res<SoundBank<UiSfx>>>,
    sources: InputSources,
    keys: Res<ButtonInput<KeyCode>>,
    mut rebind: ResMut<PendingRebind>,
    mut bindings: ResMut<InputBindings>,
    panels: Query<&Visibility, Or<(With<SettingsPanel>, With<PauseSettingsPanel>)>>,
    sections: SectionBindings,
) {
    // A capture belongs to the row that armed it, and this system is ungated by
    // menu state on purpose - the pause overlay shows the same body. So the arm
    // has to be dropped HERE when the surface goes away: Back and the pause
    // toggle only flip `Visibility`, and a state exit despawns the panel
    // outright, so neither runs a handler that could lower it. An arm that
    // outlived its own screen would silently take the next key the player
    // pressed anywhere, write it to the table, and persist it.
    if !panels.iter().any(|vis| *vis == Visibility::Visible) {
        disarm(&mut rebind);
        return;
    }
    let Some((action, device, awaiting_release)) = rebind
        .armed
        .as_ref()
        .map(|armed| (armed.action, armed.device, armed.awaiting_release))
    else {
        return;
    };
    if keys.just_pressed(KeyCode::Escape) {
        disarm(&mut rebind);
        return;
    }
    if awaiting_release {
        if sources.all_released() {
            if let Some(armed) = rebind.armed.as_mut() {
                armed.awaiting_release = false;
            }
        }
        return;
    }

    let captured = match device {
        RebindDevice::Desk => sources.captured_desk(),
        RebindDevice::Pad => sources.captured_pad(),
    };
    let Some(source) = captured else {
        return;
    };
    // What else answers on this source: an action in the same live set, or a
    // trigger on a live ship section, which the table cannot see. The policy
    // that turns that into a refusal is `RebindSurface::Settings` - one table
    // for every rebind surface in the game, so the pointer rule and the
    // refuse-rather-than-warn rule are stated once.
    let held_by = bindings
        .conflict_for(action, source)
        .map(|taken_by| RebindHolder::Action(taken_by.follows.unwrap_or(taken_by.name)))
        .or_else(|| section_conflict(bindings.get(action), source, &sections));
    if let RebindVerdict::Refuse(refusal) = rebind_verdict(RebindSurface::Settings, source, held_by)
    {
        play_menu_deny(&mut commands, bank.as_deref());
        rebind.refusal = Some(refusal);
        return;
    }

    let Some(current) = bindings.get(action) else {
        disarm(&mut rebind);
        return;
    };
    let spec = current.spec().captured(source);
    // The verdict above already refused every collision `commit_rebind`
    // checks, so what is left is the table refusing the spec itself - not a
    // press the player can fix by picking another key. The capture stays
    // armed and the deny cue plays; the reason goes to the log.
    if let Err(reason) = bindings.commit_rebind(action, spec) {
        warn!("settings rebind of `{action}` refused: {reason}");
        play_menu_deny(&mut commands, bank.as_deref());
        return;
    }
    disarm(&mut rebind);
}

/// Every live section that carries a player trigger, with the stable id the
/// refusal names it by.
type SectionBindings<'w, 's> = Query<
    'w,
    's,
    (
        &'static EntityId,
        Option<&'static SpaceshipThrusterInputBinding>,
        Option<&'static SpaceshipTurretInputBinding>,
        Option<&'static SpaceshipTorpedoInputBinding>,
        Option<&'static SpaceshipRailgunInputBinding>,
        Option<&'static SpaceshipMiningInputBinding>,
    ),
    Or<(
        With<SpaceshipThrusterInputBinding>,
        With<SpaceshipTurretInputBinding>,
        With<SpaceshipTorpedoInputBinding>,
        With<SpaceshipRailgunInputBinding>,
        With<SpaceshipMiningInputBinding>,
    )>,
>;

/// What a LIVE ship section already spends `source` on.
///
/// A section's trigger is not a registry action - it lives on the section
/// entity, authored per ship - so [`InputBindings::conflict_for`] cannot see
/// it and the guard was one-directional: the Ship pane refuses a section
/// binding a flight verb holds, and nothing refused a flight verb landing on
/// a section's trigger. Every base scenario arms its turrets on the right
/// trigger, so Main Drive could be bound to it and one pull would burn AND
/// fire.
///
/// Only actions that can be live WITH the ship are checked, for the same
/// reason `conflict_for` checks contexts: an interface verb on the turret
/// trigger is not a collision, because the flight rig is down while the
/// interface holds the screen.
fn section_conflict(
    action: Option<&ActionBinding>,
    source: InputSource,
    sections: &SectionBindings,
) -> Option<RebindHolder> {
    if !action?.context.overlaps(ActionContext::Flight) {
        return None;
    }
    sections
        .iter()
        .find(|(_, thruster, turret, torpedo, railgun, mining)| {
            let held = |binds: Option<&Vec<InputSource>>| {
                binds.is_some_and(|binds| binds.contains(&source))
            };
            held(thruster.map(|b| &b.0))
                || held(turret.map(|b| &b.0))
                || held(torpedo.map(|b| &b.0))
                || held(railgun.map(|b| &b.0))
                || held(mining.map(|b| &b.0))
        })
        .map(|(id, ..)| RebindHolder::Section(id.0.to_string()))
}

/// Drop the armed chip and the refusal beside it, marking the resource changed
/// exactly once so the body redraws.
fn disarm(rebind: &mut ResMut<'_, PendingRebind>) {
    if rebind.armed.is_some() || rebind.refusal.is_some() {
        rebind.armed = None;
        rebind.refusal = None;
    }
}

/// One rebindable row: the action, then a chip per device column.
///
/// A column with no source of its own is not a chip. `rcs_aim` is raw mouse
/// motion and `camera_rotate` is motion plus a stick: an action is MOVED here,
/// never given a button it never had, because a key bound to a `Vec2` action
/// would read as bound and do nothing.
fn spawn_rebind_row(
    list: &mut ChildSpawnerCommands,
    action: &ActionBinding,
    rebind: &PendingRebind,
    glyphs: Option<&KeyGlyphs>,
) {
    list.spawn((
        Name::new(format!("Keybind: {}", action.label)),
        Node {
            width: percent(100),
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: px(GAP_L),
            ..default()
        },
    ))
    .with_children(|row| {
        row.spawn((
            UiText,
            Text::new(action.label.to_string()),
            TextFont {
                font_size: FontSize::Px(13.0),
                ..default()
            },
            TextColor(Color::NONE),
            ThemedText::new(UiColorType::TextBody),
            // The label takes ALL the leftover width, so the two chip columns
            // land at the same x on every row. Sized by the label instead, a
            // long verb pushed its chips right and the column read as ragged.
            Node {
                flex_grow: 1.0,
                flex_basis: px(0),
                ..default()
            },
        ));
        spawn_chip(
            row,
            action,
            RebindDevice::Desk,
            !action.keyboard.is_empty(),
            &action.keyboard_chips(),
            rebind,
            glyphs,
        );
        spawn_chip(
            row,
            action,
            RebindDevice::Pad,
            !action.gamepad.is_empty(),
            &action.gamepad_chips(),
            rebind,
            glyphs,
        );
    });
}

/// One device column of a rebind row: a button when the action holds a source
/// there, plain text when it does not.
///
/// The button carries NO label of its own - [`spawn_binding_chips`] fills it
/// with keycap pictures instead, which is why it is built from an empty
/// `segmented_option`.
fn spawn_chip(
    row: &mut ChildSpawnerCommands,
    action: &ActionBinding,
    device: RebindDevice,
    rebindable: bool,
    chips: &[BindingChip],
    rebind: &PendingRebind,
    glyphs: Option<&KeyGlyphs>,
) {
    let armed = rebind.armed_on(action.name, device);
    // A fixed-width CELL, not a fixed-width chip: `segmented_option` brings its
    // own `Node` and a second one would replace the button's padding with this.
    let mut cell = row.spawn((
        Name::new(format!("Controls Cell: {} {:?}", action.name, device)),
        Node {
            width: px(CHIP_WIDTH),
            ..default()
        },
    ));
    if !rebindable {
        // The SAME chip, wearing the disabled face: a column an action cannot
        // hold a button in still reads as a chip in the column, and the paint
        // is what says it will not take a press. `InteractionDisabled` also
        // stops it lighting under the pointer, which a bare frame could not.
        cell.with_children(|cell| {
            cell.spawn((
                Name::new(format!("Controls Fixed: {} {:?}", action.name, device)),
                segmented_option(""),
                InteractionDisabled,
            ))
            .with_children(|slot| {
                spawn_binding_chips(
                    slot,
                    chips,
                    glyphs,
                    UiColorType::TextMuted,
                    Some(UiColorType::TextMuted),
                );
            });
        });
        return;
    }
    // A refused press marks what holds its source: this chip when its action
    // is the holder, or the armed chip itself when nothing on the tab holds
    // it (the pointer, a ship section). The armed chip is otherwise a blank
    // selected face waiting for its press.
    let holder = rebind.refused_by() == Some((action.name, device));
    let refused_here = armed && rebind.refused_without_row();
    cell.with_children(|cell| {
        let mut chip = cell.spawn((
            Name::new(format!("Rebind: {} {:?}", action.name, device)),
            segmented_option(""),
            RebindChip {
                action: action.name,
                device,
            },
            observe(on_rebind_chip),
        ));
        if holder || refused_here {
            chip.insert(ButtonVariant::Danger);
        }
        if armed {
            if !refused_here {
                chip.insert(Selected);
            }
            // A blank keycap-sized slot: with no child the face collapses to
            // its padding and the armed chip vanishes from the row.
            chip.with_child((
                Name::new("Rebind Armed Slot"),
                Node {
                    width: px(CHIP_GLYPH_PX),
                    height: px(CHIP_GLYPH_PX),
                    ..default()
                },
            ));
        } else {
            chip.with_children(|slot| {
                spawn_binding_chips(slot, chips, glyphs, UiColorType::TextBody, None);
            });
        }
    });
}

/// Draw one binding column: a KEYCAP per chip where the pack has art for it,
/// the chip's own text where it does not.
///
/// A keycap is sized off its measured cap rect ([`KeyCap::node`]), so the wide
/// ones (Space, Shift, Tab) keep their proportions instead of being squashed
/// into a square.
pub(crate) fn spawn_binding_chips(
    slot: &mut ChildSpawnerCommands,
    chips: &[BindingChip],
    glyphs: Option<&KeyGlyphs>,
    text_color: UiColorType,
    // `None` = the art as drawn. A disabled row passes a tint so the PICTURE
    // greys with its text: while the tint reached the text branch alone, an
    // unchangeable row - Escape, Aim - drew a full-brightness keycap
    // indistinguishable from the rebindable row under it.
    glyph_tint: Option<UiColorType>,
) {
    if chips.is_empty() {
        slot.spawn((
            UiText,
            Text::new("Unbound"),
            TextFont {
                font_size: FontSize::Px(12.0),
                ..default()
            },
            TextColor(Color::NONE),
            ThemedText::new(text_color),
        ));
        return;
    }
    for chip in chips {
        let cap =
            glyphs.and_then(|glyphs| chip.glyph.as_deref().and_then(|label| glyphs.get(label)));
        match cap {
            Some(cap) => {
                let (image, node) = cap.node(CHIP_GLYPH_PX);
                let mut cap =
                    slot.spawn((Name::new(format!("Keycap: {}", chip.text)), image, node));
                if let Some(tint) = glyph_tint {
                    cap.insert(ThemedImageTint::new(tint));
                }
            }
            None => {
                slot.spawn((
                    UiText,
                    Text::new(chip.text.clone()),
                    TextFont {
                        font_size: FontSize::Px(12.0),
                        ..default()
                    },
                    TextColor(Color::NONE),
                    ThemedText::new(text_color),
                ));
            }
        }
    }
}

/// How wide each device column of a Controls row is. Fixed so the two columns
/// line up down the tab whatever a row happens to be bound to.
const CHIP_WIDTH: f32 = 132.0;

/// How tall a keycap picture is drawn in a Controls chip. Width follows the
/// art, so this is the ONE number that sets the row rhythm.
const CHIP_GLYPH_PX: f32 = 20.0;

/// Mirror a volume slider's value onto its track's resource as it is dragged.
/// bevy's `slider_self_update` (registered alongside this) commits the value
/// onto the slider's own `SliderValue`; this copies it to the resource, whose
/// change then drives the audio and the save-on-change persistence. Guarded on
/// [`VolumeSlider`], whose channel says which resource to write, so it ignores
/// any other slider.
/// One notch of a volume slider: the arrow-key step, and the spacing the drag
/// cue ticks at.
const VOLUME_STEP: f32 = 0.05;

/// Which `step`-wide notch a value falls in. The drag cue's whole detent.
fn notch(value: f32, step: f32) -> i32 {
    (value / step).round() as i32
}

pub(crate) fn on_volume_slider_change(
    change: On<ValueChange<f32>>,
    sliders: Query<&VolumeSlider>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
    mut master: ResMut<MasterVolume>,
    mut interface: ResMut<InterfaceVolume>,
    mut world: ResMut<WorldVolume>,
    mut music: ResMut<MusicVolume>,
) {
    let Ok(slider) = sliders.get(change.source) else {
        return;
    };
    let value = change.value.clamp(0.0, 1.0);
    let was = match slider.0 {
        VolumeChannel::Master => master.0,
        VolumeChannel::Interface => interface.0,
        VolumeChannel::World => world.0,
        VolumeChannel::Music => music.0,
    };
    match slider.0 {
        VolumeChannel::Master => *master = MasterVolume(value),
        VolumeChannel::Interface => *interface = InterfaceVolume(value),
        VolumeChannel::World => *world = WorldVolume(value),
        VolumeChannel::Music => *music = MusicVolume(value),
    }

    // The detent, and it has to be counted here. `SliderStep` governs the
    // arrow keys and a click on the track; the DRAG path rounds on
    // `SliderPrecision`, which this slider does not carry and nothing in the
    // repo sets - so a drag emits a raw float every frame it moves and a
    // straight `value != was` would tick once per FRAME. The notch index is
    // the comparison the old one only looked like. The volume itself stays
    // continuous: the tick is the detent, not the value.
    if notch(value, VOLUME_STEP) == notch(was, VOLUME_STEP) {
        return;
    }
    play_detent_tick(&mut commands, bank.as_deref());
}

/// Mirror a sensitivity slider's value onto [`MouseSensitivity`] as it is
/// dragged, and tick once per detent crossed - the volume slider's contract, on
/// the mouse gains.
///
/// The slider reports a PERCENTAGE of the path's own baseline; the resource
/// stores the raw engine gain, and `apply_mouse_sensitivity` (nova_input) puts
/// it on the live bindings - which is what makes a slider moved from the pause
/// overlay reach a ship that is already flying, with no respawn or reload.
pub(crate) fn on_sensitivity_slider_change(
    change: On<ValueChange<f32>>,
    sliders: Query<&SensitivitySlider>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
    mut sensitivity: ResMut<MouseSensitivity>,
) {
    let Ok(slider) = sliders.get(change.source) else {
        return;
    };
    let path = slider.0;
    let range = path.range();
    let was = sensitivity.percent(path);
    let value = range.clamp_percent(change.value);
    sensitivity.set_percent(path, value);

    // The same detent rule the volume sliders use: a DRAG emits a raw float
    // every frame it moves, so the tick has to count notches rather than
    // compare values.
    let step = range.percent_step();
    if notch(value, step) == notch(was, step) {
        return;
    }
    play_detent_tick(&mut commands, bank.as_deref());
}

/// The UI cue one crossed slider detent makes. Shared so the audio and mouse
/// sliders cannot end up ticking differently.
fn play_detent_tick(commands: &mut Commands, bank: Option<&SoundBank<UiSfx>>) {
    if let Some(bank) = bank {
        commands.trigger(PlaySound::ui(
            bank.get(UiSfx::UiTick),
            SoundCategoryType::UiTick,
        ));
    }
}

/// Keep each volume slider's percent readout in sync with its own value. The
/// bar fill is the shared `slider_track`, shown by nova_ui's
/// `sync_slider_tracks` in every theme - so this only owns the `NN%` text. Runs
/// every frame; there is at most one Audio tab open (main-menu or pause), and
/// none while no settings panel is open.
pub(crate) fn sync_volume_slider(
    sliders: Query<(&SliderValue, &VolumeSlider)>,
    mut labels: Query<(&mut Text, &VolumeLabel)>,
) {
    for (value, slider) in &sliders {
        for (mut text, label) in &mut labels {
            if label.0 == slider.0 {
                set_label(&mut text, volume_label(value.0));
            }
        }
    }
}

/// Write `reading` onto a label only when it differs.
///
/// Both sync systems run every frame the tab is open, by design: the label is
/// spawned by the tab body and a `Changed<SliderValue>` gate would leave a
/// freshly built one blank. So the guard is on the WRITE - an unconditional
/// assignment marks every readout changed each frame and hands the layout pass
/// work it has nothing to do with.
fn set_label(text: &mut Mut<Text>, reading: String) {
    if text.0 != reading {
        text.0 = reading;
    }
}

/// Keep each sensitivity slider's percent readout in sync with its own value,
/// exactly as [`sync_volume_slider`] does for the mixer tracks.
pub(crate) fn sync_sensitivity_slider(
    sliders: Query<(&SliderValue, &SensitivitySlider)>,
    mut labels: Query<(&mut Text, &SensitivityLabel)>,
) {
    for (value, slider) in &sliders {
        for (mut text, label) in &mut labels {
            if label.0 == slider.0 {
                set_label(&mut text, percent_label(value.0));
            }
        }
    }
}

/// The controls that are not enhanced-input actions, and so are not in the
/// registry: raw `ButtonInput` chords read by the pause overlay. They stay
/// declared here until someone names them.
const FIXED_ROWS: &[(&str, &str, &str, &str)] = &[("SYSTEM", "Pause / Menu", "Esc", "Start")];

/// One read-only keybind row: the action on the left, the keyboard and gamepad
/// bindings on the right, in the same two columns a rebindable row uses so the
/// fixed chords line up with the ones above them.
pub(crate) fn spawn_keybind_row(
    list: &mut ChildSpawnerCommands,
    action: &str,
    keyboard: &str,
    gamepad: &str,
    glyphs: Option<&KeyGlyphs>,
) {
    list.spawn((
        Name::new(format!("Keybind: {action}")),
        Node {
            width: percent(100),
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: px(GAP_L),
            ..default()
        },
    ))
    .with_children(|row| {
        row.spawn((
            UiText,
            Text::new(action.to_string()),
            TextFont {
                font_size: FontSize::Px(13.0),
                ..default()
            },
            TextColor(Color::NONE),
            ThemedText::new(UiColorType::TextBody),
            Node {
                flex_grow: 1.0,
                flex_basis: px(0),
                ..default()
            },
        ));
        for (device, column) in [("Desk", keyboard), ("Pad", gamepad)] {
            // A fixed chord is spelled, not bound, so it has no `InputSource`
            // to label - the spelling IS the keycap key, which is why `Esc`
            // sits in the glyph table beside `Escape`.
            let chip = BindingChip {
                text: column.to_string(),
                glyph: Some(column.to_string()),
            };
            row.spawn((
                Name::new(format!("Controls Cell: {action} {device}")),
                Node {
                    width: px(CHIP_WIDTH),
                    ..default()
                },
            ))
            .with_children(|cell| {
                cell.spawn((
                    Name::new(format!("Controls Fixed: {action} {device}")),
                    segmented_option(""),
                    InteractionDisabled,
                ))
                .with_children(|slot| {
                    spawn_binding_chips(
                        slot,
                        &[chip],
                        glyphs,
                        UiColorType::TextMuted,
                        Some(UiColorType::TextMuted),
                    );
                });
            });
        }
    });
}
