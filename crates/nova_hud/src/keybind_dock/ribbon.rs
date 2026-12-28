//! When the keybind ribbon (the dock) shows: the player's setting, the show
//! window that hides it by itself, and the Tab latch.
//!
//! Under [`RibbonModeType::Auto`] the ribbon shows when it teaches or when the
//! player just came back from Tab:
//!
//! | Event | Ribbon |
//! | - | - |
//! | a scenario starts (New Game, a pick, a Retry) | [`WORLD_START_SECS`], then a [`FADE_SECS`] fade |
//! | Tab closes | [`TAB_CLOSED_SECS`], then the fade |
//! | a spotlight is set ([`HintEmphasis`]) | shown until it clears, then the fade |
//! | Tab never opened in this world ([`RibbonTabLatch`]) | shown, the INTERFACE chip pulses |
//!
//! A Load gives the saved window and latch back, so the ribbon shows with the
//! same time left. A new verb that applies does not show the ribbon: the
//! anchored verb cues already appear on the thing.

use bevy::prelude::*;
use nova_gameplay::PauseStates;
use nova_ship::input::prelude::FlightVerbHints;
use serde::{Deserialize, Serialize};

use super::HintEmphasis;

/// The verb the Tab latch pulses: the chip that opens the interface.
pub(super) const LATCH_VERB: &str = "INTERFACE";

/// Seconds the ribbon shows when a scenario starts (decision 8).
pub const WORLD_START_SECS: f32 = 8.0;

/// Seconds the ribbon shows after Tab closes.
pub const TAB_CLOSED_SECS: f32 = 3.0;

/// Seconds the ribbon takes to fade out at the end of a window. Counted
/// inside [`RibbonShow::left_secs`]: the last `FADE_SECS` of a window are
/// the fade.
pub const FADE_SECS: f32 = 0.4;

/// The player's ribbon setting, kept in `settings.ron`.
///
/// `Resource`-only on purpose, like the menu's settings: on Bevy 0.20 a
/// `#[derive(Resource)]` type is component-backed, so this doubles as the
/// `Component` that `button_on_setting::<RibbonModeType>` needs.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Resource)]
pub enum RibbonModeType {
    /// The ribbon shows when it teaches or after Tab, and hides by itself.
    #[default]
    Auto,
    /// The ribbon always shows.
    Shown,
    /// The ribbon never shows, except a spotlit chip (decision 9): a tutorial
    /// that points at a key the player cannot see fails its step.
    Off,
}

impl RibbonModeType {
    /// The options, in row order.
    pub const ALL: [Self; 3] = [Self::Auto, Self::Shown, Self::Off];

    /// What the option reads.
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Shown => "Shown",
            Self::Off => "Off",
        }
    }
}

/// Why the ribbon's show window last opened.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect, Serialize, Deserialize)]
pub enum RibbonShowCauseType {
    /// No window opened yet.
    #[default]
    None,
    /// A scenario started.
    WorldStart,
    /// The player closed Tab.
    TabClosed,
    /// A spotlight or the Tab latch held the ribbon up, and the fade runs
    /// when it lets go.
    Held,
}

/// The ribbon's show window: the seconds left, fade included, and why it
/// opened. A world save keeps it, so a Load shows the ribbon with the same
/// time left and the same alpha.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Reflect, Serialize, Deserialize)]
#[reflect(Resource)]
#[serde(deny_unknown_fields)]
pub struct RibbonShow {
    /// Virtual seconds left, the [`FADE_SECS`] fade included; 0 when closed.
    pub left_secs: f32,
    /// Why the window last opened.
    pub cause: RibbonShowCauseType,
}

impl RibbonShow {
    /// The window a scenario start opens.
    pub fn world_start() -> Self {
        Self {
            left_secs: WORLD_START_SECS,
            cause: RibbonShowCauseType::WorldStart,
        }
    }

    /// Open a window of `secs`, unless a longer one already runs.
    pub fn open(&mut self, secs: f32, cause: RibbonShowCauseType) {
        if secs > self.left_secs {
            self.left_secs = secs;
            self.cause = cause;
        }
    }

    /// The window after `dt` more seconds. While `held`, it never drops
    /// under the fade, so the ribbon fades when the hold lets go.
    pub fn ticked(self, dt: f32, held: bool) -> Self {
        let floor = if held { FADE_SECS } else { 0.0 };
        let left_secs = (self.left_secs - dt).max(floor);
        let cause = if held && self.left_secs <= FADE_SECS {
            RibbonShowCauseType::Held
        } else {
            self.cause
        };
        Self { left_secs, cause }
    }

    /// The ribbon's alpha in this window: 1 until the fade, then down to 0.
    pub fn alpha(&self) -> f32 {
        (self.left_secs / FADE_SECS).clamp(0.0, 1.0)
    }
}

/// Whether the player has opened Tab in this world. A scenario start clears
/// it; the first Tab sets it; a world save keeps it. While clear, the
/// INTERFACE chip pulses like a spotlight and holds the ribbon up.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Resource)]
pub struct RibbonTabLatch(pub bool);

