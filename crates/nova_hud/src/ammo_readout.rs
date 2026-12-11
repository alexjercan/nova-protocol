//! Diegetic per-weapon ammo readouts: a small chunked gauge drawn ON each
//! player weapon that still carries a finite [`SectionAmmo`], so the player
//! can see a turret or torpedo bay running dry without reading a corner
//! panel.
//!
//! A thin consumer of the [`screen_indicator`](mod@super::screen_indicator)
//! widget with `Entity` anchors: a reconcile system keeps one readout per
//! player weapon section that has a `SectionAmmo`, anchored to that section so
//! the gauge rides on the weapon in screen space, and a driver reads
//! `rounds/capacity` each frame and lights the matching chunks. The gauge is
//! deliberately quantized, not a number:
//!
//! - a turret shows a ring of [`RING_SEGMENTS`] pips that drains from a full
//!   `o` toward an empty `c` as rounds deplete (at least one pip stays lit
//!   while any round remains, so "nearly empty" never reads as "empty");
//! - a torpedo bay shows a `||||` row of one pip per round of capacity, the
//!   remaining rounds lit;
//! - a railgun shows the same row in Pierce blue, which for the shipped lance
//!   is a single pip: loaded or spent.
//!
//! While a weapon reloads, only the next authored batch pulses above the live
//! rounds. Its alpha rises with delay progress, then the pips become solid when
//! the batch lands. A spent PDC previews its incoming ring segments; a torpedo
//! bay previews exactly one returning torpedo, and a spent lance previews the
//! one shell coming back across its long reload.
//!
//! A BAR pip also FILLS from its floor with the wait ([`AmmoReadoutPipFill`]).
//! Brightness can say a shell is coming; it cannot say how much of twelve
//! seconds is left, and on a one-shell lance that wait is most of what the
//! weapon feels like. A ring segment gets no column: it previews a batch of two
//! hundred rounds rather than a moment worth counting down.
//!
//! A weapon with no `SectionAmmo` fires without limit (an authored
//! `ammunition: Unlimited`, or the `ammo <ship> infinite` cheat taking the component
//! off a live section): the reconcile filter skips it and it gets no readout at
//! all, which is the intended "don't even show it" behavior for unlimited
//! ammunition.
//!
//! The exact count is a debug-only overlay, never a gameplay affordance: the
//! `rounds/capacity` `Text` child, its resource and its toggle only compile
//! under the `debug` cargo feature (`--features debug`), so a release build has
//! no numeric readout at all. Under that feature the number shows while
//! `AmmoReadoutDebug` is on, which nova_debug's ammo-number overlay writes.
//!
//! Like the other combat overlays the layer is `HudTier::Instrument` and is
//! spawned/despawned with the player ship by the hud/mod.rs observers.
//!
//! A gauge whose weapon's hold reserve crosses under one magazine
//! ([`AmmoReserveCrossed`] into LOW) gives one short flash: the whole gauge
//! brightens in its own hue three times over about a second and a half, then
//! stops ([`AmmoReadoutReserveFlash`]). No text marks the reserve. The breath
//! says the magazine is nearly spent; the flash says no full refill is left
//! behind it. A DRY reserve adds nothing: the magazine runs down to a dark
//! track and the reload pulse never comes.
//!
//! CONTEXTUAL: the gauges are a combat instrument, not on whenever a weapon
//! has ammo - the layer carries a [`HudContextGate`] driven by
//! `sync_ammo_gate`, open in combat mode (weapons hot) or under a combat lock
//! and shut in normal flight, travel lock or not. The low-ammo breath, the
//! reload pulse and the reserve flash paint a gauge that is already shown;
//! none of them opens the gate. A reserve crossing that lands while the gauge
//! is not drawn waits and flashes the next time it is, if the reserve is still
//! LOW: reloads run off the trigger with the weapons cold, so that is where a
//! drain usually crosses the line.

use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::prelude::*;
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;

use crate::prelude::*;

/// Number of chunks in a turret's ring gauge. Fixed (not the magazine size):
/// turret magazines are large, so the ring conveys a coarse fraction, not an
/// exact count - the exact count is the debug number.
pub const RING_SEGMENTS: usize = 8;

/// On-screen size (px) of a turret ring gauge. Small: it is a status mark on
/// the weapon, not a reticle.
const RING_PX: f32 = 28.0;
/// Diameter (px) of one ring pip.
const RING_PIP_PX: f32 = 6.0;

/// Width, height and gap (px) of one torpedo bar pip.
const BAR_PIP_W: f32 = 3.0;
const BAR_PIP_H: f32 = 12.0;
const BAR_PIP_GAP: f32 = 2.0;

/// A spent chunk's initial color at spawn: the Kinetic amber, dimmed.
/// `drive_ammo_readouts` overwrites this each frame in the loaded round's hue;
/// this is just the neutral pre-drive fill (the ring exists a frame before the
/// driver runs). The lit/dim HUES now come from [`damage_type_color`]; the
/// alphas are `LIT_ALPHA`/`DIM_ALPHA` on the driver.
const DIM_COLOR: Color = Color::srgba(1.0, 0.75, 0.2, 0.16);

/// How the gauge stands off its mount so it reads as attached to, not painted
/// over, the barrel. Up and to the right of the weapon's projected edge; the
/// floor is the diagonal the old fixed offset placed it at, so a small mount
/// at normal range keeps the composition it has always had.
const GAUGE_CLEARANCE: ScreenIndicatorClearance = ScreenIndicatorClearance {
    direction: Vec2::new(1.0, -1.0),
    gap_px: 4.0,
    min_px: RING_PX * 0.6 * std::f32::consts::SQRT_2,
};
use nova_ui::{
    theme::{ActiveUiTheme, UiColorType},
    widget::{ThemedText, UiText},
};

/// Visual gap (px) two gauges of the same kind keep before they read as one.
/// Measured between the gauge BOXES, so a wide torpedo bar and a ring cluster
/// on what each of them actually covers.
const CLUSTER_GAP_PX: f32 = 4.0;

/// Extra separation (px) a clustered gauge must win back before it stands on
/// its own again. Hysteresis: a bank sitting exactly at the gap would
/// otherwise split and re-fold every frame the ship rolls.
const CLUSTER_RELEASE_PX: f32 = 12.0;

/// Font size (px) of the `xN` mount-count badge on a clustered gauge.
const BADGE_FONT_PX: f32 = 9.0;

/// A thin dark outline around every pip so the amber gauge holds contrast on
/// light or same-hue backgrounds (grey hull, orange nebula) - the way a
/// dark-edged cursor stays visible on any desktop. Applied to lit and dim pips
/// alike so the whole track reads regardless of what is behind it.
const PIP_OUTLINE_PX: f32 = 1.0;
const PIP_OUTLINE_COLOR: Color = Color::srgba(0.0, 0.0, 0.0, 0.85);

/// The `ammo_readout_hud` spawner, the readout components, `RING_SEGMENTS` and `AmmoReadoutPlugin`;
/// the numeric debug overlay names arrive with the `debug` feature.
pub mod prelude {
    pub use super::{
        ammo_readout_hud, AmmoReadoutCluster, AmmoReadoutClusterBadge, AmmoReadoutClustered,
        AmmoReadoutHudMarker, AmmoReadoutKind, AmmoReadoutMarker, AmmoReadoutPip,
        AmmoReadoutPipFill, AmmoReadoutPlugin, AmmoReadoutReserveFlash, AmmoReadoutSection,
        RING_SEGMENTS,
    };
    #[cfg(feature = "debug")]
    pub use super::{AmmoReadoutDebug, AmmoReadoutNumber};
}

/// Marker for the full-screen readout layer (the root the HUD setup spawns).
#[derive(Component, Debug, Clone, Reflect)]
pub struct AmmoReadoutHudMarker;

/// Marker for one weapon's readout node.
#[derive(Component, Debug, Clone, Reflect)]
pub struct AmmoReadoutMarker;

/// The weapon section entity this readout renders the ammo of.
#[derive(Component, Debug, Clone, Copy, Deref, DerefMut, Reflect)]
pub struct AmmoReadoutSection(pub Entity);

/// Which gauge shape a readout draws, and thus how a fraction maps to lit
/// chunks.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Reflect)]
pub enum AmmoReadoutKind {
    /// A ring of [`RING_SEGMENTS`] pips lit by the coarse fill fraction.
    Turret,
    /// A `||||` row of one pip per round of capacity, `rounds` of them lit.
    Torpedo,
    /// The same bar, in the slug's Pierce blue. A separate kind rather than a
    /// one-pip torpedo because the hue is the point: a spinal magazine of one
    /// says almost nothing by its length, and the colour is what tells you
    /// which of your two loaded weapons just went dark.
    Railgun,
}

/// A single chunk of a gauge, carrying its position in the lit order.
#[derive(Component, Debug, Clone, Copy, Deref, DerefMut, Reflect)]
pub struct AmmoReadoutPip(pub usize);

/// The reload COLUMN inside one bar pip: a child node whose height is the
/// fraction of the current wait that has run.
///
/// A bar pip is the entire gauge on a one-shell lance, so the pulse's
/// brightness was carrying twelve seconds on its own - and brightness cannot
/// say "four seconds left". A column can, and it reads at the same glance the
/// pip does.
///
/// Only bar pips carry one. A ring segment is a coarse fraction of a large
/// magazine, where the thing that is coming back is a batch of two hundred
/// rounds rather than a moment worth waiting for.
#[derive(Component, Debug, Clone, Copy, Reflect)]
pub struct AmmoReadoutPipFill;

/// How many mounts a gauge currently stands for, on the one gauge of an
/// overlapping group that stays drawn. Absent means the gauge speaks for its
/// own mount alone.
///
/// The group's gauge is its EMPTIEST member, so a cluster answers the question
/// a glance at a weapon bank is asking - is anything in there running dry -
/// rather than averaging the answer away.
#[derive(Component, Debug, Clone, Copy, Deref, DerefMut, PartialEq, Eq, Reflect)]
pub struct AmmoReadoutCluster(pub usize);

/// Marker on a gauge folded into a neighbour's cluster: it keeps projecting
/// (that is how it gets back out again) but it does not draw.
#[derive(Component, Debug, Clone, Copy, Reflect)]
pub struct AmmoReadoutClustered;

/// The `xN` mount-count badge child of a gauge, shown only while the gauge
/// speaks for more than its own mount.
#[derive(Component, Debug, Clone, Copy, Reflect)]
pub struct AmmoReadoutClusterBadge;

/// The one flash a gauge gives when its weapon's hold reserve crosses into
/// LOW. Removed when the flash ends, so a gauge carries it at most once per
/// crossing. Public so walks can wait on the flash the player sees.
#[derive(Component, Debug, Clone, Copy, PartialEq, Reflect)]
pub enum AmmoReadoutReserveFlash {
    /// Crossed while the gauge was not drawn. Flashes the first frame it is,
    /// if the reserve is still LOW; dropped once it is not.
    Pending,
    /// Flashing since `started`, in seconds of the [`PresentationClock`],
    /// which a save keeps.
    Running {
        /// [`PresentationClock::secs`] on the frame the flash began.
        started: f32,
    },
}

impl AmmoReadoutReserveFlash {
    /// The flash's strength at `now` seconds, `0.0..=1.0`: [`RESERVE_FLASH_PULSES`]
    /// smooth pulses that start and end at rest. `None` once the flash is over,
    /// and `0.0` while it is still pending.
    pub fn glow(&self, now: f32) -> Option<f32> {
        match *self {
            Self::Pending => Some(0.0),
            Self::Running { started } => {
                let t = now - started;
                let period = RESERVE_FLASH_SECS / RESERVE_FLASH_PULSES as f32;
                (t < RESERVE_FLASH_SECS).then(|| 0.5 - 0.5 * (t.max(0.0) * TAU / period).cos())
            }
        }
    }
}

/// The debug `rounds/capacity` text child of a readout. Debug-only: only
/// compiled under the `debug` feature.
#[cfg(feature = "debug")]
#[derive(Component, Debug, Clone, Reflect)]
pub struct AmmoReadoutNumber;

/// Whether the debug ammo number is shown. Off by default. nova_debug owns the
/// switch (its ammo-number overlay) and writes it here, because this crate
/// cannot depend on nova_debug. The gauge itself is always on. Debug-only:
/// only compiled under the `debug` feature, so release builds have no numeric
/// readout at all.
#[cfg(feature = "debug")]
#[derive(Resource, Debug, Clone, Copy, Deref, DerefMut, PartialEq, Eq, Reflect)]
#[reflect(Resource)]
pub struct AmmoReadoutDebug(pub bool);

