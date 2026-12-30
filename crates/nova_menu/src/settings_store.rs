//! The persisted form of the player settings.
//!
//! The settings menu writes a handful of Bevy resources; this module snapshots
//! them into one versionable blob and names the store key. Storage, and its
//! best-effort semantics, belong to [`nova_assets::persist`].
//!
//! Every field carries a serde default, so a store written before a setting
//! existed still loads and picks that setting's default - which is what lets the
//! three mixer-bus volumes join `master_volume` without invalidating anyone's
//! saved file.

use std::collections::BTreeMap;

use bevy::prelude::*;
use nova_assets::persist;
use nova_gameplay::prelude::{
    harness_env_active, GraphicsBudget, GraphicsQuality, InterfaceTimeType,
};
use nova_hud::prelude::{MessageNextType, RibbonModeType, StatusBarSetting};
use nova_input::prelude::{BindingSpec, InputBindings, MouseInvertY, MousePath, MouseSensitivity};
use nova_interface::prelude::NovaOsMonitorSettings;
use nova_sound::prelude::{
    InterfaceVolume, MasterVolume, MusicVolume, SoundSwitchType, WorldVolume,
};
use nova_ui::theme::{SelectedUiTheme, PHOSPHOR_THEME_ID};
use serde::{Deserialize, Serialize};

use crate::settings::{
    FieldNoteSetting, FocusPauseSetting, TrainingPromptSetting, UiScaleSetting, VsyncSetting,
    WindowModeSetting,
};

/// The persisted form of the settings: plain, versionable data decoupled from
/// the live resources. Missing/extra fields are tolerated by serde defaults so
/// an older or newer file still loads.
/// Not `Copy`: `keybinds` owns heap data. Nothing needed the bound - the
/// value is built once per save and read through `&self` - so dropping it
/// cost no call site.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct PersistedSettings {
    /// Whether the game makes sound at all. The volumes below are saved as
    /// they stand, also while this is off. An older store with no field makes
    /// sound. Not the console's [`Self::nova_os_sound_enabled`].
    #[serde(default = "default_sound")]
    pub sound: bool,
    /// Linear master volume `0.0..=1.0`.
    #[serde(default = "default_volume")]
    pub master_volume: f32,
    /// Linear volume of the Interface mixer bus (UI chrome).
    #[serde(default = "default_volume")]
    pub interface_volume: f32,
    /// The Effects slider (everything in the world). Stored under its old
    /// name, `world_volume`.
    #[serde(default = "default_volume")]
    pub world_volume: f32,
    /// The Music slider. v0.17.0 saved this field for a slider that played
    /// nothing and v0.18.0 dropped it; a file that still carries it loads
    /// that value.
    #[serde(default = "default_volume")]
    pub music_volume: f32,
    /// Raw mouse-look gain (ship steering, free look, turret aim).
    #[serde(default = "default_look_sensitivity")]
    pub mouse_look_sensitivity: f32,
    /// Raw gain of mouse-driven RCS translation.
    #[serde(default = "default_rcs_sensitivity")]
    pub mouse_rcs_sensitivity: f32,
    /// Raw gain of free-camera mouse look.
    #[serde(default = "default_free_camera_sensitivity")]
    pub mouse_free_camera_sensitivity: f32,
    /// Whether mouse look pitches the other way.
    #[serde(default)]
    pub mouse_invert_y: bool,
    /// The graphics preset, or `Custom` when the four `graphics_*` levers
    /// below are the budget. A tier here wins over the levers, so a store
    /// written before the levers existed still loads as its tier.
    #[serde(default)]
    pub graphics_quality: GraphicsPresetSetting,
    /// [`GraphicsBudget::particles`], read under `Custom`.
    #[serde(default = "default_particles")]
    pub graphics_particles: bool,
    /// [`GraphicsBudget::render_scale`], read under `Custom` and clamped on
    /// load like the sensitivities.
    #[serde(default = "default_render_scale")]
    pub graphics_render_scale: f32,
    /// [`GraphicsBudget::transient_lights`], read under `Custom`.
    #[serde(default = "default_transient_lights")]
    pub graphics_transient_lights: usize,
    /// [`GraphicsBudget::shake`], read under `Custom`.
    #[serde(default = "default_shake")]
    pub graphics_shake: bool,
    /// The selected UI theme, by stable id (`base/phosphor`, `base/hardware`,
    /// or a theme a mod declares). A string, not an enum: the set of themes is
    /// open, and a mod's theme has to survive a restart.
    #[serde(default = "default_ui_theme")]
    pub ui_theme: String,
    /// NOVA OS BRIGHT knob detent.
    #[serde(default = "default_bright_detent")]
    pub nova_os_bright_detent: usize,
    /// NOVA OS SCAN knob detent.
    #[serde(default = "default_scan_detent")]
    pub nova_os_scan_detent: usize,
    /// NOVA OS SND speaker toggle (default ON).
    #[serde(default = "default_sound_enabled")]
    pub nova_os_sound_enabled: bool,
    /// Windowed or borderless fullscreen. Written on every platform; only the
    /// native build has a row that moves it.
    #[serde(default)]
    pub window_mode: WindowModeSetting,
    /// Whether presentation waits for the display's refresh. Written on every
    /// platform; only the native build has a row that moves it.
    #[serde(default)]
    pub vsync: VsyncSetting,
    /// How large the interface draws.
    #[serde(default)]
    pub ui_scale: UiScaleSetting,
    /// Whether losing the window pauses play. An older store with no field
    /// takes the default, which keeps the run going.
    #[serde(default)]
    pub focus_pause: FocusPauseSetting,
    /// Whether the main menu shows its corner prompt. This is the ONE place
    /// the first-launch training offer is remembered: an older store with no
    /// field at all takes the default and shows the prompt once.
    #[serde(default)]
    pub training_prompt: TrainingPromptSetting,
    /// Whether the main menu shows its field note. An older store with no
    /// field takes the default and shows the hint, the same way a fresh
    /// install does.
    #[serde(default)]
    pub field_note: FieldNoteSetting,
    /// When the flight HUD's keybind ribbon shows. An older store with no
    /// field takes the default, which hides the ribbon by itself.
    #[serde(default)]
    pub keybind_ribbon: RibbonModeType,
    /// Whether the flight HUD shows the FPS and version bar.
    #[serde(default)]
    pub status_bar: bool,
    /// Whether the next message comes by itself. An older store with no field
    /// takes the default, which goes on by itself.
    #[serde(default)]
    pub message_next: MessageNextType,
    /// Whether the world goes on while the TAB interface is open. An older
    /// store with no field takes the default, which goes on.
    #[serde(default)]
    pub interface_time: InterfaceTimeType,
    /// Keybinds the player moved, by action name. Only the CHANGED rows are
    /// here, so a default the game later moves reaches a player who never
    /// touched that row.
    #[serde(default)]
    pub keybinds: BTreeMap<String, BindingSpec>,
}

fn default_sound() -> bool {
    SoundSwitchType::default().is_on()
}

fn default_volume() -> f32 {
    MasterVolume::default().0
}

fn default_look_sensitivity() -> f32 {
    MousePath::Look.default_raw()
}

fn default_rcs_sensitivity() -> f32 {
    MousePath::Rcs.default_raw()
}

