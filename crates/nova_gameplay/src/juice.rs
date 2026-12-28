//! Nova's combat juice: moment-to-moment feedback when a shot lands or a target
//! dies. Two effects (camera shake and a spark burst), both driven off the same
//! existing seams the audio layer uses so no gameplay system has to know about
//! them:
//!
//! - damage applied to a target -> a small camera-shake kick + a spark burst
//!   (`On<HealthApplyDamage>`, at the struck collider's origin); a rock body is
//!   cued from its contact instead (`On<SurfaceImpact>`);
//! - a section/asteroid destroyed or a torpedo detonating -> a big camera-shake
//!   kick + a bigger burst (`On<Add<IntegrityDestroyMarker>>`);
//! - the player's torpedo getting the kill -> the camera held at a trauma
//!   floor, unattenuated (`On<PlayerKillConfirmed>`).
//!
//! **Camera shake** reuses the generic trauma model from [`shake`](crate::shake)
//! ([`CameraShakePlugin`]): it is drift-free (offset is un-applied and re-applied
//! around the base-writing driver) and already orders itself around the chase
//! camera. This module only *feeds* it trauma; `ensure_camera_shake` attaches a
//! [`CameraShake`] (configured from [`JuiceSettings`]) to the gameplay camera.
//!
//! **The impact burst** is an [`ImpactSparks`] request, which
//! [`impact_spark`](crate::impact_spark) answers with a handful of short-lived
//! incandescent streaks. What used to stand here was an expanding camera-facing
//! gizmo ring, drawn immediate-mode for zero entity churn - cheap, and the most
//! seen and least believable effect in a fight. A ring is a diagram of a hit.
//! Sparks are the hit.
//!
//! This module decides WHETHER a burst happens and how big; the spark module
//! decides what one looks like. Everything below the split - the throttle, the
//! distance falloff, the settings toggle - is inherited by whatever replaces
//! the look.
//!
//! Both effects are **distance-attenuated** from the gameplay camera (the one
//! carrying `SfxListenerMarker`, shared with the audio layer; the trauma
//! impulse and the spark count both scale with the falloff) and **throttled per
//! STRUCTURE**, on the audio layer's own [`CueGroup`]: a blast that damages a
//! dozen colliders of one ship in a single frame collapses to one kick and one
//! burst, a capital shedding two hundred sections at once is one collapse
//! rather than two dozen kicks, and a distant event kicks weaker and throws
//! fewer sparks than one in your face. Every tunable
//! lives on the [`JuiceSettings`] resource (with per-effect enable toggles and a
//! master switch) so a settings menu can bind to it later. All the math a headless
//! run cannot exercise (the rendering) is pushed into pure helpers that are
//! unit-tested.

use avian3d::prelude::{ComputedCenterOfMass, RigidBody};
use bevy::prelude::*;
use nova_sound::{cue_group, prelude::SfxListenerMarker, CueGroup, CueThrottle};

use crate::prelude::*;

/// The shake and spark settings, `JuiceSettings` and `NovaJuicePlugin`.
pub mod prelude {
    pub use super::{
        JuiceSettings, JuiceThrottle, JuiceThrottleKey, NovaJuicePlugin, PlayerKillConfirmed,
        QuietDestroyMarker, ShakeSettings, SparkSettings,
    };
}

/// Minimum seconds between successive impact / destruction juice events per cell.
/// Without this a single blast's many-collider damage burst would stack a dozen
/// identical kicks (saturating trauma instantly) and a dozen overlapping bursts.
/// A dying multi-section ship marks every section in one frame, so destruction is
/// throttled too, just a touch looser so genuinely separate kills still each read.
const IMPACT_MIN_INTERVAL: f32 = 0.04;
const DESTROY_MIN_INTERVAL: f32 = 0.06;

/// Drop throttle keys not touched within this many seconds, so the map stays
/// bounded as combat moves through new bodies and cells (mirrors the audio
/// throttle).
const JUICE_THROTTLE_PRUNE_WINDOW: f32 = 2.0;