/// Starts off, like every nova_debug overlay.
#[cfg(feature = "debug")]
impl Default for AmmoReadoutDebug {
    fn default() -> Self {
        Self(false)
    }
}

/// UI bundle for the readout layer. Readouts are spawned under it by
/// `sync_ammo_readouts`, one per player weapon section with ammo.
pub fn ammo_readout_hud() -> impl Bundle {
    (
        Name::new("AmmoReadoutHUD"),
        AmmoReadoutHudMarker,
        // Contextual: shut until the weapons are hot or a combat lock is
        // held. The readouts underneath are projected indicators, so the gate
        // has to be enforced downstream of the projection - which is exactly
        // where `apply_hud_visibility` reads it from this layer.
        HudContextGate(false),
        screen_indicator_layer(),
    )
}

/// Open the ammo layer's gate while the gauges are relevant. Separate from
/// `drive_ammo_readouts` (which paints pips) because this decides whether the
/// gauges are on screen AT ALL, and it must keep answering while they are off.
fn sync_ammo_gate(
    situations: Res<HudSituations>,
    mut q_layer: Query<&mut HudContextGate, With<AmmoReadoutHudMarker>>,
) {
    for mut gate in &mut q_layer {
        gate.set_if_neq(HudContextGate(situations.ammo_relevant()));
    }
}

/// How many of a turret ring's [`RING_SEGMENTS`] pips are lit for the given
/// magazine. Empty lights none; any remaining round lights at least one, so a
/// nearly-spent turret never reads as fully empty; a full magazine lights them
/// all. A zero-capacity magazine (degenerate) lights none.
pub fn turret_lit_segments(rounds: u32, capacity: u32) -> usize {
    if rounds == 0 || capacity == 0 {
        return 0;
    }
    let fraction = rounds as f32 / capacity as f32;
    let lit = (fraction * RING_SEGMENTS as f32).round() as usize;
    lit.clamp(1, RING_SEGMENTS)
}

/// Absolute position (left, top in px) of ring pip `index` within a `RING_PX`
/// node: evenly spaced around a circle, pip 0 at the top, going clockwise.
fn ring_pip_pos(index: usize) -> (f32, f32) {
    let center = RING_PX / 2.0;
    let radius = (RING_PX - RING_PIP_PX) / 2.0;
    let angle = index as f32 / RING_SEGMENTS as f32 * TAU - FRAC_PI_2;
    let left = center + radius * angle.cos() - RING_PIP_PX / 2.0;
    let top = center + radius * angle.sin() - RING_PIP_PX / 2.0;
    (left, top)
}

/// The shared screen-projected node for a readout, anchored to `section` and
/// stood off the mount's own projected extent by [`GAUGE_CLEARANCE`].
fn readout_indicator(section: Entity, size: Vec2) -> impl Bundle {
    (
        screen_indicator(ScreenIndicatorConfig {
            anchor: Some(ScreenIndicatorAnchorKind::Entity(section)),
            size: ScreenIndicatorSize::Fixed(size),
            offset: Vec2::ZERO,
            offscreen: ScreenIndicatorOffscreen::Hide,
        }),
        GAUGE_CLEARANCE,
    )
}

/// The mount-count badge child of a readout, blank and hidden until
/// `cluster_ammo_readouts` folds neighbours into this gauge.
fn cluster_badge() -> impl Bundle {
    (
        Name::new("AmmoReadoutClusterBadge"),
        AmmoReadoutClusterBadge,
        Text::new(""),
        TextFont::from_font_size(BADGE_FONT_PX),
        UiText,
        TextColor(Color::NONE),
        ThemedText::new(UiColorType::Accent),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Percent(100.0),
            ..default()
        },
        Visibility::Hidden,
    )
}

/// The debug number child (hidden until [`AmmoReadoutDebug`] is on). Debug-only.
#[cfg(feature = "debug")]
fn readout_number() -> impl Bundle {
    (
        Name::new("AmmoReadoutNumber"),
        AmmoReadoutNumber,
        Text::new(""),
        TextFont::from_font_size(9.0),
        UiText,
        TextColor(Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Percent(100.0),
            ..default()
        },
        Visibility::Hidden,
    )
}

/// Spawn one turret ring readout under `layer` for `turret`.
fn spawn_turret_readout(commands: &mut Commands, layer: Entity, turret: Entity) {
    commands.entity(layer).with_children(|layer_children| {
        layer_children
            .spawn((
                Name::new("AmmoReadout(Turret)"),
                AmmoReadoutMarker,
                AmmoReadoutSection(turret),
                AmmoReadoutKind::Turret,
                readout_indicator(turret, Vec2::splat(RING_PX)),
            ))
            .with_children(|readout| {
                for index in 0..RING_SEGMENTS {
                    let (left, top) = ring_pip_pos(index);
                    readout.spawn((
                        AmmoReadoutPip(index),
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(left),
                            top: Val::Px(top),
                            width: Val::Px(RING_PIP_PX),
                            height: Val::Px(RING_PIP_PX),
                            // Round the pip so the ring reads as dots, not a
                            // grid of squares.
                            border_radius: BorderRadius::MAX,
                            ..default()
                        },
                        BackgroundColor(DIM_COLOR),
                        Outline::new(Val::Px(PIP_OUTLINE_PX), Val::ZERO, PIP_OUTLINE_COLOR),
                    ));
                }
                readout.spawn(cluster_badge());
                #[cfg(feature = "debug")]
                readout.spawn(readout_number());
            });
    });
}

/// Spawn one bar readout under `layer` for `section` with `capacity` pips.
///
/// Shared by the torpedo bay and the lance: both are magazines you count, and
/// `kind` is what the driver reads back to pick the hue.
fn spawn_bar_readout(
    commands: &mut Commands,
    layer: Entity,
    section: Entity,
    capacity: u32,
    kind: AmmoReadoutKind,
) {
    let pips = capacity.max(1);
    let width = pips as f32 * BAR_PIP_W + (pips.saturating_sub(1)) as f32 * BAR_PIP_GAP;
    commands.entity(layer).with_children(|layer_children| {
        layer_children
            .spawn((
                Name::new(format!("AmmoReadout({kind:?})")),
                AmmoReadoutMarker,
                AmmoReadoutSection(section),
                kind,
                readout_indicator(section, Vec2::new(width, BAR_PIP_H)),
            ))
            // Replace the widget's plain Node with a flex row so the bar pips
            // lay out left-to-right; the widget still writes size/position each
            // frame (insert-on-existing replaces, never a second Node - the
            // duplicate-Node panic from hud/mod.rs).
            .insert(Node {
                position_type: PositionType::Absolute,
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                column_gap: Val::Px(BAR_PIP_GAP),
                ..default()
            })
            .with_children(|readout| {
                for index in 0..pips as usize {
                    readout.spawn((
                        AmmoReadoutPip(index),
                        // A column of its own so the reload fill can grow from
                        // the pip's floor; clipped so a rounding error at the
                        // top of the wait cannot spill past the outline.
                        Node {
                            width: Val::Px(BAR_PIP_W),
                            height: Val::Px(BAR_PIP_H),
                            flex_direction: FlexDirection::Column,
                            justify_content: JustifyContent::FlexEnd,
                            overflow: Overflow::clip(),
                            ..default()
                        },
                        BackgroundColor(DIM_COLOR),
                        Outline::new(Val::Px(PIP_OUTLINE_PX), Val::ZERO, PIP_OUTLINE_COLOR),
                        children![(
                            AmmoReadoutPipFill,
                            Node {
                                width: Val::Percent(100.0),
                                height: Val::Percent(0.0),
                                ..default()
                            },
                            BackgroundColor(Color::NONE),
                        )],
                    ));
                }
                readout.spawn(cluster_badge());
                #[cfg(feature = "debug")]
                readout.spawn(readout_number());
            });
    });
}

/// Keep exactly one readout per player weapon section that carries a
/// [`SectionAmmo`]. A reconcile system (like `sync_turret_pips`): weapon
/// sections are destroyed mid-fight, ships gain their sections after the
/// player marker, and a section can lose its ammo component, so one idempotent
/// pass covers every ordering. Sections without `SectionAmmo` (infinite ammo)
/// never match, so they draw nothing.
#[expect(
    clippy::type_complexity,
    reason = "one query per weapon kind plus the readout layer"
)]
fn sync_ammo_readouts(
    mut commands: Commands,
    q_layer: Query<Entity, With<AmmoReadoutHudMarker>>,
    q_turrets: Query<(Entity, &ChildOf), (With<TurretSectionMarker>, With<SectionAmmo>)>,
    q_torpedoes: Query<(Entity, &ChildOf, &SectionAmmo), With<TorpedoSectionMarker>>,
    q_railguns: Query<(Entity, &ChildOf, &SectionAmmo), With<RailgunSectionMarker>>,
    q_readouts: Query<(Entity, &AmmoReadoutSection), With<AmmoReadoutMarker>>,
    q_player: Query<Entity, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>,
) {
    let Ok(layer) = q_layer.single() else {
        // No layer means no player HUD; the layer's despawn took its readouts.
        return;
    };
    let Ok(player) = q_player.single() else {
        // Player gone but HUD teardown has not run; the removal observer
        // despawns the layer (and its readouts).
        return;
    };

    // Despawn readouts whose section died, left the player, or lost its ammo
    // (turned infinite). A section that no longer matches either weapon query
    // as a player child is stale.
    for (readout, section) in &q_readouts {
        let alive = q_turrets
            .get(**section)
            .is_ok_and(|(_, ChildOf(parent))| *parent == player)
            || q_torpedoes
                .get(**section)
                .is_ok_and(|(_, ChildOf(parent), _)| *parent == player)
            || q_railguns
                .get(**section)
                .is_ok_and(|(_, ChildOf(parent), _)| *parent == player);
        if !alive {
            commands.entity(readout).despawn();
        }
    }

    // Spawn readouts for player weapon sections that have ammo but none yet.
    let has_readout = |section: Entity| q_readouts.iter().any(|(_, s)| **s == section);
    for (turret, ChildOf(parent)) in &q_turrets {
        if *parent == player && !has_readout(turret) {
            spawn_turret_readout(&mut commands, layer, turret);
        }
    }
    for (torpedo, ChildOf(parent), ammo) in &q_torpedoes {
        if *parent == player && !has_readout(torpedo) {
            spawn_bar_readout(
                &mut commands,
                layer,
                torpedo,
                ammo.capacity,
                AmmoReadoutKind::Torpedo,
            );
        }
    }
    for (railgun, ChildOf(parent), ammo) in &q_railguns {
        if *parent == player && !has_readout(railgun) {
            spawn_bar_readout(
                &mut commands,
                layer,
                railgun,
                ammo.capacity,
                AmmoReadoutKind::Railgun,
            );
        }
    }
}

/// One gauge as the clustering pass sees it: where it landed this frame, how
/// empty it is, and whether it was already folded into a neighbour.
struct Gauge {
    entity: Entity,
    kind: AmmoReadoutKind,
    box_px: Rect,
    fraction: f32,
    clustered: bool,
}

/// What the clustering pass decided about one gauge.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Clustering {
    /// Drawn, standing for this many mounts (at least its own).
    Stands(usize),
    /// Folded into a neighbour: projected but not drawn.
    Folded,
}

/// The gauge's on-screen box, as the indicator projection just wrote it. A
/// gauge that has not been placed yet (or hugs its content) has no box and
/// takes no part in clustering.
fn gauge_box(node: &Node) -> Option<Rect> {
    let (Val::Px(left), Val::Px(top), Val::Px(width), Val::Px(height)) =
        (node.left, node.top, node.width, node.height)
    else {
        return None;
    };
    Some(Rect::new(left, top, left + width, top + height))
}

/// Whether two gauge boxes are close enough to read as one mark, each grown by
/// half the gap they are required to keep.
fn crowds(a: Rect, b: Rect, gap_px: f32) -> bool {
    let a = a.inflate(gap_px * 0.5);
    let b = b.inflate(gap_px * 0.5);
    a.min.x <= b.max.x && b.min.x <= a.max.x && a.min.y <= b.max.y && b.min.y <= a.max.y
}

