//! The player's heads-up display: the diegetic instruments and overlays drawn
//! for the player ship (velocity/flight status, lock crosshairs and dwell rings,
//! torpedo target reticles, ammo readouts, edge/threat indicators, objective
//! markers, the comms panel and the keybind dock). Each widget lives in its own
//! submodule, and almost every one is a [`HudTier`] layer: tagged,
//! HUD-managed, and cleared by the level the player's own hide-HUD toggle sets.
//!
//! The two cinematic surfaces are the deliberate exception. The title card
//! (`cinematic_title`) and the skip prompt (`cinematic_prompt`) spawn untagged
//! in `Startup` and drive their own visibility. Untagged means not HUD-managed -
//! `apply_hud_visibility` filters `With<HudTier>` - so each module owns its own
//! on-screen rule: the title card ignores the player's toggle, because a shot's
//! title belongs to the shot, and the skip prompt reads the level itself.
//!
//! Touch this crate (or add a module) to change what the player sees.
//! [`NovaHudPlugin`] adds every widget; the HUD reads gameplay state (locks,
//! flight, sections) but does not drive it, so the dependency runs
//! `nova_hud -> nova_gameplay` and never the reverse. This is the code-level
//! view; the HUD design lives in the wiki.
//!
//! CONVENTION - every world-space HUD mesh carries `NotShadowCaster`. An
//! instrument is a projection the flight computer draws for the pilot, not a
//! thing in the world, so it must not throw a shadow onto the scene. Bevy casts
//! from every `Mesh3d` by default and the opt-out is per-entity, so a new
//! instrument that forgets it drops its own shadow across the hull - the
//! velocity sphere sits a radius ahead of the ship, and its round shadow
//! covered the ship's own until this was swept in. Not `NotShadowReceiver` as
//! well: the holo instruments and the target-inset highlight are `unlit`, which
//! never samples lighting anyway, and the velocity widget's shading is
//! deliberate.

#![warn(missing_docs)]

use bevy::prelude::*;
use nova_events::units::prelude::*;
use nova_gameplay::prelude::*;
use nova_input::prelude::*;
use nova_ship::prelude::*;

use crate::prelude::*;

pub mod allegiance_markers;
pub mod ammo_readout;
pub mod anchored_chip;
pub mod beacon_chips;
pub mod bore_sight;
pub mod cargo_canister_chips;
pub mod cinematic_prompt;
pub mod cinematic_title;
pub mod comms_panel;
pub mod component_lock;
mod detection_warning;
pub mod docking_sight;
pub mod edge_indicators;
pub mod emphasis;
pub mod flight_status;
pub mod holo_instruments;
pub mod hud_keep_out;
pub mod hud_notice;
pub mod hull_shell;
mod interface_alarm;
pub mod interface_bindings;
pub mod key_glyphs;
pub mod keybind_dock;
pub mod lock_crosshairs;
pub mod lock_dwell_ring;
pub mod maneuver_instruments;
pub mod message_text;
pub mod objective_feedback;
pub mod objective_markers;
pub mod objective_stack;
pub mod pickup_sight;
pub mod pickup_tick;
pub mod preview;
pub mod readout;
pub mod screen_glow;
pub mod screen_indicator;
pub mod ship_jobs;
pub mod situation;
pub mod target_inset;
pub mod torpedo_target;
pub mod velocity;
pub mod waypoint_chip;

/// Live-tree UI layout rig shared by the world-anchored chip tests.
#[cfg(test)]
mod chip_layout_rig;

/// Every HUD submodule's prelude, plus the visibility and tier gating types, `NovaHudAssets`, and
/// `NovaHudPlugin` with its system sets.
pub mod prelude {
    pub use super::{
        allegiance_markers::prelude::*, ammo_readout::prelude::*, anchored_chip::prelude::*,
        beacon_chips::prelude::*, bore_sight::prelude::*, cargo_canister_chips::prelude::*,
        cinematic_prompt::prelude::*, cinematic_title::prelude::*, comms_panel::prelude::*,
        component_lock::prelude::*, docking_sight::prelude::*, edge_indicators::prelude::*,
        emphasis::prelude::*, flight_status::prelude::*, holo_instruments::prelude::*,
        hud_keep_out::prelude::*, hud_notice::prelude::*, hull_shell::prelude::*,
        interface_bindings::prelude::*, key_glyphs::prelude::*, keybind_dock::prelude::*,
        lock_crosshairs::prelude::*, lock_dwell_ring::prelude::*, maneuver_instruments::prelude::*,
        message_text::prelude::*, objective_feedback::prelude::*, objective_markers::prelude::*,
        objective_stack::prelude::*, pickup_sight::prelude::*, pickup_tick::prelude::*,
        preview::prelude::*, readout::prelude::*, screen_glow::prelude::*,
        screen_indicator::prelude::*, ship_jobs::prelude::*, situation::prelude::*,
        target_inset::prelude::*, torpedo_target::prelude::*, velocity::prelude::*,
        waypoint_chip::prelude::*, HudContextGate, HudInterfaceExempt, HudSelfDrivenVisibility,
        HudSituationSensingSystems, HudTier, HudVisibility, NovaHudAssets, NovaHudPlugin,
        NovaHudSystems, StatusBarSetting,
    };
}

/// Place [`NovaHudSystems`] in the gameplay frame: after the sections that
/// produce what the widgets read (ammo, locks, integrity), before the camera
/// that consumes the screen-space anchors they write. `nova_gameplay` chains
/// its own subsystem sets and no longer names the HUD, so this edge is the HUD
/// crate's to declare - it IS the seam. Both schedules, because the gameplay
/// chain is configured in both. Factored out so the test below exercises the
/// production wiring.
fn configure_hud_seam(app: &mut App) {
    app.configure_sets(
        Update,
        NovaHudSystems
            .after(SpaceshipSectionSystems)
            .before(NovaCameraSystems),
    );
    app.configure_sets(
        FixedUpdate,
        NovaHudSystems
            .after(SpaceshipSectionSystems)
            .before(NovaCameraSystems),
    );
}

