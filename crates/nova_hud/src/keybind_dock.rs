//! The contextual keybind **dock** and the anchored verb cues.
//!
//! Nobody memorizes X/G/O/Z, and nobody reads a wall of bracketed-key-plus-verb
//! text while flying either. Both surfaces render from the input layer's
//! [`FlightVerbHints`] resource - which verbs apply, which are available and
//! what key each is bound to are resolved where the verbs live; this module is
//! a dumb view.
//!
//! - **Dock**: a row of icon chips along the bottom of the screen, each a real
//!   keycap PICTURE (see [`super::key_glyphs`]) plus the verb's word. A chip
//!   draws only while its verb applies to the situation
//!   ([`VerbHint::shown`]), in three groups, in [`DOCK_VERBS`] order: the
//!   core group (INTERFACE, DRIVE as THRUST, STOP, RCS, RADAR) while the flight rig
//!   exists; the situational group (GOTO, ORBIT, CANCEL, DOCK, HELM, MINE)
//!   while there is a lock, a well, a maneuver, a port, a docked pair or a
//!   bound mining section to act on; the weapon group (AIM, FIRE, TORPEDO,
//!   RAILGUN) while the hull is armed and the weapons are hot. The shown
//!   chips stand centred on the screen with one gap between each pair. A row
//!   too wide for the screen less [`DOCK_SIDE_PX`] at each side wraps its last
//!   chips onto lines above it, and every line is centred.
//!   A shown chip reads in three states - dim
//!   (pressing it now does nothing), available (full phosphor) and hot
//!   (inverted, the verb is what the ship is doing).
//! - **Anchored cues**: the hint sits on the thing you would act on - ORBIT
//!   projected on the dominant well, GOTO on the aim lock while no maneuver is
//!   engaged - the same keycap chip rather than `[O] ORBIT` text.
//!
//! The scenario spotlight ([`HintEmphasis`], driven by the
//! `HintEmphasisSet`/`HintEmphasisClear` actions) pulses a dock chip by verb
//! name. An emphasized verb is always drawn, dim while it is unavailable, so
//! a tutorial can point at a key BEFORE it applies: the spotlight pulses the
//! dim chip in the unavailable alpha band. The Tab latch
//! ([`ribbon::RibbonTabLatch`]) pulses the INTERFACE chip the same way until the
//! player first opens Tab.
//!
//! When the row shows at all is the [`ribbon`] module's: the player's
//! [`ribbon::RibbonModeType`] setting and the [`ribbon::RibbonShow`] window that hides the
//! row by itself.

use bevy::{platform::collections::HashSet, prelude::*};
use nova_gameplay::clock::PresentationClock;
use nova_ship::input::prelude::*;
use nova_ui::hud as chip;

use super::{
    cinematic_prompt::prelude::*,
    cinematic_title::prelude::*,
    emphasis::{drive_hud_emphasis, grown_px, prelude::*},
    key_glyphs::prelude::*,
    screen_indicator::prelude::*,
    situation::prelude::*,
    NovaHudAssets, OBJECTIVE_GOLD,
};
use crate::prelude::HudKeepOutPanel;

pub mod ribbon;

use ribbon::{Ribbon, RibbonChipsType};

/// The keybind-dock and verb-cue spawners, `DockChip` with its state and emphasis, `DOCK_VERBS`
/// with `DOCK_BOTTOM_PX`, the ribbon's setting, show window and Tab latch, and
/// `KeybindDockPlugin`.
pub mod prelude {
    pub use super::{
        keybind_dock_hud,
        ribbon::{
            ribbon_view, RibbonChipsType, RibbonKeys, RibbonModeType, RibbonShow,
            RibbonShowCauseType, RibbonTabLatch, RibbonView, FADE_SECS, TAB_CLOSED_SECS,
            WORLD_START_SECS,
        },
        verb_cues_hud, DockChip, DockChipState, HintEmphasis, KeybindDockMarker, KeybindDockPlugin,
        VerbCuesHudMarker, DOCK_BOTTOM_PX, DOCK_VERBS,
    };
}

/// The keycap picture's on-screen HEIGHT (px) inside a chip - demo 2's `.ki`.
/// Height only: the PNGs share a square 128x128 canvas but the caps drawn in it
/// do not (a letter cap is 96x104, Tab/Shift/Ctrl 112x74, Space 128x68), so the
/// width follows each cap's own aspect and a wide cap draws WIDE at full legend
/// size instead of being squeezed into a square. [`KeyCap`] owns that rule.
const GLYPH_PX: f32 = 22.0;

/// The (smaller) keycap height on an anchored cue, which sits over the world and
/// must not eclipse the thing it labels.
const CUE_GLYPH_PX: f32 = 20.0;

/// Chip text size (px) - the dock is a glance surface, the word is a reminder.
const CHIP_TEXT_PX: f32 = 11.0;

/// How the cue stands off its object: below it, clear of its projected
/// silhouette, so it reads as a caption and not as a lock marker.
///
/// The floor is the 48 px the cue has always sat at - the composition on a
/// small contact. Without the clearance the same 48 px lands inside a big
/// silhouette, where a verb cue reads as something painted ON the target.
const CUE_CLEARANCE: ScreenIndicatorClearance = ScreenIndicatorClearance {
    direction: Vec2::Y,
    gap_px: 16.0,
    min_px: 48.0,
};
use nova_ui::{
    hud::chip_node,
    theme::{ActiveUiTheme, UiColorType},
    widget::{metrics, ThemedBorder, ThemedRadius, ThemedText, UiText},
};

/// How far off the bottom of the screen the dock row sits: the HUD's screen
/// edge inset, the same as its side margin ([`DOCK_SIDE_PX`]).
///
/// Public because the dock is the floor of the bottom-centre column: anything
/// else that wants that spot stacks ON it, measuring the row's live height
/// rather than assuming one (see [`dock_top_px`]).
pub const DOCK_BOTTOM_PX: f32 = metrics::GAP_XL;

/// The dock root as the last layout pass left it, for [`dock_top_px`].
pub(crate) type LaidOutDock<'w, 's> =
    Query<'w, 's, (&'static ComputedNode, &'static InheritedVisibility), With<KeybindDockMarker>>;

/// How far off the bottom of the screen the dock row's top edge is, in
/// logical px. `None` with no dock on screen: a hidden dock, or one with no
/// flight rig, which measures zero.
///
/// MEASURED, not assumed: the row is as tall as its chips, and it wraps to a
/// second line on a narrow window. One frame stale by construction, because
/// it reads the last layout pass.
pub(crate) fn dock_top_px(q_dock: &LaidOutDock) -> Option<f32> {
    let height = q_dock
        .iter()
        .filter(|(_, visible)| visible.get())
        .map(|(node, _)| node.size().y * node.inverse_scale_factor)
        .fold(0.0_f32, f32::max);
    (height > 0.0).then_some(DOCK_BOTTOM_PX + height)
}

