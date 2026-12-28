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

#[cfg(test)]
mod tests {
    use core::time::Duration;

    use bevy::{ecs::system::RunSystemOnce, state::app::StatesPlugin, time::TimeUpdateStrategy};
    use nova_gameplay::objectives::Objective;

    use super::*;

    /// A readout strip of `height` logical px at the top inset the strip
    /// spawns with.
    fn spawn_strip(world: &mut World, height: f32) {
        world.spawn((
            HudReadoutStripMarker,
            Node {
                top: Val::Px(16.0),
                ..default()
            },
            ComputedNode {
                size: Vec2::new(160.0, height),
                ..ComputedNode::DEFAULT
            },
        ));
    }

    fn stack_top(world: &mut World) -> f32 {
        let node = world
            .query_filtered::<&Node, With<ObjectiveStackHudMarker>>()
            .single(world)
            .expect("one stack");
        match node.top {
            Val::Px(px) => px,
            other => panic!("the stack is placed in pixels, got {other:?}"),
        }
    }

    #[test]
    fn the_stack_clears_the_live_readout_strip() {
        let mut world = World::new();
        world.spawn(objective_stack_hud());

        // No strip at all: the stack sits at the demo's own top.
        world.run_system_once(clear_the_readout_strip).unwrap();
        assert_eq!(stack_top(&mut world), STACK_TOP_MIN_PX);

        // One two-line readout reaching ~65 px puts the stack back where the
        // lifeline walk tuned it.
        spawn_strip(&mut world, 49.0);
        world.run_system_once(clear_the_readout_strip).unwrap();
        assert_eq!(stack_top(&mut world), 95.0);
    }

    #[test]
    fn a_taller_strip_pushes_the_stack_further_down() {
        let mut world = World::new();
        world.spawn(objective_stack_hud());
        spawn_strip(&mut world, 49.0);
        world.run_system_once(clear_the_readout_strip).unwrap();
        let one_readout = stack_top(&mut world);

        let strip = world
            .query_filtered::<Entity, With<HudReadoutStripMarker>>()
            .single(&world)
            .expect("one strip");
        world.get_mut::<ComputedNode>(strip).unwrap().size.y = 147.0;
        world.run_system_once(clear_the_readout_strip).unwrap();

        assert!(
            stack_top(&mut world) > one_readout + 90.0,
            "three readouts push the chips clear of the clock"
        );
    }

    /// Virtual time each `app.update()` actually advances in this rig.
    /// MEASURED, not assumed (`manual-time-rig` lesson): the strategy below
    /// asks for 0.5 s but `Time<Virtual>`'s `max_delta` clamps every frame to
    /// 0.25 s, and the first frame advances 0.0. Driving the dwell off the
    /// requested 0.5 would run the loops at half the intended time.
    const FRAME_SECS: f32 = 0.25;

    /// Advance at least `secs` of virtual time.
    fn advance(app: &mut App, secs: f32) {
        for _ in 0..=(secs / FRAME_SECS).ceil() as usize {
            app.update();
        }
    }