/// System set that all HUD update systems belong to, for ordering against the rest of the app.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct NovaHudSystems;

/// The contextual-situation sense, ordered before [`NovaHudSystems`] so every
/// widget driver in that set reads the same frame's [`HudSituations`].
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct HudSituationSensingSystems;

/// Player-facing HUD level, cycled with grave/tilde: `On` is the full
/// contextual HUD - which is already near-empty in idle cruise and surfaces
/// each element while its situation is live - and `Cinematic` clears the
/// screen entirely.
///
/// The old three-level `All`/`Minimal`/`None` triple existed because the HUD
/// showed everything all the time, so "everything minus the chrome" was a
/// useful middle. Contextual visibility IS that middle now, and a manual
/// detail dial on top of it would just be a second, competing answer to the
/// same question. The menu (nova_menu) also drives this to `Cinematic` while
/// the main menu is up.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug, Hash, Default, Reflect)]
#[reflect(Resource)]
pub enum HudVisibility {
    #[default]
    /// The full contextual HUD.
    On,
    /// A clean screen for cinematic captures.
    Cinematic,
}

impl HudVisibility {
    /// The cycle order behind the grave/tilde key.
    pub fn next(self) -> Self {
        match self {
            HudVisibility::On => HudVisibility::Cinematic,
            HudVisibility::Cinematic => HudVisibility::On,
        }
    }

    /// Whether HUD widgets are visible at this level. Every tier answers the
    /// same at two levels (see [`HudTier`]), so the tier is not a parameter.
    pub fn shows(self) -> bool {
        matches!(self, HudVisibility::On)
    }
}

/// The kind of HUD widget a layer is, and - the part the enforcement actually
/// uses - the marker that says this subtree is HUD-MANAGED at all. Tag the
/// widget's root where it spawns; screen-indicator nodes resolve their tier
/// from the nearest tagged ancestor (or their own tag), so reconciled children
/// (pips, brackets, arrows) inherit their module's tier automatically, and an
/// untagged tree is left alone.
///
/// Since the level cycle collapsed to On/Cinematic the three variants no
/// longer differ in what the LEVEL does to them - all show at
/// `On`, all clear at `Cinematic`. They stay because they are the vocabulary
/// the HUD is documented and reasoned in (the wiki's tier table, the interface
/// exemption rules below), and because deciding a widget's kind at its spawn
/// site is what keeps the marker honest. Whether an element is on screen RIGHT
/// NOW is the contextual question, answered per widget by [`HudContextGate`].
/// Deliberately untagged: the juice gizmo flashes (juice.rs) are combat FX,
/// not HUD, and stay visible at every level.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug, Reflect)]
#[reflect(Component)]
pub enum HudTier {
    /// Flight/combat instruments (velocity sphere, flight chips, reticles, the
    /// target inset).
    Instrument,
    /// Learning aids and secondary overlays (the keybind dock, verb cues, edge
    /// indicators, objective markers).
    Chrome,
    /// Persistent status/reference chrome (the fps/version status bar): it
    /// rides the whole session rather than the moment-to-moment flight HUD,
    /// and the cinematic level still clears it so screenshots stay clean.
    /// Meant to persist
    /// through the command modal too - tag such a widget `HudInterfaceExempt` as
    /// well, which keeps it visible while the modal is open and z-lifts it
    /// above the backdrop.
    Status,
}

/// The contextual show rule on a HUD widget: `false` hides the widget (and its
/// screen-indicator descendants) even at [`HudVisibility::On`], because its
/// situation is not live. Absent means "always on",
/// which is what most widgets are - either they are unconditional (the velocity
/// shader, the speed chip) or they already gate themselves by driving their own
/// anchor/visibility (the reticle, the target inset).
///
/// Written by the widget's OWN driver from [`HudSituations`], enforced centrally
/// in `apply_hud_visibility` - because a projected indicator re-asserts
/// `Visibility::Visible` every frame downstream of any Update-schedule writer,
/// exactly like the level enforcement it rides along with.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug, Reflect)]
#[reflect(Component)]
pub struct HudContextGate(pub bool);

impl Default for HudContextGate {
    /// Open: a gate only ever narrows what the level already allows.
    fn default() -> Self {
        Self(true)
    }
}

/// Opt-out for widgets that drive their own `Visibility` every frame (the
/// gravity sphere hides itself in flat space): the level-change restore skips
/// them so it cannot stomp their state for a frame; the Hidden enforcement
/// still applies while their tier is off.
#[derive(Component, Clone, Copy, Debug, Reflect)]
#[reflect(Component)]
pub struct HudSelfDrivenVisibility;

/// Chrome that stays visible while the TAB interface or the command modal is
/// open: the dialogue box and the danger strip. Both surfaces hide ordinary
/// flight HUD and key hints so they own the screen; widgets tagged with this
/// marker are exempt from that hide and lifted over the surface, so the root
/// needs a `GlobalZIndex`. They are still subject to
/// the grave/tilde [`HudVisibility`] cycle. Tag the widget's tiered root.
#[derive(Component, Clone, Copy, Debug, Reflect)]
#[reflect(Component)]
pub struct HudInterfaceExempt;

/// Nav cyan, the family color of every flight-computer projection (the
/// destination marker tint, the orbit cue, the maneuver chips, the holo
/// ring).
pub(crate) const NAV_CYAN: Color = nova_ui::theme::semantic::NAV;