fn default_free_camera_sensitivity() -> f32 {
    MousePath::FreeCamera.default_raw()
}

fn default_particles() -> bool {
    GraphicsBudget::default().particles
}

fn default_render_scale() -> f32 {
    GraphicsBudget::default().render_scale
}

fn default_transient_lights() -> usize {
    GraphicsBudget::default().transient_lights
}

fn default_shake() -> bool {
    GraphicsBudget::default().shake
}

/// The persisted graphics preset: [`GraphicsQuality`]'s three tiers, plus the
/// `Custom` a hand-assembled budget saves as. A store word only: live, a
/// custom budget is one whose [`GraphicsBudget::preset`] is `None`.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum GraphicsPresetSetting {
    /// [`GraphicsQuality::Low`].
    Low,
    /// [`GraphicsQuality::Medium`].
    Medium,
    /// [`GraphicsQuality::High`].
    #[default]
    High,
    /// None of the tiers: the `graphics_*` levers are the budget.
    Custom,
}

impl GraphicsPresetSetting {
    /// The word a live budget saves as.
    pub fn of(budget: GraphicsBudget) -> Self {
        match budget.preset() {
            Some(GraphicsQuality::Low) => Self::Low,
            Some(GraphicsQuality::Medium) => Self::Medium,
            Some(GraphicsQuality::High) => Self::High,
            None => Self::Custom,
        }
    }

    /// The tier this word names, `None` for `Custom`.
    pub fn tier(self) -> Option<GraphicsQuality> {
        match self {
            Self::Low => Some(GraphicsQuality::Low),
            Self::Medium => Some(GraphicsQuality::Medium),
            Self::High => Some(GraphicsQuality::High),
            Self::Custom => None,
        }
    }
}

/// The theme a store written before this field, or by a player who never
/// opened Settings, comes back as: the base terminal look.
fn default_ui_theme() -> String {
    PHOSPHOR_THEME_ID.to_string()
}

fn default_bright_detent() -> usize {
    NovaOsMonitorSettings::default().bright_detent
}

fn default_scan_detent() -> usize {
    NovaOsMonitorSettings::default().scan_detent
}

fn default_sound_enabled() -> bool {
    NovaOsMonitorSettings::default().sound_enabled
}

// Every field defaults through the `#[serde(default = ...)]` fn beside it, so
// the value a fresh install starts on and the value an older store falls back
// to are the same one number, named once.
impl Default for PersistedSettings {
    fn default() -> Self {
        Self {
            sound: default_sound(),
            master_volume: default_volume(),
            interface_volume: default_volume(),
            world_volume: default_volume(),
            music_volume: default_volume(),
            mouse_look_sensitivity: default_look_sensitivity(),
            mouse_rcs_sensitivity: default_rcs_sensitivity(),
            mouse_free_camera_sensitivity: default_free_camera_sensitivity(),
            mouse_invert_y: false,
            graphics_quality: GraphicsPresetSetting::default(),
            graphics_particles: default_particles(),
            graphics_render_scale: default_render_scale(),
            graphics_transient_lights: default_transient_lights(),
            graphics_shake: default_shake(),
            ui_theme: default_ui_theme(),
            nova_os_bright_detent: default_bright_detent(),
            nova_os_scan_detent: default_scan_detent(),
            nova_os_sound_enabled: default_sound_enabled(),
            window_mode: WindowModeSetting::default(),
            vsync: VsyncSetting::default(),
            ui_scale: UiScaleSetting::default(),
            focus_pause: FocusPauseSetting::default(),
            training_prompt: TrainingPromptSetting::default(),
            field_note: FieldNoteSetting::default(),
            keybind_ribbon: RibbonModeType::default(),
            status_bar: false,
            message_next: MessageNextType::default(),
            interface_time: InterfaceTimeType::default(),
            keybinds: BTreeMap::new(),
        }
    }
}

impl PersistedSettings {
    /// The persisted graphics budget as the live resource: the tier's budget
    /// under a tier, the four levers under `Custom`, with the render scale
    /// clamped so a hand-edited fraction can only load as one the row could
    /// have produced.
    pub fn graphics_budget(&self) -> GraphicsBudget {
        match self.graphics_quality.tier() {
            Some(tier) => GraphicsBudget::for_quality(tier),
            None => GraphicsBudget {
                particles: self.graphics_particles,
                render_scale: self
                    .graphics_render_scale
                    .clamp(GraphicsBudget::MIN_RENDER_SCALE, 1.0),
                transient_lights: self.graphics_transient_lights,
                shake: self.graphics_shake,
            },
        }
    }

    /// The persisted Invert Y switch as the live resource.
    pub fn mouse_invert_y(&self) -> MouseInvertY {
        if self.mouse_invert_y {
            MouseInvertY::On
        } else {
            MouseInvertY::Off
        }
    }

    /// The persisted mouse sensitivities as the live resource, with every
    /// value clamped - a hand-edited or out-of-range number can only ever load
    /// as one the slider could have produced.
    pub fn mouse_sensitivity(&self) -> MouseSensitivity {
        let mut sensitivity = MouseSensitivity::default();
        sensitivity.set_raw(MousePath::Look, self.mouse_look_sensitivity);
        sensitivity.set_raw(MousePath::Rcs, self.mouse_rcs_sensitivity);
        sensitivity.set_raw(MousePath::FreeCamera, self.mouse_free_camera_sensitivity);
        sensitivity
    }

    /// The persisted NOVA OS monitor settings as the live resource.
    pub fn nova_os_monitor(&self) -> NovaOsMonitorSettings {
        let mut monitor = NovaOsMonitorSettings {
            bright_detent: self.nova_os_bright_detent,
            scan_detent: self.nova_os_scan_detent,
            sound_enabled: self.nova_os_sound_enabled,
        };
        // Clamp like the volume beside it: a corrupt index survives the read
        // paths (they clamp) but breaks the wrapping knob cycle.
        monitor.clamp_detents();
        monitor
    }
}

/// The store key: `<config_dir>/nova-protocol/settings.ron` on native,
/// `nova_protocol.settings` in localStorage on the web.
pub(crate) const KEY: &str = "settings";

/// Where the settings file lands.
///
/// `None` is the player's own store: the platform config directory (or
/// `$NOVA_CONFIG_ROOT`) on native, the origin's localStorage on the web.
///
/// A root exists so a test can drive the load and save paths without moving
/// `NOVA_CONFIG_ROOT`, which is process-wide: a fixture that repoints it is
/// also repointing every fixture running beside it, which is how a settings
/// test once made an unrelated panel test read a look sensitivity of 300
/// percent.
#[derive(Resource, Default, Clone, Debug, PartialEq, Eq)]
pub struct SettingsStoreRoot(pub Option<std::path::PathBuf>);

impl SettingsStoreRoot {
    /// The store this root names, or `None` when the platform offers none.
    ///
    /// `pub(crate)`, not private: the training record is a second file in the
    /// same profile directory, so one override redirects both.
    pub(crate) fn store(&self) -> Option<nova_assets::storage::PlatformStorage> {
        nova_assets::storage::platform_at(self.0.as_deref())
    }
}