/// Fold gauges of the same kind that crowd each other in screen space into one
/// gauge carrying an [`AmmoReadoutCluster`] count.
///
/// A weapon bank mounts its turrets a metre apart, so at any range worth
/// shooting at their rings land on the same handful of pixels: eight gauges
/// stack into an unreadable smear that says less than one of them would. The
/// surviving gauge is the EMPTIEST of the group, which is the member the
/// player needs to see, and a `xN` badge says how many mounts stand behind it.
///
/// Runs downstream of the projection because that is where the screen
/// positions exist, and it only ever HIDES: the projection re-asserts a folded
/// gauge's visibility every frame, so a bank that spreads out again separates
/// on its own.
fn cluster_ammo_readouts(
    mut commands: Commands,
    mut q_readouts: Query<
        (
            Entity,
            &AmmoReadoutSection,
            &AmmoReadoutKind,
            &Node,
            &mut Visibility,
            Has<AmmoReadoutClustered>,
            Option<&AmmoReadoutCluster>,
        ),
        With<AmmoReadoutMarker>,
    >,
    q_ammo: Query<&SectionAmmo>,
    q_children: Query<&Children>,
    mut q_badges: Query<
        (&mut Text, &mut Visibility),
        (With<AmmoReadoutClusterBadge>, Without<AmmoReadoutMarker>),
    >,
) {
    let mut gauges: Vec<Gauge> = Vec::new();
    for (entity, section, kind, node, visibility, clustered, _) in &q_readouts {
        // Hidden here is the projection's own verdict (off screen, or the HUD
        // tier is down); a gauge nobody can see crowds nobody.
        if *visibility == Visibility::Hidden {
            continue;
        }
        let Some(box_px) = gauge_box(node) else {
            continue;
        };
        let fraction = q_ammo.get(**section).map_or(1.0, |ammo| {
            if ammo.capacity == 0 {
                0.0
            } else {
                ammo.rounds as f32 / ammo.capacity as f32
            }
        });
        gauges.push(Gauge {
            entity,
            kind: *kind,
            box_px,
            fraction,
            clustered,
        });
    }

    // Emptiest first, so the gauge a group keeps is the one with the least
    // left in it. Entity breaks the tie, so a bank of full magazines keeps the
    // same gauge frame to frame instead of shuffling.
    gauges.sort_unstable_by(|a, b| {
        a.fraction
            .total_cmp(&b.fraction)
            .then_with(|| a.entity.cmp(&b.entity))
    });

    let mut standing: Vec<usize> = Vec::new();
    let mut decided: Vec<(Entity, Clustering)> = Vec::with_capacity(gauges.len());
    let mut counts: Vec<usize> = Vec::new();
    for (index, gauge) in gauges.iter().enumerate() {
        let joined = standing.iter().position(|&leader| {
            let leader = &gauges[leader];
            // A gauge that is already folded has to win back real distance
            // before it stands on its own again.
            let gap = if gauge.clustered || leader.clustered {
                CLUSTER_GAP_PX + CLUSTER_RELEASE_PX
            } else {
                CLUSTER_GAP_PX
            };
            leader.kind == gauge.kind && crowds(leader.box_px, gauge.box_px, gap)
        });
        match joined {
            Some(leader) => {
                counts[leader] += 1;
                decided.push((gauge.entity, Clustering::Folded));
            }
            None => {
                standing.push(index);
                counts.push(1);
                decided.push((gauge.entity, Clustering::Stands(0)));
            }
        }
    }
    for (slot, &leader) in standing.iter().enumerate() {
        let entity = gauges[leader].entity;
        for decision in &mut decided {
            if decision.0 == entity {
                decision.1 = Clustering::Stands(counts[slot]);
            }
        }
    }

    for (entity, _, _, _, mut visibility, clustered, cluster) in &mut q_readouts {
        // A gauge the pass skipped stands alone: it is off screen, and it must
        // not come back wearing a stale badge.
        let decision = decided
            .iter()
            .find(|(decided, _)| *decided == entity)
            .map_or(Clustering::Stands(1), |(_, decision)| *decision);
        let count = match decision {
            Clustering::Folded => {
                visibility.set_if_neq(Visibility::Hidden);
                if !clustered {
                    commands.entity(entity).insert(AmmoReadoutClustered);
                }
                1
            }
            Clustering::Stands(count) => {
                if clustered {
                    commands.entity(entity).remove::<AmmoReadoutClustered>();
                }
                count
            }
        };
        let want = (count > 1).then_some(AmmoReadoutCluster(count));
        if cluster.copied() != want {
            match want {
                Some(cluster) => commands.entity(entity).insert(cluster),
                None => commands.entity(entity).remove::<AmmoReadoutCluster>(),
            };
        }
        for child in q_children
            .get(entity)
            .map(Children::iter)
            .into_iter()
            .flatten()
        {
            let Ok((mut text, mut badge_visibility)) = q_badges.get_mut(child) else {
                continue;
            };
            let wanted = if count > 1 {
                format!("x{count}")
            } else {
                String::new()
            };
            if text.0 != wanted {
                text.0 = wanted;
            }
            badge_visibility.set_if_neq(if count > 1 {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
        }
    }
}

/// Alpha of a lit / spent chunk. The hue now comes from the loaded round's
/// [`damage_type_color`]; these are the lit-vs-dim alphas applied over it (the
/// old `LIT_COLOR`/`DIM_COLOR` were this alpha over the Kinetic amber).
const LIT_ALPHA: f32 = 0.95;
const DIM_ALPHA: f32 = 0.16;
/// At or below this fraction of capacity a weapon group is NEARLY DRY and
/// switches to the warn state: amber pips with a slow breath (demo 2
/// `.grp.low`). A quarter magazine is the point where "top up before the next
/// pass" stops being optional; above it the gauge stays in its damage-type hue
/// so the normal readout never nags.
const LOW_AMMO_FRACTION: f32 = 0.25;

/// The warn breath: ~1.1 Hz, sweeping the lit alpha over this band. Slow enough
/// to read as a state, not an alarm strobe - it shares the emphasis-pulse
/// philosophy of the keybind dock (hue constant, alpha moves).
const WARN_PERIOD_SECS: f32 = 0.9;
// The band's floor stays ABOVE the lit/dim midpoint so a warning pip still
// reads (and still counts) as LIT at every phase of the breath.
const WARN_ALPHA: (f32, f32) = (0.62, LIT_ALPHA);

/// Alpha of the reload COLUMN inside an incoming bar pip. Above the pulse's
/// own peak, so the level reads against the pip it is filling; below
/// [`LIT_ALPHA`], so a column cannot be mistaken for a loaded round even at
/// the top of its travel - and the top of its travel is the tick the shell
/// lands. `the_reload_column_sits_between_the_pulse_and_a_live_round` pins
/// both ends.
const RELOAD_FILL_ALPHA: f32 = 0.70;

/// Percent steps the reload column is quantized to. The column is a `Node`
/// height, so every distinct value is a UI layout pass: at 100 steps a twelve
/// second reload relayouts about eight times a second and still reads as
/// continuous.
const RELOAD_FILL_STEPS: f32 = 100.0;

/// Incoming-batch pulse. Both ends brighten with progress, but the peak stays
/// below the live-pip threshold so incoming rounds never read as usable.
const RELOAD_PERIOD_SECS: f32 = 0.65;
const RELOAD_ALPHA_START: (f32, f32) = (0.24, 0.36);
const RELOAD_ALPHA_END: (f32, f32) = (0.40, 0.54);

/// The reserve flash: three pulses over 1.5 s, then rest. Quicker than the
/// warn breath and over in a moment, so it reads as "this just happened"
/// rather than as a state the gauge is in.
const RESERVE_FLASH_SECS: f32 = 1.5;
/// Pulses in one reserve flash.
const RESERVE_FLASH_PULSES: u32 = 3;
/// How far a pip's lightness moves toward white at a flash peak. The hue
/// stays: this is the gauge brightening in its own colour, not a new colour.
const RESERVE_FLASH_LIGHTEN: f32 = 0.45;
/// The alpha a spent or incoming pip rises to at a flash peak, so the whole
/// track flashes and a full magazine still shows it. Under the lit/dim
/// midpoint, so a flashing spent pip never reads as a loaded round.
const RESERVE_FLASH_TRACK_ALPHA: f32 = 0.42;

/// Whether a weapon group is nearly dry (see [`LOW_AMMO_FRACTION`]). A group at
/// zero rounds counts as low too: an empty gauge with a dark track is easy to
/// mistake for "no weapon", and the amber tells you it is a weapon out of ammo.
fn is_low_ammo(ammo: &SectionAmmo) -> bool {
    ammo.capacity > 0 && (ammo.rounds as f32) <= LOW_AMMO_FRACTION * ammo.capacity as f32
}

/// The warn breath's lit alpha at `elapsed` seconds.
fn warn_alpha(elapsed: f32) -> f32 {
    let (lo, hi) = WARN_ALPHA;
    let wave = 0.5 + 0.5 * (elapsed * std::f32::consts::TAU / WARN_PERIOD_SECS).sin();
    lo + (hi - lo) * wave
}

/// Alpha for an incoming batch: a visible pulse whose whole band brightens as
/// the delay approaches completion.
fn reload_alpha(elapsed: f32, progress: f32) -> f32 {
    let progress = progress.clamp(0.0, 1.0);
    let lo = RELOAD_ALPHA_START.0 + (RELOAD_ALPHA_END.0 - RELOAD_ALPHA_START.0) * progress;
    let hi = RELOAD_ALPHA_START.1 + (RELOAD_ALPHA_END.1 - RELOAD_ALPHA_START.1) * progress;
    let wave = 0.5 + 0.5 * (elapsed * std::f32::consts::TAU / RELOAD_PERIOD_SECS).sin();
    lo + (hi - lo) * wave
}

/// Light each readout's chunks from its section's current `rounds/capacity`, in
/// the color of the loaded round's damage type. Turret
/// readouts read the section's [`LoadedBullet`] slot; torpedo readouts are
/// Explosive (a torpedo always detonates an Explosive `NovaBlast`).
///
/// While the section reloads, the pips in its next batch pulse in the same hue
/// and brighten with progress. Live rounds remain solid; later missing rounds
/// remain dark. A BAR pip also fills from its floor with the wait, which is how
/// a one-shell lance says how long is left rather than only that something is
/// coming.
/// This is the single point that reads ammo/reload state, so growing to
/// per-bullet-type magazines later stays a local change.
fn drive_ammo_readouts(
    clock: Res<PresentationClock>,
    theme: Res<ActiveUiTheme>,
    q_readouts: Query<(&AmmoReadoutSection, &AmmoReadoutKind, &Children), With<AmmoReadoutMarker>>,
    q_ammo: Query<&SectionAmmo>,
    q_reload: Query<(NameOrEntity, &SectionReload, &ChildOf)>,
    q_inventory: Query<&ShipInventory>,
    q_loaded: Query<&LoadedBullet>,
    mut q_pips: Query<
        (&AmmoReadoutPip, &mut BackgroundColor, Option<&Children>),
        Without<AmmoReadoutPipFill>,
    >,
    mut q_fills: Query<(&mut Node, &mut BackgroundColor), With<AmmoReadoutPipFill>>,
) {
    for (section, kind, children) in &q_readouts {
        let Ok(ammo) = q_ammo.get(**section) else {
            continue;
        };
        // Total pips in this gauge: the fixed ring for a turret, one bar pip per
        // round of capacity for a torpedo bay.
        let (steady_lit, damage_type) = match kind {
            AmmoReadoutKind::Turret => (
                turret_lit_segments(ammo.rounds, ammo.capacity),
                // The turret's loaded round; default Kinetic if the slot is
                // somehow absent (production turrets always carry one).
                q_loaded
                    .get(**section)
                    .map(|loaded| loaded.kind)
                    .unwrap_or(DamageType::Kinetic),
            ),
            AmmoReadoutKind::Torpedo => (ammo.rounds as usize, DamageType::Explosive),
            // Pierce, and not read off a `LoadedBullet`: a lance has no
            // magazine of types to choose from, it authors the one slug.
            AmmoReadoutKind::Railgun => (ammo.rounds as usize, DamageType::Pierce),
        };
        // Preview only the next batch, as much as the ship's matching reserve
        // can supply. Progress changes its pulse brightness, not its size, so
        // the gauge says both how much is coming and how near.
        let active_reload = q_reload
            .get(**section)
            .ok()
            .map(|(name, reload, parent)| {
                let reserve = q_inventory
                    .get(parent.parent())
                    .unwrap_or_else(|_| {
                        panic!("weapon section {name} reloads from a parent with no ShipInventory")
                    })
                    .count(&reload.item);
                (reload, reserve)
            })
            .filter(|(reload, reserve)| reload.is_reloading(ammo, *reserve));
        let reload_end = active_reload.map_or(steady_lit, |(reload, reserve)| match kind {
            AmmoReadoutKind::Turret => {
                turret_lit_segments(reload.incoming_rounds(ammo, reserve), ammo.capacity)
            }
            AmmoReadoutKind::Torpedo | AmmoReadoutKind::Railgun => {
                reload.incoming_rounds(ammo, reserve) as usize
            }
        });
        // Nearly dry: the whole group goes amber and breathes, so a magazine
        // about to run out is visible without reading a number (demo 2
        // `.grp.low`). A group in a reload cycle is deliberately NOT warned -
        // it is already coming back.
        let low = is_low_ammo(ammo) && active_reload.is_none();
        let hue = if low {
            theme.color(UiColorType::Accent)
        } else {
            damage_type_color(damage_type)
        };
        let lit_alpha = if low {
            warn_alpha(clock.secs())
        } else {
            LIT_ALPHA
        };
        let lit_color = hue.with_alpha(lit_alpha);
        let reload_color = hue.with_alpha(active_reload.map_or(DIM_ALPHA, |(reload, _)| {
            reload_alpha(clock.secs(), reload.progress())
        }));
        let dim_color = hue.with_alpha(DIM_ALPHA);
        // Quantized so a pip that is not moving writes no `Node` at all, and a
        // pip that is moving writes one a hundred times over the whole wait
        // instead of once a frame.
        let fill_height = active_reload.map_or(0.0, |(reload, _)| {
            (reload.progress() * RELOAD_FILL_STEPS).round() / RELOAD_FILL_STEPS
        });
        let fill_color = hue.with_alpha(RELOAD_FILL_ALPHA);
        for &child in children {
            let Ok((pip, mut color, pip_children)) = q_pips.get_mut(child) else {
                continue;
            };
            let incoming = **pip >= steady_lit && **pip < reload_end;
            color.0 = if **pip < steady_lit {
                lit_color
            } else if incoming {
                reload_color
            } else {
                dim_color
            };
            for fill in pip_children.map(Children::iter).into_iter().flatten() {
                let Ok((mut node, mut fill_background)) = q_fills.get_mut(fill) else {
                    continue;
                };
                let height = Val::Percent(if incoming { fill_height * 100.0 } else { 0.0 });
                let color = if incoming { fill_color } else { Color::NONE };
                if node.height != height {
                    node.height = height;
                }
                if fill_background.0 != color {
                    fill_background.0 = color;
                }
            }
        }
    }
}

/// A pip's colour lifted by a reserve flash of strength `glow`: lighter in
/// the same hue, and a dark pip raised toward [`RESERVE_FLASH_TRACK_ALPHA`].
fn reserve_flash_color(color: Color, glow: f32) -> Color {
    let mut hsla = Hsla::from(color);
    hsla.lightness += (1.0 - hsla.lightness) * RESERVE_FLASH_LIGHTEN * glow;
    hsla.alpha += (RESERVE_FLASH_TRACK_ALPHA - hsla.alpha).max(0.0) * glow;
    hsla.into()
}

/// The hold reserve that `section` reloads from, as its ship's warnings
/// record it. `None` for a weapon with no reload or a reserve over the line.
fn reserve_warning(
    section: Entity,
    q_reload: &Query<(&SectionReload, &ChildOf)>,
    q_warnings: &Query<&AmmoReserveWarnings>,
) -> Option<AmmoReserveWarningType> {
    let (reload, &ChildOf(ship)) = q_reload.get(section).ok()?;
    q_warnings.get(ship).ok()?.warning(&reload.item)
}

/// Arm the reserve flash on every gauge whose weapon reloads from the item
/// that just crossed into LOW. A crossing into DRY arms nothing: an empty
/// reserve already shows as a magazine that runs dark and never refills.
fn arm_ammo_reserve_flash(
    crossed: On<AmmoReserveCrossed>,
    mut commands: Commands,
    q_readouts: Query<(Entity, &AmmoReadoutSection), With<AmmoReadoutMarker>>,
    q_reload: Query<(&SectionReload, &ChildOf)>,
) {
    if crossed.warning != AmmoReserveWarningType::Low {
        return;
    }
    for (readout, section) in &q_readouts {
        let feeds = q_reload
            .get(**section)
            .is_ok_and(|(reload, &ChildOf(ship))| {
                ship == crossed.ship && reload.item == crossed.item
            });
        if feeds {
            commands
                .entity(readout)
                .insert(AmmoReadoutReserveFlash::Pending);
        }
    }
}

/// Run each gauge's reserve flash over the colours `drive_ammo_readouts` just
/// wrote. A pending flash starts on the first frame the gauge is drawn, or is
/// folded into a drawn neighbour that speaks for the same reserve, and is
/// dropped if the reserve left LOW first. A finished flash is removed.
///
/// Drawn is read off the gauge's `Visibility` as last frame's projection,
/// clustering and gate left it: this runs before the projection.
#[expect(
    clippy::type_complexity,
    reason = "the gauge, its flash, its draw state and its pips"
)]
fn drive_ammo_reserve_flash(
    mut commands: Commands,
    clock: Res<PresentationClock>,
    q_layer: Query<&HudContextGate, With<AmmoReadoutHudMarker>>,
    mut q_readouts: Query<
        (
            Entity,
            &AmmoReadoutSection,
            &mut AmmoReadoutReserveFlash,
            &Visibility,
            Has<AmmoReadoutClustered>,
            &Children,
        ),
        With<AmmoReadoutMarker>,
    >,
    q_reload: Query<(&SectionReload, &ChildOf)>,
    q_warnings: Query<&AmmoReserveWarnings>,
    mut q_pips: Query<&mut BackgroundColor, With<AmmoReadoutPip>>,
) {
    let gate_open = q_layer.iter().any(|gate| gate.0);
    let now = clock.secs();
    for (readout, section, mut flash, visibility, clustered, children) in &mut q_readouts {
        if *flash == AmmoReadoutReserveFlash::Pending {
            if reserve_warning(**section, &q_reload, &q_warnings)
                != Some(AmmoReserveWarningType::Low)
            {
                commands.entity(readout).remove::<AmmoReadoutReserveFlash>();
                continue;
            }
            let drawn = *visibility == Visibility::Visible || (clustered && gate_open);
            if !drawn {
                continue;
            }
            *flash = AmmoReadoutReserveFlash::Running { started: now };
        }
        let Some(glow) = flash.glow(now) else {
            commands.entity(readout).remove::<AmmoReadoutReserveFlash>();
            continue;
        };
        for &child in children {
            if let Ok(mut color) = q_pips.get_mut(child) {
                color.0 = reserve_flash_color(color.0, glow);
            }
        }
    }
}