/// Objective gold, the "do this now" accent: the objective marker chip and
/// the hint-emphasis pulse draw from it. One hue
/// per meaning - cyan is nav infrastructure, red is threat, green is
/// own/done, gold is the current objective.
pub(crate) const OBJECTIVE_GOLD: Color = nova_ui::theme::semantic::OBJECTIVE;

/// Shared HUD art handles ([`NovaHudPlugin`] inits it): the target-reticle
/// sprite reused by the lock crosshairs, torpedo reticle and destination
/// marker. Populated by asset loading; read by the per-widget setup observers.
#[derive(Resource, Clone, Default, Debug)]
pub struct NovaHudAssets {
    /// The shared target-reticle sprite (lock crosshairs, torpedo reticle, destination marker).
    pub target_sprite: Handle<Image>,
    /// The NOVA CRT brand mark (the NOVA OS drawer plate logo).
    pub nova_crt_mark: Handle<Image>,
    /// The preloaded keycap glyphs, keyed by display label - the icon dock, the
    /// anchored verb cues and the objective stack's Tab affordance draw from
    /// here (see [`key_glyphs`]). Empty on bare-app rigs, which fall back to
    /// text chips.
    pub key_glyphs: key_glyphs::KeyGlyphs,
}

/// The player HUD umbrella: adds every widget sub-plugin and the observers
/// that spawn/despawn each [`HudTier`] layer with the player ship.
/// Inits [`NovaHudAssets`] and [`HudVisibility`], adds all the per-widget
/// plugins (velocity, flight status, maneuver instruments, crosshairs, insets,
/// readouts, indicators, objectives, comms, ...), runs `cycle_hud_visibility`
/// in Update within [`NovaHudSystems`], and runs `apply_hud_visibility` in
/// PostUpdate after `ScreenIndicatorSystems` and before UI layout.
#[derive(Default)]
pub struct NovaHudPlugin;