/// Which kind of juice event this is, selecting its trauma from
/// [`ShakeSettings`] and its spark count from [`SparkSettings`].
#[derive(Clone, Copy, PartialEq, Eq, Debug, Reflect)]
pub enum JuiceEventKind {
    /// Damage landed on a still-living target.
    Impact,
    /// A target was destroyed / a torpedo detonated.
    Destroy,
}

/// Marks a destructible whose destruction throws no destroy juice and plays no
/// destroy sound: no spark burst, no camera kick, no explosion cue.
///
/// For a body whose death has its own look and sound. A torpedo's controller
/// and thruster sections carry it, because a torpedo that dies is a dud or an
/// intercept, and `nova_ship` presents each of those itself. The generic
/// orange burst on top of either told the player nothing about which one it
/// was, and the explosion cue found the warhead's `detonation_sound` on the
/// torpedo above the section, so a dud boomed like a hit.
#[derive(Component, Clone, Copy, Debug, Default, Reflect)]
#[reflect(Component)]
pub struct QuietDestroyMarker;

/// The player's ship got the kill: a hull its fire damaged was defeated
/// (destroyed or neutralized) inside the kill-credit window.
///
/// Fired once per defeated hull by `nova_ship`'s kill credit. Declared here,
/// below every consumer, so the juice, the audio and the achievement layers
/// can all answer it.
#[derive(Event, Clone, Copy, Debug)]
pub struct PlayerKillConfirmed {
    /// The defeated hull's root.
    pub ship: Entity,
    /// Where the defeated hull was, in world space.
    pub at: Vec3,
    /// The player's last hit on the hull was a railgun slug.
    pub railgun: bool,
}

/// Tunables for the trauma-driven camera shake. Fed into a [`CameraShake`] on the
/// gameplay camera; `hit_trauma`/`destroy_trauma` are the per-event impulses.
#[derive(Clone, Debug, Reflect)]
pub struct ShakeSettings {
    /// Master toggle for camera shake.
    pub enabled: bool,
    /// Trauma added by one (attenuated) damage event.
    pub hit_trauma: f32,
    /// Trauma added by one (attenuated) destruction event.
    pub destroy_trauma: f32,
    /// The least trauma the camera holds when the player's torpedo gets the
    /// kill ([`PlayerKillConfirmed`]). A floor and not an impulse, and with no
    /// distance falloff: a kill far down the range still lands in the seat,
    /// and one beside a close blast adds nothing to it.
    pub player_kill_floor: f32,
    /// Trauma decay per second (passed to [`CameraShake::decay`]).
    pub decay: f32,
    /// Peak positional offset at full trauma, world units ([`CameraShake::max_offset`]).
    pub max_offset: Vec3,
    /// Peak rotational kick at full trauma, radians ([`CameraShake::max_kick`]).
    pub max_kick: Vec3,
    /// Trauma->amount exponent ([`CameraShake::exponent`]); 2.0 is the classic value.
    pub exponent: f32,
}

impl Default for ShakeSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            // Kept deliberately subtle: a single PDC round is barely a flicker, and
            // even a close detonation is a short bump, not a screen-thrower. These
            // are the *point-blank* impulses; distance attenuation (see
            // `JuiceSettings::near_distance`/`far_distance`) scales them down fast,
            // so anything more than a few units away is gentler still.
            //
            // Softened from the first tune, which read as thrashing under
            // sustained fire (owner: "feels really bad"). The offset/kick are
            // re-sampled EVERY frame, so aggressiveness is frame-rate noise,
            // not swing - the kick (rotation) reads harshest and is cut most.
            // DEFAULTS only; the settings menu edits the live resource.
            // Old -> new:
            //   hit_trauma     0.08 -> 0.05   (sustained fire saturates slower)
            //   destroy_trauma 0.24 -> 0.16   (a kill still out-kicks a hit 3:1)
            //   decay          2.4  -> 3.2    (a burst settles in ~0.3 s, not 0.4)
            //   max_offset     (0.18, 0.18, 0.10)   -> (0.10, 0.10, 0.06)
            //   max_kick       (0.008, 0.008, 0.012) -> (0.003, 0.003, 0.0045)
            //   exponent       2.0 unchanged (the classic curve already crushes
            //                  residual trauma; raising it would erase single hits)
            hit_trauma: 0.05,
            destroy_trauma: 0.16,
            // A little over a point-blank destroy: the kill is the bigger
            // news, and squared by `exponent` it is still a short bump.
            player_kill_floor: 0.20,
            decay: 3.2,
            max_offset: Vec3::new(0.10, 0.10, 0.06),
            max_kick: Vec3::new(0.003, 0.003, 0.0045),
            exponent: 2.0,
        }
    }
}