/// Clearance (px) between the column floor and what stands under it.
const COLUMN_GAP_PX: f32 = metrics::GAP;

/// The lowest a panel may stand over the key row, in logical px off the
/// bottom of the screen: [`dock_top_px`] and a gap. The dialogue box stands
/// here. `None` with no dock on screen.
pub(crate) fn column_floor_px(q_dock: &LaidOutDock) -> Option<f32> {
    dock_top_px(q_dock).map(|top| top + COLUMN_GAP_PX)
}

/// The margin the dock row keeps from the left and right screen edges: the
/// HUD's screen edge inset.
const DOCK_SIDE_PX: f32 = metrics::GAP_XL;

/// Space between dock chips, across a line and between wrapped lines: the
/// kit's tight gap, so the row stays a compact strip.
const DOCK_CHIP_GAP_PX: f32 = metrics::GAP_S;

/// A dock chip's padding on every side: the kit's tight gap, the same as the
/// gap between its keycap and word, so the row stays a compact strip.
const DOCK_CHIP_PAD_PX: f32 = metrics::GAP_S;

/// The verb names, in dock display order (left to right): the core group,
/// then the situational group, then the weapon group. A name is the
/// scenario emphasis token; the chip's word is [`verb_word`]'s.
pub const DOCK_VERBS: [&str; 18] = [
    "INTERFACE",
    "LOOK",
    "FREE LOOK",
    "DRIVE",
    "ROLL",
    "STOP",
    "RCS",
    "RADAR",
    "GOTO",
    "ORBIT",
    "CANCEL",
    "DOCK",
    "HELM",
    "MINE",
    "AIM",
    "FIRE",
    "TORPEDO",
    "RAILGUN",
];

/// Emphasis pulse rate and the alpha bands it sweeps. The emphasized chip
/// renders PURE OBJECTIVE_GOLD hue at all times and only its alpha pulses: the
/// first cut cross-mixed the availability color toward gold, and a lit chip's
/// phosphor->gold RGB path passes through a washed near-white blend every
/// cycle - unreadable at 11 px.
/// Availability still reads from the band: available chips sweep the bright
/// band, unavailable chips a dim one (spotlight, not a state change). ~1 Hz -
/// present in peripheral vision, not a strobe.
const EMPHASIS_PERIOD_SECS: f32 = 1.0;
const EMPHASIS_ALPHA_AVAILABLE: (f32, f32) = (0.7, 1.0);
const EMPHASIS_ALPHA_UNAVAILABLE: (f32, f32) = (0.3, 0.5);

/// Peak scale of a HOT chip - demo 2's `.vchip.hot { transform: scale(1.08) }`.
/// Small on purpose: the inversion already carries the state, the growth just
/// pulls the eye. The chip lays itself out at the scale ([`grow_dock_chips`])
/// rather than taking a `UiTransform` scale, so its text is rasterized at the
/// size it shows: a transform stretched the 11 px word soft.
const HOT_CHIP_EMPHASIS: f32 = 1.08;

/// Marker for the bottom-centre keybind dock root; spawned by
/// [`keybind_dock_hud`].
#[derive(Component, Debug, Clone, Reflect)]
pub struct KeybindDockMarker;

/// One dock chip; the index picks the verb (see [`DOCK_VERBS`] and
/// `verb_hint`), and its label is that verb's name. Public so range examples
/// and screenshot rigs can assert on the dock's contents.
#[derive(Component, Debug, Clone, Copy, Deref, DerefMut, Reflect)]
pub struct DockChip(pub usize);

/// A dock chip's rendered state, written every update from availability (and,
/// for `Hot`, from what the ship is actually doing). Public so tests and the
/// situational-emphasis driver can read and drive it.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default, Reflect)]
pub enum DockChipState {
    /// Pressing it now would do nothing: the chip draws muted in its slot, and
    /// a scenario spotlight pulses it in the unavailable alpha band.
    #[default]
    Dim,
    /// Pressing it now does something.
    Available,
    /// The verb is what the ship is doing right now (inverted chip).
    Hot,
}

/// The keycap picture inside a dock chip or cue.
#[derive(Component, Debug, Clone, Reflect)]
struct ChipGlyph;

/// The fallback key TEXT inside a chip, shown only when the bound key has no
/// keycap art (an exotic rebind) - so the dock degrades instead of rendering an
/// empty box.
#[derive(Component, Debug, Clone, Reflect)]
struct ChipKeyText;

/// The keycap picture of a chord's first button ([`VerbHint::modifier`]),
/// drawn ahead of [`ChipGlyph`]. Out of the layout for a one-button verb.
#[derive(Component, Debug, Clone, Reflect)]
struct ChipModifierGlyph;

/// The fallback TEXT for a chord's first button, the [`ChipKeyText`] of
/// [`ChipModifierGlyph`].
#[derive(Component, Debug, Clone, Reflect)]
struct ChipModifierText;

/// The keycap picture of a split verb's second key ([`VerbHint::pair`]),
/// drawn after [`ChipGlyph`]. Out of the layout for a one-key verb.
#[derive(Component, Debug, Clone, Reflect)]
struct ChipPairGlyph;

/// The fallback TEXT for a split verb's second key, the [`ChipKeyText`] of
/// [`ChipPairGlyph`].
#[derive(Component, Debug, Clone, Reflect)]
struct ChipPairText;

/// The verb word inside a dock chip.
#[derive(Component, Debug, Clone, Reflect)]
struct ChipLabel;

/// The verbs the scenario wants the player's eyes on:
/// names from [`DOCK_VERBS`], set/cleared by the `HintEmphasisSet`/
/// `HintEmphasisClear` scenario actions, cleared wholesale on scenario
/// teardown and kept by a world save. Emphasis is a SPOTLIGHT, not a state change - it never alters
/// availability; an unavailable chip pulses from dim, still clearly "not yet".
#[derive(Resource, Debug, Clone, Default, Reflect)]
#[reflect(Resource)]
pub struct HintEmphasis {
    verbs: HashSet<String>,
}

impl HintEmphasis {
    /// Emphasize `verb` (a [`DOCK_VERBS`] name). Unknown verbs are refused with
    /// a warning - a typo in scenario data should be loud, not a silently dead
    /// handler.
    pub fn set(&mut self, verb: &str) -> bool {
        if !DOCK_VERBS.contains(&verb) {
            warn!(
                "HintEmphasis: '{}' is not a dock verb (chips: {:?})",
                verb, DOCK_VERBS
            );
            return false;
        }
        self.verbs.insert(verb.to_string());
        true
    }

