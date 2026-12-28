//! The HUD readout strip: a generic surface for showing a SCENARIO VARIABLE on
//! the HUD - the modding-surface piece a time-trial mod needs and any mod can
//! reuse. It is the display half of the
//! scenario-variable vocabulary: `scenario_elapsed` (and any authored variable)
//! already exists on the event world; nothing put one on screen until now.
//!
//! Data path mirrors the comms panel exactly. A scenario's `HudReadout` action
//! upserts a named readout on the event world (nova_scenario), whose sync copies
//! the active readouts - each with its CURRENT variable value read that frame -
//! into [`HudReadouts`] here (nova_gameplay). The strip reconciles one row per
//! active readout and formats the value ([`HudReadoutFormat`]): `Time` renders
//! `mm:ss.s`, `Number` one decimal, `Integer` none.
//!
//! The strip is an [`HudTier::Instrument`] widget (a flight readout, shown with
//! the velocity/speed chips whenever the HUD is on), positioned
//! top-center. It freezes automatically on pause and behind the outcome overlay:
//! `scenario_elapsed` freezes there (the clock stops ticking), so the last
//! synced value simply holds - a time-trial's FINAL time stays on screen,
//! frozen, through the Victory banner with no extra machinery.
//!
//! Scenario teardown clears the event world; the sync writes an empty
//! [`HudReadouts`]; the strip despawns every row instantly - the same reset
//! class as the comms panel and objectives, so a readout cannot leak into the
//! next scenario or the menu.

use bevy::prelude::*;
use nova_ui::{
    hud::{chip_node, chip_paint, ChipText, ChipTone},
    widget::{metrics, UiText},
};

use super::HudTier;
use crate::prelude::HudKeepOutPanel;

/// Glob-import surface: `use nova_hud::readout::prelude::*`
/// re-exports the public API of this module.
pub mod prelude {
    pub use super::{HudReadoutEntry, HudReadoutFormat, HudReadoutStripMarker, HudReadouts};
}

/// How a [`HudReadoutEntry`] value renders as text. The scenario-side
/// `HudReadoutFormatConfig` maps onto this, the same nova_scenario -> nova_hud
/// split as `NarrativeCueActionConfig` -> `StoryLine` (the HUD cannot depend on
/// nova_scenario).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HudReadoutFormat {
    /// One decimal place, e.g. `12.3`.
    Number,
    /// No decimals (rounded), e.g. `12`.
    Integer,
    /// Minutes and seconds, `mm:ss.s`, e.g. `01:23.4` - the time-trial clock.
    Time,
}

impl HudReadoutFormat {
    /// Render `value` in this format.
    pub fn render(self, value: f64) -> String {
        let mut out = String::new();
        self.render_into(&mut out, value);
        out
    }

    /// [`Self::render`] appending into an existing buffer, so the per-frame
    /// reconcile can format into one reused `String` instead of allocating a
    /// fresh one per readout per frame.
    fn render_into(self, out: &mut String, value: f64) {
        use core::fmt::Write;

        // Formatting into a String cannot fail.
        let _ = match self {
            HudReadoutFormat::Number => write!(out, "{value:.1}"),
            HudReadoutFormat::Integer => write!(out, "{:.0}", value.round()),
            HudReadoutFormat::Time => {
                // mm:ss.s. Clamp negatives to zero so a stray negative never
                // prints a minus that reads as garbage on a clock.
                let value = value.max(0.0);
                let minutes = (value / 60.0).floor() as u64;
                let seconds = value - (minutes as f64) * 60.0;
                write!(out, "{minutes:02}:{seconds:04.1}")
            }
        };
    }
}

/// One active HUD readout: a named slot showing a variable's current value in a
/// chosen format, with an optional label. Delivered to the HUD by
/// nova_scenario's event-world sync (rebuilt every frame so the value tracks the
/// live variable); the strip renders one row per entry.
#[derive(Clone, Debug, PartialEq)]
pub struct HudReadoutEntry {
    /// The readout's stable id, so a scenario can update or clear one slot
    /// without disturbing the others; also the row's reconciliation key.
    pub slot: String,
    /// Optional caption shown before the value, e.g. `TIME`.
    pub label: Option<String>,
    /// How [`value`](Self::value) renders.
    pub format: HudReadoutFormat,
    /// The variable's value this frame (already read off the event world).
    pub value: f64,
}

/// The scenario's active HUD readouts, in authored order. Written by
/// nova_scenario's event-world sync (rebuilt each frame with fresh variable
/// values, emptied on teardown); the readout strip renders them. Lives in
/// nova_gameplay because the HUD cannot depend on nova_scenario (the dependency
/// points the other way) - the same split as `StoryFeed`/`GameObjectives`.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct HudReadouts(pub Vec<HudReadoutEntry>);