/// Tunables for the impact spark burst.
///
/// Counts and nothing else: how HOT a spark is, how fast it leaves and how long
/// it lives are properties of incandescent metal, not preferences, and they
/// live with the look in [`impact_spark`](crate::impact_spark). What a player
/// or a graphics tier wants to turn down is density.
#[derive(Clone, Debug, Reflect)]
pub struct SparkSettings {
    /// Master toggle for the spark burst.
    pub enabled: bool,
    /// Sparks thrown by a point-blank hit on a living target.
    pub impact_count: u32,
    /// Sparks thrown by a point-blank destruction.
    pub destroy_count: u32,
}

impl Default for SparkSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            // A kill throws roughly four times a hit. The ratio matters more
            // than either number: under sustained PDC fire the impact burst is
            // on screen constantly, so it has to stay small enough that a kill
            // still reads as a different event.
            impact_count: 5,
            destroy_count: 20,
        }
    }
}

impl SparkSettings {
    /// Point-blank spark count for an event of `kind`.
    fn count(&self, kind: JuiceEventKind) -> u32 {
        match kind {
            JuiceEventKind::Impact => self.impact_count,
            JuiceEventKind::Destroy => self.destroy_count,
        }
    }
}

/// All combat-juice tunables in one resource, so a future settings menu can edit a
/// single reflected struct. Systems read it every frame; changes to the shake
/// fields are pushed onto the live [`CameraShake`] by `sync_camera_shake_config`.
#[derive(Resource, Clone, Debug, Reflect)]
#[reflect(Resource)]
pub struct JuiceSettings {
    /// Kill switch for all juice at once (a settings-menu "reduce motion" toggle).
    pub master_enabled: bool,
    /// Camera-shake tunables.
    pub shake: ShakeSettings,
    /// Spark-burst tunables.
    pub sparks: SparkSettings,
    /// A juice event at or nearer than this to the camera fires at full strength.
    pub near_distance: f32,
    /// A juice event at or beyond this is fully attenuated (no kick, no sparks).
    pub far_distance: f32,
}

impl Default for JuiceSettings {
    fn default() -> Self {
        Self {
            master_enabled: true,
            shake: ShakeSettings::default(),
            sparks: SparkSettings::default(),
            // Only a near, in-your-face event shakes at full strength; the camera
            // chases the player from ~20 units back, so `near_distance` is kept
            // tight (roughly the ship's own length) and `far_distance` well inside
            // the audio range, making the shake fall off with distance noticeably
            // faster than the sound does - a detonation across the arena is a faint
            // tremor, one on your hull is a real bump.
            near_distance: 8.0,
            far_distance: 200.0,
        }
    }
}

impl JuiceSettings {
    /// Whether the shake effect should run (master + per-effect toggle).
    fn shake_on(&self) -> bool {
        self.master_enabled && self.shake.enabled
    }

    /// Whether the spark burst should run (master + per-effect toggle).
    fn sparks_on(&self) -> bool {
        self.master_enabled && self.sparks.enabled
    }
}

/// What a juice event is throttled against: the event kind and what the event
/// happened TO, so one structure's burst collapses while distinct structures
/// each fire. The grouping is the audio layer's [`CueGroup`], shared
/// deliberately: a frame that is one bang has to be one kick.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum JuiceThrottleKey {
    /// A hit on the group.
    Impact(CueGroup),
    /// A destruction in the group.
    Destroy(CueGroup),
}

