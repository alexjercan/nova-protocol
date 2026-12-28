//! The objective NOTIFICATION stack: demo 2's top-centre amber objective
//! chip, one per posted objective, read like a notification.
//!
//! Demo 2 (`web/design/hud_rework_poc.html`) puts the objective ITSELF on the
//! flight HUD - `<div class="chip obj">&#9670; SALVAGE WRECK ...</div>`, a
//! top-centre bordered amber chip that pops when posted and then breathes.
//! This module is that chip, with two changes the game needs and the mock did
//! not have:
//!
//! - it STACKS: several objectives can be active, so the artifact is a column
//!   of chips, newest on top, not a single element;
//! - it is READ like a notification, not a permanent readout: a chip shows on
//!   posting and leaves when it has been read - EITHER its dwell elapses OR the
//!   player opens the TAB interface. Once read it does not come back; re-wording an objective
//!   posts it again, unread.
//!
//! A scenario can opt ONE objective out of that read model with the
//! `ObjectiveChipHold` action: a chip named in [`ObjectiveChipHolds`] stays up,
//! unread, until its objective leaves, and leads with the interface key in
//! place of the diamond. The open world's first-step chip is the one held
//! chip: it names the key, and its scenario completes the objective on the
//! first interface open.
//!
//! A stranded player ship with no rescue call placed leads the stack with
//! one more held chip, `CALL SOS`, in the threat red ([`CallSosObjective`]).
//! It is not an objective: no scenario posts it, it never reads, and the
//! ordinary chips below it keep their own lifecycle. It names the interface
//! key, which then opens on the Hull pane and its Distress block. It never
//! places the call; the player does, in that block.
//!
//! That read model is the owner's call: idle cruise has NO objective cue at
//! all, on purpose. The
//! standing answers to "what am I doing" are the world-anchored objective
//! marker chips ([`super::objective_markers`], which own the "go HERE" job and
//! the live range) and the `objectives` command.
//!
//! This REPLACES the top-right status-bar hint: the count-plus-TAB block is
//! gone from the bcs status bar,
//! which is back to fps + version. The `TAB` affordance it owned moved here and
//! rides the stack, leaving with it. A held chip carries its own key, so a
//! stack of held chips draws no footer.
//!
//! The chip IS the posting: it spawns and pops on the
//! frame the objective posts, arriving like a chat message. It used to wait
//! ~3.2 s behind a diegetic cockpit reveal card that tucked into this stack;
//! the owner retired that card, so the stack is the sole presentation of a
//! posting and no handover gate stands between the two.

use bevy::{ecs::relationship::RelatedSpawner, platform::collections::HashSet, prelude::*};
use nova_gameplay::{objectives::GameObjectives, prelude::*};
use nova_input::prelude::{InputBindings, InputDeviceType};
use nova_ui::{
    hud::{chip_node, ChipText, ChipTone},
    prelude::bottom_edge_px,
    theme::ActiveUiTheme,
    widget::{metrics, ThemedRadius, UiText},
};

use super::{
    emphasis::{grown_px, prelude::*},
    HudTier, NovaHudAssets, NovaHudSystems,
};
use crate::prelude::*;

/// The `objective_stack_hud` spawner, `ObjectiveNotifications`, the stack chip,
/// `ObjectiveChipHolds`, `OBJECTIVE_DWELL_SECS` and `ObjectiveStackPlugin`.
pub mod prelude {
    pub use super::{
        objective_stack_hud, CallSosObjective, ObjectiveChipHolds, ObjectiveNotifications,
        ObjectiveStackChip, ObjectiveStackHudMarker, ObjectiveStackPlugin, ObjectiveStackSosChip,
        OBJECTIVE_DWELL_SECS,
    };
}

/// How long a posted objective stays on screen before it counts as read,
/// counted from the POSTING (the chip is on screen from that frame). Generous:
/// the chip is the only place the objective's text lives while it is up.
/// Tunable at the playtest gate.
pub const OBJECTIVE_DWELL_SECS: f32 = 12.0;

/// Fade-out once a chip is read, matching the dialogue box's tail so the two
/// notification surfaces leave at the same speed.
const OBJECTIVE_FADE_SECS: f32 = 0.4;

/// The posting POP and the settle-into breath - demo 2's `.obj.emph` (1.16 for
/// 1.2 s) and `@keyframes breathe` (2.4 s, down to 0.72 alpha). The chip lays
/// itself out at the pop's scale rather than taking a `UiTransform` scale, so
/// its text is rasterized at the size it shows: a transform stretched the
/// label soft.
const CHIP_POP_SCALE: f32 = 1.16;
const CHIP_POP_SECS: f32 = 1.2;
const CHIP_BREATH_PERIOD_SECS: f32 = 2.4;
const CHIP_BREATH_MIN_ALPHA: f32 = 0.72;

/// Where the stack sits when nothing is above it - demo 2's `.obj { top: 58px }`.
/// The floor, not the answer: the game's scenario readout strip
/// (`super::readout`) is a top-centre column that grows DOWNWARD, and the stack
/// clears whatever height that strip currently has.
pub(crate) const STACK_TOP_MIN_PX: f32 = 58.0;