    /// Drop the emphasis on `verb` (no-op when it was not emphasized).
    pub fn clear(&mut self, verb: &str) {
        self.verbs.remove(verb);
    }

    /// Drop every emphasis (scenario teardown).
    pub fn clear_all(&mut self) {
        self.verbs.clear();
    }

    /// Whether `verb` is currently emphasized.
    pub fn contains(&self, verb: &str) -> bool {
        self.verbs.contains(verb)
    }

    /// Whether nothing is emphasized (the pulse system's early-out).
    pub fn is_empty(&self) -> bool {
        self.verbs.is_empty()
    }

    /// The emphasized verbs, in no order.
    pub fn verbs(&self) -> impl Iterator<Item = &String> {
        self.verbs.iter()
    }
}

/// Marker for the anchored verb-cue layer (the orbit and goto cue chips
/// projected on their objects); spawned by [`verb_cues_hud`].
#[derive(Component, Debug, Clone, Reflect)]
pub struct VerbCuesHudMarker;

/// Marker for the orbit cue chip (anchored on the dominant well).
#[derive(Component, Debug, Clone, Reflect)]
struct OrbitCueUIMarker;

/// Marker for the goto cue chip (anchored on the aim lock).
#[derive(Component, Debug, Clone, Reflect)]
struct GotoCueUIMarker;

/// The paint a chip carries in `state`: fill, border, text, each scaled by
/// the ribbon's fade `alpha`. `Hot` inverts - phosphor slab, dark ink text -
/// which is why it reads instantly at the edge of vision (demo 2
/// `.vchip.hot`).
fn chip_paint(state: DockChipState, theme: &ActiveUiTheme, alpha: f32) -> (Color, Color, Color) {
    let (fill, border, text) = match state {
        DockChipState::Dim => (
            chip::CHIP_FILL_QUIET.with_alpha(0.62),
            theme.color_alpha(UiColorType::Text, 0.22),
            theme.color_alpha(UiColorType::TextMuted, 0.8),
        ),
        DockChipState::Available => (
            chip::CHIP_FILL,
            theme.color_alpha(UiColorType::Text, 0.4),
            theme.color(UiColorType::Text),
        ),
        DockChipState::Hot => (
            theme.color(UiColorType::Text),
            theme.color(UiColorType::Text),
            theme.color(UiColorType::TextInverse),
        ),
    };
    (faded(fill, alpha), faded(border, alpha), faded(text, alpha))
}

/// The keycap image tint for `state` - Bevy UI has no grayscale filter, so the
/// dim state is alpha-dimming; the dark keycaps with white glyphs read well
/// over the phosphor HUD either way.
fn glyph_tint(state: DockChipState) -> Color {
    match state {
        DockChipState::Dim => Color::WHITE.with_alpha(0.6),
        _ => Color::WHITE,
    }
}

/// UI bundle for the keybind dock: one row of chips on the bottom edge,
/// centred, [`DOCK_CHIP_GAP_PX`] between chips. A row wider than the screen
/// less [`DOCK_SIDE_PX`] at each side wraps: [`FlexWrap::WrapReverse`] keeps
/// the first line on the bottom edge and puts the overflow on lines above
/// it, and each line is centred on its own. A line's chips stretch to its
/// tallest chip, so a mouse cap does not leave its neighbours short.
///
/// The chips spawn EMPTY - no keycap, no key text, collapsed. `update_dock`
/// fills them, and its `Added<DockChip>` gate makes that happen on the same
/// frame they appear. Resolving the art here as well would mean guessing each
/// verb's key at spawn time, and the binding is only knowable from the live
/// [`FlightVerbHints`] the update system already reads.
pub fn keybind_dock_hud() -> impl Bundle {
    let chip_of = |index: usize| {
        (
            DockChip(index),
            DockChipState::Dim,
            // A hot chip grows a little as well as inverting (demo 2's
            // `.vchip.hot`), driven by `grow_hot_chips` from the state above
            // and laid out by `grow_dock_chips`.
            HudEmphasis::settle(HOT_CHIP_EMPHASIS).laid_out(),
            HudEmphasisKey(format!("dock_chip/{index}")),
            Node {
                display: Display::None,
                // A chip keeps its content width: a squeezed chip breaks its
                // word onto two lines. A row that does not fit wraps instead.
                flex_shrink: 0.0,
                padding: UiRect::all(Val::Px(DOCK_CHIP_PAD_PX)),
                ..chip_node()
            },
            ThemedRadius::control(),
            // Unpainted: `update_dock` paints every chip, and its `Added` gate
            // makes that the frame the chip appears.
            BackgroundColor(Color::NONE),
            BorderColor::all(Color::NONE),
            Pickable::IGNORE,
            children![
                (
                    ChipModifierGlyph,
                    ImageNode::default(),
                    Node {
                        display: Display::None,
                        ..default()
                    },
                    Pickable::IGNORE,
                ),
                (
                    ChipModifierText,
                    Text::new(""),
                    TextFont::from_font_size(CHIP_TEXT_PX),
                    UiText,
                    TextColor(Color::NONE),
                    Node {
                        display: Display::None,
                        ..default()
                    },
                ),
                (
                    ChipGlyph,
                    ImageNode::default(),
                    // No size here: the keycap's box depends on WHICH cap the
                    // live binding resolves to, and only `paint_key_visual`
                    // knows that. A hand-set square here would be both dead and
                    // wrong for every wide cap.
                    Node {
                        display: Display::None,
                        ..default()
                    },
                    Pickable::IGNORE,
                ),
                (
                    ChipKeyText,
                    Text::new(""),
                    TextFont::from_font_size(CHIP_TEXT_PX),
                    UiText,
                    TextColor(Color::NONE),
                    Node {
                        display: Display::None,
                        ..default()
                    },
                ),
                (
                    ChipPairGlyph,
                    ImageNode::default(),
                    Node {
                        display: Display::None,
                        ..default()
                    },
                    Pickable::IGNORE,
                ),
                (
                    ChipPairText,
                    Text::new(""),
                    TextFont::from_font_size(CHIP_TEXT_PX),
                    UiText,
                    TextColor(Color::NONE),
                    Node {
                        display: Display::None,
                        ..default()
                    },
                ),
                (
                    ChipLabel,
                    Text::new(verb_word(DOCK_VERBS[index])),
                    TextFont::from_font_size(CHIP_TEXT_PX),
                    UiText,
                    TextColor(Color::NONE),
                ),
            ],
        )
    };

    (
        Name::new("KeybindDockHUD"),
        KeybindDockMarker,
        HudKeepOutPanel,
        Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(DOCK_BOTTOM_PX),
            left: Val::Px(0.0),
            width: Val::Percent(100.0),
            padding: UiRect::horizontal(Val::Px(DOCK_SIDE_PX)),
            flex_wrap: FlexWrap::WrapReverse,
            justify_content: JustifyContent::Center,
            column_gap: Val::Px(DOCK_CHIP_GAP_PX),
            row_gap: Val::Px(DOCK_CHIP_GAP_PX),
            ..default()
        },
        Pickable::IGNORE,
        Children::spawn(SpawnIter((0..DOCK_VERBS.len()).map(chip_of))),
    )
}