/// How far this app's store reaches into the player's settings file.
///
/// Reading and writing are separate powers, because the apps that want them
/// are different apps. EVERY app reads, so an example that supplies its own
/// game plugins still flies on the player's own sensitivity, keybinds and
/// quality preset. Only an app that carries a settings PANEL writes, because a
/// panel is the only place a player asks for a change to be kept - a bench
/// that pokes `GraphicsQuality` on a keypress is not.
///
/// One enum and not two flags: "writes but does not read" is the combination
/// that must not exist, because it saves the defaults the run started on over
/// whatever the player had.
///
/// Inserted either way, so a scripted run can ASSERT that its store is inert
/// rather than trust that it is: a run whose store went live would start from
/// the developer's own keybinds and end by overwriting them, and both halves of
/// that are silent.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingsStoreAccess {
    /// Neither direction: every setting holds its default for the whole run
    /// and no file is touched. What a scripted run gets, and the default here
    /// because a store nobody configured must not write.
    #[default]
    Inert,
    /// Read at startup, never written. What an app with no settings panel
    /// gets.
    Read,
    /// Read at startup and written back as the player edits.
    ReadWrite,
}

impl SettingsStoreAccess {
    /// Whether the store is read into the live resources at startup.
    pub fn reads(self) -> bool {
        !matches!(self, Self::Inert)
    }

    /// Whether an edit reaches the file.
    pub fn writes(self) -> bool {
        matches!(self, Self::ReadWrite)
    }
}

/// Run condition on both write systems, so the write direction can be granted
/// after the plugin is built - which is what [`allow_settings_saves`] does.
fn the_store_writes(access: Res<SettingsStoreAccess>) -> bool {
    access.writes()
}

/// Grant this app the write direction.
///
/// Called by [`NovaMenuPlugin`](crate::NovaMenuPlugin): a settings panel is
/// what makes a setting worth keeping, so it is what turns a reading store
/// into a writing one. An INERT store stays inert - a scripted run must not
/// start saving because it happened to build a menu.
///
/// # Panics
///
/// If no [`SettingsStorePlugin`] has been added. Every caller adds it first,
/// under its own guard; a silent no-op here would be a menu that cannot save.
pub fn allow_settings_saves(app: &mut App) {
    let mut access = app.world_mut().resource_mut::<SettingsStoreAccess>();
    if *access == SettingsStoreAccess::Read {
        *access = SettingsStoreAccess::ReadWrite;
    }
}

/// The saved settings, or `None` if nothing has been saved yet (or the store is
/// unreadable/corrupt). `None` means "use the defaults".
pub fn load_settings(root: &SettingsStoreRoot) -> Option<PersistedSettings> {
    persist::load_from(&root.store()?, KEY)
}

/// Persist the settings. Best-effort - failures are logged, not returned.
pub fn save_settings(root: &SettingsStoreRoot, settings: &PersistedSettings) {
    let Some(store) = root.store() else {
        warn!("persist[{KEY}]: no store available; the value will not persist");
        return;
    };
    persist::save_to(&store, KEY, settings);
}

/// Reads the store into the live settings resources at startup and, where the
/// app may, writes it back as they change.
///
/// Separate from [`NovaMenuPlugin`](crate::NovaMenuPlugin) because a settings
/// PANEL is not what makes a setting apply. `AppBuilder` adds this to every
/// app, so an example that supplies its own game plugins and never builds a
/// menu still flies on the player's own mouse sensitivity, keybinds, volumes
/// and quality preset instead of silently on the defaults - while staying
/// unable to write any of them back, because it has nowhere for a player to
/// ask for that ([`SettingsStoreAccess`]).
///
/// Owns the settings-backed resources as well as both directions, so the
/// plugin stands alone: an app with this and nothing else has a complete,
/// loaded settings state.
pub struct SettingsStorePlugin {
    /// How far this app's store reaches; see [`SettingsStoreAccess`].
    ///
    /// The write direction can also be granted afterwards, by
    /// [`allow_settings_saves`], which is how the menu upgrades the store
    /// `AppBuilder` already gave the app.
    pub access: SettingsStoreAccess,
    /// Where the file lands; see [`SettingsStoreRoot`]. `None` is the player's
    /// own store, which is what every shipped app wants.
    pub root: Option<std::path::PathBuf>,
}

impl SettingsStorePlugin {
    /// A store that READS for a human at the keyboard and is INERT under a
    /// scripted run ([`harness_env_active`]).
    ///
    /// Reading only, because this is what every app gets: an app earns the
    /// write direction by carrying a settings panel, and says so with
    /// [`allow_settings_saves`].
    ///
    /// A capture or a probe sweep must produce the same frames and the same
    /// numbers on any machine, and the developer's own graphics preset, theme
    /// or window mode would otherwise decide what a screenshot shows. The
    /// write direction matters more: a scripted run that saves is a run that
    /// rewrites the settings of whoever launched it, which is how a screenshot
    /// pass once overwrote a keybind table (see `tests::support`).
    ///
    /// NATIVE only: a wasm build has no process environment, so `var_os` is
    /// always `None` and this always reads. A web app that must be inert -
    /// `nova_perf_web` - says so with the field instead.
    pub fn from_env() -> Self {
        Self {
            access: if harness_env_active() {
                SettingsStoreAccess::Inert
            } else {
                SettingsStoreAccess::Read
            },
            root: None,
        }
    }
}

impl Plugin for SettingsStorePlugin {
    fn build(&self, app: &mut App) {
        // Every one of these is owned by some other plugin in the assembled
        // app - the mixer buses and the quality preset by `NovaGameplayPlugin`,
        // the sensitivities by `NovaInputPlugin`, the theme selection by `NovaUiPlugin`,
        // the monitor knobs by `InterfacePlugin`. `init_resource` is idempotent,
        // so initing them here as well is what lets this plugin be added first,
        // last, or alone.
        app.init_resource::<SoundSwitchType>();
        app.init_resource::<MasterVolume>();
        app.init_resource::<InterfaceVolume>();
        app.init_resource::<WorldVolume>();
        app.init_resource::<MusicVolume>();
        app.init_resource::<MouseSensitivity>();
        app.init_resource::<MouseInvertY>();
        app.init_resource::<GraphicsBudget>();
        app.init_resource::<SelectedUiTheme>();
        app.init_resource::<NovaOsMonitorSettings>();
        app.init_resource::<WindowModeSetting>();
        app.init_resource::<VsyncSetting>();
        app.init_resource::<UiScaleSetting>();
        app.init_resource::<FocusPauseSetting>();
        app.init_resource::<TrainingPromptSetting>();
        app.init_resource::<FieldNoteSetting>();
        app.init_resource::<RibbonModeType>();
        app.init_resource::<StatusBarSetting>();
        app.init_resource::<MessageNextType>();
        app.init_resource::<InterfaceTimeType>();
        // The keybind overrides land on the same table every rig is built
        // from, so the load needs it present even in an app that has not added
        // `NovaInputPlugin` yet.
        app.init_resource::<InputBindings>();

        app.insert_resource(SettingsStoreRoot(self.root.clone()));
        app.insert_resource(self.access);

        if !self.access.reads() {
            return;
        }
        app.add_systems(Startup, load_persisted_settings);
        app.init_resource::<PendingSettingsSave>();
        // Registered for any READING store and gated on the write direction,
        // because the menu grants that while it builds - which is after this.
        app.add_systems(Update, persist_settings_on_change.run_if(the_store_writes));
        app.add_systems(Last, flush_settings_on_exit.run_if(the_store_writes));
        // Behind the same switch as the load: the mode only ever arrives from
        // the store, so an inert run has no mode to apply and must leave the
        // harness's window alone.
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(Update, (apply_window_mode, apply_vsync));
        app.add_systems(Update, apply_ui_scale);
    }
}