/// Clear space (px) between the readout strip's live bottom edge and the first
/// objective chip. One two-line readout (a time trial's `RELIEF 01:09.7`)
/// reaches ~65 px, which with this gap puts the stack at the 96 px the
/// lifeline walk was tuned to; a scenario with three readouts now pushes the
/// stack down instead of stacking chips on the run clock.
const STACK_GAP_PX: f32 = 30.0;

/// The diamond that leads every objective chip - demo 2's `.di` glyph. Drawn
/// as a rotated bordered SQUARE, not the `\u{25c6}` character: the shipped
/// Iosevka font has no diamond glyph and renders it as tofu (seen on the
/// lifeline walk). This is the same trick `objective_markers`
/// already uses for the same mark.
const DIAMOND_PX: f32 = 11.0;
const DIAMOND_BORDER_PX: f32 = 2.0;
/// How far a diamond `side` px across draws past its layout box on each side
/// after its 45 degree turn: half the square's diagonal less half its side.
/// Its margin, so the chip gap and padding are measured from the drawn point,
/// not from the box.
fn diamond_overhang_px(side: f32) -> f32 {
    side * (std::f32::consts::SQRT_2 - 1.0) / 2.0
}

const CHIP_FONT_PX: f32 = 17.0;
/// The TAB keycap's HEIGHT on the stack's footer, sized like the dock's
/// keycaps: the width follows the cap's own aspect (`KeyCap`), which matters
/// here more than anywhere - Tab is one of the WIDE caps.
const TAB_GLYPH_PX: f32 = 18.0;
const TAB_FONT_PX: f32 = 11.0;

/// The keycap's HEIGHT inside a held chip, where it stands in for the
/// diamond beside the chip's text.
const HELD_KEY_PX: f32 = 20.0;

/// The footer word under a stack of ordinary notifications.
const TAB_LABEL: &str = "OBJECTIVES";

/// The words of the [`CallSosObjective`] chip.
const CALL_SOS_LABEL: &str = "CALL SOS";

/// Marker for the top-centre stack root; spawned by [`objective_stack_hud`].
#[derive(Component, Debug, Clone, Reflect)]
pub struct ObjectiveStackHudMarker;

/// The column under the root that holds the chips and is as wide as they are.
/// It outlives them, so it carries the [`HudKeepOutPanel`]: a chip of this
/// frame's rebuild has no size yet when the floating labels are placed.
#[derive(Component, Debug)]
struct ObjectiveStackColumn;

/// One rendered objective chip, carrying the id of the objective it shows.
/// Public so rigs and screenshot examples can assert on the stack's contents.
#[derive(Component, Debug, Clone, Deref, DerefMut, Reflect)]
pub struct ObjectiveStackChip(pub String);

/// The `CALL SOS` chip at the top of the stack, shown while
/// [`CallSosObjective`] does. Public so driven runs can find it.
#[derive(Component, Debug, Clone, Reflect)]
pub struct ObjectiveStackSosChip;

/// The stack's `TAB` footer - one per stack, shown while any chip is.
#[derive(Component, Debug, Clone, Reflect)]
struct ObjectiveStackTabMarker;

/// The interface key leading a held chip, in place of the diamond.
#[derive(Component, Debug, Clone, Reflect)]
struct ObjectiveStackKeyMarker;

/// The diamond mark leading a chip. Tagged so the breath and the read-fade can
/// drive its BORDER colour alongside the chip's text.
#[derive(Component, Debug, Clone, Reflect)]
struct ObjectiveStackDiamondMarker;

/// One posted objective's notification state.
///
/// ONE clock: the chip is on screen from the posting frame, so `age_secs`
/// seeds the pop AND runs the read dwell. (It used to take two - the chip
/// waited behind a diegetic reveal card and its pop/dwell ran from the card's
/// tuck - until that card was retired.)
#[derive(Clone, Debug, PartialEq)]
struct ObjectiveNotification {
    /// The objective's id, the identity this is tracked by.
    id: String,
    /// The text shown on the chip - re-posting on a change compares this.
    message: String,
    /// Seconds since it was posted (or re-posted).
    age_secs: f32,
    /// Seconds since it was read; `None` while it is still unread.
    read_secs: Option<f32>,
}

impl ObjectiveNotification {
    /// Alpha to render at: full while unread, fading out once read.
    fn alpha(&self) -> f32 {
        match self.read_secs {
            None => 1.0,
            Some(read) => (1.0 - read / OBJECTIVE_FADE_SECS).clamp(0.0, 1.0),
        }
    }

    /// Whether the fade has finished and the chip should leave the stack.
    fn gone(&self) -> bool {
        self.read_secs
            .is_some_and(|read| read >= OBJECTIVE_FADE_SECS)
    }

    /// Mark read (no-op if it already is, so the interface sweep cannot restart
    /// a fade that is already running).
    fn mark_read(&mut self) {
        if self.read_secs.is_none() {
            self.read_secs = Some(0.0);
        }
    }
}