/// UI bundle for the anchored cues: one indicator layer with the orbit and goto
/// keycap chips. Each cue hugs its content ([`ScreenIndicatorSize::Content`]) so
/// a keycap + word chip is never clipped into a fixed box.
///
/// Like the dock, a cue spawns with an EMPTY key visual: its drive system fills
/// the keycap (or the text fallback) from the LIVE binding every update, so a
/// remap moves the cue with it and a cue spawned before the glyph collection
/// finished loading still picks its picture up.
pub fn verb_cues_hud() -> impl Bundle {
    let cue = |label: &'static str| {
        (
            ScreenLabelType::InputCue,
            screen_indicator_node(
                ScreenIndicatorConfig {
                    anchor: None,
                    size: ScreenIndicatorSize::Content,
                    offset: Vec2::ZERO,
                    offscreen: ScreenIndicatorOffscreen::HideWithAnchor {
                        margin_px: metrics::GAP,
                    },
                },
                chip_node(),
            ),
            ThemedRadius::control(),
            CUE_CLEARANCE,
            BackgroundColor(chip::CHIP_FILL),
            BorderColor::all(Color::NONE),
            ThemedBorder::alpha(UiColorType::Text, 0.4),
            children![
                (
                    ChipGlyph,
                    ImageNode::default(),
                    // Sized by `paint_key_visual` from the live binding's cap,
                    // exactly like the dock's chips.
                    Node {
                        display: Display::None,
                        ..default()
                    },
                    Pickable::IGNORE,
                ),
                (
                    ChipKeyText,
                    Text::new(""),
                    TextFont::from_font_size(CHIP_TEXT_PX),
                    UiText,
                    TextColor(Color::NONE),
                    ThemedText::new(UiColorType::Text),
                    Node {
                        display: Display::None,
                        ..default()
                    },
                ),
                (
                    ChipLabel,
                    Text::new(label),
                    TextFont::from_font_size(CHIP_TEXT_PX),
                    UiText,
                    TextColor(Color::NONE),
                    ThemedText::new(UiColorType::Text),
                ),
            ],
        )
    };

    (
        Name::new("VerbCuesHUD"),
        VerbCuesHudMarker,
        screen_indicator_layer(),
        children![
            (Name::new("OrbitCueUI"), OrbitCueUIMarker, cue("ORBIT")),
            (Name::new("GotoCueUI"), GotoCueUIMarker, cue("GOTO")),
        ],
    )
}

/// Drives the contextual keybind surfaces: the bottom-centre dock (with the
/// scenario-driven emphasis pulse) and the orbit/goto anchored cues, all a dumb
/// view over the input layer's [`FlightVerbHints`].
/// Inits/registers [`HintEmphasis`] and the ribbon state, and runs
/// `tick_ribbon_show`, then `update_dock`, then `pulse_emphasized_chips`, plus
/// `drive_orbit_cue` and `drive_goto_cue`, in Update within
/// [`super::NovaHudSystems`]. `grow_dock_chips` runs in PostUpdate after
/// [`drive_hud_emphasis`] and before the UI layout. The Tab edges run on
/// `OnEnter`/`OnExit(PauseStates::Interface)`.
#[derive(Default)]
pub struct KeybindDockPlugin;

impl Plugin for KeybindDockPlugin {
    fn build(&self, app: &mut App) {
        // Its pulse reads the presentation clock `NovaHudPlugin` advances.
        app.init_resource::<PresentationClock>();
        trace!("KeybindDockPlugin: build");

        app.init_resource::<HintEmphasis>();
        app.init_resource::<CinematicPrompt>();
        app.init_resource::<CinematicTitle>();
        app.register_type::<HintEmphasis>();
        app.register_type::<DockChip>();
        app.register_type::<DockChipState>();
        ribbon::add_ribbon(app);

        app.add_systems(
            Update,
            (
                // The dock paints this frame's window, so the tick runs first.
                ribbon::tick_ribbon_show.before(update_dock),
                update_dock,
                // The pulse layers OVER the availability paint, so it must run
                // downstream of the writer inside the frame.
                pulse_emphasized_chips.after(update_dock),
                // Same reason: it reads the state update_dock writes.
                grow_hot_chips.after(update_dock),
                (drive_orbit_cue, drive_goto_cue),
                hide_covered_dock,
            )
                .in_set(super::NovaHudSystems),
        );
        // After the ease this frame, before the layout that measures it.
        app.add_systems(
            PostUpdate,
            grow_dock_chips
                .after(drive_hud_emphasis)
                .before(bevy::ui::UiSystems::Layout),
        );
    }
}

/// What takes the bottom of the screen from the dock: a scene, which has the
/// flight controls, and the black bar of a title card or an outcome screen.
#[derive(bevy::ecs::system::SystemParam)]
struct DockCover<'w, 's> {
    scene: Res<'w, CinematicPrompt>,
    title: Res<'w, CinematicTitle>,
    q_outcome: Query<'w, 's, (), With<crate::comms_panel::OutcomeScreen>>,
}

impl DockCover<'_, '_> {
    fn is_up(&self) -> bool {
        self.scene.playing || self.title.card.is_some() || !self.q_outcome.is_empty()
    }
}

