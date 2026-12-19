//! railgun_wake_bench: the lance slug's ionized wake, three speeds side by
//! side, every knob live.
//!
//! The visual bench for the railgun slug's ionized wake. The slug is the
//! production slug - the real marker, the real sweep, and the weapon's own
//! observer dressing it with the dart, the tracer, the wake and the riding
//! light - and what the bench adds is the range and the knobs: it writes its
//! sliders into every live [`RailgunWakeEmitter`] and [`RailgunSlugLight`] each
//! frame, so a hand-run turns the same values the weapon ships as constants.
//!
//! Three lanes fire the same slug at 2.5, 7.5 and the shipped 15 km/s, so the
//! one question a constant cannot answer is on screen at once: a wake that
//! lives half a second is 1.25 km long on the top lane and 7.5 km on the bottom
//! one. The three wake policies (`1`-`3`) turn that trade into a picture. Dark
//! hull plates stand behind and beneath each lane so the moving light is
//! judged by what it lights, not by its own core.
//!
//! `T` switches off the spread of each frame's particles along the ground the
//! slug covered, to show the row of puffs a point spawner draws at 15 km/s.
//!
//! `B` turns the whole range - lanes, plates and camera - onto another bore
//! ([`HEADINGS`]). The picture must not change with it: a wake that is right
//! only down world -Z is handing the particle system a vector in the wrong
//! frame.
//!
//! Hand-run (the bench fires by itself every couple of seconds):
//! ```text
//! cargo run --example railgun_wake_bench --features debug
//! # Enter: volley    F: auto-fire    P: pause    [ ]: slow motion
//! # 1-3: wake policy    Up/Down + Left/Right: tune (Shift = coarse)
//! # H haze  J filaments  L light  T spread  G quality  C camera  B bore
//! # R reset
//! ```
//!
//! Two harnessed modes, the fleet's capture idiom:
//! - `NOVA_AUTOPILOT=1`: smoke path - load, frame, fire a volley under each
//!   policy and pose, exit clean. This is the path `probe run` takes.
//! - `NOVA_AUTOPILOT=1 NOVA_CAPTURE=1`: also shoot one fixed-camera frame per
//!   step, in slow motion so all three wakes are in flight at once (staged
//!   under `NOVA_CAPTURE_DIR`).
//! - `NOVA_AUTOPILOT=1 NOVA_CAPTURE=1 NOVA_WAKE_LOOP=1`: record the close pass
//!   instead - one volley, slowed as its slug crosses the frame - as the
//!   v0.13.0 post's `news-0130-railgun-wake.webm` (see [`LOOP_ENV`]).

#[cfg(feature = "debug")]
use std::sync::Arc;

use avian3d::prelude::{Physics, PhysicsTime};
use bevy::prelude::*;
use clap::Parser;
#[cfg(feature = "debug")]
use nova_debug::harness::Predicate;
// Only the harnessed build asks whether it is capturing; a plain run never
// hides the HUD.
#[cfg(feature = "debug")]
use nova_debug::prelude::capturing;
use nova_protocol::prelude::*;

#[derive(Parser)]
#[command(name = "railgun_wake_bench")]
#[command(version = "1.0.0")]
#[command(about = "The railgun slug's ionized wake at three speeds, every knob live", long_about = None)]
struct Cli;

/// The lanes, slowest first, in engine world units per second - they become a
/// `RoundVelocity`, so they stay in Bevy space. In meters that is 2.5, 7.5 and
/// the shipped lance's 15 km/s `slug_speed`. Every figure on screen is printed
/// through [`meters`] and [`speed_label`], which cross the seam with the
/// quantity types rather than by hand.
const LANE_SPEEDS: [f32; 3] = [250.0, 750.0, 1500.0];

/// Length of every lane (2.4 km), in engine world units - it lays out Bevy-space
/// transforms and the deck mesh.
///
/// The shipped half-second wake is longer than this behind the two fast
/// lanes, so on those the whole lane is wake while the slug is in flight and
/// the tail fades after it is gone. A slug is born at `+LANE_LENGTH / 2` on
/// its lane and flies down the range's -Z, exactly as a fired slug does.
const LANE_LENGTH: f32 = 240.0;

/// The bores `B` turns the range to: a label, then yaw and pitch in degrees.
///
/// World -Z is the one bore a slug's rotation is the identity on, so it is the
/// one bore that cannot show a wake vector applied in the wrong frame. +X is
/// where a ship that spawned facing its enemy across the X axis fires, and the
/// third is on no world axis at all.
const HEADINGS: [(&str, f32, f32); 3] = [
    ("-Z", 0.0, 0.0),
    ("+X", -90.0, 0.0),
    ("35 yaw 20 pitch", 35.0, 20.0),
];

/// The rotation that turns the range's own -Z onto bore `index` of
/// [`HEADINGS`].
fn heading_rotation(index: usize) -> Quat {
    let (_, yaw, pitch) = HEADINGS[index];
    Quat::from_euler(EulerRot::YXZ, yaw.to_radians(), pitch.to_radians(), 0.0)
}

/// Half of [`LANE_LENGTH`], the lane's start and end.
const LANE_HALF: f32 = LANE_LENGTH / 2.0;

/// Where each lane sits relative to the middle one, per index step.
///
/// Diagonal rather than stacked: from the side pose the lanes read as three
/// lines one above the other, and from the chase pose as three lines side by
/// side, so neither fixed camera has them overlap.
const LANE_STEP: Vec3 = Vec3::new(8.0, -8.0, 0.0);

/// How far behind its lane (away from the side camera) a hull plate stands.
/// Inside the shipped light range, so a passing slug lights it.
const PLATE_STANDOFF: f32 = 5.0;

/// Where along each lane the plates stand, in engine world units of Z.
const PLATE_STATIONS: [f32; 6] = [-100.0, -60.0, -20.0, 20.0, 60.0, 100.0];

/// A plate's size: long along the lane, tall, thin.
const PLATE_SIZE: Vec3 = Vec3::new(0.5, 6.0, 8.0);

/// The deck strip under each lane, so the light's highlight has a surface to
/// slide along for the whole flight and not only at the plates.
const DECK_SIZE: Vec3 = Vec3::new(6.0, 0.4, LANE_LENGTH);

/// How far under its lane the deck lies.
const DECK_DROP: f32 = 4.0;

/// Key light, in lux. Deliberately dim - a tenth of the standard rig's fill -
/// so an unlit plate is dark and a lit one is the slug's doing.
const KEY_LUX: f32 = 250.0;