/// The posted-objective notifications currently on screen, newest LAST (the
/// stack renders newest on top). Read state lives here rather than on the chip
/// entities because the chips are rebuilt from this list every frame.
#[derive(Resource, Clone, Debug, Default)]
pub struct ObjectiveNotifications {
    shown: Vec<ObjectiveNotification>,
    /// Objective ids already posted at least once, so a chip that has been
    /// read is not re-posted every time `GameObjectives` is touched. Cleared
    /// with the feed on scenario teardown.
    seen: Vec<(String, String)>,
}

impl ObjectiveNotifications {
    /// How many chips are on screen (including ones mid-fade).
    pub fn shown(&self) -> usize {
        self.shown.len()
    }

    /// Whether `id` currently has a chip up.
    pub fn contains(&self, id: &str) -> bool {
        self.shown.iter().any(|shown| shown.id == id)
    }

    /// Whether `id`'s chip is still unread (a test seam; a read chip is
    /// fading and about to leave).
    pub fn is_unread(&self, id: &str) -> bool {
        self.shown
            .iter()
            .any(|shown| shown.id == id && shown.read_secs.is_none())
    }

    /// Every chip on screen as a save keeps it, oldest first: its objective
    /// id, its text, the seconds since it posted and the seconds since it
    /// was read.
    pub fn saved_shown(&self) -> Vec<(String, String, f32, Option<f32>)> {
        self.shown
            .iter()
            .map(|shown| {
                (
                    shown.id.clone(),
                    shown.message.clone(),
                    shown.age_secs,
                    shown.read_secs,
                )
            })
            .collect()
    }

    /// Every objective posted at least once, by id and text, as a save
    /// keeps it.
    pub fn saved_seen(&self) -> Vec<(String, String)> {
        self.seen.clone()
    }

    /// Put a saved stack back ([`Self::saved_shown`], [`Self::saved_seen`]):
    /// a Load's chips keep their pop, their dwell and their fade.
    pub fn restore(
        &mut self,
        shown: Vec<(String, String, f32, Option<f32>)>,
        seen: Vec<(String, String)>,
    ) {
        self.shown = shown
            .into_iter()
            .map(|(id, message, age_secs, read_secs)| ObjectiveNotification {
                id,
                message,
                age_secs,
                read_secs,
            })
            .collect();
        self.seen = seen;
    }
}

/// The objective ids whose chips stay up, unread, until the objective leaves.
/// A held chip leads with the interface key.
///
/// Set by the `ObjectiveChipHold` scenario action, cleared wholesale on
/// scenario teardown, and kept by a world save. The dwell and the interface sweep still run on a held chip;
/// `keep_held_objective_chips` undoes them each frame, so a chip read before
/// its hold arrived comes back too.
#[derive(Resource, Debug, Clone, Default, Reflect)]
#[reflect(Resource)]
pub struct ObjectiveChipHolds {
    ids: HashSet<String>,
}

impl ObjectiveChipHolds {
    /// Hold the chip of the objective `id`.
    pub fn hold(&mut self, id: &str) {
        self.ids.insert(id.to_string());
    }

    /// Whether the chip of the objective `id` is held.
    pub fn contains(&self, id: &str) -> bool {
        self.ids.contains(id)
    }

    /// Drop every hold (scenario teardown).
    pub fn clear_all(&mut self) {
        self.ids.clear();
    }

    /// The held objective ids, in no order.
    pub fn ids(&self) -> impl Iterator<Item = &String> {
        self.ids.iter()
    }
}

/// Whether the player ship is stranded with no rescue call placed: the
/// stack then leads with the held `CALL SOS` chip
/// ([`ObjectiveStackSosChip`]), and the interface opens on the Hull pane.
///
/// The Hull pane's Distress owner in `nova_interface` writes it each frame
/// by the rule its SOS offer shows by; nothing else does. A run without that
/// owner leaves it hidden.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq)]
pub struct CallSosObjective {
    shown: bool,
    /// Seconds since the chip showed, which seeds its posting pop.
    age_secs: f32,
}

impl CallSosObjective {
    /// Show or hide the chip. A chip that comes back pops again.
    pub fn show(&mut self, shown: bool) {
        if shown && !self.shown {
            self.age_secs = 0.0;
        }
        self.shown = shown;
    }

    /// Whether the chip shows.
    pub fn shown(&self) -> bool {
        self.shown
    }
}

/// UI bundle for the stack: a top-centre column the chips are reconciled into.
/// Empty until an objective posts.
pub fn objective_stack_hud() -> impl Bundle {
    (
        Name::new("ObjectiveStackHUD"),
        ObjectiveStackHudMarker,
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(STACK_TOP_MIN_PX),
            left: Val::Px(0.0),
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            ..default()
        },
        Pickable::IGNORE,
        children![(
            Name::new("ObjectiveStackColumn"),
            ObjectiveStackColumn,
            HudKeepOutPanel,
            Node {
                max_width: Val::Percent(80.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: Val::Px(metrics::GAP_S),
                ..default()
            },
            Pickable::IGNORE,
        )],
    )
}