/// The juice layer's own cue budget, running the shared [`CueThrottle`]
/// algorithm over [`JuiceThrottleKey`]. Its intervals are the juice layer's
/// own: `IMPACT_MIN_INTERVAL` here is not the sound category's repeat
/// interval.
///
/// It counts the [`PresentationClock`]: the budget stands still while play is
/// paused, and a save keeps each stamp as that clock read it, which a Load
/// puts back with the clock.
pub type JuiceThrottle = CueThrottle<JuiceThrottleKey>;

/// Distance attenuation in `[0, 1]`: full within `near`, zero at/beyond `far`, with
/// a smoothstep ramp between so the falloff eases in and out rather than kinking at
/// the endpoints. A degenerate `far <= near` collapses to a hard near/far step.
/// Pure for unit testing.
fn distance_falloff(distance: f32, near: f32, far: f32) -> f32 {
    if distance <= near {
        1.0
    } else if distance >= far || far <= near {
        0.0
    } else {
        let t = (distance - near) / (far - near);
        // Smoothstep on the *remaining* loudness (1 - t) so full at near, zero at far.
        let s = 1.0 - t;
        s * s * (3.0 - 2.0 * s)
    }
}

/// The gameplay camera's world position (the attenuation listener), or `None` if no
/// listener exists yet (early startup, or the editor). Keys off
/// [`SfxListenerMarker`], the same explicit listener the audio layer uses, so shake
/// and spark attenuation can never diverge from the sound attenuation.
fn listener_position(q_camera: &Query<&GlobalTransform, With<SfxListenerMarker>>) -> Option<Vec3> {
    q_camera.iter().next().map(|t| t.translation())
}

/// How many sparks a burst of `kind` throws at `falloff` distance strength.
///
/// At least one whenever the event fired at all: an event that passed the
/// falloff gate and the throttle happened, and a burst that rounds to nothing
/// is a hit with no cue. Pure for unit testing.
fn spark_count(base: u32, falloff: f32) -> u32 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "falloff is clamped to 0..=1 by `distance_falloff`, so the product fits"
    )]
    let scaled = (base as f32 * falloff.clamp(0.0, 1.0)).round() as u32;
    scaled.max(1)
}

/// Plugin wiring Nova's combat feedback: the reusable [`CameraShakePlugin`] plus
/// Nova's own trauma-feeding observers, the impact burst, and the [`JuiceSettings`]
/// resource that tunes them.
#[derive(Default)]
pub struct NovaJuicePlugin;

impl Plugin for NovaJuicePlugin {
    fn build(&self, app: &mut App) {
        trace!("NovaJuicePlugin: build");

        // Generic drift-free trauma shake (CameraShake / CameraShakeInput live here).
        if !app.is_plugin_added::<CameraShakePlugin>() {
            app.add_plugins(CameraShakePlugin);
        }

        // The throttle's clock; `NovaHudPlugin` advances it.
        app.init_resource::<PresentationClock>();
        app.init_resource::<JuiceSettings>()
            // Register the whole reflected tree, not just the root, so the debug
            // WorldInspector and a future settings menu can traverse into the nested
            // shake/spark configs rather than seeing them as unregistered.
            .register_type::<JuiceSettings>()
            .register_type::<ShakeSettings>()
            .register_type::<SparkSettings>()
            .register_type::<JuiceEventKind>()
            .register_type::<QuietDestroyMarker>()
            .init_resource::<JuiceThrottle>();

        // The look the burst takes. Added HERE rather than left to the app, so
        // a request this module makes always has an answer.
        if !app.is_plugin_added::<ImpactSparkPlugin>() {
            app.add_plugins(ImpactSparkPlugin);
        }

        app.add_observer(on_damage_juice);
        app.add_observer(on_rock_impact_juice);
        app.add_observer(on_destroy_juice);
        app.add_observer(on_player_kill_juice);

        app.add_systems(
            Update,
            (
                ensure_camera_shake,
                sync_camera_shake_config,
                prune_juice_throttle,
            ),
        );
    }
}