impl Plugin for NovaHudPlugin {
    fn build(&self, app: &mut App) {
        trace!("HudPlugin: build");

        configure_hud_seam(app);

        app.init_resource::<NovaHudAssets>();

        // The pulses take their phase from the saved presentation clock,
        // advanced before any widget driver reads it.
        app.init_resource::<PresentationClock>();
        app.add_systems(PreUpdate, advance_presentation_clock);
        app.init_resource::<HudVisibility>();
        app.init_resource::<StatusBarSetting>();
        app.register_type::<HudVisibility>();
        app.register_type::<HudTier>();
        app.register_type::<HudContextGate>();
        app.register_type::<HudInterfaceExempt>();

        // The contextual layer is bounded on both sides of the widget
        // drivers: the situations are sensed BEFORE
        // [`NovaHudSystems`], so every driver in that set reads this frame's
        // truth, and the shared emphasis is applied in PostUpdate, so a
        // driver's `set_held`/`pop` lands in the SAME frame it is written
        // rather than by schedule tie-break.
        app.init_resource::<situation::HudSituations>();
        app.register_type::<situation::HudSituations>();
        app.register_type::<emphasis::HudEmphasis>();
        app.add_systems(
            Update,
            situation::sense_hud_situations
                .in_set(HudSituationSensingSystems)
                .before(NovaHudSystems),
        );
        app.add_systems(
            PostUpdate,
            emphasis::drive_hud_emphasis.before(bevy::ui::UiSystems::Layout),
        );
        // The cycle key is gameplay-only (the menu drives the resource
        // itself). `register_input_actions` brings the button resources
        // `InputSources` reads with it, so a headless HUD app with no
        // `InputPlugin` still polls.
        app.register_input_actions(hud_bindings());
        app.add_systems(
            Update,
            cycle_hud_visibility.run_if(hud_key_is_the_players()),
        );
        // Visibility enforcement runs AFTER the screen-indicator
        // projection: the widget writes Visibility::Visible on its nodes in
        // PostUpdate (ignoring hidden ancestors), so a tier-hidden node must
        // be overwritten downstream of that producer, not from Update.
        // Bounded on both sides: after the indicator projection (whose
        // Visible writes it must overrule) and before UI layout - which runs
        // upstream of transform + visibility propagation - so the writes land
        // in THIS frame's propagation deterministically instead of by
        // schedule tie-break.
        app.add_systems(
            PostUpdate,
            (gate_status_bar, apply_hud_visibility)
                .chain()
                .after(ScreenIndicatorSystems)
                .before(bevy::ui::UiSystems::Layout),
        );
        app.add_plugins(velocity::VelocityHudPlugin);
        app.add_plugins(hull_shell::HullShellPlugin);
        app.add_plugins(flight_status::FlightStatusHudPlugin);
        app.add_plugins(maneuver_instruments::ManeuverInstrumentsPlugin);
        app.add_plugins(keybind_dock::KeybindDockPlugin);
        app.add_plugins(holo_instruments::HoloInstrumentsPlugin);
        app.add_plugins(bore_sight::BoreSightPlugin);
        app.add_plugins(docking_sight::DockingSightPlugin);
        app.add_plugins(message_text::MessageTextPlugin);
        app.add_plugins(comms_panel::CommsPanelPlugin);
        app.add_plugins(interface_alarm::InterfaceAlarmPlugin);
        app.add_plugins(detection_warning::DetectionWarningPlugin);
        app.add_plugins(cinematic_prompt::CinematicPromptPlugin);
        app.add_plugins(cinematic_title::CinematicTitlePlugin);
        app.add_plugins(screen_glow::ScreenGlowPlugin);
        app.add_plugins(readout::HudReadoutPlugin);
        app.add_plugins(screen_indicator::ScreenIndicatorPlugin);
        app.add_plugins(hud_keep_out::HudKeepOutPlugin);
        app.add_plugins(torpedo_target::TorpedoTargetHudPlugin);
        app.add_plugins(ammo_readout::AmmoReadoutPlugin);
        app.add_plugins(component_lock::ComponentLockHudPlugin);
        app.add_plugins(lock_dwell_ring::LockDwellRingHudPlugin);
        app.add_plugins(lock_crosshairs::LockCrosshairsHudPlugin);
        app.add_plugins(target_inset::TargetInsetHudPlugin);
        app.add_plugins(edge_indicators::EdgeIndicatorsHudPlugin);
        app.add_plugins(beacon_chips::BeaconChipsHudPlugin);
        app.add_plugins(waypoint_chip::WaypointChipHudPlugin);
        app.add_plugins(allegiance_markers::AllegianceMarkerHudPlugin);
        app.add_plugins(objective_markers::ObjectiveMarkersHudPlugin);
        app.add_plugins(cargo_canister_chips::CargoCanisterChipsHudPlugin);
        app.add_plugins(pickup_sight::PickupSightPlugin);
        app.add_plugins(pickup_tick::PickupTickPlugin);
        app.add_plugins(objective_feedback::ObjectiveFeedbackPlugin);
        // The top-centre objective NOTIFICATION stack: demo 2's objective chip,
        // one per posting, read by its dwell or by opening the interface. The chip IS
        // the posting - it spawns and pops the frame the objective arrives,
        // replacing both the top-right status-bar hint and the diegetic
        // cockpit reveal card.
        app.add_plugins(objective_stack::ObjectiveStackPlugin);
        app.add_plugins(hud_notice::HudNoticePlugin);

        // Screen indicators project through the spaceship chase camera. The
        // widget is camera-agnostic (its own marker keeps it promotable), so
        // nova tags the camera whenever the controller hands it over.
        app.add_observer(add_screen_indicator_camera);
        app.add_observer(remove_screen_indicator_camera);

        // The player-scoped HUD: every widget below spawns when the player ship
        // appears and despawns when it goes. A Switch (`PlayerControlSwitch`)
        // keeps it, and `retarget_player_hud` points the widgets that track a
        // ship at the hull taken. The ones whose bundle needs
        // nothing at spawn time are registered whole by `add_player_hud`; the
        // rest keep a setup observer for their resource and pair it with
        // `despawn_player_hud` for the teardown.
        add_player_hud::<AmmoReadoutHudMarker, _>(app, HudTier::Instrument, ammo_readout_hud);
        add_player_hud::<ComponentLockHudMarker, _>(app, HudTier::Chrome, component_lock_hud);
        add_player_hud::<EdgeIndicatorsHudMarker, _>(app, HudTier::Chrome, edge_indicators_hud);
        add_player_hud::<HudNoticeColumnMarker, _>(app, HudTier::Chrome, hud_notice_column_hud);

        app.add_observer(setup_hud_lock_dwell_ring);
        app.add_observer(despawn_player_hud::<LockDwellRingHudMarker>);
        app.add_observer(setup_hud_lock_crosshairs);
        app.add_observer(despawn_player_hud::<LockCrosshairsHudMarker>);
        app.add_observer(setup_hud_torpedo_target);
        app.add_observer(despawn_player_hud::<TorpedoTargetHudMarker>);

        // Target-filtered teardown: these widgets carry a back-pointer to the
        // ship they track, so they despawn only the nodes aimed at the ship
        // that left. `despawn_player_hud` would take a second player's HUD too.
        app.add_observer(setup_hud_velocity);
        app.add_observer(remove_hud_velocity);
        app.add_observer(setup_hud_flight_status);
        app.add_observer(remove_hud_flight_status);
        // The flight-status widget spawns a fleet of unowned companion nodes;
        // each tears down on its own marker.
        app.add_observer(despawn_player_hud::<AutopilotDestinationHudMarker>);
        app.add_observer(despawn_player_hud::<KeybindDockMarker>);
        app.add_observer(despawn_player_hud::<VerbCuesHudMarker>);
        app.add_observer(despawn_player_hud::<ManeuverInstrumentsHudMarker>);
        // The holo pieces draw the left hull's own maneuver: a Switch drops
        // them too, and they redraw from the hull taken's plan.
        app.add_observer(despawn_ship_holo::<OrbitRingMarker>);
        app.add_observer(despawn_ship_holo::<RadiusSpokeMarker>);
        app.add_observer(despawn_ship_holo::<TrajectoryRibbonSegment>);
        app.add_observer(retarget_player_hud);

        // The inset owns three entity kinds (panel, camera, highlight) that no
        // single marker covers.
        app.add_observer(setup_hud_target_inset);
        app.add_observer(remove_hud_target_inset);

        app.add_observer(objective_stack::setup_objective_stack);
        app.add_observer(objective_stack::remove_objective_stack);
    }
}

/// The HUD's own action: drop the instruments for a clean view and bring them
/// back.
///
/// Not a `bevy_enhanced_input` rig. The rig spawns with the player ship, and
/// this has to answer wherever the HUD is drawn, so it stays a polling system
/// that asks the registry which sources it holds.
pub fn hud_bindings() -> Vec<ActionBinding> {
    vec![
        // Always: the whole point is that it answers at every rung, so it is
        // stated rather than inherited from the default.
        ActionBinding::new("hud_cinematic", "SYSTEM", "HUD (On / Cinematic)")
            .context(ActionContext::Always)
            .keyboard([InputSource::Keyboard(KeyCode::Backquote)])
            .gamepad([InputSource::Gamepad(GamepadButton::Select)]),
    ]
}