/// The slow-motion ladder `[` and `]` walk.
const TIME_SCALES: [f32; 6] = [1.0, 0.5, 0.25, 0.1, 0.05, 0.02];

/// Seconds the bench sits before the first automatic volley, so the scene is
/// framed before anything flies.
const FIRST_VOLLEY_DELAY: f32 = 1.0;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new().with_game_plugins(bench_plugin).build();

    #[cfg(feature = "debug")]
    {
        // Probe wiring (each plugin is inert without its NOVA_PROBE_* env): run
        // timeline + engine-bound invariants, so `probe run` grades this
        // example instead of asserting nothing. No frame-time capture - the
        // wake's cost is measured on `loop_vfx_range` against the same
        // revision every run, not here.
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        app.add_plugins(nova_protocol::nova_debug::harness::LoopCapturePlugin::default());
        app.add_systems(Startup, (force_capture_resolution, hide_dev_overlays));
        if capturing() {
            app.add_systems(Startup, hide_hud);
        }
        app.add_plugins(bench_script());
    }

    app.run()
}

fn bench_plugin(app: &mut App) {
    // A measurement tool owns its own tier. G cycles the `GraphicsBudget`
    // through the presets from whatever the store loaded, so a reading taken
    // here would otherwise depend on the preset the developer happens to play
    // at. Inert, not merely
    // read-only: the bench has to start from the DEFAULT tier every run.
    app.add_plugins(SettingsStorePlugin {
        access: SettingsStoreAccess::Inert,
        root: None,
    });
    app.init_resource::<Bench>();
    app.init_resource::<VolleyClock>();
    app.add_systems(OnEnter(GameAssetsStates::Loaded), load_scene);
    app.add_systems(
        Update,
        (
            read_keys,
            apply_clock,
            apply_heading,
            apply_camera,
            fire_volleys,
            tune_wakes,
            tune_lights,
            update_readout,
            place_lane_labels,
        )
            .chain()
            .run_if(in_state(GameStates::Playing)),
    );
}

/// How a wake's lifetime follows the slug's speed.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum WakePolicy {
    /// One lifetime at every speed: the wake's LENGTH grows with the slug.
    /// The shipped policy.
    #[default]
    FixedLifetime,
    /// One length at every speed: the wake's LIFETIME shrinks with the slug.
    FixedDistance,
    /// A lifetime, clamped so the wake never exceeds a maximum length.
    ClampedLifetime,
}

impl WakePolicy {
    const ALL: [WakePolicy; 3] = [
        WakePolicy::FixedLifetime,
        WakePolicy::FixedDistance,
        WakePolicy::ClampedLifetime,
    ];

    fn label(self) -> &'static str {
        match self {
            WakePolicy::FixedLifetime => "1 fixed lifetime",
            WakePolicy::FixedDistance => "2 fixed distance",
            WakePolicy::ClampedLifetime => "3 lifetime, length-clamped",
        }
    }

    /// The particle lifetime a slug at `speed` gets under this policy.
    fn lifetime(self, bench: &Bench, speed: f32) -> f32 {
        match self {
            WakePolicy::FixedLifetime => bench.lifetime,
            WakePolicy::FixedDistance => bench.fixed_distance / speed,
            WakePolicy::ClampedLifetime => bench.lifetime.min(bench.max_length / speed),
        }
    }
}

/// The fixed framings `C` cycles, and the loader's free-fly rig.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum CameraPose {
    /// Side on, all three lanes end to end. The comparison frame.
    #[default]
    Wide,
    /// Behind the lane starts, the shot receding: the pilot's own view of a
    /// slug leaving.
    Chase,
    /// Broadside on the middle lane at plate height: a slug crossing the
    /// frame a ship's length from the lens, its wake behind it.
    Close,
    /// The scenario's WASD free-fly camera, from wherever it was parked.
    Free,
}

impl CameraPose {
    const ALL: [CameraPose; 4] = [
        CameraPose::Wide,
        CameraPose::Chase,
        CameraPose::Close,
        CameraPose::Free,
    ];

    fn label(self) -> &'static str {
        match self {
            CameraPose::Wide => "wide",
            CameraPose::Chase => "chase",
            CameraPose::Close => "close pass",
            CameraPose::Free => "free-fly",
        }
    }

    /// Position and look-at in engine world units, or `None` for the free-fly
    /// rig. They are laid out against [`LANE_HALF`], which is Bevy-space, in
    /// the range's own frame: [`apply_camera`] turns them with the bore.
    fn pose(self) -> Option<(Vec3, Vec3)> {
        match self {
            // At bevy's 45 degree vertical fov and 16:9 the whole lane fits
            // from about 165 engine world units; a little further keeps the
            // wake thrown past the lane end in frame.
            CameraPose::Wide => Some((Vec3::new(175.0, 14.0, 0.0), Vec3::new(0.0, -2.0, 0.0))),
            CameraPose::Chase => Some((
                Vec3::new(0.0, 6.0, LANE_HALF + 28.0),
                Vec3::new(0.0, -2.0, 0.0),
            )),
            CameraPose::Close => Some((Vec3::new(16.0, 2.0, -20.0), Vec3::new(0.0, 0.0, -20.0))),
            CameraPose::Free => None,
        }
    }
}

/// One of the sliders `Up`/`Down` walk and `Left`/`Right` move.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tune {
    Lifetime,
    FixedDistance,
    MaxLength,
    Density,
    HazeWidth,
    HazeIntensity,
    FilamentIntensity,
    LightLumens,
    LightRange,
    AutoPeriod,
}

impl Tune {
    const ALL: [Tune; 10] = [
        Tune::Lifetime,
        Tune::FixedDistance,
        Tune::MaxLength,
        Tune::Density,
        Tune::HazeWidth,
        Tune::HazeIntensity,
        Tune::FilamentIntensity,
        Tune::LightLumens,
        Tune::LightRange,
        Tune::AutoPeriod,
    ];