    /// A headless app with the stack's own wiring: the notification lifecycle
    /// plus the rendered chips, on a manual clock so the dwell is
    /// deterministic.
    fn stack_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.add_plugins(StatesPlugin);
        // `NovaUiPlugin` owns the live theme in production; this harness adds
        // no plugins, and the paint systems below read it as a required
        // resource.
        app.init_resource::<ActiveUiTheme>();
        app.init_state::<nova_gameplay::PauseStates>();
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            0.5,
        )));
        app.init_resource::<GameObjectives>();
        app.init_resource::<ObjectiveNotifications>();
        app.init_resource::<ObjectiveChipHolds>();
        app.init_resource::<CallSosObjective>();
        nova_gameplay::test_support::show_every_interface_feature(&mut app);
        // `NovaHudPlugin` keeps the pulse clock in the game.
        app.init_resource::<PresentationClock>();
        app.add_systems(
            PreUpdate,
            nova_gameplay::prelude::advance_presentation_clock,
        );
        app.add_systems(
            Update,
            (
                post_objective_notifications.run_if(resource_changed::<GameObjectives>),
                age_objective_notifications,
                read_on_nova_os,
                keep_held_objective_chips,
                sync_objective_chips,
                breathe_objective_chips,
            )
                .chain(),
        );
        // The shared emphasis driver, in PostUpdate exactly where the real
        // NovaHudPlugin puts it - its absence from this rig is what let a DEAD
        // pop ship. NOTE: it must not go in the Update chain
        // above: the chips come from `sync_objective_chips`'s commands, which
        // are not applied until the schedule's next sync point, so an in-chain
        // driver would never see this frame's chips and every scale would read
        // the default 1.0.
        app.add_systems(PostUpdate, super::super::emphasis::drive_hud_emphasis);
        app.world_mut().spawn(objective_stack_hud());
        app.update();
        app
    }

    fn post(app: &mut App, id: &str, message: &str) {
        app.world_mut()
            .resource_mut::<GameObjectives>()
            .objectives
            .push(Objective::new(id, message));
    }

    /// The chip's transform scale and its label's font size.
    fn chip_draw(app: &mut App) -> Option<(f32, FontSize)> {
        let (scale, children) = app
            .world_mut()
            .query_filtered::<(&UiTransform, &Children), With<ObjectiveStackChip>>()
            .iter(app.world())
            .map(|(transform, children)| (transform.scale.x, children.to_vec()))
            .next()?;
        let font = children.into_iter().find_map(|child| {
            let child = app.world().entity(child);
            (child.get::<Name>()?.as_str() == "ObjectiveStackLabel")
                .then(|| child.get::<TextFont>())
                .flatten()
                .map(|font| font.font_size)
        })?;
        Some((scale, font))
    }

    fn chip_text_alpha(app: &mut App) -> Option<f32> {
        let mut q = app
            .world_mut()
            .query_filtered::<&Children, With<ObjectiveStackChip>>();
        let children: Vec<Entity> = q.iter(app.world()).next()?.to_vec();
        children
            .into_iter()
            .find_map(|child| Some(app.world().entity(child).get::<TextColor>()?.0.alpha()))
    }

    fn chip_labels(app: &mut App) -> Vec<String> {
        let mut q = app
            .world_mut()
            .query_filtered::<&Children, With<ObjectiveStackChip>>();
        let chips: Vec<Vec<Entity>> = q.iter(app.world()).map(|c| c.to_vec()).collect();
        chips
            .into_iter()
            .filter_map(|children| {
                children
                    .into_iter()
                    .find_map(|child| Some(app.world().entity(child).get::<Text>()?.0.clone()))
            })
            .collect()
    }

    fn chip_ids(app: &mut App) -> Vec<String> {
        app.world_mut()
            .query::<&ObjectiveStackChip>()
            .iter(app.world())
            .map(|chip| (**chip).clone())
            .collect()
    }

    fn node_names(app: &mut App) -> Vec<String> {
        app.world_mut()
            .query::<&Name>()
            .iter(app.world())
            .map(|name| name.as_str().to_string())
            .collect()
    }

    /// A held chip names the interface key itself, in place of the diamond,
    /// and outlasts its dwell. The footer stays for the ordinary chips only.
    #[test]
    fn a_held_chip_leads_with_the_key_and_drops_the_footer() {
        let mut app = stack_app();
        app.world_mut()
            .resource_mut::<ObjectiveChipHolds>()
            .hold("take_a_job");
        post(&mut app, "take_a_job", "Take a job");
        app.update();
        advance(&mut app, OBJECTIVE_DWELL_SECS + OBJECTIVE_FADE_SECS);

        let names = node_names(&mut app);
        assert_eq!(chip_ids(&mut app), vec!["take_a_job".to_string()]);
        assert!(names.iter().any(|name| name == "ObjectiveStackKey"));
        assert!(!names.iter().any(|name| name == "ObjectiveStackDiamond"));
        assert!(
            !names.iter().any(|name| name == "ObjectiveStackTab"),
            "a held chip carries its key, so no footer repeats it"
        );

        post(&mut app, "salvage", "Salvage the wreck");
        app.update();
        let names = node_names(&mut app);
        assert!(names.iter().any(|name| name == "ObjectiveStackDiamond"));
        assert!(names.iter().any(|name| name == "ObjectiveStackTab"));
    }

    /// The footer names TAB, so a run whose TAB opens nothing has none.
    #[test]
    fn a_run_that_shows_no_interface_feature_has_no_tab_footer() {
        let mut app = stack_app();
        app.insert_resource(InterfaceFeatures::from_list(&[]));
        post(&mut app, "salvage", "Salvage the wreck");
        app.update();
        let names = node_names(&mut app);
        assert!(names.iter().any(|name| name == "ObjectiveStackDiamond"));
        assert!(!names.iter().any(|name| name == "ObjectiveStackTab"));
    }

    /// A posting puts the objective's own TEXT on screen - not a count, which
    /// is what the retired hint showed - on the SAME frame, like a chat
    /// notification.
    #[test]
    fn a_posting_shows_the_objective_text_not_a_count() {
        let mut app = stack_app();
        assert!(chip_ids(&mut app).is_empty(), "nothing before a posting");

        post(&mut app, "salvage", "Salvage the wreck");
        app.update();

        assert_eq!(
            chip_labels(&mut app),
            vec!["SALVAGE THE WRECK".to_string()],
            "the chip carries the objective's message"
        );
    }

    /// Several objectives stack as several chips, newest on top.
    #[test]
    fn multiple_objectives_stack_newest_first() {
        let mut app = stack_app();
        post(&mut app, "first", "Scan the relay");
        app.update();
        post(&mut app, "second", "Salvage the wreck");
        app.update();

        assert_eq!(
            chip_ids(&mut app),
            vec!["second".to_string(), "first".to_string()],
            "both are up, newest on top"
        );
    }

    /// The dwell reads the chip on its own and it leaves after the fade -
    /// nothing else has to happen.
    #[test]
    fn a_chip_reads_itself_after_the_dwell_and_leaves() {
        let mut app = stack_app();
        post(&mut app, "salvage", "Salvage the wreck");
        app.update();
        assert!(
            app.world()
                .resource::<ObjectiveNotifications>()
                .is_unread("salvage"),
            "unread while it is being read"
        );

        advance(&mut app, OBJECTIVE_DWELL_SECS);
        assert!(
            !app.world()
                .resource::<ObjectiveNotifications>()
                .is_unread("salvage"),
            "the dwell elapsed, so it is read"
        );

        advance(&mut app, OBJECTIVE_FADE_SECS);
        assert!(
            chip_ids(&mut app).is_empty(),
            "and the faded chip has left the stack"
        );
    }

    /// Opening the TAB interface reads every chip at once - the other half
    /// of the read model.
    #[test]
    fn opening_the_interface_reads_every_chip() {
        let mut app = stack_app();
        post(&mut app, "first", "Scan the relay");
        post(&mut app, "second", "Salvage the wreck");
        app.update();
        assert_eq!(chip_ids(&mut app).len(), 2, "two chips up");

        app.world_mut()
            .resource_mut::<NextState<nova_gameplay::PauseStates>>()
            .set(nova_gameplay::PauseStates::Interface);
        app.update();
        let notifications = app.world().resource::<ObjectiveNotifications>();
        assert!(
            !notifications.is_unread("first") && !notifications.is_unread("second"),
            "opening the interface reads them all"
        );

        advance(&mut app, OBJECTIVE_FADE_SECS);
        assert!(
            chip_ids(&mut app).is_empty(),
            "and the stack is empty by the time it closes"
        );
    }

    /// A read chip does not come back on its own, but RE-WORDING its objective
    /// posts it again as unread.
    #[test]
    fn a_read_chip_returns_only_when_its_objective_changes() {
        let mut app = stack_app();
        post(&mut app, "salvage", "Salvage the wreck");
        app.update();
        advance(&mut app, OBJECTIVE_DWELL_SECS + OBJECTIVE_FADE_SECS);
        assert!(chip_ids(&mut app).is_empty(), "read and gone");

        // The objective is still active - touching the resource must NOT
        // re-post it.
        app.world_mut()
            .resource_mut::<GameObjectives>()
            .set_changed();
        app.update();
        assert!(
            chip_ids(&mut app).is_empty(),
            "a read notification stays read while its objective is unchanged"
        );

        // Re-wording it is news again.
        app.world_mut().resource_mut::<GameObjectives>().objectives[0].message =
            "Salvage the wreck - two crates left".to_string();
        app.update();
        assert!(
            app.world()
                .resource::<ObjectiveNotifications>()
                .is_unread("salvage"),
            "a re-worded objective posts again, unread"
        );
    }

    /// A completed objective (gone from the list) takes its chip with it
    /// rather than re-posting stale text; emptying the feed is teardown.
    #[test]
    fn a_completed_objective_takes_its_chip_with_it() {
        let mut app = stack_app();
        post(&mut app, "first", "Scan the relay");
        post(&mut app, "second", "Salvage the wreck");
        app.update();

        app.world_mut()
            .resource_mut::<GameObjectives>()
            .objectives
            .retain(|objective| objective.id != "first");
        app.update();
        assert_eq!(
            chip_ids(&mut app),
            vec!["second".to_string()],
            "the completed objective's chip is gone, the other stays"
        );

        app.world_mut()
            .resource_mut::<GameObjectives>()
            .objectives
            .clear();
        app.update();
        assert!(
            chip_ids(&mut app).is_empty(),
            "teardown resets the whole stack"
        );
    }

    /// The POP is the chip's arrival: it appears on the posting frame already
    /// growing, reaches its peak, and settles back on its own. The chip grows
    /// by its layout, never by a transform: a `UiTransform` scale resamples
    /// the label rasterized at the rest size, which reads soft.
    ///
    /// Asserts the rendered SIZE, not the intent: a pop written straight onto the
    /// chip entity, which `sync_objective_chips` rebuilds every frame, is
    /// overwritten before it can play, and only the rendered size says so.
    #[test]
    fn the_chip_pops_on_the_posting_and_settles_back() {
        let mut app = stack_app();
        assert_eq!(chip_draw(&mut app), None, "no chip before a posting");

        post(&mut app, "salvage", "Salvage the wreck");
        app.update();
        // One frame past the posting. NB this rig's 0.25 s frame is COARSER
        // than the emphasis's 0.2 s ease, so the ease-in and ease-out each
        // collapse into a single frame here - the eased SHAPE is pinned in
        // `hud::emphasis`'s own tests; what this test pins is that the pop
        // happens at all, and at the posting.
        app.update();
        assert_eq!(
            chip_draw(&mut app),
            Some((1.0, FontSize::Px((CHIP_FONT_PX * CHIP_POP_SCALE).round()))),
            "the posted chip arrives laid out at full pop, its label at whole px"
        );

        advance(&mut app, CHIP_POP_SECS);
        assert_eq!(
            chip_draw(&mut app),
            Some((1.0, FontSize::Px(CHIP_FONT_PX))),
            "and the pop settles by itself"
        );
    }

    /// Postings that arrive on DIFFERENT frames each keep their own clock: the
    /// older chip is further through its dwell than the younger one. (The two
    /// retired handover tests pinned that each reveal card handed over its own
    /// objective; with the card gone, the surviving edge is that two live
    /// postings do not share one clock.)
    #[test]
    fn each_posting_runs_its_own_dwell() {
        let mut app = stack_app();
        post(&mut app, "first", "Scan the relay");
        app.update();
        advance(&mut app, OBJECTIVE_DWELL_SECS * 0.75);

        post(&mut app, "second", "Salvage the wreck");
        app.update();
        assert_eq!(
            chip_ids(&mut app),
            vec!["second".to_string(), "first".to_string()],
            "both up, newest on top"
        );

        // Enough for "first" to time out, not enough for "second".
        advance(&mut app, OBJECTIVE_DWELL_SECS * 0.3);
        let notifications = app.world().resource::<ObjectiveNotifications>();
        assert!(
            !notifications.is_unread("first"),
            "the older posting's dwell elapsed first"
        );
        assert!(
            notifications.is_unread("second"),
            "the younger posting is still being read"
        );
    }

    /// A settled UNREAD chip breathes; a read one does not (it is fading, and
    /// two systems driving one alpha is how a chip gets stuck mid-breath).
    #[test]
    fn a_settled_chip_breathes_until_it_is_read() {
        let mut app = stack_app();
        post(&mut app, "salvage", "Salvage the wreck");
        app.update();
        advance(&mut app, CHIP_POP_SECS);

        let rest = ChipTone::Amber.text(&ActiveUiTheme::default()).alpha();
        let (mut dimmed, mut bright) = (false, false);
        for _ in 0..16 {
            app.update();
            let alpha = chip_text_alpha(&mut app).expect("the chip is up");
            assert!(
                alpha <= rest + f32::EPSILON
                    && alpha >= rest * CHIP_BREATH_MIN_ALPHA - f32::EPSILON,
                "the breath stays inside its band (alpha {alpha})"
            );
            dimmed |= alpha < rest * 0.95;
            bright |= alpha > rest * 0.98;
        }
        assert!(dimmed && bright, "an unread chip breathes both ways");

        // Reading it hands the alpha to the FADE. Assert that directly rather
        // than sampling for non-monotonicity: the fade is short (0.4 s) and at
        // this rig's 0.25 s frame only a frame or two are observable, which is
        // not enough to be sure a breath would have been caught - the first cut
        // of this test sampled two frames and passed with the read-guard
        // REMOVED.
        app.world_mut()
            .resource_mut::<NextState<nova_gameplay::PauseStates>>()
            .set(nova_gameplay::PauseStates::Interface);
        app.update();
        let alpha = chip_text_alpha(&mut app).expect("still fading");
        let expected = app
            .world()
            .resource::<ObjectiveNotifications>()
            .shown
            .first()
            .expect("the notification is fading")
            .alpha()
            * rest;
        assert!(
            (alpha - expected).abs() < 1e-4,
            "a read chip renders the FADE's alpha ({expected}), not a breath sample ({alpha})"
        );
    }

    /// A RE-WORDED objective shows its chip on the same frame too. It is the
    /// awkward case - `objective_feedback` spawns it no reveal card, since it is
    /// not an "addition" - so a timed fallback would leave it waiting. Every
    /// posting is the same posting.
    #[test]
    fn a_re_worded_objective_shows_its_chip_on_the_same_frame() {
        let mut app = stack_app();
        post(&mut app, "salvage", "Crates: 0/3");
        app.update();
        advance(&mut app, OBJECTIVE_DWELL_SECS + OBJECTIVE_FADE_SECS);
        assert!(chip_ids(&mut app).is_empty(), "read and gone");

        app.world_mut().resource_mut::<GameObjectives>().objectives[0].message =
            "Crates: 1/3".to_string();
        app.update();
        assert_eq!(
            chip_labels(&mut app),
            vec!["CRATES: 1/3".to_string()],
            "the re-worded posting is up immediately, with the new words"
        );
    }

    /// The stack rebuild must be ONE silenced command, so a stack despawned in
    /// the same frame - after `sync_objective_chips` queued its rebuild, before
    /// that rebuild applies - no-ops instead of panicking.
    /// `remove_objective_stack`, the `On<Remove<PlayerSpaceshipMarker>>`
    /// observer, is that despawner in production: no ordering edge covers every
    /// ship-destroy and scenario-unload path, so which of the two lands first is
    /// a system-index accident. A `despawn_related()` plus `with_children(..)`
    /// split cannot survive it - `despawn_related` queues through the fallback
    /// error handler, which scripted runs escalate to a panic (see
    /// examples/systems/system_menu_boot.rs).
    ///
    /// `auto_insert_apply_deferred: false` is what makes the race
    /// deterministic: with the default ON, the `.before` edge inserts a flush,
    /// the despawn lands first, `sync_objective_chips` no longer matches a
    /// stack and the race cannot happen at all.
    #[test]
    fn the_rebuild_survives_a_stack_despawned_in_the_same_frame() {
        use bevy::ecs::{
            error::{panic, FallbackErrorHandler},
            schedule::ScheduleBuildSettings,
        };

        fn despawn_the_stack(
            mut commands: Commands,
            q_stack: Query<Entity, With<ObjectiveStackHudMarker>>,
        ) {
            for stack in &q_stack {
                commands.entity(stack).despawn();
            }
        }

        let mut app = stack_app();
        // The handler the game installs under `NOVA_AUTOPILOT`, which is how
        // every scripted run works - the configuration this bites in.
        app.insert_resource(FallbackErrorHandler(panic));
        app.edit_schedule(Update, |schedule| {
            schedule.set_build_settings(ScheduleBuildSettings {
                auto_insert_apply_deferred: false,
                ..default()
            });
        });
        app.add_systems(Update, despawn_the_stack.before(sync_objective_chips));

        post(&mut app, "salvage", "Salvage the wreck");
        app.update();

        assert!(
            chip_ids(&mut app).is_empty(),
            "the stack is gone, so its rebuild spawned nothing"
        );
    }
}