/// Write `rounds/capacity` onto each readout's debug number child and show it
/// while [`AmmoReadoutDebug`] is on. Debug-only: compiled out of release builds
/// so the exact count is never a gameplay affordance.
#[cfg(feature = "debug")]
fn drive_ammo_readout_numbers(
    debug: Res<AmmoReadoutDebug>,
    q_readouts: Query<(&AmmoReadoutSection, &Children), With<AmmoReadoutMarker>>,
    q_ammo: Query<&SectionAmmo>,
    mut q_number: Query<(&mut Text, &mut Visibility), With<AmmoReadoutNumber>>,
) {
    let number_visibility = if **debug {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };

    for (section, children) in &q_readouts {
        let Ok(ammo) = q_ammo.get(**section) else {
            continue;
        };
        for &child in children {
            if let Ok((mut text, mut visibility)) = q_number.get_mut(child) {
                let wanted = format!("{}/{}", ammo.rounds, ammo.capacity);
                if text.0 != wanted {
                    text.0 = wanted;
                }
                visibility.set_if_neq(number_visibility);
            }
        }
    }
}

/// Draws the diegetic per-weapon ammo gauges (turret ring, torpedo bar) on
/// each player weapon section that carries a finite [`SectionAmmo`], with a
/// incoming-batch pulse, a reserve flash and a debug-only numeric readout.
/// Registers the readout marker/kind/pip/cluster/flash types and the
/// `AmmoReserveCrossed` observer that arms the flash, runs
/// `sync_ammo_readouts`, `drive_ammo_readouts` then `drive_ammo_reserve_flash`
/// (chained) in PostUpdate before `ScreenIndicatorSystems` and
/// `cluster_ammo_readouts` after it;
/// under the `debug` feature also inits `AmmoReadoutDebug` and adds the
/// numeric driver.
#[derive(Default)]
pub struct AmmoReadoutPlugin;