/// Readout font size (px), a touch larger than comms body text so the clock
/// reads at a glance.
const READOUT_FONT_SIZE_PX: f32 = 18.0;

/// The strip container (top-center). Public so the widgets that have to
/// stay clear of the strip can MEASURE it instead of guessing how tall a
/// scenario's readouts are.
#[derive(Component, Debug, Clone, Copy, Reflect)]
pub struct HudReadoutStripMarker;

/// One readout row, keyed by its [`HudReadoutEntry::slot`] for reconciliation.
#[derive(Component)]
struct HudReadoutRow {
    slot: String,
}

/// Drives the HUD readout strip: inits [`HudReadouts`], spawns the (empty)
/// top-center strip in Startup, and reconciles one row per active readout each
/// frame within [`super::NovaHudSystems`].
pub struct HudReadoutPlugin;

impl Plugin for HudReadoutPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HudReadouts>();
        app.add_systems(Startup, spawn_readout_strip);
        app.add_systems(Update, sync_readout_rows.in_set(super::NovaHudSystems));
    }
}

/// The strip: a top-center column, empty until a scenario shows a readout. It is
/// always spawned (like the comms panel) so the reconcile has a stable parent to
/// grow rows under; the container itself has no visible chrome, so an empty
/// strip draws nothing.
fn spawn_readout_strip(mut commands: Commands) {
    commands.spawn((
        Name::new("HudReadoutStrip"),
        HudReadoutStripMarker,
        HudKeepOutPanel,
        HudTier::Instrument,
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(metrics::GAP_XL),
            left: Val::Percent(50.0),
            // Center the column on the screen's horizontal midpoint.
            margin: UiRect {
                left: Val::Px(-80.0),
                ..default()
            },
            width: Val::Px(160.0),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: Val::Px(metrics::GAP_S),
            ..default()
        },
    ));
}

/// Reconcile the strip's rows against [`HudReadouts`]: add a row for a new
/// slot, drop a row whose slot is gone (teardown empties the whole set), and
/// update the text of a surviving row in place - no per-frame despawn/respawn
/// even though the value changes every frame (the row entity persists; only its
/// `Text` is rewritten).
fn sync_readout_rows(
    readouts: Res<HudReadouts>,
    mut commands: Commands,
    strip: Query<Entity, With<HudReadoutStripMarker>>,
    mut rows: Query<(Entity, &HudReadoutRow, &mut Text)>,
    // One buffer for the whole system, reused across frames: the text of a
    // readout is unchanged on most frames, and formatting it is how we find
    // out.
    mut scratch: Local<String>,
) {
    let Ok(strip) = strip.single() else {
        return;
    };

    // Drop rows whose slot is no longer active (covers teardown wholesale).
    for (entity, row, _) in &rows {
        if !readouts.0.iter().any(|r| r.slot == row.slot) {
            commands.entity(entity).despawn();
        }
    }

    for entry in &readouts.0 {
        write_readout(&mut scratch, entry);
        // Update in place if the row already exists.
        if let Some((_, _, mut existing)) =
            rows.iter_mut().find(|(_, row, _)| row.slot == entry.slot)
        {
            if existing.0 != *scratch {
                existing.0.clear();
                existing.0.push_str(&scratch);
            }
            continue;
        }
        // Otherwise grow a new row under the strip.
        let text = scratch.clone();
        commands.entity(strip).with_children(|parent| {
            parent.spawn((
                Name::new(format!("HudReadoutRow({})", entry.slot)),
                HudReadoutRow {
                    slot: entry.slot.clone(),
                },
                Text::new(text),
                TextFont::from_font_size(READOUT_FONT_SIZE_PX),
                UiText,
                // Each row is a member of the HUD chip family - a
                // scenario clock reads as an instrument readout, not as text
                // floating over the starfield.
                chip_node(),
                chip_paint(ChipTone::Readout),
                ChipText::value(ChipTone::Readout),
                TextColor(Color::NONE),
            ));
        });
    }
}

/// Render a readout row's text - `LABEL value` (label upper-cased, matching the
/// comms speaker styling) or just the value when no label is authored - into a
/// caller-owned buffer, which it CLEARS first.
///
/// The reconcile above runs this per readout per frame and throws the result
/// away whenever the text has not changed, so it must not allocate to find that
/// out.
fn write_readout(out: &mut String, entry: &HudReadoutEntry) {
    out.clear();
    if let Some(label) = &entry.label {
        out.extend(label.chars().flat_map(char::to_uppercase));
        out.push(' ');
    }
    entry.format.render_into(out, entry.value);
}