/// Hide the flight keybind dock while it is covered.
fn hide_covered_dock(
    cover: DockCover,
    mut q_dock: Query<&mut Visibility, With<KeybindDockMarker>>,
) {
    let target = if cover.is_up() {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    for mut vis in &mut q_dock {
        vis.set_if_neq(target);
    }
}

/// The hint behind dock chip `index`.
fn verb_hint(hints: &FlightVerbHints, index: usize) -> &VerbHint {
    match dock_verb(index) {
        "INTERFACE" => &hints.interface,
        "LOOK" => &hints.look,
        "FREE LOOK" => &hints.free_look,
        "DRIVE" => &hints.drive,
        "ROLL" => &hints.roll,
        "STOP" => &hints.stop,
        "RCS" => &hints.rcs,
        "RADAR" => &hints.radar,
        "GOTO" => &hints.goto,
        "ORBIT" => &hints.orbit,
        "CANCEL" => &hints.cancel,
        "DOCK" => &hints.dock,
        "HELM" => &hints.helm,
        "MINE" => &hints.mine,
        "AIM" => &hints.aim,
        "FIRE" => &hints.fire,
        "TORPEDO" => &hints.torpedo,
        _ => &hints.railgun,
    }
}

/// The state chip `index` should render, from availability plus what the ship
/// is actually doing right now.
///
/// The `Hot` rules are the demo's, mapped onto the real verbs: the engaged
/// maneuver's own chip is hot (GOTO while a GOTO burns, STOP while stopping,
/// ORBIT while parking), CANCEL is hot whenever anything is engaged (it is the
/// live way out), RADAR is hot while a combat lock is held - the lock IS the
/// radar's product, and it is the chip you press to change it - DOCK is hot
/// while the hull is held by a docking joint, and HELM while the player holds
/// the docked pair's helm.
///
/// STOP is hot only while the maneuver its own word names flies
/// ([`FlightVerbHints::stop_flying`]: STOP while a STOP burns, MATCH while a
/// match flies and the modifier is held). A flying match leaves the plain
/// STOP chip lit as an offer and not hot.
///
/// `Hot` is checked BEFORE availability, because it means "this is what the
/// ship is doing", not "press this": the ORBIT offer is retired the moment you
/// are parked (`orbit.available` goes false), and that is precisely when the
/// ORBIT chip should read as the live maneuver.
///
/// RCS, DRIVE and ROLL are hot while their key is held and the hold moves the
/// ship: the held key is a live state, the same meaning HELM's hot paint has.
/// AIM is hot while the weapons are hot and FIRE while a trigger is down.
/// INTERFACE, LOOK, MINE, TORPEDO and RAILGUN are never hot: a press of each is an
/// instant, not a state the ship stays in.
fn chip_state(hints: &FlightVerbHints, situations: &HudSituations, index: usize) -> DockChipState {
    let hint = verb_hint(hints, index);
    let hot = match dock_verb(index) {
        "FREE LOOK" => hints.free_look_held,
        "DRIVE" => hints.drive_held && hint.available,
        "ROLL" => hints.roll_held && hint.available,
        "STOP" => hints.stop_flying,
        "GOTO" => situations.maneuver == Some(ManeuverChip::Goto),
        "ORBIT" => situations.maneuver == Some(ManeuverChip::Orbit),
        "CANCEL" => hints.engaged,
        "RADAR" => situations.combat_lock,
        // DOCK is the only chip whose hot state is not a maneuver: it says the
        // hull is HELD. Its offer is retired the instant the joint exists (the
        // ports are spoken for), so without this the chip would vanish at the
        // exact moment docking becomes worth reporting.
        "DOCK" => situations.docked,
        "HELM" => hints.helm_held,
        "RCS" => hints.rcs_held && hint.available,
        "AIM" => situations.weapons_hot,
        "FIRE" => situations.firing,
        _ => false,
    };
    if hot {
        return DockChipState::Hot;
    }
    if !hint.available {
        return DockChipState::Dim;
    }
    DockChipState::Available
}

/// The verb name behind chip `index`, clamped rather than panicking - the dock
/// spawns exactly [`DOCK_VERBS`]-many chips, so an out-of-range index means a
/// caller invented a chip and the last verb is a harmless answer.
fn dock_verb(index: usize) -> &'static str {
    DOCK_VERBS[index.min(DOCK_VERBS.len() - 1)]
}

/// Point a chip's KEY visual at `key`: the keycap picture when the bound key has
/// art, the bare key text when it does not - so a rebind to an exotic key
/// degrades to a readable chip instead of rendering an empty box.
///
/// Shared by the dock and the anchored cues (generic over their query filters,
/// which differ only in the `Without` terms each system needs to stay disjoint
/// from its own root query). `size_of` is the SITE's keycap sizing rule
/// ([`KeyCap::row_size`] or [`KeyCap::node_size`] at its height), applied via
/// [`KeyCap::apply`].
fn paint_key_visual<FG, FT>(
    key: &str,
    cap: Option<KeyCap>,
    size_of: impl Fn(&KeyCap) -> Vec2,
    tint: Color,
    children: &Children,
    q_glyph: &mut Query<(&mut ImageNode, &mut Node), FG>,
    q_key_text: &mut Query<(&mut Text, &mut Node), FT>,
) where
    FG: bevy::ecs::query::QueryFilter,
    FT: bevy::ecs::query::QueryFilter,
{
    for &child in children {
        if let Ok((mut image, mut node)) = q_glyph.get_mut(child) {
            let display = if cap.is_some() {
                Display::Flex
            } else {
                Display::None
            };
            if node.display != display {
                node.display = display;
            }
            if let Some(cap) = cap.as_ref() {
                // Guarded: `apply` writes the node's box, and dirtying a `Node`
                // costs a UI relayout even when the numbers are unchanged.
                let size = size_of(cap);
                if !cap.is_applied(&image, &node, size) {
                    cap.apply(size, &mut image, &mut node);
                }
            }
            image.color = tint;
        }
        if let Ok((mut text, mut node)) = q_key_text.get_mut(child) {
            let display = if cap.is_some() {
                Display::None
            } else {
                Display::Flex
            };
            if node.display != display {
                node.display = display;
            }
            if cap.is_none() && **text != key {
                **text = key.to_string();
            }
        }
    }
}

/// Paint a chip's second-place key `glyph_px` tall: `key` when the verb has
/// one, else take both of its parts out of the layout. Shared by the chord's
/// first button and a split verb's second key.
fn paint_extra_key<FG, FT>(
    key: Option<&str>,
    glyphs: Option<&KeyGlyphs>,
    glyph_px: f32,
    tint: Color,
    children: &Children,
    q_glyph: &mut Query<(&mut ImageNode, &mut Node), FG>,
    q_key_text: &mut Query<(&mut Text, &mut Node), FT>,
) where
    FG: bevy::ecs::query::QueryFilter,
    FT: bevy::ecs::query::QueryFilter,
{
    if let Some(key) = key {
        paint_key_visual(
            key,
            glyphs.and_then(|glyphs| glyphs.get(key)),
            |cap| cap.row_size(glyph_px),
            tint,
            children,
            q_glyph,
            q_key_text,
        );
        return;
    }
    for &child in children {
        let node = match q_glyph.get_mut(child) {
            Ok((_, node)) => Some(node),
            Err(_) => q_key_text.get_mut(child).ok().map(|(_, node)| node),
        };
        if let Some(mut node) = node.filter(|node| node.display != Display::None) {
            node.display = Display::None;
        }
    }
}