impl Plugin for AmmoReadoutPlugin {
    fn build(&self, app: &mut App) {
        // Its pulse reads the presentation clock `NovaHudPlugin` advances.
        app.init_resource::<PresentationClock>();
        trace!("AmmoReadoutPlugin: build");

        app.register_type::<AmmoReadoutHudMarker>();
        app.register_type::<AmmoReadoutMarker>();
        app.register_type::<AmmoReadoutSection>();
        app.register_type::<AmmoReadoutKind>();
        app.register_type::<AmmoReadoutPip>();
        app.register_type::<AmmoReadoutPipFill>();
        app.register_type::<AmmoReadoutCluster>();
        app.register_type::<AmmoReadoutClustered>();
        app.register_type::<AmmoReadoutClusterBadge>();
        app.register_type::<AmmoReadoutReserveFlash>();
        app.add_observer(arm_ammo_reserve_flash);

        // Reconcile then light the chunks before the indicator projection
        // places the nodes.
        app.add_systems(
            PostUpdate,
            (
                sync_ammo_readouts,
                drive_ammo_readouts,
                drive_ammo_reserve_flash,
            )
                .chain()
                .before(ScreenIndicatorSystems),
        );
        // Clustering needs the screen positions, so it runs downstream of the
        // projection, in the same slot the tier/gate enforcement uses. Both
        // only ever hide, so their order against each other does not matter.
        app.add_systems(
            PostUpdate,
            cluster_ammo_readouts
                .after(ScreenIndicatorSystems)
                .before(bevy::ui::UiSystems::Layout),
        );
        // The contextual gate rides the normal HUD drivers: written in Update
        // from this frame's situations, enforced in PostUpdate by
        // `apply_hud_visibility` after the projection.
        app.add_systems(Update, sync_ammo_gate.in_set(super::NovaHudSystems));

        // The numeric readout is debug-only (never compiled into release): its
        // resource and driver live behind the `debug` feature.
        #[cfg(feature = "debug")]
        {
            app.init_resource::<AmmoReadoutDebug>();
            app.register_type::<AmmoReadoutDebug>();
            app.register_type::<AmmoReadoutNumber>();
            app.add_systems(
                PostUpdate,
                drive_ammo_readout_numbers
                    .after(drive_ammo_readouts)
                    .before(ScreenIndicatorSystems),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;
    use nova_gameplay::test_support::test_items;

    use super::*;

    /// The player ship, carrying a reserve for every weapon's reload.
    fn spawn_player(world: &mut World) -> Entity {
        let items = test_items();
        world
            .spawn((
                SpaceshipRootMarker,
                PlayerSpaceshipMarker,
                ShipInventory::new(
                    &items,
                    10_000_000,
                    [
                        (ItemRoleType::PdcRound.into(), 1000),
                        (ItemRoleType::RailSlug.into(), 10),
                        (ItemRoleType::Torpedo.into(), 10),
                    ],
                ),
            ))
            .id()
    }

    fn spawn_turret(world: &mut World, parent: Entity, ammo: Option<SectionAmmo>) -> Entity {
        let mut ec = world.spawn((TurretSectionMarker, ChildOf(parent)));
        if let Some(ammo) = ammo {
            ec.insert(ammo);
        }
        ec.id()
    }

    fn spawn_torpedo(world: &mut World, parent: Entity, ammo: Option<SectionAmmo>) -> Entity {
        let mut ec = world.spawn((TorpedoSectionMarker, ChildOf(parent)));
        if let Some(ammo) = ammo {
            ec.insert(ammo);
        }
        ec.id()
    }

    fn spawn_railgun(world: &mut World, parent: Entity, ammo: Option<SectionAmmo>) -> Entity {
        let mut ec = world.spawn((RailgunSectionMarker, ChildOf(parent)));
        if let Some(ammo) = ammo {
            ec.insert(ammo);
        }
        ec.id()
    }

    fn readout_sections(world: &mut World) -> Vec<Entity> {
        let mut sections: Vec<Entity> = world
            .query_filtered::<&AmmoReadoutSection, With<AmmoReadoutMarker>>()
            .iter(world)
            .map(|section| **section)
            .collect();
        sections.sort();
        sections
    }

    /// A placed gauge, as the projection would have left it: `AmmoReadoutMarker`
    /// with a laid-out box and a badge child.
    fn spawn_gauge(
        world: &mut World,
        kind: AmmoReadoutKind,
        left: f32,
        size: Vec2,
        ammo: SectionAmmo,
    ) -> Entity {
        let section = world.spawn(ammo).id();
        world
            .spawn((
                AmmoReadoutMarker,
                AmmoReadoutSection(section),
                kind,
                Node {
                    left: Val::Px(left),
                    top: Val::Px(100.0),
                    width: Val::Px(size.x),
                    height: Val::Px(size.y),
                    ..default()
                },
                Visibility::Visible,
                children![cluster_badge()],
            ))
            .id()
    }

    fn cluster_of(world: &World, gauge: Entity) -> Option<usize> {
        world.get::<AmmoReadoutCluster>(gauge).map(|count| **count)
    }

    fn badge_text(world: &mut World, gauge: Entity) -> String {
        let children: Vec<Entity> = world
            .get::<Children>(gauge)
            .map(|children| children.iter().collect())
            .unwrap_or_default();
        children
            .into_iter()
            .find_map(|child| {
                world
                    .get::<AmmoReadoutClusterBadge>(child)
                    .is_some()
                    .then(|| world.get::<Text>(child).expect("badge text").0.clone())
            })
            .expect("a badge child")
    }

    // -- clustering --

    #[test]
    fn crowded_gauges_of_one_kind_fold_into_the_emptiest() {
        let mut world = World::new();
        let full = spawn_gauge(
            &mut world,
            AmmoReadoutKind::Turret,
            100.0,
            Vec2::splat(RING_PX),
            SectionAmmo::new(200),
        );
        let nearly_dry = spawn_gauge(
            &mut world,
            AmmoReadoutKind::Turret,
            108.0,
            Vec2::splat(RING_PX),
            SectionAmmo {
                rounds: 10,
                ..SectionAmmo::new(200)
            },
        );

        world.run_system_once(cluster_ammo_readouts).unwrap();

        assert_eq!(
            cluster_of(&world, nearly_dry),
            Some(2),
            "the emptiest draws"
        );
        assert_eq!(
            world.get::<Visibility>(nearly_dry),
            Some(&Visibility::Visible)
        );
        assert_eq!(cluster_of(&world, full), None);
        assert_eq!(world.get::<Visibility>(full), Some(&Visibility::Hidden));
        assert!(world.get::<AmmoReadoutClustered>(full).is_some());
        assert_eq!(badge_text(&mut world, nearly_dry), "x2");
        assert_eq!(badge_text(&mut world, full), "");
    }

    #[test]
    fn gauges_with_room_between_them_each_keep_their_own() {
        let mut world = World::new();
        let near = spawn_gauge(
            &mut world,
            AmmoReadoutKind::Turret,
            100.0,
            Vec2::splat(RING_PX),
            SectionAmmo::new(200),
        );
        let far = spawn_gauge(
            &mut world,
            AmmoReadoutKind::Turret,
            400.0,
            Vec2::splat(RING_PX),
            SectionAmmo::new(200),
        );

        world.run_system_once(cluster_ammo_readouts).unwrap();

        assert_eq!(cluster_of(&world, near), None);
        assert_eq!(cluster_of(&world, far), None);
        assert_eq!(world.get::<Visibility>(near), Some(&Visibility::Visible));
        assert_eq!(world.get::<Visibility>(far), Some(&Visibility::Visible));
    }

    #[test]
    fn a_bar_never_folds_into_a_ring() {
        let mut world = World::new();
        let ring = spawn_gauge(
            &mut world,
            AmmoReadoutKind::Turret,
            100.0,
            Vec2::splat(RING_PX),
            SectionAmmo::new(200),
        );
        let bar = spawn_gauge(
            &mut world,
            AmmoReadoutKind::Torpedo,
            104.0,
            Vec2::new(BAR_PIP_W, BAR_PIP_H),
            SectionAmmo::new(4),
        );

        world.run_system_once(cluster_ammo_readouts).unwrap();

        assert_eq!(cluster_of(&world, ring), None);
        assert_eq!(cluster_of(&world, bar), None);
        assert_eq!(world.get::<Visibility>(bar), Some(&Visibility::Visible));
    }

    #[test]
    fn a_folded_gauge_holds_until_it_wins_back_real_room() {
        let mut world = World::new();
        let leader = spawn_gauge(
            &mut world,
            AmmoReadoutKind::Turret,
            100.0,
            Vec2::splat(RING_PX),
            SectionAmmo {
                rounds: 10,
                ..SectionAmmo::new(200)
            },
        );
        let follower = spawn_gauge(
            &mut world,
            AmmoReadoutKind::Turret,
            108.0,
            Vec2::splat(RING_PX),
            SectionAmmo::new(200),
        );
        world.run_system_once(cluster_ammo_readouts).unwrap();
        assert_eq!(cluster_of(&world, leader), Some(2));

        // Just past the join gap, still inside the release margin: the pair
        // holds instead of flickering apart.
        let drift = RING_PX + CLUSTER_GAP_PX + CLUSTER_RELEASE_PX * 0.5;
        world.get_mut::<Node>(follower).unwrap().left = Val::Px(100.0 + drift);
        world
            .get_mut::<Visibility>(follower)
            .unwrap()
            .clone_from(&Visibility::Visible);
        world.run_system_once(cluster_ammo_readouts).unwrap();
        assert_eq!(cluster_of(&world, leader), Some(2), "hysteresis holds");

        // Clear of the release margin: it stands on its own again.
        let clear = RING_PX + CLUSTER_GAP_PX + CLUSTER_RELEASE_PX + 2.0;
        world.get_mut::<Node>(follower).unwrap().left = Val::Px(100.0 + clear);
        world
            .get_mut::<Visibility>(follower)
            .unwrap()
            .clone_from(&Visibility::Visible);
        world.run_system_once(cluster_ammo_readouts).unwrap();
        assert_eq!(cluster_of(&world, leader), None);
        assert_eq!(cluster_of(&world, follower), None);
        assert!(world.get::<AmmoReadoutClustered>(follower).is_none());
        assert_eq!(badge_text(&mut world, leader), "");
    }

    // -- pure helper --

    #[test]
    fn turret_lit_segments_buckets_full_partial_empty() {
        assert_eq!(turret_lit_segments(0, 8), 0, "empty lights none");
        assert_eq!(turret_lit_segments(8, 8), RING_SEGMENTS, "full lights all");
        assert_eq!(turret_lit_segments(4, 8), 4, "half lights half");
        // Any remaining round lights at least one chunk, even far below 1/8.
        assert_eq!(turret_lit_segments(1, 100), 1, "one round still lit");
        // Degenerate zero-capacity magazine never divides by zero.
        assert_eq!(turret_lit_segments(0, 0), 0);
    }

    // -- reconcile --

    #[test]
    fn sync_spawns_one_readout_per_player_weapon_with_ammo() {
        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<PresentationClock>();
        world.init_resource::<ActiveUiTheme>();
        world.spawn(ammo_readout_hud());
        let player = spawn_player(&mut world);
        let turret = spawn_turret(&mut world, player, Some(SectionAmmo::new(8)));
        let torpedo = spawn_torpedo(&mut world, player, Some(SectionAmmo::new(4)));

        world.run_system_once(sync_ammo_readouts).unwrap();

        let mut expected = vec![turret, torpedo];
        expected.sort();
        assert_eq!(readout_sections(&mut world), expected);

        // Idempotent: a second pass adds nothing.
        world.run_system_once(sync_ammo_readouts).unwrap();
        assert_eq!(readout_sections(&mut world), expected);
    }

    #[test]
    fn sync_ignores_infinite_ammo_weapons() {
        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<PresentationClock>();
        world.init_resource::<ActiveUiTheme>();
        world.spawn(ammo_readout_hud());
        let player = spawn_player(&mut world);
        // No SectionAmmo == infinite ammo: no readout at all.
        spawn_turret(&mut world, player, None);
        let finite = spawn_torpedo(&mut world, player, Some(SectionAmmo::new(4)));

        world.run_system_once(sync_ammo_readouts).unwrap();

        assert_eq!(readout_sections(&mut world), vec![finite]);
    }

    #[test]
    fn sync_ignores_other_ships_weapons() {
        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<PresentationClock>();
        world.init_resource::<ActiveUiTheme>();
        world.spawn(ammo_readout_hud());
        spawn_player(&mut world);
        let enemy = world.spawn(SpaceshipRootMarker).id();
        spawn_turret(&mut world, enemy, Some(SectionAmmo::new(8)));

        world.run_system_once(sync_ammo_readouts).unwrap();

        assert!(readout_sections(&mut world).is_empty());
    }

    #[test]
    fn sync_despawns_readout_of_a_dead_weapon() {
        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<PresentationClock>();
        world.init_resource::<ActiveUiTheme>();
        world.spawn(ammo_readout_hud());
        let player = spawn_player(&mut world);
        let turret = spawn_turret(&mut world, player, Some(SectionAmmo::new(8)));
        let torpedo = spawn_torpedo(&mut world, player, Some(SectionAmmo::new(4)));
        world.run_system_once(sync_ammo_readouts).unwrap();

        world.despawn(turret);
        world.run_system_once(sync_ammo_readouts).unwrap();

        assert_eq!(readout_sections(&mut world), vec![torpedo]);
    }

    #[test]
    fn sync_despawns_readout_when_ammo_becomes_infinite() {
        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<PresentationClock>();
        world.init_resource::<ActiveUiTheme>();
        world.spawn(ammo_readout_hud());
        let player = spawn_player(&mut world);
        let turret = spawn_turret(&mut world, player, Some(SectionAmmo::new(8)));
        world.run_system_once(sync_ammo_readouts).unwrap();
        assert_eq!(readout_sections(&mut world), vec![turret]);

        // Dropping the component (a reload-to-infinite, say) removes the gauge.
        world.entity_mut(turret).remove::<SectionAmmo>();
        world.run_system_once(sync_ammo_readouts).unwrap();
        assert!(readout_sections(&mut world).is_empty());
    }

    // -- driver --

    /// Count lit pips (by color) among a readout's pip children.
    fn lit_pip_count(world: &mut World, section: Entity) -> usize {
        let readout = world
            .query_filtered::<(Entity, &AmmoReadoutSection), With<AmmoReadoutMarker>>()
            .iter(world)
            .find(|(_, s)| ***s == section)
            .map(|(entity, _)| entity)
            .expect("readout exists");
        let children: Vec<Entity> = world
            .entity(readout)
            .get::<Children>()
            .map(|children| children.iter().collect())
            .unwrap_or_default();
        children
            .into_iter()
            .filter_map(|child| world.entity(child).get::<BackgroundColor>().copied())
            // Lit pips carry LIT_ALPHA, dim pips DIM_ALPHA, regardless of the
            // per-type hue - count by alpha so this works for any ammo type.
            .filter(|color| color.0.alpha() > (LIT_ALPHA + DIM_ALPHA) / 2.0)
            .count()
    }

    /// The colour of a LIT pip in `section`'s readout (the first one found).
    fn lit_pip_color(world: &mut World, section: Entity) -> Option<Color> {
        let readout = world
            .query_filtered::<(Entity, &AmmoReadoutSection), With<AmmoReadoutMarker>>()
            .iter(world)
            .find(|(_, s)| ***s == section)
            .map(|(entity, _)| entity)?;
        let children: Vec<Entity> = world
            .entity(readout)
            .get::<Children>()
            .map(|children| children.iter().collect())
            .unwrap_or_default();
        children
            .into_iter()
            .filter_map(|child| world.entity(child).get::<BackgroundColor>().copied())
            .find(|color| color.0.alpha() > (LIT_ALPHA + DIM_ALPHA) / 2.0)
            .map(|color| color.0)
    }

    #[test]
    fn driver_lights_turret_chunks_by_fraction() {
        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<PresentationClock>();
        world.init_resource::<ActiveUiTheme>();
        world.spawn(ammo_readout_hud());
        let player = spawn_player(&mut world);
        let turret = spawn_turret(&mut world, player, Some(SectionAmmo::new(8)));
        world.run_system_once(sync_ammo_readouts).unwrap();

        // Full magazine: all segments lit.
        world.run_system_once(drive_ammo_readouts).unwrap();
        assert_eq!(lit_pip_count(&mut world, turret), RING_SEGMENTS);

        // Spend to half: half the ring.
        world
            .entity_mut(turret)
            .get_mut::<SectionAmmo>()
            .unwrap()
            .rounds = 4;
        world.run_system_once(drive_ammo_readouts).unwrap();
        assert_eq!(lit_pip_count(&mut world, turret), 4);

        // Empty: nothing lit.
        world
            .entity_mut(turret)
            .get_mut::<SectionAmmo>()
            .unwrap()
            .rounds = 0;
        world.run_system_once(drive_ammo_readouts).unwrap();
        assert_eq!(lit_pip_count(&mut world, turret), 0);
    }

    /// The lance gets a gauge like any other finite magazine, and it is the
    /// HUE that carries the message: one pip is one pip either way, so a bar
    /// in Explosive orange and a bar in Pierce blue is how the player tells a
    /// spent bay from a spent lance without counting anything.
    #[test]
    fn a_spent_lance_darkens_its_one_pierce_blue_pip() {
        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<PresentationClock>();
        world.init_resource::<ActiveUiTheme>();
        world.spawn(ammo_readout_hud());
        let player = spawn_player(&mut world);
        let lance = spawn_railgun(&mut world, player, Some(SectionAmmo::new(1)));
        world.run_system_once(sync_ammo_readouts).unwrap();

        assert_eq!(
            readout_sections(&mut world),
            vec![lance],
            "a lance with a finite magazine draws a readout"
        );

        world.run_system_once(drive_ammo_readouts).unwrap();
        assert_eq!(lit_pip_count(&mut world, lance), 1, "loaded");
        let lit = first_lit_pip_color(&mut world, lance);
        assert_eq!(
            lit,
            damage_type_color(DamageType::Pierce).with_alpha(LIT_ALPHA),
            "the slug is Pierce, and the gauge says so"
        );
        assert_ne!(
            lit,
            damage_type_color(DamageType::Explosive).with_alpha(LIT_ALPHA),
            "a lance must not read as a torpedo bay - the hue is the whole tell"
        );

        world
            .entity_mut(lance)
            .get_mut::<SectionAmmo>()
            .unwrap()
            .rounds = 0;
        world.run_system_once(drive_ammo_readouts).unwrap();
        assert_eq!(lit_pip_count(&mut world, lance), 0, "spent");
    }

    #[test]
    fn driver_lights_one_torpedo_pip_per_remaining_round() {
        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<PresentationClock>();
        world.init_resource::<ActiveUiTheme>();
        world.spawn(ammo_readout_hud());
        let player = spawn_player(&mut world);
        let torpedo = spawn_torpedo(&mut world, player, Some(SectionAmmo::new(4)));
        world.run_system_once(sync_ammo_readouts).unwrap();

        world.run_system_once(drive_ammo_readouts).unwrap();
        assert_eq!(lit_pip_count(&mut world, torpedo), 4);

        world
            .entity_mut(torpedo)
            .get_mut::<SectionAmmo>()
            .unwrap()
            .rounds = 1;
        world.run_system_once(drive_ammo_readouts).unwrap();
        assert_eq!(lit_pip_count(&mut world, torpedo), 1);
    }

    /// The color of the first lit pip of `section`'s readout.
    fn first_lit_pip_color(world: &mut World, section: Entity) -> Color {
        let readout = world
            .query_filtered::<(Entity, &AmmoReadoutSection), With<AmmoReadoutMarker>>()
            .iter(world)
            .find(|(_, s)| ***s == section)
            .map(|(entity, _)| entity)
            .expect("readout exists");
        let children: Vec<Entity> = world
            .entity(readout)
            .get::<Children>()
            .map(|children| children.iter().collect())
            .unwrap_or_default();
        children
            .into_iter()
            .filter_map(|child| world.entity(child).get::<BackgroundColor>().copied())
            .map(|c| c.0)
            .find(|c| c.alpha() > (LIT_ALPHA + DIM_ALPHA) / 2.0)
            .expect("at least one lit pip")
    }

    #[test]
    fn driver_colors_pips_by_loaded_ammo_type() {
        // The readout hue tracks the loaded round's DamageType: a turret loaded
        // with Pierce reads in the penetrator blue (differs from the Kinetic
        // amber), and a torpedo reads Explosive.
        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<PresentationClock>();
        world.init_resource::<ActiveUiTheme>();
        world.spawn(ammo_readout_hud());
        let player = spawn_player(&mut world);
        let turret = spawn_turret(&mut world, player, Some(SectionAmmo::new(8)));
        world.entity_mut(turret).insert(LoadedBullet {
            kind: DamageType::Pierce,
            damage: 5.0,
        });
        let torpedo = spawn_torpedo(&mut world, player, Some(SectionAmmo::new(4)));
        world.run_system_once(sync_ammo_readouts).unwrap();
        world.run_system_once(drive_ammo_readouts).unwrap();

        let turret_lit = first_lit_pip_color(&mut world, turret);
        assert_eq!(
            turret_lit,
            damage_type_color(DamageType::Pierce).with_alpha(LIT_ALPHA),
            "a Pierce-loaded turret reads in the penetrator hue"
        );
        assert_ne!(
            turret_lit,
            damage_type_color(DamageType::Kinetic).with_alpha(LIT_ALPHA),
            "Pierce must read differently from the Kinetic amber (the point of color-coding)"
        );

        // Torpedoes always detonate an Explosive blast, so their readout is
        // Explosive-colored even though they carry no LoadedBullet slot.
        assert_eq!(
            first_lit_pip_color(&mut world, torpedo),
            damage_type_color(DamageType::Explosive).with_alpha(LIT_ALPHA),
            "a torpedo bay reads Explosive"
        );
    }

    #[cfg(feature = "debug")]
    #[test]
    fn driver_debug_number_follows_the_toggle() {
        let mut world = World::new();
        world.init_resource::<AmmoReadoutDebug>();
        world.spawn(ammo_readout_hud());
        let player = spawn_player(&mut world);
        let turret = spawn_turret(&mut world, player, Some(SectionAmmo::new(8)));
        world.run_system_once(sync_ammo_readouts).unwrap();
        world
            .entity_mut(turret)
            .get_mut::<SectionAmmo>()
            .unwrap()
            .rounds = 5;

        // Debug off: the number is hidden.
        **world.resource_mut::<AmmoReadoutDebug>() = false;
        world.run_system_once(drive_ammo_readout_numbers).unwrap();
        let (text, visibility) = world
            .query_filtered::<(&Text, &Visibility), With<AmmoReadoutNumber>>()
            .single(&world)
            .unwrap();
        assert_eq!(text.0, "5/8");
        assert_eq!(*visibility, Visibility::Hidden);

        // Debug on: the number shows.
        **world.resource_mut::<AmmoReadoutDebug>() = true;
        world.run_system_once(drive_ammo_readout_numbers).unwrap();
        let visibility = world
            .query_filtered::<&Visibility, With<AmmoReadoutNumber>>()
            .single(&world)
            .unwrap();
        assert_eq!(*visibility, Visibility::Inherited);
    }

    // -- reload batch pulse --

    #[test]
    fn reload_alpha_brightens_with_progress_and_pulses() {
        let peak = RELOAD_PERIOD_SECS * 0.25;
        let trough = RELOAD_PERIOD_SECS * 0.75;
        assert!(reload_alpha(peak, 1.0) > reload_alpha(peak, 0.0));
        assert!(reload_alpha(peak, 0.5) > reload_alpha(trough, 0.5));
        assert!(reload_alpha(peak, 1.0) < (LIT_ALPHA + DIM_ALPHA) / 2.0);
    }

    /// Count pips rendered as incoming: brighter than missing, dimmer than live.
    fn reload_pip_count(world: &mut World, section: Entity) -> usize {
        let readout = world
            .query_filtered::<(Entity, &AmmoReadoutSection), With<AmmoReadoutMarker>>()
            .iter(world)
            .find(|(_, s)| ***s == section)
            .map(|(entity, _)| entity)
            .expect("readout exists");
        world
            .entity(readout)
            .get::<Children>()
            .map(|children| children.iter().collect::<Vec<_>>())
            .unwrap_or_default()
            .into_iter()
            .filter_map(|child| world.entity(child).get::<BackgroundColor>().copied())
            .filter(|color| {
                color.0.alpha() > DIM_ALPHA + 0.02
                    && color.0.alpha() < (LIT_ALPHA + DIM_ALPHA) / 2.0
            })
            .count()
    }

    fn reload_at(item: ItemDesignId, delay: f32, amount: u32, progress: f32) -> SectionReload {
        let mut reload = SectionReload::from_config(SectionReloadConfig { delay, amount }, item);
        reload.elapsed = delay * progress;
        reload
    }

    #[test]
    fn driver_pulses_only_the_next_pdc_batch() {
        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<PresentationClock>();
        world.init_resource::<ActiveUiTheme>();
        world.spawn(ammo_readout_hud());
        let player = spawn_player(&mut world);
        let turret = spawn_turret(&mut world, player, Some(SectionAmmo::new(500)));
        world
            .entity_mut(turret)
            .get_mut::<SectionAmmo>()
            .unwrap()
            .rounds = 0;
        world
            .entity_mut(turret)
            .insert(reload_at(ItemRoleType::PdcRound.into(), 3.0, 200, 0.5));
        world.run_system_once(sync_ammo_readouts).unwrap();
        world.run_system_once(drive_ammo_readouts).unwrap();

        assert_eq!(lit_pip_count(&mut world, turret), 0);
        assert_eq!(
            reload_pip_count(&mut world, turret),
            3,
            "200 of 500 previews three coarse ring segments"
        );

        // A short reserve previews only what it can load; an empty one
        // previews nothing.
        let items = test_items();
        world.entity_mut(player).insert(ShipInventory::new(
            &items,
            10_000_000,
            [(ItemRoleType::PdcRound.into(), 50)],
        ));
        world.run_system_once(drive_ammo_readouts).unwrap();
        assert_eq!(
            reload_pip_count(&mut world, turret),
            turret_lit_segments(50, 500)
        );
        world
            .entity_mut(player)
            .insert(ShipInventory::new(&items, 10_000_000, []));
        world.run_system_once(drive_ammo_readouts).unwrap();
        assert_eq!(reload_pip_count(&mut world, turret), 0);

        world.entity_mut(turret).remove::<SectionReload>();
        world.run_system_once(drive_ammo_readouts).unwrap();
        assert_eq!(reload_pip_count(&mut world, turret), 0);
    }

    #[test]
    fn driver_pulses_one_incoming_torpedo_above_live_rounds() {
        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<PresentationClock>();
        world.init_resource::<ActiveUiTheme>();
        world.spawn(ammo_readout_hud());
        let player = spawn_player(&mut world);
        let torpedo = spawn_torpedo(&mut world, player, Some(SectionAmmo::new(4)));
        world
            .entity_mut(torpedo)
            .get_mut::<SectionAmmo>()
            .unwrap()
            .rounds = 1;
        world
            .entity_mut(torpedo)
            .insert(reload_at(ItemRoleType::Torpedo.into(), 10.0, 1, 0.5));
        world.run_system_once(sync_ammo_readouts).unwrap();
        world.run_system_once(drive_ammo_readouts).unwrap();

        assert_eq!(lit_pip_count(&mut world, torpedo), 1);
        assert_eq!(reload_pip_count(&mut world, torpedo), 1);
    }

    /// A nearly-dry group goes AMBER and breathes (demo 2
    /// `.grp.low`), while a healthy group keeps its damage-type hue. Without
    /// this the only "you are out" signal was counting dark pips.
    #[test]
    fn driver_warns_amber_on_a_nearly_dry_group() {
        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<PresentationClock>();
        world.init_resource::<ActiveUiTheme>();
        world.spawn(ammo_readout_hud());
        let player = spawn_player(&mut world);
        let turret = spawn_turret(&mut world, player, Some(SectionAmmo::new(8)));
        world.run_system_once(sync_ammo_readouts).unwrap();

        // Healthy magazine: the damage-type hue, no warning.
        world.run_system_once(drive_ammo_readouts).unwrap();
        let healthy = lit_pip_color(&mut world, turret).expect("a lit pip");
        assert_ne!(
            healthy.to_srgba().to_vec3(),
            ActiveUiTheme::default()
                .color(UiColorType::Accent)
                .to_srgba()
                .to_vec3(),
            "a full magazine does not nag"
        );

        // Down to a quarter: amber.
        world
            .entity_mut(turret)
            .get_mut::<SectionAmmo>()
            .unwrap()
            .rounds = 2;
        world.run_system_once(drive_ammo_readouts).unwrap();
        let low = lit_pip_color(&mut world, turret).expect("a lit pip");
        assert_eq!(
            low.to_srgba().to_vec3(),
            ActiveUiTheme::default()
                .color(UiColorType::Accent)
                .to_srgba()
                .to_vec3(),
            "a nearly-dry group warns in amber"
        );
        assert_eq!(
            lit_pip_count(&mut world, turret),
            2,
            "the warn state does not change WHICH pips are lit"
        );

        // The warn state actually breathes: the alpha moves across the cycle
        // (a flat pulse would be dead code), and never drops out of `lit`.
        let alphas: Vec<f32> = (0..=8)
            .map(|i| warn_alpha(i as f32 * WARN_PERIOD_SECS / 8.0))
            .collect();
        let (min, max) = alphas
            .iter()
            .fold((f32::MAX, f32::MIN), |(lo, hi), &a| (lo.min(a), hi.max(a)));
        assert!(max - min > 0.2, "the warn breath sweeps its band");
        assert!(
            min > (LIT_ALPHA + DIM_ALPHA) / 2.0,
            "a warning pip stays clearly lit at every phase"
        );

        // A group that is rearming is NOT warned - its incoming batch already
        // communicates recovery.
        let torpedo = spawn_torpedo(&mut world, player, Some(SectionAmmo::new(4)));
        world
            .entity_mut(torpedo)
            .get_mut::<SectionAmmo>()
            .unwrap()
            .rounds = 1;
        world
            .entity_mut(torpedo)
            .insert(reload_at(ItemRoleType::Torpedo.into(), 4.0, 1, 0.5));
        world.run_system_once(sync_ammo_readouts).unwrap();
        world.run_system_once(drive_ammo_readouts).unwrap();
        let reloading = lit_pip_color(&mut world, torpedo).expect("a lit pip");
        assert_ne!(
            reloading.to_srgba().to_vec3(),
            ActiveUiTheme::default()
                .color(UiColorType::Accent)
                .to_srgba()
                .to_vec3(),
            "a rearming group shows its batch pulse, not the warning"
        );
    }

    #[test]
    fn driver_at_rest_reload_is_identical_to_no_reload() {
        // A full magazine that carries a SectionReload is not reloading, so the
        // gauge is byte-identical to the shipped steady rendering (no regression
        // to loaded-type/count).
        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<PresentationClock>();
        world.init_resource::<ActiveUiTheme>();
        world.spawn(ammo_readout_hud());
        let player = spawn_player(&mut world);
        let turret = spawn_turret(&mut world, player, Some(SectionAmmo::new(8)));
        world
            .entity_mut(turret)
            .insert(reload_at(ItemRoleType::PdcRound.into(), 2.0, 8, 0.0));
        world.run_system_once(sync_ammo_readouts).unwrap();
        world.run_system_once(drive_ammo_readouts).unwrap();

        assert_eq!(
            lit_pip_count(&mut world, turret),
            RING_SEGMENTS,
            "full mag all lit"
        );
        assert_eq!(
            reload_pip_count(&mut world, turret),
            0,
            "a rested reload pulses nothing"
        );
    }

    /// The height of the reload column in `section`'s FIRST bar pip, as a
    /// percentage. `None` when that pip carries no column (a ring segment).
    fn fill_percent(world: &mut World, section: Entity) -> Option<f32> {
        let readout = world
            .query_filtered::<(Entity, &AmmoReadoutSection), With<AmmoReadoutMarker>>()
            .iter(world)
            .find(|(_, s)| ***s == section)
            .map(|(entity, _)| entity)
            .expect("readout exists");
        let pips: Vec<Entity> = world
            .entity(readout)
            .get::<Children>()
            .map(|children| children.iter().collect())
            .unwrap_or_default();
        let fills: Vec<Entity> = pips
            .into_iter()
            .filter(|pip| world.entity(*pip).contains::<AmmoReadoutPip>())
            .filter_map(|pip| world.entity(pip).get::<Children>().map(Children::iter))
            .flatten()
            .filter(|child| world.entity(*child).contains::<AmmoReadoutPipFill>())
            .collect();
        let fill = *fills.first()?;
        match world.entity(fill).get::<Node>()?.height {
            Val::Percent(percent) => Some(percent),
            other => panic!("the reload column must be a percentage, not {other:?}"),
        }
    }

    /// The lance is one pip and a twelve-second wait, so the pulse alone said
    /// only "something is coming". The column says how much of the wait is
    /// gone, which is most of what the weapon feels like.
    #[test]
    fn a_reloading_lance_fills_its_one_pip_as_the_wait_runs() {
        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<PresentationClock>();
        world.init_resource::<ActiveUiTheme>();
        world.spawn(ammo_readout_hud());
        let player = spawn_player(&mut world);
        let lance = spawn_railgun(&mut world, player, Some(SectionAmmo::new(1)));
        world
            .entity_mut(lance)
            .get_mut::<SectionAmmo>()
            .unwrap()
            .rounds = 0;
        world
            .entity_mut(lance)
            .insert(reload_at(ItemRoleType::RailSlug.into(), 12.0, 1, 0.25));
        world.run_system_once(sync_ammo_readouts).unwrap();
        world.run_system_once(drive_ammo_readouts).unwrap();

        assert_eq!(
            fill_percent(&mut world, lance),
            Some(25.0),
            "a quarter of the wait is a quarter of the pip"
        );

        world
            .entity_mut(lance)
            .insert(reload_at(ItemRoleType::RailSlug.into(), 12.0, 1, 0.75));
        world.run_system_once(drive_ammo_readouts).unwrap();
        assert_eq!(
            fill_percent(&mut world, lance),
            Some(75.0),
            "the column tracks the wait, not the pulse"
        );

        world.entity_mut(lance).remove::<SectionReload>();
        world
            .entity_mut(lance)
            .get_mut::<SectionAmmo>()
            .unwrap()
            .rounds = 1;
        world.run_system_once(drive_ammo_readouts).unwrap();
        assert_eq!(
            fill_percent(&mut world, lance),
            Some(0.0),
            "a loaded lance shows no column at all"
        );
        assert_eq!(lit_pip_count(&mut world, lance), 1, "and reads as loaded");
    }

    /// A live round is a solid pip. A column is not one, at any height, or the
    /// gauge would tell you a shell is back before it is.
    #[test]
    fn the_reload_column_sits_between_the_pulse_and_a_live_round() {
        const {
            assert!(
                RELOAD_ALPHA_END.1 < RELOAD_FILL_ALPHA,
                "the column must read against the pulse it fills"
            );
            assert!(
                RELOAD_FILL_ALPHA < LIT_ALPHA,
                "a full column must still not read as a loaded round"
            );
        }
    }

    /// A ring segment previews a batch of two hundred rounds, not a moment
    /// worth counting down, so the turret gauge is unchanged.
    #[test]
    fn a_turret_ring_segment_carries_no_reload_column() {
        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<PresentationClock>();
        world.init_resource::<ActiveUiTheme>();
        world.spawn(ammo_readout_hud());
        let player = spawn_player(&mut world);
        let turret = spawn_turret(&mut world, player, Some(SectionAmmo::new(500)));
        world
            .entity_mut(turret)
            .get_mut::<SectionAmmo>()
            .unwrap()
            .rounds = 0;
        world
            .entity_mut(turret)
            .insert(reload_at(ItemRoleType::PdcRound.into(), 3.0, 200, 0.5));
        world.run_system_once(sync_ammo_readouts).unwrap();
        world.run_system_once(drive_ammo_readouts).unwrap();

        assert_eq!(fill_percent(&mut world, turret), None);
        assert_eq!(
            reload_pip_count(&mut world, turret),
            3,
            "the ring still previews its incoming batch by pulsing"
        );
    }

    // -- contextual gate --

    fn gate(world: &mut World) -> bool {
        world
            .query_filtered::<&HudContextGate, With<AmmoReadoutHudMarker>>()
            .single(world)
            .expect("one ammo layer")
            .0
    }

    /// The situation drives the gate BOTH ways: gauges appear while the weapons
    /// are hot and go away again when the safety goes back on.
    #[test]
    fn the_ammo_gate_opens_on_weapons_hot_and_shuts_again() {
        let mut world = World::new();
        world.init_resource::<HudSituations>();
        world.spawn(ammo_readout_hud());
        assert!(
            !gate(&mut world),
            "idle cruise keeps the gauges out of sight"
        );

        world.resource_mut::<HudSituations>().weapons_hot = true;
        world.run_system_once(sync_ammo_gate).unwrap();
        assert!(gate(&mut world), "weapons hot shows the gauges");

        world.resource_mut::<HudSituations>().weapons_hot = false;
        world.run_system_once(sync_ammo_gate).unwrap();
        assert!(!gate(&mut world), "safety back on hides them again");
    }

    /// The gauge wiring as the plugins register it, on a 100 ms clock: the
    /// situation sense, the gate, the reconciler and pip driver, the real
    /// projection, the clustering pass and the central enforcement. Returns
    /// the app, the player ship and its one turret, which projects on screen.
    fn gauge_app() -> (App, Entity, Entity) {
        use bevy::{
            camera::{ComputedCameraValues, RenderTargetInfo},
            state::app::StatesPlugin,
            time::TimeUpdateStrategy,
        };

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, TransformPlugin, StatesPlugin));
        app.insert_resource(TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_millis(100),
        ));
        app.init_state::<nova_gameplay::GameStates>();
        // `apply_hud_visibility` reads the pause axis.
        app.init_state::<nova_gameplay::PauseStates>();
        app.init_resource::<HudVisibility>();
        app.init_resource::<HudSituations>();
        app.init_resource::<ActiveUiTheme>();
        // `UiPlugin` owns the scale in the game; this rig has no UI stack.
        app.init_resource::<UiScale>();
        // `NovaHudPlugin` advances the pulse clock in the game.
        app.add_systems(
            PreUpdate,
            nova_gameplay::prelude::advance_presentation_clock,
        );
        // The same registrations as `NovaHudPlugin`, which also drags in
        // assets and materials.
        app.add_systems(
            Update,
            crate::situation::sense_hud_situations
                .in_set(HudSituationSensingSystems)
                .before(NovaHudSystems),
        );
        app.add_plugins((ScreenIndicatorPlugin, AmmoReadoutPlugin));
        app.add_systems(
            PostUpdate,
            crate::apply_hud_visibility
                .after(ScreenIndicatorSystems)
                .before(bevy::ui::UiSystems::Layout),
        );

        let world = app.world_mut();
        // 800x600, 90 degree vertical fov, at the origin looking down -Z.
        world.spawn((
            Transform::IDENTITY,
            Camera {
                computed: ComputedCameraValues {
                    clip_from_view: bevy::math::proj::perspective_infinite_reverse(
                        FRAC_PI_2,
                        800.0 / 600.0,
                        0.1,
                    ),
                    target_info: Some(RenderTargetInfo {
                        physical_size: UVec2::new(800, 600),
                        scale_factor: 1.0,
                    }),
                    ..default()
                },
                ..default()
            },
            ScreenIndicatorCamera,
        ));
        let player = spawn_player(world);
        world.entity_mut(player).insert((
            Transform::from_xyz(0.0, 0.0, -10.0),
            TravelLock(None),
            CombatLock(None),
            WeaponsHot(false),
        ));
        let turret = spawn_turret(world, player, Some(SectionAmmo::new(8)));
        world.entity_mut(turret).insert(Transform::IDENTITY);
        world.spawn((HudTier::Instrument, ammo_readout_hud()));
        // `ManualDuration` gives the first update a zero delta.
        app.update();
        (app, player, turret)
    }