/// Drop the stack below the scenario readout strip's LIVE bottom edge.
///
/// Two absolute top-centre nodes cannot both guess how tall the other is: the
/// strip grows a row per authored readout, and a stack pinned at the height
/// one readout happens to need stacks chips on the run clock the moment a mod
/// shows two. Measuring costs one frame of lag, which a strip that gains a row
/// mid-run can afford and a collision cannot.
fn clear_the_readout_strip(
    q_strip: Query<(&Node, &ComputedNode), With<HudReadoutStripMarker>>,
    mut q_stack: Query<
        &mut Node,
        (
            With<ObjectiveStackHudMarker>,
            Without<HudReadoutStripMarker>,
        ),
    >,
) {
    let bottom = q_strip
        .iter()
        .map(|(node, computed)| bottom_edge_px(node, computed))
        .fold(0.0f32, f32::max);
    let want = Val::Px((bottom + STACK_GAP_PX).max(STACK_TOP_MIN_PX));
    for mut stack in &mut q_stack {
        if stack.top != want {
            stack.top = want;
        }
    }
}

/// Drives the objective notification stack: posting detection, the read
/// lifecycle and the rendered chips. Inits [`ObjectiveNotifications`],
/// [`ObjectiveChipHolds`] and [`CallSosObjective`]; runs
/// `post_objective_notifications`, `age_objective_notifications`,
/// `read_on_nova_os`, `keep_held_objective_chips`, `sync_objective_chips`,
/// `breathe_objective_chips` and `clear_the_readout_strip` in Update within
/// [`NovaHudSystems`].
pub struct ObjectiveStackPlugin;

impl Plugin for ObjectiveStackPlugin {
    fn build(&self, app: &mut App) {
        // Its pulse reads the presentation clock `NovaHudPlugin` advances.
        app.init_resource::<PresentationClock>();
        trace!("ObjectiveStackPlugin: build");

        app.init_resource::<ObjectiveNotifications>();
        app.init_resource::<ObjectiveChipHolds>();
        app.init_resource::<CallSosObjective>();
        app.register_type::<ObjectiveChipHolds>();
        app.register_type::<ObjectiveStackHudMarker>();
        app.register_type::<ObjectiveStackChip>();

        app.add_systems(
            Update,
            (
                // Order matters: post FIRST, then age and the read sweeps, and
                // only then render - so a posting's chip is on screen the same
                // frame the objective arrives, not one frame late.
                post_objective_notifications.run_if(resource_changed::<GameObjectives>),
                age_objective_notifications,
                read_on_nova_os,
                keep_held_objective_chips,
                sync_objective_chips,
                breathe_objective_chips,
                clear_the_readout_strip,
            )
                .chain()
                .in_set(NovaHudSystems),
        );
    }
}

/// Post a chip for every objective that is new or has been RE-WORDED, and drop
/// chips whose objective is gone.
///
/// A removed objective is completed or cleared: its chip leaves rather than
/// re-posting, because a chip for an objective that no longer exists would be
/// stale text. A completed objective's struck-through line in the notice
/// column under the stack, with `objective_feedback`'s chime, is the
/// completion cue.
/// Emptying the feed entirely is scenario teardown, which resets the whole
/// stack (`state-diff-aliases-reset`, like the comms panel).
fn post_objective_notifications(
    objectives: Res<GameObjectives>,
    mut notifications: ResMut<ObjectiveNotifications>,
) {
    if objectives.objectives.is_empty() {
        // Teardown: drop the queue AND the seen list, so the next scenario's
        // objectives post fresh instead of being mistaken for read ones.
        if !notifications.shown.is_empty() || !notifications.seen.is_empty() {
            *notifications = ObjectiveNotifications::default();
        }
        return;
    }

    let live: Vec<(String, String)> = objectives
        .objectives
        .iter()
        .map(|objective| (objective.id.clone(), objective.message.clone()))
        .collect();

    for (id, message) in &live {
        let already = notifications
            .seen
            .iter()
            .any(|(seen_id, seen_message)| seen_id == id && seen_message == message);
        if already {
            continue;
        }
        // New id, or the same id with new words: post it (re-posting resets an
        // existing chip to unread rather than stacking a second copy).
        notifications.seen.retain(|(seen_id, _)| seen_id != id);
        notifications.seen.push((id.clone(), message.clone()));
        notifications.shown.retain(|shown| &shown.id != id);
        notifications.shown.push(ObjectiveNotification {
            id: id.clone(),
            message: message.clone(),
            age_secs: 0.0,
            read_secs: None,
        });
    }

    // An objective that left the list is done: its chip goes with it.
    notifications
        .shown
        .retain(|shown| live.iter().any(|(id, _)| id == &shown.id));
    notifications
        .seen
        .retain(|(id, _)| live.iter().any(|(live_id, _)| live_id == id));
}