/// Whether the cycle key is the PLAYER's to press: in flight, and not while
/// the TAB interface or the command modal has the keyboard.
///
/// The binding stays `Always` - it answers at every rung the HUD is drawn at -
/// but the terminal takes a printable backquote as a character, so an ungated
/// action cycled the HUD out from under a builder typing one. The whole HUD is
/// hidden behind the monitor anyway, so nothing is lost by refusing here; what
/// was lost before was a HUD that came back cinematic with no visible cause.
fn hud_key_is_the_players() -> impl bevy::ecs::schedule::SystemCondition<()> {
    in_state(nova_gameplay::GameStates::Playing)
        .and_then(not(in_state(nova_gameplay::PauseStates::Interface)))
        .and_then(not(in_state(nova_gameplay::PauseStates::Commands)))
}

/// Cycle the HUD level on whatever `hud_cinematic` is bound to.
/// Press-to-cycle, no hold gesture: two states, so one press round-trips.
///
/// While the player ship is [`WeaponsHot`], only a keyboard or mouse source
/// cycles. The pad's HUD button is the railgun default, and a railgun commits
/// only while the weapons are hot, so one pad press must not commit a shot and
/// drop the HUD. The source is read off the button state through the binding,
/// not off the device used last.
fn cycle_hud_visibility(
    sources: InputSources,
    bindings: Res<InputBindings>,
    mut level: ResMut<HudVisibility>,
    q_hot: Query<&WeaponsHot, With<PlayerSpaceshipMarker>>,
) {
    let Some(action) = bindings.get("hud_cinematic") else {
        return;
    };
    let hot = q_hot.iter().any(|hot| hot.0);
    if sources.just_pressed_desk(action) || (!hot && sources.just_pressed_pad(action)) {
        let next = level.next();
        info!("hud visibility: {:?} -> {:?}", *level, next);
        *level = next;
    }
}

/// Whether the flight HUD shows the FPS and version bar.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct StatusBarSetting(pub bool);

fn gate_status_bar(
    setting: Res<StatusBarSetting>,
    mut bars: Query<&mut HudContextGate, With<nova_ui::prelude::StatusBarRootMarker>>,
) {
    for mut gate in &mut bars {
        gate.set_if_neq(HudContextGate(setting.0));
    }
}

/// Enforce the current [`HudVisibility`] level and every [`HudContextGate`] on
/// the tagged widgets.
///
/// A playing scene clears the [`HudTier::Instrument`] widgets the same way: the
/// scene has the flight controls, and its shot is not a flight view.
///
/// Two passes:
/// - Tagged roots (and tagged world-space instruments like ribbon segments):
///   hidden while the level is cinematic or their own gate is shut, restored to
///   `Inherited` once when either changes back. Self-driving widgets (the
///   gravity sphere) re-assert their own state every frame, so the one-shot
///   restore cannot wedge them.
/// - Screen-indicator nodes: their projection re-writes `Visibility::Visible`
///   every frame in this same schedule, so the hidden ones are overwritten here
///   (after the projection) every frame; no restore branch is needed because
///   the widget re-drives them. Tier and gate both resolve from the node or its
///   nearest tagged ancestor; untagged trees are not HUD-managed.
fn apply_hud_visibility(
    level: Res<HudVisibility>,
    pause: Res<State<nova_gameplay::PauseStates>>,
    scene: Res<cinematic_prompt::CinematicPrompt>,
    mut scene_was_playing: Local<bool>,
    mut q_roots: Query<
        (
            &HudTier,
            Option<Ref<HudContextGate>>,
            &mut Visibility,
            Has<HudSelfDrivenVisibility>,
            Has<HudInterfaceExempt>,
        ),
        Without<ScreenIndicatorMarker>,
    >,
    mut q_indicators: Query<
        (Entity, &mut Visibility, Has<HudInterfaceExempt>),
        With<ScreenIndicatorMarker>,
    >,
    q_parents: Query<&ChildOf>,
    q_tiers: Query<&HudTier>,
    q_gates: Query<&HudContextGate>,
) {
    // While the TAB interface or the command modal is open the flight HUD
    // hides so it does not fight them; only diagnostic/status widgets carrying
    // `HudInterfaceExempt` stay. The restore branch fires on a pause change too,
    // so CLOSING either surface un-hides in the same frame - not just on a
    // grave/tilde level change.
    let nova_os_open = matches!(
        pause.get(),
        nova_gameplay::PauseStates::Interface | nova_gameplay::PauseStates::Commands
    );
    let scene_ended = *scene_was_playing && !scene.playing;
    *scene_was_playing = scene.playing;
    let level_restore = level.is_changed() || pause.is_changed() || scene_ended;
    let in_scene = |tier: HudTier| scene.playing && tier == HudTier::Instrument;
    for (tier, gate, mut visibility, self_driven, exempt) in &mut q_roots {
        let open = gate.as_ref().is_none_or(|gate| gate.0) && !in_scene(*tier);
        let shown = level.shows() && open && (!nova_os_open || exempt);
        // A gate that just opened restores this widget even on a quiet level -
        // that is the whole point of a contextual show.
        let restore = level_restore || gate.is_some_and(|gate| gate.is_changed());
        if !shown {
            visibility.set_if_neq(Visibility::Hidden);
        } else if restore && !self_driven {
            visibility.set_if_neq(Visibility::Inherited);
        }
    }
    for (entity, mut visibility, exempt) in &mut q_indicators {
        // ONE walk answers both questions: is this subtree HUD-managed (does a
        // tier tag sit on the node or above it - an untagged tree is somebody
        // else's UI and is left alone), and is the nearest gate on that chain
        // open.
        let (tier, open) = resolve_chain(entity, &q_parents, &q_tiers, &q_gates);
        let Some(tier) = tier else {
            continue;
        };
        let shown = level.shows() && open && !in_scene(tier) && (!nova_os_open || exempt);
        if !shown {
            visibility.set_if_neq(Visibility::Hidden);
        }
    }
}