    fn label(self) -> &'static str {
        match self {
            Tune::Lifetime => "lifetime",
            Tune::FixedDistance => "fixed distance",
            Tune::MaxLength => "max length",
            Tune::Density => "density",
            Tune::HazeWidth => "haze width",
            Tune::HazeIntensity => "haze intensity",
            Tune::FilamentIntensity => "filament intensity",
            Tune::LightLumens => "light",
            Tune::LightRange => "light range",
            Tune::AutoPeriod => "auto-fire period",
        }
    }

    /// Lowest, highest and one step, in the slider's own unit.
    ///
    /// The top of the lifetime and density sliders together overrun the
    /// wake's GPU buffers behind the fastest lane; that shows as a tail that
    /// thins, and marks a setting past anything that should ship.
    fn range(self) -> (f32, f32, f32) {
        match self {
            Tune::Lifetime => (0.02, 1.00, 0.02),
            Tune::FixedDistance => (5.0, 400.0, 5.0),
            Tune::MaxLength => (10.0, 800.0, 10.0),
            Tune::Density => (0.5, 12.0, 0.5),
            Tune::HazeWidth => (0.2, 4.0, 0.1),
            Tune::HazeIntensity => (0.0, 8.0, 0.25),
            Tune::FilamentIntensity => (0.0, 8.0, 0.25),
            Tune::LightLumens => (0.0, 2_000_000.0, 50_000.0),
            Tune::LightRange => (5.0, 100.0, 5.0),
            Tune::AutoPeriod => (0.5, 5.0, 0.25),
        }
    }

    fn get(self, bench: &Bench) -> f32 {
        match self {
            Tune::Lifetime => bench.lifetime,
            Tune::FixedDistance => bench.fixed_distance,
            Tune::MaxLength => bench.max_length,
            Tune::Density => bench.density,
            Tune::HazeWidth => bench.haze_width,
            Tune::HazeIntensity => bench.haze_intensity,
            Tune::FilamentIntensity => bench.filament_intensity,
            Tune::LightLumens => bench.light_lumens,
            Tune::LightRange => bench.light_range,
            Tune::AutoPeriod => bench.auto_period,
        }
    }

    fn set(self, bench: &mut Bench, value: f32) {
        let (low, high, _) = self.range();
        let value = value.clamp(low, high);
        match self {
            Tune::Lifetime => bench.lifetime = value,
            Tune::FixedDistance => bench.fixed_distance = value,
            Tune::MaxLength => bench.max_length = value,
            Tune::Density => bench.density = value,
            Tune::HazeWidth => bench.haze_width = value,
            Tune::HazeIntensity => bench.haze_intensity = value,
            Tune::FilamentIntensity => bench.filament_intensity = value,
            Tune::LightLumens => bench.light_lumens = value,
            Tune::LightRange => bench.light_range = value,
            Tune::AutoPeriod => bench.auto_period = value,
        }
    }

    /// The value as the readout prints it: lengths in meters, never units.
    fn show(self, value: f32) -> String {
        match self {
            Tune::Lifetime | Tune::AutoPeriod => format!("{value:.2} s"),
            Tune::FixedDistance | Tune::MaxLength | Tune::HazeWidth | Tune::LightRange => {
                meters(value)
            }
            // Particles per engine world unit, read out per meter. One meter is
            // `Meters(1.0).to_engine()` units, so that is the factor - the seam
            // rather than the bare scale behind it.
            Tune::Density => format!("{:.2} per m", value * Meters(1.0).to_engine()),
            Tune::HazeIntensity | Tune::FilamentIntensity => format!("{value:.2}x"),
            Tune::LightLumens => format!("{:.0}k lm", value / 1000.0),
        }
    }
}

/// An engine world-unit length, printed in meters.
fn meters(units: f32) -> String {
    let meters = Meters::from_engine(units).get();
    if meters >= 1000.0 {
        format!("{:.2} km", meters / 1000.0)
    } else if meters >= 10.0 {
        format!("{meters:.0} m")
    } else {
        format!("{meters:.1} m")
    }
}

/// An engine world-unit speed, printed in kilometers per second.
fn speed_label(units_per_second: f32) -> String {
    format!(
        "{:.1} km/s",
        MetersPerSecond::from_engine(units_per_second).get() / 1000.0
    )
}

/// Everything the keys change. The readout is a print of this, and the
/// capture script writes it directly, so a hand-run and a scripted run drive
/// the same seams.
///
/// Starts at the weapon's own [`RailgunWakeTuning`] and light, so the first
/// volley IS the shipped look and every slider reads as a delta from it.
#[derive(Resource, Clone, Debug)]
struct Bench {
    policy: WakePolicy,
    /// Particle lifetime, seconds (policies 1 and 3).
    lifetime: f32,
    /// Wake length, engine world units (policy 2).
    fixed_distance: f32,
    /// Longest wake, engine world units (policy 3).
    max_length: f32,
    /// Haze particles per engine world unit of flight.
    density: f32,
    /// Haze particle size at full growth, engine world units.
    haze_width: f32,
    /// Multiplier on the haze's HDR colour.
    haze_intensity: f32,
    /// Multiplier on the filaments' HDR colour.
    filament_intensity: f32,
    /// The moving light's peak, in lumens.
    light_lumens: f32,
    /// The moving light's reach, engine world units - it is written straight
    /// into a `PointLight`.
    light_range: f32,
    /// Seconds between automatic volleys.
    auto_period: f32,
    haze: bool,
    filaments: bool,
    light: bool,
    /// Spawn along the ground covered since the last spawn, not at a point.
    spread: bool,
    auto_fire: bool,
    paused: bool,
    /// Index into [`TIME_SCALES`].
    speed_step: usize,
    /// Index into [`Tune::ALL`]: the slider the arrows move.
    selected: usize,
    camera: CameraPose,
    /// Index into [`HEADINGS`]: the bore the range is turned to.
    heading: usize,
}

impl Default for Bench {
    fn default() -> Self {
        let shipped = RailgunWakeTuning::default();
        Self {
            policy: WakePolicy::default(),
            lifetime: shipped.lifetime,
            fixed_distance: 40.0,
            max_length: 60.0,
            density: shipped.density,
            haze_width: shipped.width,
            haze_intensity: shipped.haze_intensity,
            filament_intensity: shipped.filament_intensity,
            light_lumens: RAILGUN_SLUG_LIGHT_LUMENS,
            light_range: RAILGUN_SLUG_LIGHT_RANGE,
            auto_period: 2.0,
            haze: true,
            filaments: true,
            light: true,
            spread: shipped.spread,
            auto_fire: true,
            paused: false,
            speed_step: 0,
            selected: 0,
            camera: CameraPose::default(),
            heading: 0,
        }
    }
}

impl Bench {
    /// The tuning a slug at `speed` gets from the sliders. A layer switched
    /// off is drawn at zero intensity, which is nothing.
    fn tuning(&self, speed: f32) -> RailgunWakeTuning {
        RailgunWakeTuning {
            lifetime: self.policy.lifetime(self, speed),
            density: self.density,
            width: self.haze_width,
            haze_intensity: if self.haze { self.haze_intensity } else { 0.0 },
            filament_intensity: if self.filaments {
                self.filament_intensity
            } else {
                0.0
            },
            spread: self.spread,
        }
    }
}