    /// What the last frame left on the gauge of `section`.
    fn gauge_visibility(app: &mut App, section: Entity) -> Visibility {
        let world = app.world_mut();
        world
            .query_filtered::<(&AmmoReadoutSection, &Visibility), With<AmmoReadoutMarker>>()
            .iter(world)
            .find(|(readout, _)| ***readout == section)
            .map(|(_, visibility)| *visibility)
            .expect("the section has a gauge")
    }

    /// Run `frames` updates and require the gauge of `section` to be drawn, or
    /// not drawn, at the end of EVERY one of them.
    fn hold_gauge(app: &mut App, section: Entity, frames: usize, shown: bool, state: &str) {
        let want = if shown {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        for frame in 0..frames {
            app.update();
            assert_eq!(
                gauge_visibility(app, section),
                want,
                "{state}: frame {frame}"
            );
        }
    }

    /// The reported failure: the gauges came up in normal flight whenever a
    /// magazine was low, empty or reloading, and breathed or pulsed there.
    /// They are a combat instrument. They show in combat mode (weapons hot) or
    /// under a combat lock, and at no other time; magazine state changes how a
    /// shown gauge is painted, never whether it is shown.
    #[test]
    fn the_ammo_gauges_show_only_in_combat_mode_or_under_a_combat_lock() {
        const FRAMES: usize = 6;
        let (mut app, player, turret) = gauge_app();
        let target = app.world_mut().spawn_empty().id();
        let set_rounds = |app: &mut App, rounds: u32| {
            app.world_mut()
                .get_mut::<SectionAmmo>(turret)
                .unwrap()
                .rounds = rounds;
        };

        // Normal flight, no lock: hidden from the frame the gauge spawns,
        // whatever the magazine holds.
        assert_eq!(
            gauge_visibility(&mut app, turret),
            Visibility::Hidden,
            "normal flight, full: the spawn frame"
        );
        hold_gauge(&mut app, turret, FRAMES, false, "normal flight, full");
        set_rounds(&mut app, 2);
        hold_gauge(&mut app, turret, FRAMES, false, "normal flight, low");
        set_rounds(&mut app, 0);
        hold_gauge(&mut app, turret, FRAMES, false, "normal flight, empty");
        app.world_mut().entity_mut(turret).insert(reload_at(
            ItemRoleType::PdcRound.into(),
            3.0,
            4,
            0.5,
        ));
        hold_gauge(&mut app, turret, FRAMES, false, "normal flight, reloading");
        app.world_mut().entity_mut(turret).remove::<SectionReload>();
        set_rounds(&mut app, 2);

        // A travel lock is navigation, not combat.
        app.world_mut()
            .entity_mut(player)
            .insert(TravelLock(Some(target)));
        hold_gauge(&mut app, turret, FRAMES, false, "travel lock only, low");

        // Combat mode: shown on every frame, and the low group still breathes.
        app.world_mut().entity_mut(player).insert(WeaponsHot(true));
        let mut alphas = Vec::new();
        for _ in 0..FRAMES {
            hold_gauge(&mut app, turret, 1, true, "combat mode, low");
            let lit = lit_pip_color(app.world_mut(), turret).expect("a lit pip");
            alphas.push(lit.alpha());
        }
        let (min, max) = alphas
            .iter()
            .fold((f32::MAX, f32::MIN), |(lo, hi), &a| (lo.min(a), hi.max(a)));
        assert!(
            max - min > 0.05,
            "the low-ammo breath still runs in combat: {alphas:?}"
        );

        // Leaving combat mode hides the gauge on that frame, travel lock or
        // not, and it stays hidden.
        app.world_mut().entity_mut(player).insert(WeaponsHot(false));
        hold_gauge(&mut app, turret, FRAMES, false, "combat mode left, low");

        // A combat lock alone shows it, before the safety follows the lock.
        app.world_mut()
            .entity_mut(player)
            .insert(CombatLock(Some(target)));
        hold_gauge(&mut app, turret, FRAMES, true, "combat lock only, low");
        app.world_mut().entity_mut(player).insert(CombatLock(None));
        hold_gauge(&mut app, turret, FRAMES, false, "combat lock cleared, low");

        // Repeated transitions land on their own frame every time.
        for _ in 0..4 {
            app.world_mut().entity_mut(player).insert(WeaponsHot(true));
            hold_gauge(&mut app, turret, 1, true, "combat mode again");
            app.world_mut().entity_mut(player).insert(WeaponsHot(false));
            hold_gauge(&mut app, turret, 1, false, "combat mode left again");
        }
    }

    // -- reserve flash --

    /// The gauge rig with the reserve tracker wired in and the turret drawing
    /// on the hold: an 8-round magazine, so the LOW line is 8 PDC rounds.
    fn reserve_app() -> (App, Entity, Entity) {
        let (mut app, player, turret) = gauge_app();
        app.add_systems(
            Update,
            nova_ship::sections::ammo_warning::track_player_ammo_reserve.before(NovaHudSystems),
        );
        app.world_mut().entity_mut(turret).insert(reload_at(
            ItemRoleType::PdcRound.into(),
            3.0,
            8,
            0.0,
        ));
        set_reserve(&mut app, player, 1000);
        app.update();
        (app, player, turret)
    }

    fn set_reserve(app: &mut App, player: Entity, rounds: u32) {
        let items = test_items();
        // An empty hold has no stack at all: a zero stack is refused.
        let stacks = (rounds > 0).then(|| (ItemRoleType::PdcRound.into(), rounds));
        app.world_mut()
            .entity_mut(player)
            .insert(ShipInventory::new(&items, 10_000_000, stacks));
    }

    fn set_hot(app: &mut App, player: Entity, hot: bool) {
        app.world_mut().entity_mut(player).insert(WeaponsHot(hot));
    }

    fn gauge_of(app: &mut App, section: Entity) -> Entity {
        let world = app.world_mut();
        world
            .query_filtered::<(Entity, &AmmoReadoutSection), With<AmmoReadoutMarker>>()
            .iter(world)
            .find(|(_, readout)| ***readout == section)
            .map(|(entity, _)| entity)
            .expect("the section has a gauge")
    }

    /// The colour of every pip of `section`'s gauge, in pip order.
    fn pip_colors(app: &mut App, section: Entity) -> Vec<Color> {
        let gauge = gauge_of(app, section);
        let world = app.world_mut();
        let mut pips: Vec<(usize, Color)> = world
            .get::<Children>(gauge)
            .map(|children| children.iter().collect::<Vec<_>>())
            .unwrap_or_default()
            .into_iter()
            .filter_map(|child| {
                let pip = world.get::<AmmoReadoutPip>(child)?;
                Some((**pip, world.get::<BackgroundColor>(child)?.0))
            })
            .collect();
        pips.sort_by_key(|(index, _)| *index);
        pips.into_iter().map(|(_, color)| color).collect()
    }

    /// Run `frames` updates and count the frames on which `section`'s gauge
    /// differs from `steady`.
    fn flashing_frames(app: &mut App, section: Entity, steady: &[Color], frames: usize) -> usize {
        (0..frames)
            .filter(|_| {
                app.update();
                pip_colors(app, section) != steady
            })
            .count()
    }

    /// The text a player can read on or around `section`'s gauge: every
    /// child `Text` that is not hidden and not blank.
    fn gauge_text(app: &mut App, section: Entity) -> Vec<String> {
        let gauge = gauge_of(app, section);
        let world = app.world_mut();
        world
            .get::<Children>(gauge)
            .map(|children| children.iter().collect::<Vec<_>>())
            .unwrap_or_default()
            .into_iter()
            .filter(|child| world.get::<Visibility>(*child) != Some(&Visibility::Hidden))
            .filter_map(|child| world.get::<Text>(child).map(|text| text.0.clone()))
            .filter(|text| !text.is_empty())
            .collect()
    }

    /// Owner call: the reserve is not spelled out on the gauge. LOW is a
    /// flash, DRY is the magazine running dark.
    #[test]
    fn a_reserve_warned_gauge_carries_no_text() {
        let (mut app, player, turret) = reserve_app();
        set_hot(&mut app, player, true);
        for reserve in [5, 0] {
            set_reserve(&mut app, player, reserve);
            for frame in 0..20 {
                app.update();
                assert_eq!(
                    gauge_text(&mut app, turret),
                    Vec::<String>::new(),
                    "reserve {reserve}: frame {frame}"
                );
            }
        }
    }

    /// The crossing into LOW is news: the drawn gauge brightens in its own hue
    /// for a moment, then goes back to exactly what it showed before.
    #[test]
    fn the_gauge_flashes_once_when_its_reserve_crosses_into_low_and_stops() {
        let (mut app, player, turret) = reserve_app();
        set_hot(&mut app, player, true);
        app.update();
        let steady = pip_colors(&mut app, turret);
        assert_eq!(
            flashing_frames(&mut app, turret, &steady, 10),
            0,
            "a reserve over the line does not flash"
        );

        set_reserve(&mut app, player, 5);
        let mut flashed = 0;
        for _ in 0..20 {
            app.update();
            let colors = pip_colors(&mut app, turret);
            if colors == steady {
                continue;
            }
            flashed += 1;
            for (lit, rest) in colors.iter().zip(&steady) {
                let (lit, rest) = (Hsla::from(*lit), Hsla::from(*rest));
                assert!(
                    (lit.hue - rest.hue).abs() < 0.5,
                    "the flash keeps the hue: {lit:?} vs {rest:?}"
                );
                assert!(
                    lit.lightness >= rest.lightness && lit.alpha >= rest.alpha,
                    "the flash only brightens: {lit:?} vs {rest:?}"
                );
            }
        }
        assert!(
            flashed >= 3,
            "the crossing flashes the gauge: {flashed} frames"
        );

        assert_eq!(
            flashing_frames(&mut app, turret, &steady, 30),
            0,
            "the flash ends and does not loop"
        );
        let gauge = gauge_of(&mut app, turret);
        assert!(
            app.world().get::<AmmoReadoutReserveFlash>(gauge).is_none(),
            "a finished flash leaves the gauge"
        );
    }

    /// Once per crossing, as the notice: a reserve that stays LOW, or goes on
    /// to DRY, does not flash again. Buying back over the line re-arms it.
    #[test]
    fn the_gauge_does_not_flash_again_until_the_reserve_recovers_and_crosses_again() {
        let (mut app, player, turret) = reserve_app();
        set_hot(&mut app, player, true);
        app.update();
        let steady = pip_colors(&mut app, turret);
        set_reserve(&mut app, player, 5);
        assert!(flashing_frames(&mut app, turret, &steady, 20) > 0);

        set_reserve(&mut app, player, 3);
        assert_eq!(
            flashing_frames(&mut app, turret, &steady, 30),
            0,
            "still LOW is not news"
        );
        set_reserve(&mut app, player, 0);
        assert_eq!(
            flashing_frames(&mut app, turret, &steady, 30),
            0,
            "DRY adds no cue"
        );
        set_reserve(&mut app, player, 20);
        assert_eq!(flashing_frames(&mut app, turret, &steady, 10), 0);

        set_reserve(&mut app, player, 5);
        assert!(
            flashing_frames(&mut app, turret, &steady, 20) > 0,
            "a restock re-arms the flash"
        );
    }

    /// Reloads run off the trigger with the weapons cold, so a reserve
    /// usually crosses the line while the gauges are shut. The flash waits
    /// for the next time the gauge is drawn, plays once, and is dropped if
    /// the reserve recovered first.
    #[test]
    fn a_low_crossing_behind_a_shut_gate_flashes_when_the_gauge_next_opens() {
        let (mut app, player, turret) = reserve_app();
        app.update();
        let steady = pip_colors(&mut app, turret);

        set_reserve(&mut app, player, 5);
        hold_gauge(&mut app, turret, 30, false, "crossed with the gauges shut");
        set_hot(&mut app, player, true);
        assert!(
            flashing_frames(&mut app, turret, &steady, 20) > 0,
            "the first open after the crossing flashes"
        );
        assert_eq!(flashing_frames(&mut app, turret, &steady, 10), 0);

        set_hot(&mut app, player, false);
        hold_gauge(&mut app, turret, 5, false, "shut again");
        set_hot(&mut app, player, true);
        assert_eq!(
            flashing_frames(&mut app, turret, &steady, 30),
            0,
            "the next open does not flash again"
        );

        // Crossed and recovered while shut: nothing left to say.
        set_hot(&mut app, player, false);
        set_reserve(&mut app, player, 20);
        hold_gauge(&mut app, turret, 3, false, "restocked while shut");
        set_reserve(&mut app, player, 5);
        hold_gauge(&mut app, turret, 3, false, "crossed while shut");
        set_reserve(&mut app, player, 20);
        hold_gauge(&mut app, turret, 3, false, "recovered while shut");
        set_hot(&mut app, player, true);
        assert_eq!(
            flashing_frames(&mut app, turret, &steady, 30),
            0,
            "a crossing the reserve already undid does not flash"
        );
    }
}