/// Walk from `entity` up its ancestors once, answering both questions the
/// indicator pass needs: which [`HudTier`] tag is nearest on the chain (none means
/// the subtree is not HUD-managed), and is the NEAREST [`HudContextGate`] on
/// it open. No gate anywhere on the chain means always-on.
fn resolve_chain(
    mut entity: Entity,
    parents: &Query<&ChildOf>,
    tiers: &Query<&HudTier>,
    gates: &Query<&HudContextGate>,
) -> (Option<HudTier>, bool) {
    let mut tier = None;
    let mut open = None;
    loop {
        tier = tier.or_else(|| tiers.get(entity).ok().copied());
        if open.is_none() {
            if let Ok(gate) = gates.get(entity) {
                open = Some(gate.0);
            }
        }
        // Keep walking even once the gate is known: the tier tag can sit above
        // it (the ammo layer carries both, but a widget may split them).
        let Ok(ChildOf(parent)) = parents.get(entity) else {
            return (tier, open.unwrap_or(true));
        };
        entity = *parent;
    }
}

/// Tag the spaceship chase camera as the projection camera for screen
/// indicators.
/// Spawn every `M` under `tier` when the player ship appears and despawn them
/// when it goes - the whole lifecycle of a player-scoped HUD widget that needs
/// nothing but its bundle at spawn time.
///
/// Widgets whose bundle reads a resource (a sprite handle, a material) keep
/// their own `On<Add<..>>` observer and pair it with
/// [`despawn_player_hud`] directly; only the spawn half differs.
fn add_player_hud<M: Component, B: Bundle>(app: &mut App, tier: HudTier, build: fn() -> B) {
    app.add_observer(
        move |add: On<Add<PlayerSpaceshipMarker>>,
              mut commands: Commands,
              switch: Option<Res<PlayerControlSwitch>>,
              q_spaceship: Query<
            Entity,
            (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
        >| {
            if switch.is_some_and(|switch| switch.active())
                || !is_player_ship_root(add.entity, &q_spaceship)
            {
                return;
            }
            commands.spawn((tier, build()));
        },
    );
    app.add_observer(despawn_player_hud::<M>);
}

/// Despawn every entity carrying `M` when the player ship goes away.
///
/// The teardown half of a player-scoped widget. A widget whose nodes point BACK
/// at a specific ship (`VelocityHudTargetEntity`, `FlightStatusHudTargetEntity`)
/// cannot use this - it must despawn only the nodes aimed at the ship that left,
/// or a second player ship's HUD goes with the first one's.
fn despawn_player_hud<M: Component>(
    remove: On<Remove<PlayerSpaceshipMarker>>,
    commands: Commands,
    switch: Option<Res<PlayerControlSwitch>>,
    q_hud: Query<Entity, With<M>>,
) {
    if !switch.is_some_and(|switch| switch.active()) {
        despawn_ship_holo::<M>(remove, commands, q_hud);
    }
}

/// Despawn every entity carrying `M` when the player leaves a ship, by a
/// Switch too: the widget draws that ship's own state.
fn despawn_ship_holo<M: Component>(
    remove: On<Remove<PlayerSpaceshipMarker>>,
    mut commands: Commands,
    q_hud: Query<Entity, With<M>>,
) {
    let mut despawned = 0usize;
    for hud_entity in &q_hud {
        commands.entity(hud_entity).despawn();
        despawned += 1;
    }

    trace!(
        "despawn_player_hud<{}>: player {:?}, {despawned} node(s)",
        core::any::type_name::<M>(),
        remove.entity
    );
}

/// Point the widgets that track the player's ship at the hull a Switch takes.
#[expect(
    clippy::type_complexity,
    reason = "one query per widget back-pointer the Switch moves"
)]
fn retarget_player_hud(
    _add: On<Add<PlayerSpaceshipMarker>>,
    switch: Option<Res<PlayerControlSwitch>>,
    mut q_targets: ParamSet<(
        Query<&mut VelocityHudTargetEntity>,
        Query<&mut FlightStatusHudTargetEntity>,
        Query<&mut flight_status::AutopilotDestinationShipEntity>,
        Query<&mut maneuver_instruments::ManeuverInstrumentsShipEntity>,
    )>,
) {
    let Some(SwitchedHulls { from, to }) = switch.and_then(|switch| switch.0) else {
        return;
    };
    for mut target in &mut q_targets.p0() {
        if **target == from {
            **target = to;
        }
    }
    for mut target in &mut q_targets.p1() {
        if target.0 == from {
            target.0 = to;
        }
    }
    for mut target in &mut q_targets.p2() {
        if **target == from {
            **target = to;
        }
    }
    for mut target in &mut q_targets.p3() {
        if **target == from {
            **target = to;
        }
    }
}

/// The guard every `On<Add<PlayerSpaceshipMarker>>` HUD setup shares: the marker
/// alone does not prove the entity is a ship ROOT, and a HUD built against a
/// non-root would target the wrong transform. Logs and returns false when it is
/// not.
fn is_player_ship_root(
    entity: Entity,
    q_spaceship: &Query<Entity, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>,
) -> bool {
    if q_spaceship.get(entity).is_err() {
        error!("hud setup: entity {:?} is not a player ship root", entity);
        return false;
    }
    true
}

fn add_screen_indicator_camera(
    add: On<Add<nova_ship::camera::SpaceshipCameraController>>,
    mut commands: Commands,
) {
    trace!("add_screen_indicator_camera: entity {:?}", add.entity);
    commands.entity(add.entity).insert(ScreenIndicatorCamera);
}