/// Keep the per-cell throttle map bounded by dropping idle keys.
fn prune_juice_throttle(clock: Res<PresentationClock>, mut throttle: ResMut<JuiceThrottle>) {
    throttle.prune(clock.secs(), JUICE_THROTTLE_PRUNE_WINDOW);
}

/// Attach a [`CameraShake`] (configured from settings) to the marked gameplay
/// camera when it lacks one. Runs every frame but no-ops once the camera has the
/// component; this handles the camera being (re)spawned or swapped (Nova toggles
/// the camera's controller between WASD and chase, but the entity persists).
/// Attaching is mode-agnostic ON PURPOSE: the free-fly WASD phase of that same
/// entity is muted by `CameraShakeSuppressed`, maintained by `nova_ship`'s
/// camera authority - the layer that knows which rig drives - not by removing
/// the shake here. Scoped to [`SfxListenerMarker`] rather than any `Camera3d`,
/// so the editor camera (or a future minimap camera) never grows a shake.
fn ensure_camera_shake(
    settings: Res<JuiceSettings>,
    q_camera: Query<Entity, (With<SfxListenerMarker>, Without<CameraShake>)>,
    mut commands: Commands,
) {
    for camera in &q_camera {
        commands.entity(camera).insert(CameraShake {
            decay: settings.shake.decay,
            max_offset: settings.shake.max_offset,
            max_kick: settings.shake.max_kick,
            exponent: settings.shake.exponent,
        });
    }
}

/// Push live [`JuiceSettings`] shake tunables onto existing [`CameraShake`]
/// components when the settings change, so a settings menu edit takes effect without
/// respawning the camera. No-ops on the common unchanged frame.
fn sync_camera_shake_config(settings: Res<JuiceSettings>, mut q_shake: Query<&mut CameraShake>) {
    if !settings.is_changed() {
        return;
    }
    for mut shake in &mut q_shake {
        shake.decay = settings.shake.decay;
        shake.max_offset = settings.shake.max_offset;
        shake.max_kick = settings.shake.max_kick;
        shake.exponent = settings.shake.exponent;
    }
}

/// Shared reaction to a juice event at `pos`: add attenuated trauma to the marked
/// gameplay camera and ask for a spark burst, each gated by its own toggle and
/// throttle. Called by both observers so impact and destruction share one code
/// path. The shake-input query is scoped to [`SfxListenerMarker`] so trauma lands
/// only on the listener camera, never on some other `CameraShakeInput` holder.
#[expect(
    clippy::too_many_arguments,
    reason = "one system fed by every cue the juice reads"
)]
fn emit_juice(
    pos: Vec3,
    group: CueGroup,
    kind: JuiceEventKind,
    now: f32,
    settings: &JuiceSettings,
    listener: Option<Vec3>,
    throttle: &mut JuiceThrottle,
    commands: &mut Commands,
    q_shake_input: &mut Query<&mut CameraShakeInput, With<SfxListenerMarker>>,
) {
    let falloff = listener.map_or(1.0, |l| {
        distance_falloff(
            l.distance(pos),
            settings.near_distance,
            settings.far_distance,
        )
    });
    // Fully attenuated events do nothing at all - no kick, no sparks, no
    // throttle stamp - so a far-off skirmish stays quiet even before throttling.
    if falloff <= 0.0 {
        return;
    }

    let (min_interval, throttle_key) = match kind {
        JuiceEventKind::Impact => (IMPACT_MIN_INTERVAL, JuiceThrottleKey::Impact(group)),
        JuiceEventKind::Destroy => (DESTROY_MIN_INTERVAL, JuiceThrottleKey::Destroy(group)),
    };
    if !throttle.allow(throttle_key, now, min_interval) {
        return;
    }

    if settings.shake_on() {
        let base = match kind {
            JuiceEventKind::Impact => settings.shake.hit_trauma,
            JuiceEventKind::Destroy => settings.shake.destroy_trauma,
        };
        let trauma = base * falloff;
        for mut input in q_shake_input.iter_mut() {
            input.add_trauma += trauma;
        }
    }

    if settings.sparks_on() {
        // The falloff is spent on COUNT and not on speed or size: perspective
        // already shrinks a distant burst, so shrinking it again would
        // double-attenuate, while thinning it is the one axis the camera does
        // not apply for free.
        commands.trigger(ImpactSparks {
            at: pos,
            count: spark_count(settings.sparks.count(kind), falloff),
            force: 1.0,
        });
    }
}