/// Age every notification and the shown `CALL SOS` chip, mark the
/// notifications past their dwell read, and drop the ones whose fade has
/// finished. A chip that lands behind the TAB interface, which hides the
/// stack, starts its dwell once the interface closes.
fn age_objective_notifications(
    time: Res<Time>,
    pause: Res<State<nova_gameplay::PauseStates>>,
    mut notifications: ResMut<ObjectiveNotifications>,
    mut sos: ResMut<CallSosObjective>,
) {
    let delta = time.delta_secs();
    let hidden = *pause.get() == nova_gameplay::PauseStates::Interface;
    if sos.shown && !hidden {
        sos.age_secs += delta;
    }
    if notifications.shown.is_empty() {
        return;
    }
    for shown in &mut notifications.shown {
        if hidden && shown.read_secs.is_none() {
            continue;
        }
        shown.age_secs += delta;
        // The dwell runs from the POSTING: the chip is on screen from that
        // frame, so age IS how long the player has had it to read.
        match shown.read_secs {
            Some(ref mut read) => *read += delta,
            None if shown.age_secs >= OBJECTIVE_DWELL_SECS => shown.mark_read(),
            None => {}
        }
    }
    notifications.shown.retain(|shown| !shown.gone());
}

/// Opening the TAB interface reads EVERY notification at once: the chips
/// advertise the TAB key, so once the player has opened it they have served
/// their purpose.
fn read_on_nova_os(
    pause: Res<State<nova_gameplay::PauseStates>>,
    mut notifications: ResMut<ObjectiveNotifications>,
) {
    if !pause.is_changed() || *pause.get() != nova_gameplay::PauseStates::Interface {
        return;
    }
    for shown in &mut notifications.shown {
        shown.mark_read();
    }
}

/// Put every held chip whose objective is live back to unread, posting it again
/// if it already left.
///
/// Level-driven rather than a skip inside the read sweeps: the hold command
/// queues behind `OnResume`'s spawn work, so the interface can read a restored
/// chip before its hold arrives. Iterating the live objectives is what makes
/// the chip leave with its objective, and what keeps a stale hold from drawing
/// anything.
fn keep_held_objective_chips(
    holds: Res<ObjectiveChipHolds>,
    objectives: Res<GameObjectives>,
    mut notifications: ResMut<ObjectiveNotifications>,
) {
    for objective in &objectives.objectives {
        if !holds.contains(&objective.id) {
            continue;
        }
        match notifications
            .shown
            .iter_mut()
            .find(|shown| shown.id == objective.id)
        {
            Some(shown) => {
                if shown.read_secs.is_some() {
                    shown.read_secs = None;
                }
            }
            None => notifications.shown.push(ObjectiveNotification {
                id: objective.id.clone(),
                message: objective.message.clone(),
                age_secs: 0.0,
                read_secs: None,
            }),
        }
    }
}

/// Rebuild the rendered chips from [`ObjectiveNotifications`], newest on top.
///
/// Rebuild-per-frame: the list is small and the alternative is reconciling rows
/// by id. The emphasis on each
/// chip is therefore seeded from its AGE
/// ([`HudEmphasis::popped_at_age`]) - a fresh component would restart its ease
/// every frame and never leave rest.
fn sync_objective_chips(
    notifications: Res<ObjectiveNotifications>,
    holds: Res<ObjectiveChipHolds>,
    sos: Res<CallSosObjective>,
    theme: Res<ActiveUiTheme>,
    assets: Option<Res<NovaHudAssets>>,
    bindings: Option<Res<InputBindings>>,
    device: Option<Res<InputDeviceType>>,
    features: Option<Res<InterfaceFeatures>>,
    mut commands: Commands,
    q_column: Query<Entity, With<ObjectiveStackColumn>>,
) {
    let Ok(column) = q_column.single() else {
        return;
    };
    // The stack rebuilds every frame, so a rebind or a device flip repaints
    // the footer on the next one.
    let key = novaos_key_label(
        bindings.as_deref(),
        device.as_deref().copied().unwrap_or_default(),
    );
    let tab_cap = assets
        .as_deref()
        .and_then(|assets| assets.key_glyphs.get(&key));
    let shown = notifications
        .shown
        .iter()
        .map(|shown| (shown.clone(), holds.contains(&shown.id)))
        .collect();
    // The footer names TAB, which opens nothing in a run that shows no
    // interface feature.
    let footer = features.is_some_and(|features| !features.is_empty());
    commands
        .entity(column)
        .queue_silenced(rebuild_objective_stack_children(
            shown,
            sos.shown.then_some(sos.age_secs),
            theme.clone(),
            key,
            tab_cap,
            footer,
        ));
}