/// Untag the camera when the spaceship controller releases it (e.g. back to
/// the WASD camera after the player ship dies), so indicators hide instead of
/// projecting through a free camera.
fn remove_screen_indicator_camera(
    remove: On<Remove<nova_ship::camera::SpaceshipCameraController>>,
    mut commands: Commands,
) {
    trace!("remove_screen_indicator_camera: entity {:?}", remove.entity);
    // `try_remove`, not `remove`: get_entity only proves the entity exists
    // at QUEUE time - a scenario teardown despawns the camera in the same
    // command flush, and the plain remove then warns "entity despawned".
    if let Ok(mut camera) = commands.get_entity(remove.entity) {
        camera.try_remove::<ScreenIndicatorCamera>();
    }
}

fn setup_hud_velocity(
    add: On<Add<PlayerSpaceshipMarker>>,
    switch: Option<Res<PlayerControlSwitch>>,
    mut commands: Commands,
    q_spaceship: Query<Entity, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>,
) {
    if switch.is_some_and(|switch| switch.active()) {
        return;
    }
    let entity = add.entity;
    trace!("setup_hud_velocity: entity {:?}", entity);

    let Ok(spaceship) = q_spaceship.get(entity) else {
        error!(
            "setup_hud_velocity: entity {:?} not found in q_spaceship",
            entity
        );
        return;
    };

    // Both shells spawn SIZELESS: how big they are is the hull's answer, not a
    // constant, and `hull_shell` holds each one hidden until its hull has
    // published an envelope to stand outside of.
    commands.spawn((
        HudTier::Instrument,
        velocity_hud(VelocityHudConfig {
            radius: 0.0,
            target: spaceship,
            ..default()
        }),
        hull_shell(HULL_CLEARANCE),
    ));
    // The gravity indicator: same widget, yellow, pointing down the
    // dominant well's pull, hidden in flat space. Nested outside the velocity
    // sphere by the authored separation so the two shells never z-fight.
    commands.spawn((
        HudTier::Instrument,
        // Hides itself in flat space; the level-change restore must not
        // overrule that.
        HudSelfDrivenVisibility,
        velocity_hud(VelocityHudConfig {
            radius: 0.0,
            target: spaceship,
            source: VelocityHudSource::Gravity,
            palette: VelocityHudPalette::GRAVITY,
        }),
        hull_shell(Meters(HULL_CLEARANCE.get() + SHELL_SEPARATION.get())),
    ));
}

fn remove_hud_velocity(
    remove: On<Remove<PlayerSpaceshipMarker>>,
    switch: Option<Res<PlayerControlSwitch>>,
    mut commands: Commands,
    q_hud: Query<(Entity, &VelocityHudTargetEntity), With<VelocityHudMarker>>,
) {
    if switch.is_some_and(|switch| switch.active()) {
        return;
    }
    let entity = remove.entity;
    trace!("remove_hud_velocity: entity {:?}", entity);

    for (hud_entity, target) in &q_hud {
        if **target == entity {
            commands.entity(hud_entity).despawn();
        }
    }
}

fn setup_hud_flight_status(
    add: On<Add<PlayerSpaceshipMarker>>,
    switch: Option<Res<PlayerControlSwitch>>,
    mut commands: Commands,
    q_spaceship: Query<Entity, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>,
    q_existing_dock: Query<(), With<KeybindDockMarker>>,
    assets: Res<NovaHudAssets>,
) {
    if switch.is_some_and(|switch| switch.active()) {
        return;
    }
    let entity = add.entity;
    trace!("setup_hud_flight_status: entity {:?}", entity);

    let Ok(spaceship) = q_spaceship.get(entity) else {
        error!(
            "setup_hud_flight_status: entity {:?} not found in q_spaceship",
            entity
        );
        return;
    };

    commands.spawn((
        HudTier::Instrument,
        flight_status_hud(FlightStatusHudConfig { target: spaceship }),
    ));
    commands.spawn((
        HudTier::Instrument,
        autopilot_destination_hud(AutopilotDestinationHudConfig::new(
            spaceship,
            assets.target_sprite.clone(),
        )),
    ));
    commands.spawn((
        HudTier::Instrument,
        maneuver_instruments_hud(ManeuverInstrumentsHudConfig { ship: spaceship }),
    ));
    // The dock and cues are global singletons, not ship-targeted widgets: one
    // player, one set (same guard as the flight input rig).
    if q_existing_dock.is_empty() {
        // Keybind hints are ordinary flight chrome. The interface and the
        // command monitor own the screen while open, so only diagnostic/status
        // chrome carries `HudInterfaceExempt`.
        commands.spawn((
            HudTier::Chrome,
            // It hides itself for a scene, so a pause must not restore it.
            HudSelfDrivenVisibility,
            keybind_dock_hud(),
        ));
        commands.spawn((HudTier::Chrome, verb_cues_hud()));
    }
}

/// Despawn the flight-status readout aimed at the ship that left. The companion
/// nodes it spawns (dock, cues, instruments, orbit ring, spokes, ribbon, gate)
/// carry no back-pointer and tear down through `despawn_player_hud` instead.
fn remove_hud_flight_status(
    remove: On<Remove<PlayerSpaceshipMarker>>,
    switch: Option<Res<PlayerControlSwitch>>,
    mut commands: Commands,
    q_hud: Query<(Entity, &FlightStatusHudTargetEntity), With<FlightStatusHudMarker>>,
) {
    if switch.is_some_and(|switch| switch.active()) {
        return;
    }
    let entity = remove.entity;
    trace!("remove_hud_flight_status: entity {:?}", entity);

    for (hud_entity, target) in &q_hud {
        if **target == entity {
            commands.entity(hud_entity).despawn();
        }
    }
}