impl RibbonTabLatch {
    /// Whether the INTERFACE chip still pulses: Tab never opened, and the run
    /// shows an interface to open (`interface_shown`).
    pub fn pending(self, interface_shown: bool) -> bool {
        !self.0 && interface_shown
    }
}

/// The dock verbs this scenario teaches, off its `keys` field. A listed row
/// is always up and draws these chips and no other: the player's setting, the
/// show window and what applies right now do not count. `None` for a scenario
/// with no list, which leaves the ribbon to the rules above.
///
/// Not saved: a Load reads the list again from the scenario its save names.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Resource)]
pub struct RibbonKeys(pub Option<Vec<String>>);

/// Which dock chips the ribbon draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RibbonChipsType {
    /// The chips of [`RibbonKeys`].
    Listed,
    /// Every chip whose verb applies, and every spotlit chip.
    All,
    /// Only the spotlit chips.
    Spotlit,
    /// No chip.
    None,
}

/// What the ribbon draws this frame: which chips, at what alpha.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RibbonView {
    /// Which chips draw.
    pub chips: RibbonChipsType,
    /// The alpha every chip's paint is scaled by.
    pub alpha: f32,
}

/// What the ribbon draws under `mode` with the window `show`, while
/// `spotlit` says a spotlight or the Tab latch points at a chip.
pub fn ribbon_view(mode: RibbonModeType, show: &RibbonShow, spotlit: bool) -> RibbonView {
    let view = |chips, alpha| RibbonView { chips, alpha };
    match mode {
        RibbonModeType::Shown => view(RibbonChipsType::All, 1.0),
        RibbonModeType::Off => view(RibbonChipsType::Spotlit, 1.0),
        RibbonModeType::Auto if spotlit => view(RibbonChipsType::All, 1.0),
        RibbonModeType::Auto if show.left_secs > 0.0 => view(RibbonChipsType::All, show.alpha()),
        RibbonModeType::Auto => view(RibbonChipsType::None, 0.0),
    }
}

/// The ribbon state the dock systems read, in one parameter.
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Ribbon<'w> {
    mode: Res<'w, RibbonModeType>,
    show: Res<'w, RibbonShow>,
    latch: Res<'w, RibbonTabLatch>,
    emphasis: Res<'w, HintEmphasis>,
    keys: Res<'w, RibbonKeys>,
}

impl Ribbon<'_> {
    /// Whether `verb` is spotlit: a scenario emphasizes it, or it is the
    /// INTERFACE chip while the Tab latch is clear.
    pub(super) fn spotlit(&self, verb: &str, hints: &FlightVerbHints) -> bool {
        self.emphasis.contains(verb) || (verb == LATCH_VERB && self.latch_pulses(hints))
    }

    /// Whether the Tab latch pulses the INTERFACE chip. Never on a listed
    /// row: the lesson says itself when it is time for Tab.
    fn latch_pulses(&self, hints: &FlightVerbHints) -> bool {
        self.keys.0.is_none() && self.latch.pending(hints.interface.shown)
    }

    /// Whether the scenario lists `verb`.
    pub(super) fn lists(&self, verb: &str) -> bool {
        self.keys
            .0
            .as_ref()
            .is_some_and(|keys| keys.iter().any(|key| key == verb))
    }

    /// Whether any chip is spotlit.
    pub(super) fn any_spotlit(&self, hints: &FlightVerbHints) -> bool {
        !self.emphasis.is_empty() || self.latch_pulses(hints)
    }

    /// What the ribbon draws this frame.
    pub(super) fn view(&self, hints: &FlightVerbHints) -> RibbonView {
        if self.keys.0.is_some() {
            return RibbonView {
                chips: RibbonChipsType::Listed,
                alpha: 1.0,
            };
        }
        ribbon_view(*self.mode, &self.show, self.any_spotlit(hints))
    }

    /// Whether anything the view reads changed this frame.
    pub(super) fn is_changed(&self) -> bool {
        self.mode.is_changed()
            || self.show.is_changed()
            || self.latch.is_changed()
            || self.emphasis.is_changed()
            || self.keys.is_changed()
    }
}

/// Count the show window down on virtual time. Under Auto a spotlight or the
/// Tab latch holds it at the fade. Writes only on a real change, so a closed
/// window does not repaint the dock every frame.
pub(super) fn tick_ribbon_show(
    time: Res<Time>,
    mode: Res<RibbonModeType>,
    latch: Res<RibbonTabLatch>,
    emphasis: Res<HintEmphasis>,
    hints: Res<FlightVerbHints>,
    mut show: ResMut<RibbonShow>,
) {
    let held = *mode == RibbonModeType::Auto
        && (!emphasis.is_empty() || latch.pending(hints.interface.shown));
    let next = show.ticked(time.delta_secs(), held);
    show.set_if_neq(next);
}

/// Opening Tab sets the latch: the INTERFACE chip stops pulsing.
pub(super) fn latch_tab_on_open(mut latch: ResMut<RibbonTabLatch>) {
    latch.set_if_neq(RibbonTabLatch(true));
}