/// The volley timer and the one-shot request a key or a script leaves.
///
/// Apart from [`Bench`] so the timer ticking every frame does not mark the
/// tuning as changed.
#[derive(Resource, Debug)]
struct VolleyClock {
    since_last: f32,
    requested: bool,
}

impl Default for VolleyClock {
    fn default() -> Self {
        Self {
            // Counts up to the period: the first automatic volley leaves a
            // short beat after the scene is framed.
            since_last: -FIRST_VOLLEY_DELAY,
            requested: false,
        }
    }
}

/// A slug the bench fired, and the lane it is on.
#[derive(Component, Clone, Copy, Debug)]
struct LaneSlug(usize);

/// The parent of every plate and deck, so one rotation turns the range.
#[derive(Component)]
struct RangeRoot;

/// Where a lane's middle sits.
fn lane_origin(lane: usize) -> Vec3 {
    LANE_STEP * (lane as f32 - 1.0)
}

/// Build the scene: the stage scenario (sky and a dim key), the hull plates
/// and the readout.
fn load_scene(
    mut commands: Commands,
    game_assets: Res<GameAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.trigger(LoadScenario::strict(bench_stage(&game_assets)));

    // Dark, a little metallic: what a hull is when nothing lights it. The
    // point light is judged by the highlight it puts on these.
    let plate_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.10, 0.11, 0.12),
        metallic: 0.5,
        perceptual_roughness: 0.55,
        ..default()
    });
    let plate_mesh = meshes.add(Cuboid::from_size(PLATE_SIZE));
    let deck_mesh = meshes.add(Cuboid::from_size(DECK_SIZE));
    let root = commands
        .spawn((
            Name::new("Range Root"),
            RangeRoot,
            Transform::default(),
            Visibility::default(),
        ))
        .id();

    for lane in 0..LANE_SPEEDS.len() {
        let origin = lane_origin(lane);
        for station in PLATE_STATIONS {
            commands.spawn((
                Name::new(format!("Hull Plate {lane} @ {station}")),
                Mesh3d(plate_mesh.clone()),
                MeshMaterial3d(plate_material.clone()),
                Transform::from_translation(origin + Vec3::new(-PLATE_STANDOFF, 0.0, station)),
                ChildOf(root),
            ));
        }
        commands.spawn((
            Name::new(format!("Hull Deck {lane}")),
            Mesh3d(deck_mesh.clone()),
            MeshMaterial3d(plate_material.clone()),
            Transform::from_translation(origin + Vec3::new(-1.0, -DECK_DROP, 0.0)),
            ChildOf(root),
        ));
        spawn_lane_label(&mut commands, lane);
    }

    spawn_readout(&mut commands);
}

/// The stage: the skybox and one dim key light, nothing else. The bench
/// spawns its own plates - what is compared is an effect, not a scenario
/// object.
fn bench_stage(game_assets: &GameAssets) -> ScenarioConfig {
    let key = ScenarioObjectConfig {
        base: aimed_light_base(
            "wake_key",
            "Key Light",
            Meters3::new(1_000.0, 800.0, 600.0),
            Meters3::ZERO,
        ),
        kind: ScenarioObjectKind::Light(LightConfig::Directional {
            illuminance: KEY_LUX,
            color: Color::srgb(0.85, 0.90, 1.0),
            shadows: false,
            aim: None,
        }),
    };
    ScenarioConfig {
        description: "The railgun slug's wake at three speeds, under every policy.".to_string(),
        events: vec![ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: None,
            filters: vec![],
            actions: vec![EventActionConfig::SpawnScenarioObject(key)],
        }],
        ..ScenarioConfig::new(
            "railgun_wake_bench".to_string(),
            "Railgun Wake Bench".to_string(),
            game_assets.cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }
}

/// Fire a volley on request or on the clock: one production slug per lane.
/// The weapon's own observer dresses each with its dart, tracer, wake and
/// light; nothing here draws.
fn fire_volleys(
    mut commands: Commands,
    time: Res<Time>,
    bench: Res<Bench>,
    mut clock: ResMut<VolleyClock>,
) {
    if bench.auto_fire {
        clock.since_last += time.delta_secs();
        if clock.since_last >= bench.auto_period {
            clock.since_last = 0.0;
            clock.requested = true;
        }
    }
    if !clock.requested {
        return;
    }
    clock.requested = false;
    clock.since_last = 0.0;

    let heading = heading_rotation(bench.heading);
    for (lane, &speed) in LANE_SPEEDS.iter().enumerate() {
        let start = heading * (lane_origin(lane) + Vec3::Z * LANE_HALF);
        // The production slug's own components, minus damage: there is
        // nothing on the range to hit. Its rotation is its bore, as the
        // weapon spawns it.
        commands.spawn((
            Name::new(format!("Bench Slug {lane}")),
            RailgunSlugProjectileMarker,
            LaneSlug(lane),
            Transform::from_translation(start).with_rotation(heading),
            RoundVelocity(heading * Vec3::NEG_Z * speed),
            TempEntity(LANE_LENGTH / speed),
            Visibility::Visible,
        ));
    }
}

/// Write the sliders into every wake riding a bench slug, every frame, so a
/// change reaches particles already in flight.
fn tune_wakes(
    bench: Res<Bench>,
    q_slug: Query<&LaneSlug>,
    mut q_emitter: Query<&mut RailgunWakeEmitter>,
) {
    for mut emitter in &mut q_emitter {
        let Ok(slug) = q_slug.get(emitter.slug) else {
            continue;
        };
        let tuning = bench.tuning(LANE_SPEEDS[slug.0]);
        if emitter.tuning != tuning {
            emitter.tuning = tuning;
        }
    }
}