fn setup_hud_lock_dwell_ring(
    add: On<Add<PlayerSpaceshipMarker>>,
    switch: Option<Res<PlayerControlSwitch>>,
    mut commands: Commands,
    q_spaceship: Query<Entity, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>,
    mut materials: ResMut<Assets<LockDwellRingMaterial>>,
    theme: Res<nova_ui::theme::ActiveUiTheme>,
) {
    if switch.is_some_and(|switch| switch.active()) {
        return;
    }
    let entity = add.entity;
    trace!("setup_hud_lock_dwell_ring: entity {:?}", entity);

    if !is_player_ship_root(entity, &q_spaceship) {
        return;
    }

    let material = materials.add(LockDwellRingMaterial::new(theme.progress_ring(), 0.0));
    commands.spawn((HudTier::Chrome, lock_dwell_ring_hud(material)));
}

fn setup_hud_lock_crosshairs(
    add: On<Add<PlayerSpaceshipMarker>>,
    switch: Option<Res<PlayerControlSwitch>>,
    mut commands: Commands,
    q_spaceship: Query<Entity, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>,
    assets: Res<NovaHudAssets>,
) {
    if switch.is_some_and(|switch| switch.active()) {
        return;
    }
    let entity = add.entity;
    trace!("setup_hud_lock_crosshairs: entity {:?}", entity);

    if !is_player_ship_root(entity, &q_spaceship) {
        return;
    }

    commands.spawn((
        HudTier::Instrument,
        lock_crosshairs_hud(assets.target_sprite.clone()),
    ));
}

/// Build the target-inset render target + highlight assets (Assets exist at
/// runtime, not necessarily at plugin build) and spawn the corner panel Hidden.
/// The inset camera itself spawns/despawns with the lock the inset shows
/// (`target_inset::drive_inset_camera`), not with the player.
fn setup_hud_target_inset(
    add: On<Add<PlayerSpaceshipMarker>>,
    switch: Option<Res<PlayerControlSwitch>>,
    mut commands: Commands,
    q_spaceship: Query<Entity, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut render_target: ResMut<TargetInsetRenderTarget>,
) {
    if switch.is_some_and(|switch| switch.active()) {
        return;
    }
    let entity = add.entity;
    trace!("setup_hud_target_inset: entity {:?}", entity);

    if !is_player_ship_root(entity, &q_spaceship) {
        return;
    }

    let image = target_inset::create_render_target(&mut images);
    **render_target = Some(image.clone());
    commands.insert_resource(TargetInsetHighlightAssets {
        mesh: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        material: materials.add(target_inset::highlight_material()),
    });
    commands.spawn(target_inset_hud(image));
}

fn remove_hud_target_inset(
    remove: On<Remove<PlayerSpaceshipMarker>>,
    switch: Option<Res<PlayerControlSwitch>>,
    mut commands: Commands,
    q_panel: Query<Entity, With<TargetInsetHudMarker>>,
    q_camera: Query<Entity, With<TargetInsetCameraMarker>>,
    q_highlights: Query<Entity, With<TargetInsetHighlightMarker>>,
    mut render_target: ResMut<TargetInsetRenderTarget>,
) {
    if switch.is_some_and(|switch| switch.active()) {
        return;
    }
    let entity = remove.entity;
    trace!("remove_hud_target_inset: entity {:?}", entity);

    for panel in &q_panel {
        commands.entity(panel).despawn();
    }
    for camera in &q_camera {
        commands.entity(camera).despawn();
    }
    for highlight in &q_highlights {
        commands.entity(highlight).despawn();
    }
    **render_target = None;
    commands.remove_resource::<TargetInsetHighlightAssets>();
}

fn setup_hud_torpedo_target(
    add: On<Add<PlayerSpaceshipMarker>>,
    switch: Option<Res<PlayerControlSwitch>>,
    mut commands: Commands,
    q_spaceship: Query<Entity, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>,
    assets: Res<NovaHudAssets>,
) {
    if switch.is_some_and(|switch| switch.active()) {
        return;
    }
    let entity = add.entity;
    trace!("setup_hud_torpedo_target: entity {:?}", entity);

    if !is_player_ship_root(entity, &q_spaceship) {
        return;
    }

    commands.spawn((
        HudTier::Instrument,
        torpedo_target_hud(TorpedoTargetHudConfig {
            target_sprite: assets.target_sprite.clone(),
        }),
    ));
}

#[cfg(test)]
mod tests {
    use bevy::state::app::StatesPlugin;

    use super::*;

    #[test]
    fn a_scene_clears_the_instruments_and_gives_them_back() {
        let mut app = App::new();
        app.add_plugins(StatesPlugin)
            .init_state::<nova_gameplay::PauseStates>()
            .init_resource::<HudVisibility>()
            .init_resource::<cinematic_prompt::CinematicPrompt>()
            .add_systems(Update, apply_hud_visibility);
        let instrument = app
            .world_mut()
            .spawn((HudTier::Instrument, Visibility::Inherited))
            .id();
        let status = app
            .world_mut()
            .spawn((HudTier::Status, Visibility::Inherited))
            .id();
        let mut seen = |playing: bool| {
            app.world_mut()
                .resource_mut::<cinematic_prompt::CinematicPrompt>()
                .playing = playing;
            app.update();
            [instrument, status].map(|entity| *app.world().get::<Visibility>(entity).unwrap())
        };
        assert_eq!(seen(false), [Visibility::Inherited; 2]);
        assert_eq!(seen(true), [Visibility::Hidden, Visibility::Inherited]);
        assert_eq!(seen(false), [Visibility::Inherited; 2]);
    }
}