/// Action IDs that a release saved and this build renamed, old to new: the
/// `novaos_*` monitor keys of v0.14.0 and the Hull pane's `ship_*` keys of
/// v0.18.0, now the Hull pane. A saved row under an old ID moves to its new
/// ID on load, so the next save writes only the new ID. `apply_overrides`
/// warns and skips every other unknown ID.
const RENAMED_ACTIONS: [(&str, &str); 19] = [
    ("novaos_toggle", "interface_toggle"),
    ("novaos_orbit_left", "viewer_orbit_left"),
    ("novaos_orbit_right", "viewer_orbit_right"),
    ("novaos_orbit_up", "viewer_orbit_up"),
    ("novaos_orbit_down", "viewer_orbit_down"),
    ("novaos_pan_forward", "viewer_pan_forward"),
    ("novaos_pan_back", "viewer_pan_back"),
    ("novaos_pan_left", "viewer_pan_left"),
    ("novaos_pan_right", "viewer_pan_right"),
    ("novaos_reframe", "viewer_reframe"),
    ("novaos_next", "viewer_next"),
    ("novaos_prev", "viewer_prev"),
    ("ship_mates", "hull_mates"),
    ("ship_repair", "hull_repair"),
    ("ship_rebind", "hull_rebind"),
    ("ship_delete", "hull_delete"),
    ("ship_part_roll", "hull_part_roll"),
    ("ship_part_socket", "hull_part_socket"),
    ("ship_pick", "hull_pick"),
];

/// Load the persisted settings once at startup and write them into the live
/// resources. A missing/corrupt store is a no-op (the resources keep their
/// defaults). Runs before the first `Update`, so nova_gameplay's apply systems
/// (gated on `resource_changed`) push the loaded values onto the engine on the
/// first frame.
pub(crate) fn load_persisted_settings(mut live: LiveSettingsMut, root: Res<SettingsStoreRoot>) {
    let Some(saved) = load_settings(&root) else {
        return;
    };
    *live.sound = SoundSwitchType::from(saved.sound);
    *live.volume = MasterVolume(saved.master_volume.clamp(0.0, 1.0));
    *live.interface_volume = InterfaceVolume(saved.interface_volume.clamp(0.0, 1.0));
    *live.world_volume = WorldVolume(saved.world_volume.clamp(0.0, 1.0));
    *live.music_volume = MusicVolume(saved.music_volume.clamp(0.0, 1.0));
    *live.sensitivity = saved.mouse_sensitivity();
    *live.invert_y = saved.mouse_invert_y();
    *live.budget = saved.graphics_budget();
    *live.theme = SelectedUiTheme(saved.ui_theme.clone());
    *live.monitor = saved.nova_os_monitor();
    *live.window_mode = saved.window_mode;
    *live.vsync = saved.vsync;
    *live.interface.ui_scale = saved.ui_scale;
    *live.focus_pause = saved.focus_pause;
    *live.interface.training_prompt = saved.training_prompt;
    *live.interface.field_note = saved.field_note;
    *live.interface.keybind_ribbon = saved.keybind_ribbon;
    *live.interface.status_bar = StatusBarSetting(saved.status_bar);
    *live.interface.message_next = saved.message_next;
    *live.interface.interface_time = saved.interface_time;
    // Before the first rig is built: the flight rig spawns with the player
    // ship, which is a scenario away, so a saved keybind is on the table by
    // the time anything reads it.
    let mut keybinds = saved.keybinds;
    for (old, new) in RENAMED_ACTIONS {
        if let Some(spec) = keybinds.remove(old) {
            // A row already saved under the new ID is newer than the old one.
            keybinds.entry(new.to_string()).or_insert(spec);
        }
    }
    live.bindings.apply_overrides(&keybinds);
}

/// Every resource the store fills, as one parameter: the startup load writes
/// all of them, and bevy caps a system at sixteen parameters.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct LiveSettingsMut<'w> {
    sound: ResMut<'w, SoundSwitchType>,
    volume: ResMut<'w, MasterVolume>,
    interface_volume: ResMut<'w, InterfaceVolume>,
    world_volume: ResMut<'w, WorldVolume>,
    music_volume: ResMut<'w, MusicVolume>,
    sensitivity: ResMut<'w, MouseSensitivity>,
    invert_y: ResMut<'w, MouseInvertY>,
    budget: ResMut<'w, GraphicsBudget>,
    theme: ResMut<'w, SelectedUiTheme>,
    monitor: ResMut<'w, NovaOsMonitorSettings>,
    window_mode: ResMut<'w, WindowModeSetting>,
    vsync: ResMut<'w, VsyncSetting>,
    focus_pause: ResMut<'w, FocusPauseSetting>,
    interface: InterfaceSettingsMut<'w>,
    bindings: ResMut<'w, InputBindings>,
}

/// The Interface tab's own settings in [`LiveSettingsMut`], nested to keep
/// that parameter under bevy's cap of sixteen.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct InterfaceSettingsMut<'w> {
    ui_scale: ResMut<'w, UiScaleSetting>,
    training_prompt: ResMut<'w, TrainingPromptSetting>,
    field_note: ResMut<'w, FieldNoteSetting>,
    keybind_ribbon: ResMut<'w, RibbonModeType>,
    status_bar: ResMut<'w, StatusBarSetting>,
    message_next: ResMut<'w, MessageNextType>,
    interface_time: ResMut<'w, InterfaceTimeType>,
}

/// Put the chosen window mode on the primary window. Native only - see
/// [`WindowModeSetting`].
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn apply_window_mode(
    setting: Res<WindowModeSetting>,
    mut windows: Query<&mut Window, With<bevy::window::PrimaryWindow>>,
) {
    use bevy::window::{MonitorSelection, WindowMode};

    if !setting.is_changed() {
        return;
    }
    let mode = match *setting {
        WindowModeSetting::Windowed => WindowMode::Windowed,
        WindowModeSetting::Borderless => {
            WindowMode::BorderlessFullscreen(MonitorSelection::Current)
        }
    };
    for mut window in &mut windows {
        if window.mode != mode {
            window.mode = mode;
        }
    }
}

/// Put the chosen present mode on the primary window. Native only - see
/// [`VsyncSetting`].
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn apply_vsync(
    setting: Res<VsyncSetting>,
    mut windows: Query<&mut Window, With<bevy::window::PrimaryWindow>>,
) {
    if !setting.is_changed() {
        return;
    }
    let mode = setting.present_mode();
    for mut window in &mut windows {
        if window.present_mode != mode {
            window.present_mode = mode;
        }
    }
}