/// Write the light sliders into every light riding a bench slug. Off is
/// hidden, which a light honours.
///
/// Every frame and not on change: a light spawns after its slug, on the
/// frame after the volley, and has to pick the sliders up then.
fn tune_lights(
    bench: Res<Bench>,
    q_slug: Query<(), With<LaneSlug>>,
    mut q_light: Query<(&ChildOf, &mut PointLight, &mut Visibility), With<RailgunSlugLight>>,
) {
    for (child_of, mut light, mut visibility) in &mut q_light {
        if !q_slug.contains(child_of.parent()) {
            continue;
        }
        if light.intensity != bench.light_lumens {
            light.intensity = bench.light_lumens;
        }
        if light.range != bench.light_range {
            light.range = bench.light_range;
        }
        visibility.set_if_neq(if bench.light {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

/// The keys. Nothing here touches [`Bench`] unless a key was pressed, so the
/// readout's change detection means what it says.
fn read_keys(
    keys: Res<ButtonInput<KeyCode>>,
    mut bench: ResMut<Bench>,
    mut clock: ResMut<VolleyClock>,
    mut budget: ResMut<GraphicsBudget>,
) {
    if keys.get_just_pressed().next().is_none() {
        return;
    }
    let bench = bench.as_mut();

    if keys.just_pressed(KeyCode::Enter) {
        clock.requested = true;
    }
    if keys.just_pressed(KeyCode::KeyF) {
        bench.auto_fire = !bench.auto_fire;
    }
    if keys.just_pressed(KeyCode::KeyP) {
        bench.paused = !bench.paused;
    }
    if keys.just_pressed(KeyCode::BracketLeft) {
        bench.speed_step = (bench.speed_step + 1).min(TIME_SCALES.len() - 1);
    }
    if keys.just_pressed(KeyCode::BracketRight) {
        bench.speed_step = bench.speed_step.saturating_sub(1);
    }
    for (index, key) in [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3]
        .into_iter()
        .enumerate()
    {
        if keys.just_pressed(key) {
            bench.policy = WakePolicy::ALL[index];
        }
    }
    if keys.just_pressed(KeyCode::KeyH) {
        bench.haze = !bench.haze;
    }
    if keys.just_pressed(KeyCode::KeyJ) {
        bench.filaments = !bench.filaments;
    }
    if keys.just_pressed(KeyCode::KeyL) {
        bench.light = !bench.light;
    }
    if keys.just_pressed(KeyCode::KeyT) {
        bench.spread = !bench.spread;
    }
    if keys.just_pressed(KeyCode::KeyG) {
        // A custom budget steps onto the first preset.
        let next = budget
            .preset()
            .and_then(|tier| GraphicsQuality::ALL.iter().position(|t| *t == tier))
            .map_or(0, |index| (index + 1) % GraphicsQuality::ALL.len());
        *budget = GraphicsBudget::for_quality(GraphicsQuality::ALL[next]);
    }
    if keys.just_pressed(KeyCode::KeyC) {
        let index = CameraPose::ALL
            .iter()
            .position(|pose| *pose == bench.camera)
            .unwrap_or(0);
        bench.camera = CameraPose::ALL[(index + 1) % CameraPose::ALL.len()];
    }
    if keys.just_pressed(KeyCode::KeyB) {
        bench.heading = (bench.heading + 1) % HEADINGS.len();
    }
    if keys.just_pressed(KeyCode::KeyR) {
        *bench = Bench {
            camera: bench.camera,
            heading: bench.heading,
            ..Bench::default()
        };
    }

    if keys.just_pressed(KeyCode::ArrowUp) {
        bench.selected = bench.selected.saturating_sub(1);
    }
    if keys.just_pressed(KeyCode::ArrowDown) {
        bench.selected = (bench.selected + 1).min(Tune::ALL.len() - 1);
    }
    let coarse = if keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight) {
        5.0
    } else {
        1.0
    };
    let direction = if keys.just_pressed(KeyCode::ArrowRight) {
        1.0
    } else if keys.just_pressed(KeyCode::ArrowLeft) {
        -1.0
    } else {
        0.0
    };
    if direction != 0.0 {
        let tune = Tune::ALL[bench.selected];
        let (_, _, step) = tune.range();
        tune.set(bench, tune.get(bench) + direction * step * coarse);
    }
}

/// Push pause and slow motion onto the clocks everything else reads.
///
/// Both clocks, as the pause menu does: virtual time drives the frame, the
/// fixed accumulator the slug is swept on, and hanabi's effect simulation;
/// avian's physics clock is paused beside it so nothing integrates on its own
/// schedule.
fn apply_clock(
    bench: Res<Bench>,
    mut virtual_time: ResMut<Time<Virtual>>,
    mut physics_time: ResMut<Time<Physics>>,
) {
    if !bench.is_changed() {
        return;
    }
    virtual_time.set_relative_speed(TIME_SCALES[bench.speed_step]);
    if bench.paused {
        virtual_time.pause();
        physics_time.pause();
    } else {
        virtual_time.unpause();
        physics_time.unpause();
    }
}

/// Turn the plates and decks onto the chosen bore. Slugs already in flight
/// keep the bore they were fired on.
fn apply_heading(bench: Res<Bench>, mut q_root: Query<&mut Transform, With<RangeRoot>>) {
    if !bench.is_changed() {
        return;
    }
    let heading = heading_rotation(bench.heading);
    for mut transform in &mut q_root {
        if transform.rotation != heading {
            transform.rotation = heading;
        }
    }
}

/// Pin the scenario camera to the chosen framing, or hand it back to the
/// free-fly rig.
///
/// On the frame the camera appears as well as on every change: the loader
/// spawns it with the WASD controller and its own parking pose, and a fixed
/// comparison camera has to win that frame too.
fn apply_camera(
    bench: Res<Bench>,
    mut commands: Commands,
    q_camera: Query<Entity, With<ScenarioCameraMarker>>,
    q_new: Query<(), Added<ScenarioCameraMarker>>,
) {
    if !bench.is_changed() && q_new.is_empty() {
        return;
    }
    let heading = heading_rotation(bench.heading);
    for camera in &q_camera {
        match bench.camera.pose() {
            Some((position, look_at)) => {
                commands
                    .entity(camera)
                    .remove::<WASDCameraController>()
                    .insert(ScriptedCameraPose {
                        position: Meters3::from_engine(heading * position),
                        look_at: Meters3::from_engine(heading * look_at),
                    });
            }
            None => {
                commands
                    .entity(camera)
                    .remove::<ScriptedCameraPose>()
                    .insert(WASDCameraController);
            }
        }
    }
}

/// Marks the top-left readout.
#[derive(Component)]
struct Readout;

/// Marks a lane's projected label.
#[derive(Component)]
struct LaneLabel(usize);

/// Fixed label width in pixels; labels centre on the projected point.
const LABEL_WIDTH: f32 = 260.0;

/// How far above a lane's middle its label floats, in engine world units - it
/// is projected through the camera, so it stays in Bevy space.
const LABEL_LIFT: f32 = 3.0;

fn spawn_readout(commands: &mut Commands) {
    commands.spawn((
        Readout,
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(13.0),
            ..default()
        },
        TextColor(Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(12.0),
            top: Val::Px(12.0),
            ..default()
        },
    ));
}

fn spawn_lane_label(commands: &mut Commands, lane: usize) {
    commands.spawn((
        LaneLabel(lane),
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(13.0),
            ..default()
        },
        TextColor(Color::WHITE),
        TextLayout::justify(Justify::Center),
        Node {
            position_type: PositionType::Absolute,
            width: Val::Px(LABEL_WIDTH),
            ..default()
        },
    ));
}

/// One lane's line of the readout: its speed, and what the policy gives it.
fn lane_line(bench: &Bench, speed: f32) -> String {
    let life = bench.policy.lifetime(bench, speed);
    format!(
        "{}  wake {:.3} s = {}",
        speed_label(speed),
        life,
        meters(life * speed)
    )
}

/// Rewrite the readout from the settings.
fn update_readout(
    bench: Res<Bench>,
    budget: Res<GraphicsBudget>,
    q_lit: Query<(), LitSlots>,
    mut q_readout: Query<&mut Text, With<Readout>>,
) {
    let Ok(mut text) = q_readout.single_mut() else {
        return;
    };
    let on = |flag: bool| if flag { "on" } else { "off" };
    let mut lines = vec![
        format!(
            "RAILGUN WAKE BENCH   policy {}   bore {}   quality {}   lights {}/{}   time {}x{}",
            bench.policy.label(),
            HEADINGS[bench.heading].0,
            budget.preset().map_or("Custom", GraphicsQuality::label),
            q_lit.iter().count(),
            budget.transient_lights,
            TIME_SCALES[bench.speed_step],
            if bench.paused { " PAUSED" } else { "" },
        ),
        LANE_SPEEDS
            .iter()
            .map(|&speed| lane_line(&bench, speed))
            .collect::<Vec<_>>()
            .join("   |   "),
        String::new(),
    ];
    for (index, tune) in Tune::ALL.iter().enumerate() {
        let cursor = if index == bench.selected { ">" } else { " " };
        lines.push(format!(
            "{cursor} {:<20} {}",
            tune.label(),
            tune.show(tune.get(&bench))
        ));
    }
    lines.push(String::new());
    lines.push(format!(
        "[H] haze {}   [J] filaments {}   [L] light {}   [T] spread along travel {}",
        on(bench.haze),
        on(bench.filaments),
        on(bench.light),
        on(bench.spread),
    ));
    lines.push(format!(
        "[1-3] policy   [Enter] volley   [F] auto-fire {}   [P] pause   [ [ ] ] slow motion   [C] camera {}   [B] bore   [G] quality   [R] reset",
        on(bench.auto_fire),
        bench.camera.label(),
    ));
    lines.push("[Up/Down] pick a slider   [Left/Right] move it   [Shift] coarse".to_string());
    if !budget.particles {
        lines.push(
            "Low preset: no particles spawn; the tracer and the dart are the whole slug."
                .to_string(),
        );
    }
    **text = lines.join("\n");
}

/// Pin each lane's label over the lane's middle, through the scenario camera.
fn place_lane_labels(
    bench: Res<Bench>,
    q_camera: Query<(&Camera, &GlobalTransform), With<ScenarioCameraMarker>>,
    mut q_labels: Query<(&LaneLabel, &mut Text, &mut Node, &mut Visibility)>,
) {
    let Ok((camera, camera_transform)) = q_camera.single() else {
        return;
    };
    for (label, mut text, mut node, mut visibility) in &mut q_labels {
        let speed = LANE_SPEEDS[label.0];
        **text = lane_line(&bench, speed);
        let anchor =
            heading_rotation(bench.heading) * (lane_origin(label.0) + Vec3::Y * LABEL_LIFT);
        match camera.world_to_viewport(camera_transform, anchor) {
            Ok(position) => {
                node.left = Val::Px(position.x - LABEL_WIDTH / 2.0);
                node.top = Val::Px(position.y);
                visibility.set_if_neq(Visibility::Inherited);
            }
            Err(_) => {
                visibility.set_if_neq(Visibility::Hidden);
            }
        }
    }
}

/// The slow-motion step the captures are shot at: a tenth speed, so every
/// lane's slug is still in flight when the shutter fires.
#[cfg(feature = "debug")]
const CAPTURE_SPEED_STEP: usize = 3;

/// Environment switch for the RECORDED cut.
///
/// `NOVA_WAKE_LOOP=1` records the close pass as [`LOOP_NAME`] instead of
/// walking the stills: one run, one loop, because the recording is the world
/// running and the stills pose it, so the two cuts are two rows of the capture
/// table. A value other than `0` or `1` is an authoring error and panics
/// rather than walking the stills under the loop's row.
#[cfg(feature = "debug")]
const LOOP_ENV: &str = "NOVA_WAKE_LOOP";

/// The loop the recorded cut writes - the webm's file stem. A news figure,
/// frozen once its post ships (`scripts/capture-web-media.sh`).
#[cfg(feature = "debug")]
const LOOP_NAME: &str = "news-0130-railgun-wake";

/// The lane the recorded cut follows: the middle one, which the close pose
/// frames broadside.
#[cfg(feature = "debug")]
const LOOP_LANE: usize = 1;

/// The slow-motion step the crossing is recorded at: a twentieth speed, so
/// the middle lane's slug takes most of a second to cross the close pose's
/// window and the wake grows behind it frame by frame instead of appearing.
#[cfg(feature = "debug")]
const LOOP_SPEED_STEP: usize = 4;

/// Engine world units the middle lane's slug has flown when the clock slows.
///
/// Well short of the close pose's window (which opens 128 units down the
/// lane): the slowdown is asked for by a step and applied by `apply_clock` a
/// frame later, and a frame of real time is 25 units of that lane, so a
/// request made at the window's edge lands with the slug already across it
/// and the crossing recorded at full speed - which is no crossing at all. Two
/// real frames of margin, and the rest of the approach is under a second of
/// slow motion with the plates still dark.
#[cfg(feature = "debug")]
const LOOP_SLOW_AT: f32 = 60.0;

/// Engine world units the slug has flown when the clock is handed back: past
/// the far edge of the window, so the crossing is recorded whole and the wake
/// it left dissolves at its own speed. The loop then closes on the same empty
/// range it opened on, which is what makes it loop.
#[cfg(feature = "debug")]
const LOOP_PASSED_AT: f32 = 156.0;

/// Recorded seconds of the empty range either side of the volley, so a reader
/// who arrives mid-loop sees the plates dark before anything lights them.
#[cfg(feature = "debug")]
const LOOP_HOLD_SECS: f32 = 0.6;

/// Whether THIS run records the cut.
#[cfg(feature = "debug")]
fn loop_cut() -> bool {
    let Ok(raw) = std::env::var(LOOP_ENV) else {
        return false;
    };
    match raw.as_str() {
        "0" => false,
        "1" => true,
        other => panic!("{LOOP_ENV}={other:?} must be 0 or 1"),
    }
}

/// One frame of the capture walk.
#[cfg(feature = "debug")]
struct Shot {
    policy: WakePolicy,
    camera: CameraPose,
    /// Index into [`HEADINGS`]: the bore the range is turned to.
    heading: usize,
    quality: GraphicsQuality,
    /// The lane whose slug the shutter waits on.
    lane: usize,
    /// Engine world units that slug has flown from its lane start when the
    /// shutter fires - it is compared against a `Transform`.
    ///
    /// Flight distance and not a frame count, because frames are wall-clock
    /// and a software renderer draws a tenth of them: a count tuned on a GPU
    /// shoots an empty lane on the probe box.
    travel: f32,
    haze: bool,
    filaments: bool,
    path: &'static str,
}

/// The shots, in order: one wide frame per policy, then the shipped policy
/// from the two closer poses, each layer of the wake alone from the close
/// pose, the close pose again on the Medium and Low presets, and last the wide
/// and close poses with the range turned to each other bore of [`HEADINGS`].
#[cfg(feature = "debug")]
const SHOTS: [Shot; 13] = [
    // 1.6 km at 15 km/s is 0.107 s of flight: the slowest slug has covered
    // 270 m and every lane is in flight.
    Shot {
        policy: WakePolicy::FixedLifetime,
        camera: CameraPose::Wide,
        heading: 0,
        quality: GraphicsQuality::High,
        lane: 2,
        travel: 160.0,
        haze: true,
        filaments: true,
        path: "railgun-wake-fixed-lifetime.png",
    },
    Shot {
        policy: WakePolicy::FixedDistance,
        camera: CameraPose::Wide,
        heading: 0,
        quality: GraphicsQuality::High,
        lane: 2,
        travel: 160.0,
        haze: true,
        filaments: true,
        path: "railgun-wake-fixed-distance.png",
    },
    Shot {
        policy: WakePolicy::ClampedLifetime,
        camera: CameraPose::Wide,
        heading: 0,
        quality: GraphicsQuality::High,
        lane: 2,
        travel: 160.0,
        haze: true,
        filaments: true,
        path: "railgun-wake-clamped.png",
    },
    Shot {
        policy: WakePolicy::FixedLifetime,
        camera: CameraPose::Chase,
        heading: 0,
        quality: GraphicsQuality::High,
        lane: 2,
        travel: 120.0,
        haze: true,
        filaments: true,
        path: "railgun-wake-chase.png",
    },
    // The close pose frames the middle lane from z = -32 to -8: with its slug
    // at -28 the wake fills the frame and the slug sits at its leading edge.
    Shot {
        policy: WakePolicy::FixedLifetime,
        camera: CameraPose::Close,
        heading: 0,
        quality: GraphicsQuality::High,
        lane: 1,
        travel: 148.0,
        haze: true,
        filaments: true,
        path: "railgun-wake-close.png",
    },
    Shot {
        policy: WakePolicy::FixedLifetime,
        camera: CameraPose::Close,
        heading: 0,
        quality: GraphicsQuality::High,
        lane: 1,
        travel: 148.0,
        haze: true,
        filaments: false,
        path: "railgun-wake-close-haze.png",
    },
    Shot {
        policy: WakePolicy::FixedLifetime,
        camera: CameraPose::Close,
        heading: 0,
        quality: GraphicsQuality::High,
        lane: 1,
        travel: 148.0,
        haze: false,
        filaments: true,
        path: "railgun-wake-close-filaments.png",
    },
    Shot {
        policy: WakePolicy::FixedLifetime,
        camera: CameraPose::Close,
        heading: 0,
        quality: GraphicsQuality::Medium,
        lane: 1,
        travel: 148.0,
        haze: true,
        filaments: true,
        path: "railgun-wake-close-medium.png",
    },
    // Low: no particles and no transient lights. What is left is the dart
    // and the tracer, which is the whole of the slug on that preset.
    Shot {
        policy: WakePolicy::FixedLifetime,
        camera: CameraPose::Close,
        heading: 0,
        quality: GraphicsQuality::Low,
        lane: 1,
        travel: 148.0,
        haze: true,
        filaments: true,
        path: "railgun-wake-close-low.png",
    },
    // The same two framings on the other bores. The camera turns with the
    // range, so each of these must match its -Z frame above: a wake that lies
    // across the lane here is a wake vector applied in the wrong frame.
    Shot {
        policy: WakePolicy::FixedLifetime,
        camera: CameraPose::Wide,
        heading: 1,
        quality: GraphicsQuality::High,
        lane: 2,
        travel: 160.0,
        haze: true,
        filaments: true,
        path: "railgun-wake-bore-x-wide.png",
    },
    Shot {
        policy: WakePolicy::FixedLifetime,
        camera: CameraPose::Close,
        heading: 1,
        quality: GraphicsQuality::High,
        lane: 1,
        travel: 148.0,
        haze: true,
        filaments: true,
        path: "railgun-wake-bore-x-close.png",
    },
    Shot {
        policy: WakePolicy::FixedLifetime,
        camera: CameraPose::Wide,
        heading: 2,
        quality: GraphicsQuality::High,
        lane: 2,
        travel: 160.0,
        haze: true,
        filaments: true,
        path: "railgun-wake-bore-oblique-wide.png",
    },
    Shot {
        policy: WakePolicy::FixedLifetime,
        camera: CameraPose::Close,
        heading: 2,
        quality: GraphicsQuality::High,
        lane: 1,
        travel: 148.0,
        haze: true,
        filaments: true,
        path: "railgun-wake-bore-oblique-close.png",
    },
];

/// Advance once the graphics budget has followed `quality`.
///
/// The budget is what the slug's observer reads when it decides whether a
/// wake spawns, and it follows the quality a frame behind the write, so a
/// volley fired on the write's own frame would be dressed for the previous
/// preset.
#[cfg(feature = "debug")]
fn budget_follows(quality: GraphicsQuality) -> Arc<Predicate> {
    Arc::new(move |world: &World| {
        world
            .get_resource::<GraphicsBudget>()
            .is_some_and(|budget| *budget == GraphicsBudget::for_quality(quality))
    })
}

/// Advance once the slug on `lane` has flown `travel` engine world units down
/// it, on whichever bore the range is turned to.
#[cfg(feature = "debug")]
fn slug_flew(lane: usize, travel: f32) -> Arc<Predicate> {
    let reached = LANE_HALF - travel;
    Arc::new(move |world: &World| {
        let to_range = heading_rotation(world.resource::<Bench>().heading).inverse();
        world
            .try_query::<(&LaneSlug, &Transform)>()
            .is_some_and(|mut query| {
                query.iter(world).any(|(slug, transform)| {
                    slug.0 == lane && (to_range * transform.translation).z <= reached
                })
            })
    })
}

/// Advance once no slug and no wake is left on the range.
#[cfg(feature = "debug")]
fn lanes_clear() -> Arc<Predicate> {
    Arc::new(|world: &World| {
        world
            .try_query_filtered::<(), Or<(With<LaneSlug>, With<RailgunWakeEmitter>)>>()
            .is_none_or(|mut query| query.iter(world).next().is_none())
    })
}

/// Take the bench's own text - the readout and the lane labels - out of the
/// recording. The stills keep theirs, a caption being what makes a frame
/// reproducible; a loop on a post is a picture, not a reading.
#[cfg(feature = "debug")]
fn strip_bench_text(world: &mut World) {
    let text: Vec<Entity> = world
        .query_filtered::<Entity, Or<(With<Readout>, With<LaneLabel>)>>()
        .iter(world)
        .collect();
    for entity in text {
        world.despawn(entity);
    }
}

/// The recorded cut: the close pose under the shipped policy and preset, one
/// volley slowed to a twentieth as the middle lane's slug enters the frame,
/// and real time again once it has left, so the wake dissolves at its own
/// speed and the loop closes on the empty range it opened on.
#[cfg(feature = "debug")]
fn wake_loop(
    script: nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates>,
) -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    script
        .step("pose the close pass")
        .on_enter(|world: &mut World| {
            strip_bench_text(world);
            let mut bench = world.resource_mut::<Bench>();
            bench.policy = WakePolicy::default();
            bench.camera = CameraPose::Close;
            bench.haze = true;
            bench.filaments = true;
            bench.speed_step = 0;
            world
                .resource_mut::<GraphicsBudget>()
                .set_if_neq(GraphicsBudget::for_quality(GraphicsQuality::High));
        })
        .until(budget_follows(GraphicsQuality::High))
        .deadline(STEP_DEADLINE_SECS)
        .add()
        .step("open the wake loop")
        .on_enter(|world| loop_start(world, LOOP_NAME))
        .add()
        .step("hold the empty range")
        .until(elapsed(LOOP_HOLD_SECS))
        .add()
        .step("volley at real time")
        .on_enter(|world: &mut World| world.resource_mut::<VolleyClock>().requested = true)
        .until(slug_flew(LOOP_LANE, LOOP_SLOW_AT))
        .deadline(STEP_DEADLINE_SECS)
        .add()
        .step("slow the crossing")
        .on_enter(|world: &mut World| {
            world.resource_mut::<Bench>().speed_step = LOOP_SPEED_STEP;
        })
        .until(slug_flew(LOOP_LANE, LOOP_PASSED_AT))
        .deadline(STEP_DEADLINE_SECS)
        .add()
        .step("let the wake go at real time")
        .on_enter(|world: &mut World| world.resource_mut::<Bench>().speed_step = 0)
        .until(lanes_clear())
        .deadline(STEP_DEADLINE_SECS)
        .add()
        .step("hold the empty range again")
        .until(elapsed(LOOP_HOLD_SECS))
        .add()
        .step("close the wake loop")
        .on_enter(|world| loop_end(world, LOOP_NAME))
        .until(loop_written(LOOP_NAME))
        .deadline(120.0)
        .add()
}