/// Scale a color's alpha by the ribbon's fade.
fn faded(color: Color, alpha: f32) -> Color {
    color.with_alpha(color.alpha() * alpha)
}

/// Paint every dock chip from the hints. Which chips are in the layout is
/// the [`ribbon`] view's: under `All` a chip shows while its verb is shown
/// ([`VerbHint::shown`]) or spotlit, under `Spotlit` only while spotlit, and
/// under `None` no chip shows. An unavailable verb draws in the muted
/// [`DockChipState::Dim`] paint, and every paint is scaled by the ribbon's
/// fade alpha. The dock is `Pickable::IGNORE` throughout, so a dim chip is no
/// target. A missing flight rig empties every key and takes every chip out
/// of the layout.
#[expect(clippy::type_complexity, reason = "one query per chip part")]
fn update_dock(
    hints: Res<FlightVerbHints>,
    theme: Res<ActiveUiTheme>,
    situations: Res<HudSituations>,
    ribbon: Ribbon,
    assets: Option<Res<NovaHudAssets>>,
    mut q_chip: Query<(
        &DockChip,
        &mut DockChipState,
        &HudEmphasis,
        &mut Node,
        &mut BackgroundColor,
        &mut BorderColor,
        &Children,
    )>,
    mut q_glyph: Query<(&mut ImageNode, &mut Node), (With<ChipGlyph>, Without<DockChip>)>,
    mut q_key_text: Query<
        (&mut Text, &mut Node),
        (
            With<ChipKeyText>,
            Without<DockChip>,
            Without<ChipGlyph>,
            Without<ChipLabel>,
        ),
    >,
    mut q_modifier_glyph: Query<
        (&mut ImageNode, &mut Node),
        (
            With<ChipModifierGlyph>,
            Without<DockChip>,
            Without<ChipGlyph>,
            Without<ChipKeyText>,
            Without<ChipModifierText>,
        ),
    >,
    mut q_modifier_text: Query<
        (&mut Text, &mut Node),
        (
            With<ChipModifierText>,
            Without<DockChip>,
            Without<ChipGlyph>,
            Without<ChipKeyText>,
            Without<ChipLabel>,
            Without<ChipModifierGlyph>,
        ),
    >,
    mut q_pair_glyph: Query<
        (&mut ImageNode, &mut Node),
        (
            With<ChipPairGlyph>,
            Without<DockChip>,
            Without<ChipGlyph>,
            Without<ChipKeyText>,
            Without<ChipModifierGlyph>,
            Without<ChipModifierText>,
        ),
    >,
    mut q_pair_text: Query<
        (&mut Text, &mut Node),
        (
            With<ChipPairText>,
            Without<DockChip>,
            Without<ChipGlyph>,
            Without<ChipKeyText>,
            Without<ChipLabel>,
            Without<ChipModifierGlyph>,
            Without<ChipModifierText>,
            Without<ChipPairGlyph>,
        ),
    >,
    mut q_text_color: Query<
        &mut TextColor,
        Or<(
            With<ChipLabel>,
            With<ChipKeyText>,
            With<ChipModifierText>,
            With<ChipPairText>,
        )>,
    >,
    mut q_label: Query<&mut Text, (With<ChipLabel>, Without<ChipKeyText>)>,
    q_added: Query<(), Added<DockChip>>,
) {
    // Skip quiet frames, but never skip freshly spawned chips (a respawned HUD
    // may appear while the resource is unchanged), nor the frame the glyph
    // collection finishes loading (chips spawned before it must pick it up).
    let assets_changed = assets.as_ref().is_some_and(|a| a.is_changed());
    // The theme is in the gate for the same reason `assets` is: it decides
    // what a chip is PAINTED, and this system is the only writer of that
    // paint, so a theme change that skipped here left the dock in the old look
    // until the next hint moved.
    // The ribbon is in the gate because it decides what is SHOWN and at what
    // alpha: a spotlight on a hidden verb brings its chip back, and the show
    // window fades the row.
    if !hints.is_changed()
        && !situations.is_changed()
        && !ribbon.is_changed()
        && !assets_changed
        && !theme.is_changed()
        && q_added.is_empty()
    {
        return;
    }
    let glyphs = assets.as_ref().map(|a| &a.key_glyphs);
    let view = ribbon.view(&hints);

    for (chip, mut state, emphasis, mut node, mut fill, mut border, children) in &mut q_chip {
        let hint = verb_hint(&hints, **chip);
        let next = chip_state(&hints, &situations, **chip);
        // No key means no flight rig: the whole row leaves the layout. A
        // verb that does not apply leaves too, unless it is spotlit, which
        // keeps the chip on the row to point at.
        let spotlit = ribbon.spotlit(dock_verb(**chip), &hints);
        let shown = !hint.key.is_empty()
            && match view.chips {
                RibbonChipsType::Listed => ribbon.lists(dock_verb(**chip)),
                RibbonChipsType::All => hint.shown || spotlit,
                RibbonChipsType::Spotlit => spotlit,
                RibbonChipsType::None => false,
            };
        let tint = faded(glyph_tint(next), view.alpha);
        let display = if shown { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }

        // The height `grow_dock_chips` keeps a hot chip's caps at, so the
        // two writers agree.
        let glyph_px = grown_px(GLYPH_PX, emphasis.scale());
        let cap = glyphs.and_then(|glyphs| glyphs.get(&hint.key));
        paint_key_visual(
            &hint.key,
            cap,
            |cap| cap.row_size(glyph_px),
            tint,
            children,
            &mut q_glyph,
            &mut q_key_text,
        );
        // A chord draws its first button ahead of the key and a split verb
        // its second key after it, in the same paint; a one-key verb takes
        // those parts out of the layout.
        paint_extra_key(
            hint.modifier.as_deref(),
            glyphs,
            glyph_px,
            tint,
            children,
            &mut q_modifier_glyph,
            &mut q_modifier_text,
        );
        paint_extra_key(
            hint.pair.as_deref(),
            glyphs,
            glyph_px,
            tint,
            children,
            &mut q_pair_glyph,
            &mut q_pair_text,
        );
        // A hidden chip still tracks a state, so a pulse that was running
        // when it left restores the RIGHT base. Writing `Dim` rather than
        // `next` keeps a hidden chip from staying `Hot` while
        // `HudSituations` still claims a maneuver, which `grow_hot_chips`
        // would hold grown until the chip came back. It takes the `Dim`
        // paint too: a paint kept from when it last showed is history a
        // Load has not got.
        let next = if shown { next } else { DockChipState::Dim };
        state.set_if_neq(next);
        let (fill_color, border_color, text_color) = chip_paint(next, &theme, view.alpha);
        fill.set_if_neq(BackgroundColor(fill_color));
        border.set_if_neq(BorderColor::all(border_color));
        let word = chip_word(&hints, **chip);
        for &child in children {
            if let Ok(mut color) = q_text_color.get_mut(child) {
                color.set_if_neq(TextColor(text_color));
            }
            if let Ok(mut label) = q_label.get_mut(child) {
                if label.0 != word {
                    label.0 = word.to_string();
                }
            }
        }
    }
}