/// Put the chosen interface scale on bevy's [`UiScale`]. `Option` on the
/// target: a headless rig without bevy's `UiPlugin` has none, and this must
/// not panic it.
pub(crate) fn apply_ui_scale(setting: Res<UiScaleSetting>, scale: Option<ResMut<UiScale>>) {
    if !setting.is_changed() {
        return;
    }
    let Some(mut scale) = scale else {
        return;
    };
    let factor = setting.factor();
    if scale.0 != factor {
        scale.0 = factor;
    }
}

/// Idle frames a settings value must hold steady before it is written to disk.
/// Debounces the volume slider, whose drag mutates `MasterVolume` every frame:
/// without this, one drag would trigger a full config write per frame. ~0.25s at
/// 60fps - imperceptible for a settings save, and it collapses a whole drag (or
/// a track-click, which emits no final `ValueChange`) into a single write.
pub(crate) const SETTINGS_SAVE_DEBOUNCE_FRAMES: u32 = 15;

/// Persist the settings a short beat after the player stops editing. Any change
/// (re)arms the debounce; the save fires once the value has held steady for
/// [`SETTINGS_SAVE_DEBOUNCE_FRAMES`]. The initial add (startup load /
/// `init_resource`) is skipped via `is_added`, so a launch that changes nothing
/// never arms the debounce and never rewrites the store. `Local` holds the idle
/// countdown: `None` = nothing pending, `Some(n)` = `n` idle frames so far.
pub(crate) fn persist_settings_on_change(
    settings: LiveSettings,
    mut pending: ResMut<PendingSettingsSave>,
    root: Res<SettingsStoreRoot>,
) {
    if settings.edited() {
        // A fresh edit: (re)start the debounce, coalescing a drag's per-frame
        // changes into one pending save.
        pending.idle_frames = Some(0);
        return;
    }
    if let Some(frames) = pending.idle_frames {
        if frames + 1 >= SETTINGS_SAVE_DEBOUNCE_FRAMES {
            // NOTE: `save_settings` fsyncs on the calling thread, and this
            // debounce expires ~0.25s after the player closes the pause menu -
            // inside the first gameplay frames after Resume. Accepted while the
            // blob is this small; the fix, if a frame ever shows it, is the
            // `IoTaskPool` or a flush on `OnExit(Paused)`.
            save_settings(&root, &settings.snapshot());
            pending.idle_frames = None;
        } else {
            pending.idle_frames = Some(frames + 1);
        }
    }
}

/// Every resource the store holds, as one system parameter: the two systems
/// that write the file both need all of them, and a settings added to one and
/// not the other is how a value silently stops being saved.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct LiveSettings<'w> {
    sound: Res<'w, SoundSwitchType>,
    volume: Res<'w, MasterVolume>,
    interface_volume: Res<'w, InterfaceVolume>,
    world_volume: Res<'w, WorldVolume>,
    music_volume: Res<'w, MusicVolume>,
    sensitivity: Res<'w, MouseSensitivity>,
    invert_y: Res<'w, MouseInvertY>,
    budget: Res<'w, GraphicsBudget>,
    theme: Res<'w, SelectedUiTheme>,
    monitor: Res<'w, NovaOsMonitorSettings>,
    window_mode: Res<'w, WindowModeSetting>,
    vsync: Res<'w, VsyncSetting>,
    focus_pause: Res<'w, FocusPauseSetting>,
    interface: InterfaceSettings<'w>,
    bindings: Res<'w, InputBindings>,
}

/// The Interface tab's own settings in [`LiveSettings`], nested to keep that
/// parameter under bevy's cap of sixteen.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct InterfaceSettings<'w> {
    ui_scale: Res<'w, UiScaleSetting>,
    training_prompt: Res<'w, TrainingPromptSetting>,
    field_note: Res<'w, FieldNoteSetting>,
    keybind_ribbon: Res<'w, RibbonModeType>,
    status_bar: Res<'w, StatusBarSetting>,
    message_next: Res<'w, MessageNextType>,
    interface_time: Res<'w, InterfaceTimeType>,
}

impl LiveSettings<'_> {
    /// Whether the player moved something this frame. The initial add (startup
    /// load / `init_resource`) does not count: a launch that changes nothing
    /// must not rewrite the store.
    fn edited(&self) -> bool {
        let moved = |changed: bool, added: bool| changed && !added;
        moved(self.sound.is_changed(), self.sound.is_added())
            || moved(self.volume.is_changed(), self.volume.is_added())
            || moved(
                self.interface_volume.is_changed(),
                self.interface_volume.is_added(),
            )
            || moved(self.world_volume.is_changed(), self.world_volume.is_added())
            || moved(self.music_volume.is_changed(), self.music_volume.is_added())
            || moved(self.sensitivity.is_changed(), self.sensitivity.is_added())
            || moved(self.invert_y.is_changed(), self.invert_y.is_added())
            || moved(self.budget.is_changed(), self.budget.is_added())
            || moved(self.theme.is_changed(), self.theme.is_added())
            || moved(self.monitor.is_changed(), self.monitor.is_added())
            || moved(self.window_mode.is_changed(), self.window_mode.is_added())
            || moved(self.vsync.is_changed(), self.vsync.is_added())
            || moved(self.focus_pause.is_changed(), self.focus_pause.is_added())
            || self.interface.edited()
            || moved(self.bindings.is_changed(), self.bindings.is_added())
    }

    /// The persistable form of what is live right now.
    fn snapshot(&self) -> PersistedSettings {
        PersistedSettings {
            sound: self.sound.is_on(),
            master_volume: self.volume.factor(),
            interface_volume: self.interface_volume.factor(),
            world_volume: self.world_volume.factor(),
            music_volume: self.music_volume.factor(),
            mouse_look_sensitivity: self.sensitivity.raw(MousePath::Look),
            mouse_rcs_sensitivity: self.sensitivity.raw(MousePath::Rcs),
            mouse_free_camera_sensitivity: self.sensitivity.raw(MousePath::FreeCamera),
            mouse_invert_y: self.invert_y.inverted(),
            graphics_quality: GraphicsPresetSetting::of(*self.budget),
            graphics_particles: self.budget.particles,
            graphics_render_scale: self.budget.render_scale,
            graphics_transient_lights: self.budget.transient_lights,
            graphics_shake: self.budget.shake,
            ui_theme: self.theme.0.clone(),
            nova_os_bright_detent: self.monitor.bright_detent,
            nova_os_scan_detent: self.monitor.scan_detent,
            nova_os_sound_enabled: self.monitor.sound_enabled,
            window_mode: *self.window_mode,
            vsync: *self.vsync,
            ui_scale: *self.interface.ui_scale,
            focus_pause: *self.focus_pause,
            training_prompt: *self.interface.training_prompt,
            field_note: *self.interface.field_note,
            keybind_ribbon: *self.interface.keybind_ribbon,
            status_bar: self.interface.status_bar.0,
            message_next: *self.interface.message_next,
            interface_time: *self.interface.interface_time,
            keybinds: self.bindings.overrides(),
        }
    }
}

impl InterfaceSettings<'_> {
    /// Whether the player moved one of these this frame; the initial add
    /// does not count, as in [`LiveSettings::edited`].
    fn edited(&self) -> bool {
        let moved = |changed: bool, added: bool| changed && !added;
        moved(self.ui_scale.is_changed(), self.ui_scale.is_added())
            || moved(
                self.training_prompt.is_changed(),
                self.training_prompt.is_added(),
            )
            || moved(self.field_note.is_changed(), self.field_note.is_added())
            || moved(self.status_bar.is_changed(), self.status_bar.is_added())
            || moved(
                self.keybind_ribbon.is_changed(),
                self.keybind_ribbon.is_added(),
            )
            || moved(self.message_next.is_changed(), self.message_next.is_added())
            || moved(
                self.interface_time.is_changed(),
                self.interface_time.is_added(),
            )
    }
}