/// The stack rebuild, as ONE entity command.
///
/// It is one command, and a SILENCED one, on purpose. `remove_objective_stack`
/// can despawn this same stack in the same frame - a ship destroy or a scenario
/// unload fires `On<Remove<PlayerSpaceshipMarker>>`, and no ordering edge forces
/// a flush between that observer and this rebuild - so neither half may act on
/// an already-dead entity. Splitting it as `despawn_related()` plus
/// `with_children(..)` does NOT achieve that: `despawn_related` queues through
/// the default handler, which scripted runs escalate to a panic (see
/// examples/systems/system_menu_boot.rs), killing the proof process.
///
/// Pinned by `the_rebuild_survives_a_stack_despawned_in_the_same_frame`. This is
/// the slider track's remedy (`nova_ui::widget::slider`), for the same race.
fn rebuild_objective_stack_children(
    shown: Vec<(ObjectiveNotification, bool)>,
    sos_age_secs: Option<f32>,
    theme: ActiveUiTheme,
    key: String,
    tab_cap: Option<KeyCap>,
    footer: bool,
) -> impl EntityCommand {
    move |mut entity: EntityWorldMut| {
        entity.despawn_related::<Children>();
        if shown.is_empty() && sos_age_secs.is_none() {
            return;
        }
        entity.insert(Children::spawn(SpawnWith(
            move |stack: &mut RelatedSpawner<ChildOf>| {
                // The SOS chip leads: a stranded ship's way out comes before
                // any errand.
                if let Some(age) = sos_age_secs {
                    let pop =
                        HudEmphasis::popped_at_age(CHIP_POP_SCALE, CHIP_POP_SECS, age).laid_out();
                    let scale = pop.scale();
                    let ink = ChipTone::Threat.text(&theme);
                    stack.spawn(sos_chip(pop, &theme)).with_children(|chip| {
                        match tab_cap.as_ref() {
                            Some(cap) => chip.spawn(held_key_cap(cap, scale)),
                            None => chip.spawn(held_key_text(&key, ink, scale)),
                        };
                        chip.spawn(chip_label(CALL_SOS_LABEL, ink, scale));
                    });
                }
                // Newest on top: the freshest posting is the one to read first.
                for (shown, held) in shown.iter().rev() {
                    let alpha = shown.alpha();
                    // The posting pop, seeded from the chip's age so a
                    // rebuilt node keeps playing the same one-shot. The chip
                    // and its parts are laid out at its scale.
                    let pop =
                        HudEmphasis::popped_at_age(CHIP_POP_SCALE, CHIP_POP_SECS, shown.age_secs)
                            .laid_out();
                    let scale = pop.scale();
                    stack
                        .spawn(objective_chip(shown, pop, &theme))
                        .with_children(|chip| {
                            match (held, tab_cap.as_ref()) {
                                (true, Some(cap)) => {
                                    chip.spawn(held_key_cap(cap, scale));
                                }
                                (true, None) => {
                                    chip.spawn(held_key_text(
                                        &key,
                                        chip_alpha(alpha, &theme),
                                        scale,
                                    ));
                                }
                                (false, _) => {
                                    chip.spawn(chip_diamond(alpha, scale, &theme));
                                }
                            }
                            chip.spawn(chip_label(
                                &shown.message,
                                chip_alpha(alpha, &theme),
                                scale,
                            ));
                        });
                }
                // One TAB affordance for the ordinary chips, riding them: it
                // leaves when the last one does. A held chip names the key
                // itself.
                if footer && shown.iter().any(|(_, held)| !held) {
                    stack.spawn(tab_footer(&key, tab_cap, TAB_LABEL));
                }
            },
        )));
    }
}

/// The keycap the affordance draws: whatever `interface_toggle` holds NOW on
/// the device the player pressed last. With nothing bound it reads `Unbound`,
/// which has no keycap art and so draws as text.
fn novaos_key_label(bindings: Option<&InputBindings>, device: InputDeviceType) -> String {
    bindings
        .and_then(|table| table.get("interface_toggle"))
        .and_then(|action| action.hint_source(device))
        .map(|source| source.glyph_label())
        .unwrap_or_else(|| "Unbound".to_string())
}

/// One objective chip's amber demo-2 shell, laid out at its `pop` scale
/// ([`HudEmphasisDrawType::Layout`]). Its children are the lead mark
/// ([`chip_diamond`], or [`held_key_cap`] on a held chip) and [`chip_label`].
///
/// No `// <range>` suffix (demo 2 mocks one): an [`Objective`] carries no link
/// to the world entity it is about - `ObjectiveMarkerTarget` has a free-form
/// label and no objective id - so there is nothing to measure a distance to.
/// Range stays the world-anchored marker chip's job, which HAS the target.
fn objective_chip(
    shown: &ObjectiveNotification,
    pop: HudEmphasis,
    theme: &ActiveUiTheme,
) -> impl Bundle {
    let alpha = shown.alpha();
    let node = stack_chip_node(pop.scale());
    (
        Name::new("ObjectiveStackChip"),
        ObjectiveStackChip(shown.id.clone()),
        pop,
        node,
        // The chip paints itself (below), so the themed corner is named here.
        ThemedRadius::control(),
        // NOT `chip_paint(ChipTone::Amber)`: that bundle already carries a
        // BackgroundColor + BorderColor, and a second pair in the same bundle
        // is a duplicate-component panic at spawn. The fade needs alpha-scaled
        // colours, so the chip paints itself from the same tone.
        BackgroundColor(
            ChipTone::Amber
                .fill()
                .with_alpha(ChipTone::Amber.fill().alpha() * alpha),
        ),
        BorderColor::all({
            let edge = ChipTone::Amber.border(theme);
            edge.with_alpha(edge.alpha() * alpha)
        }),
        Pickable::IGNORE,
    )
}