/// The word chip `index` shows. STOP reads MATCH while the RCS modifier is
/// held, because the key press is then the MATCH chord; the chip index and its
/// emphasis name do not change.
fn chip_word(hints: &FlightVerbHints, index: usize) -> &'static str {
    match (dock_verb(index), hints.stop_verb) {
        ("STOP", StopVerbType::Match) => "MATCH",
        (verb, _) => verb_word(verb),
    }
}

/// The word a dock verb's chip shows. DRIVE's chip reads THRUST; DRIVE stays
/// its name in [`DOCK_VERBS`], so a scenario's `HintEmphasisSet("DRIVE")`
/// still pulses it.
fn verb_word(verb: &'static str) -> &'static str {
    match verb {
        "DRIVE" => "THRUST",
        verb => verb,
    }
}

/// Grow the chip whose verb the ship is currently doing.
/// Reads the state [`update_dock`] just wrote rather than re-deriving it, so the
/// grown chip and the inverted chip can never be different chips.
fn grow_hot_chips(mut q_chip: Query<(&DockChipState, &mut HudEmphasis), With<DockChip>>) {
    for (state, mut emphasis) in &mut q_chip {
        emphasis.set_held(*state == DockChipState::Hot);
    }
}

/// Lay every dock chip out at its emphasis scale: its padding and gap, its
/// text sizes and its keycap heights, in [`grown_px`] sizes. The border keeps
/// its width. A chip's [`HudEmphasis`] is [`HudEmphasisDrawType::Layout`], so
/// no transform resamples its glyphs. A keycap keeps the aspect
/// [`update_dock`] gave it from its cap, as [`KeyCap::row_size`] is linear in
/// the height.
#[expect(
    clippy::type_complexity,
    reason = "each part carries the one size it grows"
)]
fn grow_dock_chips(
    mut q_chips: Query<(&HudEmphasis, &mut Node, &Children), With<DockChip>>,
    mut q_texts: Query<
        &mut TextFont,
        Or<(
            With<ChipLabel>,
            With<ChipKeyText>,
            With<ChipModifierText>,
            With<ChipPairText>,
        )>,
    >,
    mut q_glyphs: Query<
        &mut Node,
        (
            Or<(
                With<ChipGlyph>,
                With<ChipModifierGlyph>,
                With<ChipPairGlyph>,
            )>,
            Without<DockChip>,
        ),
    >,
) {
    for (emphasis, mut node, children) in &mut q_chips {
        let scale = emphasis.scale();
        let padding = UiRect::all(Val::Px(grown_px(DOCK_CHIP_PAD_PX, scale)));
        let gap = Val::Px(grown_px(metrics::GAP_S, scale));
        if node.padding != padding || node.column_gap != gap {
            node.padding = padding;
            node.column_gap = gap;
        }
        let font_size = FontSize::Px(grown_px(CHIP_TEXT_PX, scale));
        let glyph_px = grown_px(GLYPH_PX, scale);
        for &child in children {
            if let Ok(mut font) = q_texts.get_mut(child) {
                if font.font_size != font_size {
                    font.font_size = font_size;
                }
            }
            if let Ok(mut glyph) = q_glyphs.get_mut(child) {
                // A cap `update_dock` has not sized yet has no aspect to keep.
                let (Val::Px(width), Val::Px(height)) = (glyph.width, glyph.height) else {
                    continue;
                };
                if height != glyph_px && height > 0.0 {
                    glyph.width = Val::Px(width * glyph_px / height);
                    glyph.height = Val::Px(glyph_px);
                }
            }
        }
    }
}

/// The availability border and label colors [`update_dock`] gives a chip - the
/// base the emphasis pulse departs from and returns to.
fn base_colors(state: DockChipState, theme: &ActiveUiTheme, alpha: f32) -> (Color, Color) {
    let (_, border, text) = chip_paint(state, theme, alpha);
    (border, text)
}

/// The emphasized chip's color at `wave` in [0,1]: pure gold hue, alpha swept
/// over the availability band - never a cross-hue blend (see the EMPHASIS_*
/// docs).
fn emphasis_color(available: bool, wave: f32) -> Color {
    let (lo, hi) = if available {
        EMPHASIS_ALPHA_AVAILABLE
    } else {
        EMPHASIS_ALPHA_UNAVAILABLE
    };
    OBJECTIVE_GOLD.with_alpha(lo + (hi - lo) * wave)
}

/// Pulse the spotlit chips (a scenario emphasis, or INTERFACE under the Tab
/// latch) in objective gold (~1 Hz alpha breath) - the chip's border and,
/// except on a hot chip, its label, so the spotlight is visible whether the player's eye lands on
/// the keycap or the word. Runs after [`update_dock`] so the availability
/// paint stays the base; on any ribbon change every chip's base is restored
/// first, so a cleared emphasis cannot leave a chip stuck mid-pulse.
fn pulse_emphasized_chips(
    clock: Res<PresentationClock>,
    theme: Res<ActiveUiTheme>,
    ribbon: Ribbon,
    hints: Res<FlightVerbHints>,
    mut q_chip: Query<(&DockChip, &DockChipState, &mut BorderColor, &Children)>,
    mut q_label: Query<&mut TextColor, With<ChipLabel>>,
) {
    if !ribbon.any_spotlit(&hints) && !ribbon.is_changed() && !hints.is_changed() {
        return;
    }
    let alpha = ribbon.view(&hints).alpha;

    let t = clock.secs() * std::f32::consts::TAU / EMPHASIS_PERIOD_SECS;
    let wave = 0.5 + 0.5 * t.sin();

    for (chip, state, mut border, children) in &mut q_chip {
        let hint = verb_hint(&hints, **chip);
        let verb = dock_verb(**chip);
        // Only a chip with a key is on screen, so only it pulses; everything
        // else takes the restore below. The restore matters for a chip whose
        // key empties MID-pulse (rig despawn): it must not keep its gold, and
        // the key emptying is a HINTS change, not an emphasis change.
        let (next_border, next_label) = if !hint.key.is_empty() && ribbon.spotlit(verb, &hints) {
            let gold = faded(emphasis_color(hint.available, wave), alpha);
            // A hot chip is filled bright, and gold words on it do not read.
            let label = match state {
                DockChipState::Hot => base_colors(*state, &theme, alpha).1,
                _ => gold,
            };
            (gold, label)
        } else if ribbon.is_changed() || hints.is_changed() {
            // Restore the base exactly once per change; steady state leaves
            // unemphasized chips to update_dock (whose own write is
            // identical, so the diffed writes below are no-ops).
            base_colors(*state, &theme, alpha)
        } else {
            continue;
        };
        border.set_if_neq(BorderColor::all(next_border));
        for &child in children {
            if let Ok(mut color) = q_label.get_mut(child) {
                color.set_if_neq(TextColor(next_label));
            }
        }
    }
}