/// Impact juice whenever damage is applied to a living target.
///
/// Propagation caveat: `HealthApplyDamage` auto-propagates up `ChildOf`
/// (section -> ship root), and ship death depends on that bubbling, so it must
/// not be stopped here - but a global observer fires once per hop, which would
/// double the kick/burst whenever the section and root land in different area
/// cells (2x trauma plus a phantom burst at the ship root's origin). Reacting
/// only to the original target keeps one hit = one cue, and the original
/// target is also the better cue position: the actual hit location. Any future
/// damage-cue observer needs this same guard (mirrors `audio/`).
///
/// A piece still in its [`ChunkGrace`] is silent, here and in
/// [`on_destroy_juice`]: it is part of the break that threw it, and that break
/// has had its kick. Each piece is a body of its own, so a round that rakes the
/// plates on the pieces of one hull would kick the camera once per piece.
#[expect(
    clippy::too_many_arguments,
    reason = "one observer: the settings, the clock, where the hit was, what it was on, the listener and the throttle"
)]
fn on_damage_juice(
    damage: On<HealthApplyDamage>,
    settings: Res<JuiceSettings>,
    clock: Res<PresentationClock>,
    q_transform: Query<&GlobalTransform>,
    q_bodies: Query<(&GlobalTransform, Option<&ComputedCenterOfMass>), With<RigidBody>>,
    q_parents: Query<&ChildOf>,
    q_camera: Query<&GlobalTransform, With<SfxListenerMarker>>,
    q_debris: Query<&CarveDebris>,
    q_clearing: Query<(), With<ChunkGrace>>,
    mut throttle: ResMut<JuiceThrottle>,
    mut commands: Commands,
    mut q_shake_input: Query<&mut CameraShakeInput, With<SfxListenerMarker>>,
) {
    if damage.entity != damage.original_event_target() {
        return;
    }
    if !settings.master_enabled {
        return;
    }
    // Rock is cued from its contact by `on_rock_impact_juice`. A rock's struck
    // collider is centred on the rock, so its origin is the wrong place.
    if inherited_material(damage.entity, &q_debris, &q_parents) == CarveDebris::Rock {
        return;
    }
    let Ok(source) = q_transform.get(damage.entity) else {
        return;
    };
    // Grouped by the hull that was hit, and thrown from the HIT: a hit is an
    // event on a surface, and where on the hull it landed is the whole read.
    let body = cue_body(damage.entity, &q_bodies, &q_parents);
    if body.is_some_and(|body| q_clearing.contains(body)) {
        return;
    }
    emit_juice(
        source.translation(),
        cue_group(body, source.translation()),
        JuiceEventKind::Impact,
        clock.secs(),
        &settings,
        listener_position(&q_camera),
        &mut throttle,
        &mut commands,
        &mut q_shake_input,
    );
}