/// The footer's TAB keycap, measured on a real layout pass.
///
/// Tab is one of the WIDE caps (112x74 inside a 128x128 canvas), so this is the
/// site where a square box hurt most: the same shared [`KeyCap`] sizing path the
/// dock and the anchored cues use has to reach here too, or the affordance that
/// tells the player where the objective list lives stays unreadable.
#[cfg(test)]
mod tab_footer_sizing_tests {
    use bevy::ecs::system::RunSystemOnce;
    use nova_gameplay::objectives::Objective;
    use nova_input::prelude::{ActionBinding, InputSource};

    use super::*;
    use crate::{
        chip_layout_rig::{chip_layout_app, load_png, measure, settle},
        key_glyphs::{KeyGlyphs, KEY_GLYPH_DIR},
    };

    /// Tab's opaque bounds inside its canvas, measured OUTSIDE this code base
    /// with `magick T_Tab_Key_Alt.png -alpha extract -threshold 0 -format '%@'
    /// info:` -> `112x74+8+32`.
    const MEASURED_TAB_CAP: [f32; 4] = [8.0, 32.0, 120.0, 106.0];

    /// A key the pack does not draw falls back to its NAME. The capture
    /// accepts `Period` and every numpad key, none of which the pack has, and
    /// the affordance used to hide the node and show no key at all.
    #[test]
    fn a_key_with_no_art_falls_back_to_its_name() {
        let mut app = chip_layout_app();
        app.init_resource::<GameObjectives>();
        app.init_resource::<ObjectiveNotifications>();
        app.init_resource::<ObjectiveChipHolds>();
        app.init_resource::<CallSosObjective>();
        nova_gameplay::test_support::show_every_interface_feature(&mut app);
        // A pack that draws Tab and nothing else, with the interface moved onto a
        // key it has no art for.
        let tab = load_png(&mut app, &format!("{KEY_GLYPH_DIR}/T_Tab_Key_Alt.png"));
        let mut key_glyphs =
            KeyGlyphs::from_stems(|stem| (stem == "T_Tab_Key_Alt").then(|| tab.clone()));
        key_glyphs.measure_caps(app.world().resource::<Assets<Image>>());
        app.insert_resource(NovaHudAssets {
            key_glyphs,
            ..default()
        });
        // `interface_toggle` is owned one crate up, so the table is built here
        // the way `nova_interface` registers it - moved onto a key the pack has no
        // art for, which is what the capture lets a player do.
        app.insert_resource(InputBindings::from_actions([ActionBinding::new(
            "interface_toggle",
            "SYSTEM",
            "Open Interface",
        )
        .keyboard([InputSource::Keyboard(KeyCode::Period)])]));

        app.world_mut().spawn(objective_stack_hud());
        app.world_mut()
            .resource_mut::<GameObjectives>()
            .objectives
            .push(Objective::new("salvage", "Salvage the wreck"));
        app.world_mut()
            .run_system_once(post_objective_notifications)
            .unwrap();
        app.world_mut()
            .run_system_once(sync_objective_chips)
            .unwrap();
        settle(&mut app);

        let words: Vec<String> = app
            .world_mut()
            .query::<(&Name, &Text)>()
            .iter(app.world())
            .filter(|(name, _)| name.as_str() == "ObjectiveStackTabKeyText")
            .map(|(_, text)| text.0.clone())
            .collect();
        assert_eq!(
            words,
            vec!["Period".to_string()],
            "the unmapped key is spelled out instead of vanishing"
        );
    }