/// The ORBIT keycap on the dominant well while parking is on offer (the
/// resolver already retires the offer while orbiting).
#[expect(clippy::type_complexity, reason = "the cue root and its two key parts")]
fn drive_orbit_cue(
    hints: Res<FlightVerbHints>,
    assets: Option<Res<NovaHudAssets>>,
    mut q_ui: Query<(&mut ScreenIndicatorAnchor, &mut Node, &Children), With<OrbitCueUIMarker>>,
    mut q_glyph: Query<(&mut ImageNode, &mut Node), (With<ChipGlyph>, Without<OrbitCueUIMarker>)>,
    mut q_key_text: Query<
        (&mut Text, &mut Node),
        (
            With<ChipKeyText>,
            Without<ChipGlyph>,
            Without<OrbitCueUIMarker>,
        ),
    >,
    q_added: Query<(), Added<OrbitCueUIMarker>>,
) {
    // Same guard shape as the dock: quiet frames write nothing, but a freshly
    // spawned cue - or the frame the glyph collection lands - always runs.
    let assets_changed = assets.as_ref().is_some_and(|a| a.is_changed());
    if !hints.is_changed() && !assets_changed && q_added.is_empty() {
        return;
    }
    let cap = assets
        .as_ref()
        .and_then(|assets| assets.key_glyphs.get(&hints.orbit.key));
    for (mut anchor, mut node, children) in &mut q_ui {
        match (hints.orbit.available, hints.orbit.anchor) {
            (true, Some(well)) => {
                **anchor = Some(ScreenIndicatorAnchorKind::Entity(well));
                node.display = Display::Flex;
            }
            _ => {
                **anchor = None;
                node.display = Display::None;
            }
        }
        // Read from the LIVE binding, so a remap moves the cue's keycap with
        // it (the text cue this replaced formatted `hints.orbit.key` the same
        // way).
        paint_key_visual(
            &hints.orbit.key,
            cap.clone(),
            |cap| cap.node_size(CUE_GLYPH_PX),
            Color::WHITE,
            children,
            &mut q_glyph,
            &mut q_key_text,
        );
    }
}

/// The GOTO keycap on the aim lock while nothing is engaged - once a maneuver
/// runs the destination marker takes over and the cue would be noise.
#[expect(clippy::type_complexity, reason = "the cue root and its two key parts")]
fn drive_goto_cue(
    hints: Res<FlightVerbHints>,
    assets: Option<Res<NovaHudAssets>>,
    mut q_ui: Query<(&mut ScreenIndicatorAnchor, &mut Node, &Children), With<GotoCueUIMarker>>,
    mut q_glyph: Query<(&mut ImageNode, &mut Node), (With<ChipGlyph>, Without<GotoCueUIMarker>)>,
    mut q_key_text: Query<
        (&mut Text, &mut Node),
        (
            With<ChipKeyText>,
            Without<ChipGlyph>,
            Without<GotoCueUIMarker>,
        ),
    >,
    q_added: Query<(), Added<GotoCueUIMarker>>,
) {
    let assets_changed = assets.as_ref().is_some_and(|a| a.is_changed());
    if !hints.is_changed() && !assets_changed && q_added.is_empty() {
        return;
    }
    let cap = assets
        .as_ref()
        .and_then(|assets| assets.key_glyphs.get(&hints.goto.key));
    for (mut anchor, mut node, children) in &mut q_ui {
        match (hints.goto.available && !hints.engaged, hints.goto.anchor) {
            (true, Some(lock)) => {
                **anchor = Some(ScreenIndicatorAnchorKind::Entity(lock));
                node.display = Display::Flex;
            }
            _ => {
                **anchor = None;
                node.display = Display::None;
            }
        }
        paint_key_visual(
            &hints.goto.key,
            cap.clone(),
            |cap| cap.node_size(CUE_GLYPH_PX),
            Color::WHITE,
            children,
            &mut q_glyph,
            &mut q_key_text,
        );
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;
    use ribbon::{RibbonModeType, RibbonShow, RibbonTabLatch, WORLD_START_SECS};

    use super::*;

    #[test]
    fn the_dock_leaves_for_a_scene_and_a_title_card_and_comes_back() {
        let mut world = World::new();
        let dock = world.spawn((KeybindDockMarker, Visibility::Inherited)).id();
        let card = TitleCard {
            corner: ScreenCorner::TopLeft,
            scene: String::new(),
            location: "ADRIFT".into(),
            date: String::new(),
            note: String::new(),
            age: 0.0,
            seconds: 5.0,
        };
        for (playing, card, shown) in [
            (false, None, Visibility::Inherited),
            // A scene that offers no skip hides it too.
            (true, None, Visibility::Hidden),
            (false, Some(card), Visibility::Hidden),
            (false, None, Visibility::Inherited),
        ] {
            world.insert_resource(CinematicPrompt {
                playing,
                skip_action: None,
            });
            world.insert_resource(CinematicTitle { card });
            world.run_system_once(hide_covered_dock).unwrap();
            assert_eq!(world.get::<Visibility>(dock), Some(&shown));
        }
    }

    #[test]
    fn a_scene_does_not_use_up_the_ribbon_window() {
        let mut world = World::new();
        world.init_resource::<RibbonModeType>();
        world.init_resource::<HintEmphasis>();
        world.init_resource::<FlightVerbHints>();
        world.init_resource::<CinematicTitle>();
        world.insert_resource(RibbonTabLatch(true));
        world.insert_resource(RibbonShow::world_start());
        let mut time = Time::<()>::default();
        time.advance_by(std::time::Duration::from_secs(3));
        world.insert_resource(time);
        for (playing, left) in [(true, WORLD_START_SECS), (false, WORLD_START_SECS - 3.0)] {
            world.insert_resource(CinematicPrompt {
                playing,
                skip_action: None,
            });
            world.run_system_once(ribbon::tick_ribbon_show).unwrap();
            assert_eq!(world.resource::<RibbonShow>().left_secs, left);
        }
    }
}