/// The driven walk: stand the range up, then for each shot fire one volley
/// in slow motion from its pose and shoot it once the lead slug is where the
/// shot wants it. Under [`LOOP_ENV`] the walk records [`wake_loop`] instead.
#[cfg(feature = "debug")]
fn bench_script() -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    let mut script = nova_protocol::nova_debug::harness::AutopilotPlugin::<GameStates>::new()
        .step("wait for the bench scene")
        .enter(GameStates::Loading)
        .until(and(
            state_is(GameStates::Playing),
            scenario_camera_present(),
        ))
        .deadline(STEP_DEADLINE_SECS)
        .add()
        .step("take the trigger off the clock")
        .on_enter(|world: &mut World| {
            let mut bench = world.resource_mut::<Bench>();
            bench.auto_fire = false;
            bench.camera = CameraPose::Wide;
        })
        .until(frames(SETTLE_FRAMES))
        .add();

    if loop_cut() {
        return wake_loop(script);
    }

    for shot in SHOTS {
        let Shot {
            policy,
            camera,
            heading,
            quality,
            lane,
            travel,
            haze,
            filaments,
            path,
        } = shot;
        script = script
            .step(format!(
                "select {} from {} on bore {}",
                policy.label(),
                camera.label(),
                HEADINGS[heading].0
            ))
            .on_enter(move |world: &mut World| {
                let mut bench = world.resource_mut::<Bench>();
                bench.policy = policy;
                bench.camera = camera;
                bench.heading = heading;
                bench.haze = haze;
                bench.filaments = filaments;
                bench.speed_step = CAPTURE_SPEED_STEP;
                world
                    .resource_mut::<GraphicsBudget>()
                    .set_if_neq(GraphicsBudget::for_quality(quality));
            })
            .until(budget_follows(quality))
            .deadline(STEP_DEADLINE_SECS)
            .add()
            .step(format!("volley under {}", policy.label()))
            .on_enter(|world: &mut World| world.resource_mut::<VolleyClock>().requested = true)
            .until(slug_flew(lane, travel))
            .deadline(STEP_DEADLINE_SECS)
            .add()
            .step(format!("shoot {path}"))
            .on_enter(move |world: &mut World| shoot(world, path))
            .until(shot_written(path))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("let the lanes clear")
            .on_enter(|world: &mut World| world.resource_mut::<Bench>().speed_step = 0)
            .until(lanes_clear())
            .deadline(STEP_DEADLINE_SECS)
            .add();
    }
    script
}