/// Impact juice for a rock body, thrown from the world-space contact.
///
/// A rock's collider node sits at the rock's centre, so the struck collider's
/// origin is up to a whole radius away from the hit. [`SurfaceImpact::at`] is
/// the sweep contact (or a blast's centre), which is where the rock was hit.
/// Rock damage that has no contact raises no `SurfaceImpact` and so no burst.
/// Ship sections keep [`on_damage_juice`] and their section origin.
#[expect(
    clippy::too_many_arguments,
    reason = "one observer: the settings, the clock, the material walk, the listener and the throttle"
)]
fn on_rock_impact_juice(
    impact: On<SurfaceImpact>,
    settings: Res<JuiceSettings>,
    clock: Res<PresentationClock>,
    q_bodies: Query<(&GlobalTransform, Option<&ComputedCenterOfMass>), With<RigidBody>>,
    q_parents: Query<&ChildOf>,
    q_debris: Query<&CarveDebris>,
    q_camera: Query<&GlobalTransform, With<SfxListenerMarker>>,
    mut throttle: ResMut<JuiceThrottle>,
    mut commands: Commands,
    mut q_shake_input: Query<&mut CameraShakeInput, With<SfxListenerMarker>>,
) {
    if !settings.master_enabled
        || inherited_material(impact.entity, &q_debris, &q_parents) != CarveDebris::Rock
    {
        return;
    }
    let body = cue_body(impact.entity, &q_bodies, &q_parents);
    emit_juice(
        impact.at,
        cue_group(body, impact.at),
        JuiceEventKind::Impact,
        clock.secs(),
        &settings,
        listener_position(&q_camera),
        &mut throttle,
        &mut commands,
        &mut q_shake_input,
    );
}

/// Destruction juice on any destroy (section, asteroid, or torpedo detonation, all
/// of which funnel through `IntegrityDestroyMarker`), except a body marked
/// [`QuietDestroyMarker`].
#[expect(
    clippy::too_many_arguments,
    reason = "one observer: the settings, the clock, where the death was, what came apart, the listener and the throttle"
)]
fn on_destroy_juice(
    add: On<Add<IntegrityDestroyMarker>>,
    settings: Res<JuiceSettings>,
    clock: Res<PresentationClock>,
    q_transform: Query<&GlobalTransform>,
    q_bodies: Query<(&GlobalTransform, Option<&ComputedCenterOfMass>), With<RigidBody>>,
    q_parents: Query<&ChildOf>,
    q_camera: Query<&GlobalTransform, With<SfxListenerMarker>>,
    q_quiet: Query<(), With<QuietDestroyMarker>>,
    q_clearing: Query<(), With<ChunkGrace>>,
    mut throttle: ResMut<JuiceThrottle>,
    mut commands: Commands,
    mut q_shake_input: Query<&mut CameraShakeInput, With<SfxListenerMarker>>,
) {
    if !settings.master_enabled || q_quiet.contains(add.entity) {
        return;
    }
    // The destroyed entity has existed for frames, so its GlobalTransform is valid.
    let Ok(source) = q_transform.get(add.entity) else {
        return;
    };
    // Grouped by the structure that came apart, and thrown from ITS middle:
    // one kick for one collapse, where the wreck is, rather than one at
    // whichever section of it happened to be destroyed first.
    let body = cue_body(add.entity, &q_bodies, &q_parents);
    if body.is_some_and(|body| q_clearing.contains(body)) {
        return;
    }
    let at = body
        .and_then(|body| body_middle(body, &q_bodies))
        .unwrap_or_else(|| source.translation());
    emit_juice(
        at,
        cue_group(body, at),
        JuiceEventKind::Destroy,
        clock.secs(),
        &settings,
        listener_position(&q_camera),
        &mut throttle,
        &mut commands,
        &mut q_shake_input,
    );
}

/// The player's torpedo got the kill: hold the camera at
/// [`ShakeSettings::player_kill_floor`] or above.
///
/// Not distance-attenuated and not throttled. The event fires once per
/// defeated hull, and it is about the pilot, not about where the hull was.
fn on_player_kill_juice(
    _confirmed: On<PlayerKillConfirmed>,
    settings: Res<JuiceSettings>,
    mut q_shake_input: Query<&mut CameraShakeInput, With<SfxListenerMarker>>,
) {
    if !settings.shake_on() {
        return;
    }
    for mut input in &mut q_shake_input {
        input.trauma_floor = input.trauma_floor.max(settings.shake.player_kill_floor);
    }
}