    /// The labels read the keep-outs after the rebuild and before the layout
    /// of the same frame, so a chip of that rebuild has no size there.
    #[test]
    fn the_floating_labels_see_the_stack_on_every_frame() {
        use crate::hud_keep_out::HudKeepOuts;

        const VIEW: Vec2 = Vec2::new(1280.0, 720.0);

        #[derive(Resource, Default)]
        struct Seen(Vec<Rect>);

        let mut app = chip_layout_app();
        app.init_resource::<GameObjectives>();
        app.init_resource::<ObjectiveNotifications>();
        app.init_resource::<ObjectiveChipHolds>();
        app.init_resource::<CallSosObjective>();
        app.init_resource::<Seen>();
        app.add_systems(Update, sync_objective_chips);
        app.add_systems(
            PostUpdate,
            (|panels: HudKeepOuts, mut seen: ResMut<Seen>| {
                seen.0 = panels.shown(VIEW).iter().map(|panel| panel.rect).collect();
            })
            .before(bevy::ui::UiSystems::Layout),
        );
        app.world_mut().spawn(objective_stack_hud());
        // The rig has no visibility pass, and a hidden panel holds no room.
        let column = app
            .world_mut()
            .query_filtered::<Entity, With<ObjectiveStackColumn>>()
            .single(app.world())
            .unwrap();
        app.world_mut()
            .entity_mut(column)
            .insert(InheritedVisibility::VISIBLE);
        app.update();
        app.update();
        assert!(
            app.world().resource::<Seen>().0.is_empty(),
            "an empty stack holds no room"
        );

        app.world_mut()
            .resource_mut::<GameObjectives>()
            .objectives
            .push(Objective::new("salvage", "Salvage the wreck"));
        app.world_mut()
            .run_system_once(post_objective_notifications)
            .unwrap();
        settle(&mut app);
        for _ in 0..3 {
            app.update();
            let seen = app.world().resource::<Seen>().0.clone();
            assert_eq!(seen.len(), 1, "the labels see the stack: {seen:?}");
            let chip = app
                .world_mut()
                .query_filtered::<Entity, With<ObjectiveStackChip>>()
                .single(app.world())
                .unwrap();
            let chip = measure(&app, chip).size;
            assert!(
                seen[0].width() >= chip.x && seen[0].width() < VIEW.x / 2.0,
                "the room is the chip's own, not the whole row: {seen:?}"
            );
        }
    }