/// A stack chip's node, laid out at its pop `scale`. The border keeps its
/// width.
fn stack_chip_node(scale: f32) -> Node {
    let mut node = chip_node();
    node.max_width = Val::Percent(100.0);
    node.padding = UiRect::axes(
        Val::Px(grown_px(metrics::PAD_X, scale)),
        Val::Px(grown_px(metrics::GAP_S, scale)),
    );
    node.column_gap = Val::Px(grown_px(metrics::GAP_S, scale));
    node
}

/// The `CALL SOS` chip's shell: [`objective_chip`]'s, in the threat tone, at
/// full opacity since it never reads. Its children are the interface key and
/// [`chip_label`].
fn sos_chip(pop: HudEmphasis, theme: &ActiveUiTheme) -> impl Bundle {
    let node = stack_chip_node(pop.scale());
    (
        Name::new("ObjectiveStackSosChip"),
        ObjectiveStackSosChip,
        pop,
        node,
        ThemedRadius::control(),
        BackgroundColor(ChipTone::Threat.fill()),
        BorderColor::all(ChipTone::Threat.border(theme)),
        Pickable::IGNORE,
    )
}

/// The diamond that leads an ordinary chip, at the chip's pop `scale`. Its
/// border keeps its width.
fn chip_diamond(alpha: f32, scale: f32, theme: &ActiveUiTheme) -> impl Bundle {
    let side = grown_px(DIAMOND_PX, scale);
    (
        Name::new("ObjectiveStackDiamond"),
        ObjectiveStackDiamondMarker,
        Node {
            width: Val::Px(side),
            height: Val::Px(side),
            border: UiRect::all(Val::Px(DIAMOND_BORDER_PX)),
            margin: UiRect::horizontal(Val::Px(diamond_overhang_px(side))),
            ..default()
        },
        UiTransform {
            rotation: Rot2::degrees(45.0),
            ..default()
        },
        BorderColor::all(chip_alpha(alpha, theme)),
        Pickable::IGNORE,
    )
}

/// The interface key that leads a held chip: the dock's keycap picture, at
/// the chip's pop `scale`.
fn held_key_cap(cap: &KeyCap, scale: f32) -> impl Bundle {
    (
        Name::new("ObjectiveStackKey"),
        ObjectiveStackKeyMarker,
        cap.node(grown_px(HELD_KEY_PX, scale)),
        Pickable::IGNORE,
    )
}

/// The interface key's NAME in the chip's text `color`, for a key the pack
/// draws no cap for (the rule `key_glyphs` states for every consumer). Text,
/// so the breath drives it with the label. At the chip's pop `scale`.
fn held_key_text(key: &str, color: Color, scale: f32) -> impl Bundle {
    (
        Name::new("ObjectiveStackKey"),
        ObjectiveStackKeyMarker,
        Text::new(key.to_string()),
        TextFont::from_font_size(grown_px(CHIP_FONT_PX, scale)),
        UiText,
        TextColor(color),
        Pickable::IGNORE,
    )
}

/// The chip's text: `message` in capitals and `color`, at the chip's pop
/// `scale`.
fn chip_label(message: &str, color: Color, scale: f32) -> impl Bundle {
    (
        Name::new("ObjectiveStackLabel"),
        Text::new(message.to_uppercase()),
        TextFont::from_font_size(grown_px(CHIP_FONT_PX, scale)),
        UiText,
        TextLayout {
            linebreak: LineBreak::WordBoundary,
            ..default()
        },
        TextColor(color),
        // A shrinkable label beside the keycap measured two lines tall at one
        // line wide (85x41 px in `system_interface_chip`), so the text sat on
        // the chip's top edge. A message past the chip's width cap now runs
        // over the chip instead of wrapping.
        Node {
            flex_shrink: 0.0,
            ..default()
        },
        Pickable::IGNORE,
    )
}

/// The chip's text/mark colour at `factor` of full opacity.
///
/// ONE convention for both the read-fade and the breath - a
/// FRACTION of whatever the tone renders at rest, never an absolute alpha. The
/// two paths agreed only because the amber tone happens to be fully opaque
/// today - give it a sub-1.0 alpha and an absolute fade would render a read
/// chip BRIGHTER than an unread one.
fn chip_alpha(factor: f32, theme: &ActiveUiTheme) -> Color {
    let text = ChipTone::Amber.text(theme);
    text.with_alpha(text.alpha() * factor)
}