/// Closing Tab shows the ribbon for [`TAB_CLOSED_SECS`].
pub(super) fn show_ribbon_on_tab_close(mut show: ResMut<RibbonShow>) {
    show.open(TAB_CLOSED_SECS, RibbonShowCauseType::TabClosed);
}

/// Register the ribbon state and the Tab edges. The dock plugin schedules
/// [`tick_ribbon_show`] ahead of its painter.
pub(super) fn add_ribbon(app: &mut App) {
    app.init_resource::<RibbonModeType>();
    app.init_resource::<RibbonShow>();
    app.init_resource::<RibbonTabLatch>();
    app.init_resource::<RibbonKeys>();
    app.register_type::<RibbonKeys>();
    app.register_type::<RibbonModeType>();
    app.register_type::<RibbonShow>();
    app.register_type::<RibbonTabLatch>();
    app.add_systems(OnEnter(PauseStates::Interface), latch_tab_on_open);
    app.add_systems(OnExit(PauseStates::Interface), show_ribbon_on_tab_close);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_world_start_window_shows_eight_seconds_then_fades() {
        let show = RibbonShow::world_start();
        let auto = |show: &RibbonShow| ribbon_view(RibbonModeType::Auto, show, false);
        assert_eq!(auto(&show).chips, RibbonChipsType::All);
        assert_eq!(auto(&show).alpha, 1.0);

        let mid_fade = show.ticked(WORLD_START_SECS - FADE_SECS / 2.0, false);
        let view = auto(&mid_fade);
        assert_eq!(view.chips, RibbonChipsType::All);
        assert!((view.alpha - 0.5).abs() < 1e-3, "half faded: {view:?}");

        let closed = mid_fade.ticked(FADE_SECS, false);
        assert_eq!(closed.left_secs, 0.0);
        assert_eq!(auto(&closed).chips, RibbonChipsType::None);
        assert_eq!(closed.ticked(1.0, false), closed, "a closed window stays");
    }

    #[test]
    fn closing_tab_shows_three_seconds_and_never_cuts_a_longer_window() {
        let mut show = RibbonShow::default();
        show.open(TAB_CLOSED_SECS, RibbonShowCauseType::TabClosed);
        assert_eq!(show.left_secs, TAB_CLOSED_SECS);
        assert_eq!(show.cause, RibbonShowCauseType::TabClosed);

        let mut start = RibbonShow::world_start();
        start.open(TAB_CLOSED_SECS, RibbonShowCauseType::TabClosed);
        assert_eq!(start, RibbonShow::world_start());
    }

    #[test]
    fn a_hold_keeps_the_ribbon_up_and_fades_it_when_it_lets_go() {
        let held = RibbonShow::default().ticked(5.0, true);
        assert_eq!(held.left_secs, FADE_SECS);
        assert_eq!(held.cause, RibbonShowCauseType::Held);
        let view = ribbon_view(RibbonModeType::Auto, &held, true);
        assert_eq!((view.chips, view.alpha), (RibbonChipsType::All, 1.0));

        let fading = held.ticked(FADE_SECS / 2.0, false);
        let view = ribbon_view(RibbonModeType::Auto, &fading, false);
        assert_eq!(view.chips, RibbonChipsType::All);
        assert!((view.alpha - 0.5).abs() < 1e-3);
    }

    #[test]
    fn shown_always_draws_and_off_draws_only_spotlit_chips() {
        let closed = RibbonShow::default();
        let shown = ribbon_view(RibbonModeType::Shown, &closed, false);
        assert_eq!((shown.chips, shown.alpha), (RibbonChipsType::All, 1.0));
        for spotlit in [false, true] {
            let off = ribbon_view(RibbonModeType::Off, &RibbonShow::world_start(), spotlit);
            assert_eq!(off.chips, RibbonChipsType::Spotlit);
        }
    }

    /// The Tab edges: opening the interface sets the latch, closing it opens
    /// the Tab-closed window.
    #[test]
    fn opening_tab_sets_the_latch_and_closing_it_opens_the_window() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin));
        app.init_state::<PauseStates>();
        add_ribbon(&mut app);
        app.update();
        let set = |app: &mut App, state| {
            app.world_mut()
                .resource_mut::<NextState<PauseStates>>()
                .set(state);
            app.update();
        };

        set(&mut app, PauseStates::Interface);
        assert!(app.world().resource::<RibbonTabLatch>().0);
        assert_eq!(*app.world().resource::<RibbonShow>(), RibbonShow::default());

        set(&mut app, PauseStates::Unpaused);
        assert_eq!(
            *app.world().resource::<RibbonShow>(),
            RibbonShow {
                left_secs: TAB_CLOSED_SECS,
                cause: RibbonShowCauseType::TabClosed,
            }
        );
    }

    #[test]
    fn the_tab_latch_pulses_only_where_an_interface_opens() {
        assert!(RibbonTabLatch(false).pending(true));
        assert!(!RibbonTabLatch(false).pending(false));
        assert!(!RibbonTabLatch(true).pending(true));
    }
}