    #[test]
    fn the_footer_keycap_renders_at_tabs_art_aspect() {
        let cap = Rect::new(
            MEASURED_TAB_CAP[0],
            MEASURED_TAB_CAP[1],
            MEASURED_TAB_CAP[2],
            MEASURED_TAB_CAP[3],
        );

        let mut app = chip_layout_app();
        app.init_resource::<GameObjectives>();
        app.init_resource::<ObjectiveNotifications>();
        app.init_resource::<ObjectiveChipHolds>();
        app.init_resource::<CallSosObjective>();
        nova_gameplay::test_support::show_every_interface_feature(&mut app);

        let tab = load_png(&mut app, &format!("{KEY_GLYPH_DIR}/T_Tab_Key_Alt.png"));
        let mut key_glyphs =
            KeyGlyphs::from_stems(|stem| (stem == "T_Tab_Key_Alt").then(|| tab.clone()));
        key_glyphs.measure_caps(app.world().resource::<Assets<Image>>());
        app.insert_resource(NovaHudAssets {
            key_glyphs,
            ..default()
        });
        app.insert_resource(InputBindings::from_actions([ActionBinding::new(
            "interface_toggle",
            "SYSTEM",
            "Open Interface",
        )
        .keyboard([InputSource::Keyboard(KeyCode::Tab)])]));

        app.world_mut().spawn(objective_stack_hud());
        app.world_mut()
            .resource_mut::<GameObjectives>()
            .objectives
            .push(Objective::new("salvage", "Salvage the wreck"));
        // The production path: posting builds the notification, the sync
        // rebuilds the chips and the footer under the stack root.
        app.world_mut()
            .run_system_once(post_objective_notifications)
            .unwrap();
        app.world_mut()
            .run_system_once(sync_objective_chips)
            .unwrap();
        settle(&mut app);

        let footer = app
            .world_mut()
            .query_filtered::<Entity, With<ObjectiveStackTabMarker>>()
            .single(app.world())
            .expect("the stack spawns exactly one TAB footer");
        let children = app
            .world()
            .entity(footer)
            .get::<Children>()
            .unwrap()
            .to_vec();
        let key = children
            .into_iter()
            .find(|child| app.world().entity(*child).contains::<ImageNode>())
            .expect("the footer carries a keycap node");

        let size = measure(&app, key).size;
        let expected_width = TAB_GLYPH_PX * cap.width() / cap.height();
        assert!(
            (size.y - TAB_GLYPH_PX).abs() <= 0.5,
            "the footer cap is pinned to TAB_GLYPH_PX ({TAB_GLYPH_PX}), got {size:?}"
        );
        // Within a pixel: bevy_ui rounds computed nodes to whole physical
        // pixels.
        assert!(
            (size.x - expected_width).abs() <= 1.0,
            "the footer cap measured {size:?} but Tab's art is {cap:?} - at a \
             pinned height of {TAB_GLYPH_PX} that is {expected_width:.1} px \
             wide, so the footer is not on the shared KeyCap sizing path"
        );
        assert_eq!(
            app.world().entity(key).get::<ImageNode>().unwrap().rect,
            Some(cap),
            "the footer draws the cap sub-rect, not the whole canvas"
        );
    }
}