/// The stack's TAB footer: the keycap plus the muted `label`.
///
/// A key the pack does not draw falls back to its NAME, the invariant
/// `key_glyphs` states for every consumer. The capture accepts `Comma`,
/// `Period`, `Backslash` and every numpad key, none of which the pack has, and
/// hiding the node instead left the affordance with no key at all - permanently
/// and with nothing on screen to say why.
fn tab_footer(key: &str, cap: Option<KeyCap>, label: &'static str) -> impl Bundle {
    (
        Name::new("ObjectiveStackTab"),
        ObjectiveStackTabMarker,
        Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: Val::Px(metrics::GAP_S),
            ..default()
        },
        Pickable::IGNORE,
        children![
            (
                Name::new("ObjectiveStackTabKey"),
                match &cap {
                    // One shared sizing path with the dock and the cues: the
                    // cap decides its own box from TAB_GLYPH_PX.
                    Some(cap) => cap.node(TAB_GLYPH_PX),
                    None => (
                        ImageNode::default(),
                        Node {
                            display: Display::None,
                            ..default()
                        },
                    ),
                },
                Pickable::IGNORE,
            ),
            (
                // The dock's two-child shape: image and word side by side,
                // exactly one of them displayed.
                Name::new("ObjectiveStackTabKeyText"),
                Text::new(if cap.is_some() {
                    String::new()
                } else {
                    key.to_string()
                }),
                TextFont::from_font_size(TAB_FONT_PX),
                UiText,
                ChipText::unit(ChipTone::Amber),
                TextColor(Color::NONE),
                Node {
                    display: if cap.is_some() {
                        Display::None
                    } else {
                        Display::Flex
                    },
                    ..default()
                },
                Pickable::IGNORE,
            ),
            (
                Name::new("ObjectiveStackTabLabel"),
                Text::new(label),
                TextFont::from_font_size(TAB_FONT_PX),
                UiText,
                // The AMBER dim tone, not the phosphor the retired hint used:
                // the footer belongs to the objective notification above it, and
                // a green word under an amber chip reads as a second element.
                ChipText::unit(ChipTone::Amber),
                TextColor(Color::NONE),
                Pickable::IGNORE,
            ),
        ],
    )
}

/// The slow breath an UNREAD chip settles into once its pop is done - demo 2's
/// `.obj:not(.emph)` animation. A chip mid-pop or mid-fade is left alone: the
/// pop is the emphasis while it plays, and the fade owns the alpha after.
fn breathe_objective_chips(
    clock: Res<PresentationClock>,
    theme: Res<ActiveUiTheme>,
    notifications: Res<ObjectiveNotifications>,
    q_chips: Query<(&ObjectiveStackChip, &HudEmphasis, &Children)>,
    mut q_text: Query<&mut TextColor>,
    mut q_diamond: Query<&mut BorderColor, With<ObjectiveStackDiamondMarker>>,
) {
    if notifications.shown.is_empty() {
        return;
    }
    let phase = clock.secs() * std::f32::consts::TAU / CHIP_BREATH_PERIOD_SECS;
    let wave = CHIP_BREATH_MIN_ALPHA + (1.0 - CHIP_BREATH_MIN_ALPHA) * (0.5 + 0.5 * phase.sin());

    for (chip, emphasis, children) in &q_chips {
        let Some(shown) = notifications.shown.iter().find(|shown| shown.id == **chip) else {
            continue;
        };
        // Read chips are fading (sync_objective_chips owns their alpha) and a
        // popping chip is already the emphasis; only a settled unread chip
        // breathes.
        let alpha = if shown.read_secs.is_some() || emphasis.popping() {
            continue;
        } else {
            chip_alpha(wave, &theme)
        };
        for &child in children {
            if let Ok(mut color) = q_text.get_mut(child) {
                color.0 = alpha;
            }
            if let Ok(mut border) = q_diamond.get_mut(child) {
                *border = BorderColor::all(alpha);
            }
        }
    }
}

/// Spawn the stack with the player ship, like the other HUD widgets.
pub(super) fn setup_objective_stack(
    add: On<Add<PlayerSpaceshipMarker>>,
    mut commands: Commands,
    switch: Option<Res<PlayerControlSwitch>>,
    q_spaceship: Query<Entity, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>,
) {
    if switch.is_some_and(|switch| switch.active()) || q_spaceship.get(add.entity).is_err() {
        return;
    }
    commands.spawn((HudTier::Chrome, objective_stack_hud()));
}

/// Despawn the stack with the player ship, and reset the notifications so a
/// respawned HUD does not inherit the last ship's unread chips. A Switch
/// keeps both: the player is the same.
pub(super) fn remove_objective_stack(
    _remove: On<Remove<PlayerSpaceshipMarker>>,
    mut commands: Commands,
    switch: Option<Res<PlayerControlSwitch>>,
    mut notifications: ResMut<ObjectiveNotifications>,
    q_stack: Query<Entity, With<ObjectiveStackHudMarker>>,
) {
    if switch.is_some_and(|switch| switch.active()) {
        return;
    }
    for stack in &q_stack {
        commands.entity(stack).despawn();
    }
    *notifications = ObjectiveNotifications::default();
}