/// The debounce countdown, as a resource rather than a `Local` so
/// [`flush_settings_on_exit`] can see that a write is owed. `None` = nothing
/// pending, `Some(n)` = `n` idle frames so far.
#[derive(Resource, Default)]
pub(crate) struct PendingSettingsSave {
    idle_frames: Option<u32>,
}

/// Write an owed settings save before the process goes away.
///
/// The debounce is [`SETTINGS_SAVE_DEBOUNCE_FRAMES`] (~0.25s) and the Exit
/// button writes [`AppExit`] the same frame it is clicked, so a value edited
/// just before quitting is otherwise lost. Runs in `Last`, which the app
/// runner drains `AppExit` after.
pub(crate) fn flush_settings_on_exit(
    mut exits: MessageReader<AppExit>,
    settings: LiveSettings,
    mut pending: ResMut<PendingSettingsSave>,
    root: Res<SettingsStoreRoot>,
) {
    if exits.is_empty() || pending.idle_frames.is_none() {
        return;
    }
    exits.clear();
    save_settings(&root, &settings.snapshot());
    pending.idle_frames = None;
}

// The storage backends live in `nova_assets::persist` and are tested there. What
// is left to pin here is the VALUE: that every field round-trips, and that an
// older store missing a field still loads on its serde default - so adding a
// setting never invalidates a player's saved store.
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use std::collections::BTreeMap;

    use nova_assets::{
        persist::{load_from, save_to},
        storage::NativeStorage,
    };
    use nova_gameplay::prelude::{GraphicsBudget, GraphicsQuality, InterfaceTimeType};
    use nova_hud::prelude::{MessageNextType, RibbonModeType};
    use nova_input::prelude::{MousePath, MouseSensitivity};
    use nova_interface::prelude::NovaOsMonitorSettings;
    use nova_sound::prelude::{InterfaceVolume, MusicVolume, WorldVolume};
    use nova_ui::theme::{HARDWARE_THEME_ID, PHOSPHOR_THEME_ID};

    mod access;

    use super::{GraphicsPresetSetting, PersistedSettings, KEY};
    use crate::settings::{
        FieldNoteSetting, FocusPauseSetting, TrainingPromptSetting, UiScaleSetting, VsyncSetting,
        WindowModeSetting,
    };

    fn temp_store(name: &str) -> NativeStorage {
        NativeStorage::at(std::env::temp_dir().join(format!("nova_settings_{name}")))
    }

    fn clear(store: &NativeStorage) {
        let _ = std::fs::remove_dir_all(store.path(KEY).parent().unwrap());
    }

    /// Plant bytes the codec must survive, bypassing it.
    fn write_raw(store: &NativeStorage, bytes: &[u8]) {
        let path = store.path(KEY);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
    }

    #[test]
    fn save_then_load_round_trips() {
        let store = temp_store("round_trip");
        clear(&store);

        // Non-default monitor detents + SND off, so the round-trip proves the NOVA OS
        // chin fields persist.
        let settings = PersistedSettings {
            sound: false,
            master_volume: 0.4,
            interface_volume: 0.6,
            world_volume: 0.7,
            music_volume: 0.2,
            mouse_look_sensitivity: MousePath::Look.range().raw(150.0),
            mouse_rcs_sensitivity: MousePath::Rcs.range().raw(300.0),
            mouse_free_camera_sensitivity: MousePath::FreeCamera.range().raw(250.0),
            mouse_invert_y: true,
            graphics_quality: GraphicsPresetSetting::Custom,
            graphics_particles: true,
            graphics_render_scale: 0.85,
            graphics_transient_lights: 3,
            graphics_shake: false,
            ui_theme: HARDWARE_THEME_ID.to_string(),
            nova_os_bright_detent: 3,
            nova_os_scan_detent: 0,
            nova_os_sound_enabled: false,
            window_mode: WindowModeSetting::Borderless,
            vsync: VsyncSetting::Off,
            ui_scale: UiScaleSetting::Large,
            focus_pause: FocusPauseSetting::Pause,
            training_prompt: TrainingPromptSetting::Hidden,
            field_note: FieldNoteSetting::Hidden,
            keybind_ribbon: RibbonModeType::Off,
            status_bar: true,
            message_next: MessageNextType::Key,
            interface_time: InterfaceTimeType::Stops,
            keybinds: BTreeMap::new(),
        };
        save_to(&store, KEY, &settings);
        assert!(
            store.path(KEY).exists(),
            "save_to must create the file and its parent dir"
        );
        assert_eq!(
            load_from::<PersistedSettings>(&store, KEY),
            Some(settings.clone()),
            "settings round-trip through RON"
        );
        assert_eq!(
            load_from::<PersistedSettings>(&store, KEY)
                .unwrap()
                .nova_os_monitor(),
            NovaOsMonitorSettings {
                bright_detent: 3,
                scan_detent: 0,
                sound_enabled: false,
            },
            "the persisted monitor fields rebuild the live monitor resource"
        );

        clear(&store);
    }

    #[test]
    fn missing_file_loads_none() {
        let store = temp_store("missing");
        clear(&store);
        assert_eq!(
            load_from::<PersistedSettings>(&store, KEY),
            None,
            "a missing file reads as no saved settings"
        );
    }

    #[test]
    fn corrupt_file_loads_none() {
        let store = temp_store("corrupt");
        clear(&store);
        write_raw(&store, b"not ron {{{");
        assert_eq!(
            load_from::<PersistedSettings>(&store, KEY),
            None,
            "corrupt data reads as none, not a panic"
        );
        clear(&store);
    }

    /// An older file carrying only `master_volume` still loads (serde
    /// defaults), so adding a setting - the three mixer buses included - never
    /// invalidates a saved store.
    #[test]
    fn partial_file_uses_defaults() {
        let store = temp_store("partial");
        clear(&store);
        write_raw(&store, b"(master_volume: 0.5)");
        assert_eq!(
            load_from::<PersistedSettings>(&store, KEY),
            Some(PersistedSettings {
                sound: true,
                master_volume: 0.5,
                interface_volume: InterfaceVolume::default().0,
                world_volume: WorldVolume::default().0,
                music_volume: MusicVolume::default().0,
                mouse_look_sensitivity: MousePath::Look.default_raw(),
                mouse_rcs_sensitivity: MousePath::Rcs.default_raw(),
                mouse_free_camera_sensitivity: MousePath::FreeCamera.default_raw(),
                mouse_invert_y: false,
                graphics_quality: GraphicsPresetSetting::default(),
                graphics_particles: true,
                graphics_render_scale: 1.0,
                graphics_transient_lights: 6,
                graphics_shake: true,
                ui_theme: PHOSPHOR_THEME_ID.to_string(),
                nova_os_bright_detent: NovaOsMonitorSettings::default().bright_detent,
                nova_os_scan_detent: NovaOsMonitorSettings::default().scan_detent,
                nova_os_sound_enabled: NovaOsMonitorSettings::default().sound_enabled,
                window_mode: WindowModeSetting::default(),
                vsync: VsyncSetting::default(),
                ui_scale: UiScaleSetting::default(),
                focus_pause: FocusPauseSetting::default(),
                training_prompt: TrainingPromptSetting::default(),
                field_note: FieldNoteSetting::default(),
                keybind_ribbon: RibbonModeType::default(),
                status_bar: false,
                message_next: MessageNextType::default(),
                interface_time: InterfaceTimeType::default(),
                keybinds: BTreeMap::new(),
            }),
            "a missing field falls back to its serde default"
        );
        clear(&store);
    }

    /// A store written by a build with the three-tier preset and no levers
    /// loads as that tier's whole budget; a `Custom` store loads its levers,
    /// with a hand-edited render scale clamped to what the row can produce.
    #[test]
    fn a_tier_loads_its_budget_and_custom_loads_the_levers() {
        let store = temp_store("graphics_budget");
        clear(&store);
        write_raw(&store, b"(graphics_quality: Low)");
        assert_eq!(
            load_from::<PersistedSettings>(&store, KEY)
                .unwrap()
                .graphics_budget(),
            GraphicsBudget::for_quality(GraphicsQuality::Low),
            "an older Low store is still the Low budget"
        );

        write_raw(
            &store,
            b"(graphics_quality: Custom, graphics_shake: false, graphics_render_scale: 0.1)",
        );
        let budget = load_from::<PersistedSettings>(&store, KEY)
            .unwrap()
            .graphics_budget();
        assert_eq!(
            budget,
            GraphicsBudget {
                shake: false,
                render_scale: GraphicsBudget::MIN_RENDER_SCALE,
                ..GraphicsBudget::for_quality(GraphicsQuality::High)
            },
            "Custom reads the levers, the missing ones at High, the scale clamped"
        );
        assert_eq!(budget.preset(), None, "and it is no tier");
        clear(&store);
    }

    /// The prompt is a FIRST-LAUNCH offer, so "no file yet" and "no field yet"
    /// must both mean "offer it". Anything else and a fresh install either
    /// never meets the first mission or meets it forever.
    #[test]
    fn a_store_with_no_training_prompt_field_still_offers_the_prompt() {
        let store = temp_store("training_prompt_absent");
        clear(&store);
        write_raw(&store, b"(master_volume: 0.5)");
        assert_eq!(
            load_from::<PersistedSettings>(&store, KEY).map(|saved| saved.training_prompt),
            Some(TrainingPromptSetting::Shown)
        );
        clear(&store);
    }

    /// The field note is a HINT the player can switch off, so a store written
    /// before the switch existed - and a fresh install - must both show it.
    /// Anything else and the upgrade silently takes the corner's second notice
    /// away from everyone who already had it.
    #[test]
    fn a_store_with_no_field_note_field_still_shows_the_note() {
        let store = temp_store("field_note_absent");
        clear(&store);
        write_raw(&store, b"(master_volume: 0.5)");
        assert_eq!(
            load_from::<PersistedSettings>(&store, KEY).map(|saved| saved.field_note),
            Some(FieldNoteSetting::Shown)
        );
        clear(&store);
    }

    /// A store written before the ribbon row existed takes Auto, the ribbon
    /// that hides by itself.
    #[test]
    fn a_store_with_no_keybind_ribbon_field_takes_auto() {
        let store = temp_store("keybind_ribbon_absent");
        clear(&store);
        write_raw(&store, b"(master_volume: 0.5)");
        assert_eq!(
            load_from::<PersistedSettings>(&store, KEY).map(|saved| saved.keybind_ribbon),
            Some(RibbonModeType::Auto)
        );
        clear(&store);
    }

    /// A store written before the messages row existed goes on by itself.
    #[test]
    fn a_store_with_no_message_next_field_takes_auto() {
        let store = temp_store("message_next_absent");
        clear(&store);
        write_raw(&store, b"(master_volume: 0.5)");
        assert_eq!(
            load_from::<PersistedSettings>(&store, KEY).map(|saved| saved.message_next),
            Some(MessageNextType::Auto)
        );
        clear(&store);
    }

    /// A store written before the window-mode row existed opens borderless.
    ///
    /// The field carries `#[serde(default)]`, so "no choice recorded" and "no
    /// field at all" are the same answer - which is what makes changing the
    /// default a change to fresh installs and to nobody else.
    #[test]
    fn an_older_store_without_a_window_mode_opens_borderless() {
        let store = temp_store("window_mode_absent");
        clear(&store);
        write_raw(&store, b"(master_volume: 0.5)");
        assert_eq!(
            load_from::<PersistedSettings>(&store, KEY).map(|saved| saved.window_mode),
            Some(WindowModeSetting::Borderless),
            "a store with no window-mode field takes the current default"
        );
        clear(&store);
    }

    /// A player who asked for a window keeps one.
    ///
    /// The pair to the test above: the new default reaches installs that never
    /// chose, and an explicit choice is not quietly upgraded out from under
    /// the player who made it.
    #[test]
    fn an_explicitly_saved_windowed_choice_survives_a_restart() {
        let store = temp_store("window_mode_explicit");
        clear(&store);
        save_to(
            &store,
            KEY,
            &PersistedSettings {
                window_mode: WindowModeSetting::Windowed,
                ..PersistedSettings::default()
            },
        );
        assert_eq!(
            load_from::<PersistedSettings>(&store, KEY).map(|saved| saved.window_mode),
            Some(WindowModeSetting::Windowed),
            "an explicit Windowed choice is not replaced by the fresh-install default"
        );
        clear(&store);
    }

    /// The UI theme choice survives a save/load round-trip as a stable ID -
    /// the whole point of the format: a theme a MOD declares has an id this
    /// crate has never heard of, so the store must carry the string through
    /// untouched rather than an enum it can name.
    #[test]
    fn the_ui_theme_id_persists_across_save_load() {
        let store = temp_store("ui_theme");
        clear(&store);

        let settings = PersistedSettings {
            ui_theme: "wildcat/amber_crt".to_string(),
            ..PersistedSettings::default()
        };
        save_to(&store, KEY, &settings);
        assert_eq!(
            load_from::<PersistedSettings>(&store, KEY).map(|s| s.ui_theme),
            Some("wildcat/amber_crt".to_string()),
            "a mod's theme id round-trips through the store unchanged"
        );

        // A store written before the field defaults to the base terminal look.
        write_raw(&store, b"(master_volume: 0.5)");
        assert_eq!(
            load_from::<PersistedSettings>(&store, KEY).map(|s| s.ui_theme),
            Some(PHOSPHOR_THEME_ID.to_string()),
            "a store with no ui_theme field falls back to base/phosphor"
        );
        clear(&store);
    }

    /// The mixer-bus volumes persist, a store written before they existed
    /// still loads on their defaults, a v0.17.0 store loads the music volume
    /// it saved, and a v0.18.0 store, which has none, loads the default.
    #[test]
    fn the_mixer_bus_volumes_persist_and_an_older_store_still_loads() {
        let store = temp_store("bus_volumes");
        clear(&store);

        let settings = PersistedSettings {
            interface_volume: 0.35,
            world_volume: 0.85,
            music_volume: 0.15,
            ..PersistedSettings::default()
        };
        save_to(&store, KEY, &settings);
        let saved = load_from::<PersistedSettings>(&store, KEY).expect("the store round-trips");
        assert_eq!(
            (
                saved.interface_volume,
                saved.world_volume,
                saved.music_volume
            ),
            (0.35, 0.85, 0.15)
        );

        // A store written before the buses existed: every bus falls back to
        // its default rather than failing the load.
        write_raw(&store, b"(master_volume: 0.5)");
        let older =
            load_from::<PersistedSettings>(&store, KEY).expect("an older store still loads");
        assert_eq!(older.master_volume, 0.5);
        assert_eq!(
            (
                older.interface_volume,
                older.world_volume,
                older.music_volume
            ),
            (
                InterfaceVolume::default().0,
                WorldVolume::default().0,
                MusicVolume::default().0
            )
        );

        // v0.17.0 saved the music volume; v0.18.0 saved the other three only.
        write_raw(
            &store,
            b"(master_volume: 0.5, interface_volume: 0.6, world_volume: 0.7, music_volume: 0.15)",
        );
        let v0_17 = load_from::<PersistedSettings>(&store, KEY).expect("a v0.17.0 store loads");
        assert_eq!(v0_17.music_volume, 0.15);
        write_raw(
            &store,
            b"(master_volume: 0.5, interface_volume: 0.6, world_volume: 0.7)",
        );
        let v0_18 = load_from::<PersistedSettings>(&store, KEY).expect("a v0.18.0 store loads");
        assert_eq!(v0_18.music_volume, MusicVolume::default().0);
        clear(&store);
    }

    /// The three mouse sensitivities persist as RAW gains, a store written
    /// before they existed loads on their defaults, and a number no slider
    /// could have produced is clamped on the way back into the resource.
    #[test]
    fn the_mouse_sensitivities_persist_default_and_clamp() {
        let store = temp_store("mouse_sensitivity");
        clear(&store);

        let non_default = PersistedSettings {
            mouse_look_sensitivity: MousePath::Look.range().raw(120.0),
            mouse_rcs_sensitivity: MousePath::Rcs.range().raw(420.0),
            mouse_free_camera_sensitivity: MousePath::FreeCamera.range().raw(280.0),
            ..PersistedSettings::default()
        };
        save_to(&store, KEY, &non_default);
        let saved = load_from::<PersistedSettings>(&store, KEY).expect("the store round-trips");
        let live = saved.mouse_sensitivity();
        assert!((live.percent(MousePath::Look) - 120.0).abs() < 1e-2);
        assert!((live.percent(MousePath::Rcs) - 420.0).abs() < 1e-2);
        assert!((live.percent(MousePath::FreeCamera) - 280.0).abs() < 1e-2);

        // A pre-sensitivity store: every path falls back to its default rather
        // than failing the load, so adding the setting invalidated nobody's
        // saved file.
        write_raw(&store, b"(master_volume: 0.5)");
        let older =
            load_from::<PersistedSettings>(&store, KEY).expect("a pre-sensitivity store loads");
        assert_eq!(older.master_volume, 0.5);
        assert_eq!(older.mouse_sensitivity(), MouseSensitivity::default());

        // A hand-edited store, well past both ends and one value not a number
        // at all: what reaches the resource is always inside the slider's own
        // range.
        write_raw(
            &store,
            b"(mouse_look_sensitivity: 12.0, mouse_rcs_sensitivity: -3.0, \
              mouse_free_camera_sensitivity: NaN)",
        );
        let corrupt = load_from::<PersistedSettings>(&store, KEY)
            .expect("a corrupt-but-parsable store still loads")
            .mouse_sensitivity();
        assert!(
            (corrupt.percent(MousePath::Look) - 300.0).abs() < 1e-2,
            "clamped to the top"
        );
        assert!(
            (corrupt.percent(MousePath::Rcs) - 100.0).abs() < 1e-2,
            "clamped to the bottom"
        );
        assert_eq!(
            corrupt.free_camera,
            MousePath::FreeCamera.default_raw(),
            "a value that is not a number reads as the default"
        );
        clear(&store);
    }

    /// A moved keybind survives the round-trip, and a store written before
    /// keybinds were persisted still loads - which is the whole reason only
    /// the CHANGED rows go in the file.
    #[test]
    fn a_moved_keybind_persists_and_an_older_store_still_loads() {
        use nova_input::prelude::{BindingSpec, InputSource};

        let store = temp_store("keybinds");
        clear(&store);

        let mut keybinds = BTreeMap::new();
        keybinds.insert(
            "main_drive".to_string(),
            BindingSpec {
                keyboard: vec![InputSource::Keyboard(bevy::prelude::KeyCode::KeyJ)],
                gamepad: vec![],
            },
        );
        let settings = PersistedSettings {
            keybinds: keybinds.clone(),
            ..PersistedSettings::default()
        };
        save_to(&store, KEY, &settings);
        assert_eq!(
            load_from::<PersistedSettings>(&store, KEY).map(|s| s.keybinds),
            Some(keybinds),
            "the moved row round-trips through RON"
        );

        write_raw(&store, b"(master_volume: 0.5)");
        assert_eq!(
            load_from::<PersistedSettings>(&store, KEY).map(|s| s.keybinds),
            Some(BTreeMap::new()),
            "a store written before keybinds reads as no overrides"
        );
        clear(&store);
    }

    /// v0.14.0 saved the monitor keys under `novaos_*` IDs. A store with a
    /// moved row under an old ID loads onto the renamed action, and the next
    /// save holds only the new ID, so the player keeps the rebind.
    #[test]
    fn a_keybind_saved_under_a_shipped_novaos_id_loads_onto_its_renamed_action() {
        use bevy::{ecs::system::RunSystemOnce, prelude::*};
        use nova_input::prelude::{BindingSpec, InputBindings, InputSource};

        let dir = std::env::temp_dir().join("nova_settings_renamed_action");
        let _ = std::fs::remove_dir_all(&dir);
        let root = super::SettingsStoreRoot(Some(dir.clone()));
        let moved = BindingSpec {
            keyboard: vec![InputSource::Keyboard(KeyCode::F1)],
            gamepad: vec![],
        };
        super::save_settings(
            &root,
            &PersistedSettings {
                keybinds: BTreeMap::from([("novaos_toggle".to_string(), moved.clone())]),
                ..PersistedSettings::default()
            },
        );

        let mut app = App::new();
        app.insert_resource(InputBindings::from_actions(
            nova_hud::prelude::interface_bindings(),
        ));
        app.add_plugins(super::SettingsStorePlugin {
            access: super::SettingsStoreAccess::Read,
            root: Some(dir.clone()),
        });
        app.world_mut()
            .run_system_once(super::load_persisted_settings)
            .expect("the load runs");

        let bindings = app.world().resource::<InputBindings>();
        assert_eq!(
            bindings.get("interface_toggle").map(|action| action.spec()),
            Some(moved.clone()),
            "the saved row lands on the renamed action"
        );
        assert_eq!(
            bindings.overrides(),
            BTreeMap::from([("interface_toggle".to_string(), moved)]),
            "the next save writes the new ID only"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
