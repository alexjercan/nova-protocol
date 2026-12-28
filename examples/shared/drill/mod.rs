//! The drill engine: what the soak drills under `examples/drills/` share.
//!
//! A drill is a list of ACTS over the shipped app. Each act holds for a stated
//! number of REAL seconds while its closure abuses the game, and the acts of
//! one drill add up to at least [`MIN_TIMELINE_SECS`]. The engine boots the
//! world, runs the acts on the ordinary [`AutopilotPlugin`], logs every frame
//! and once a second takes a census, then writes what it saw.
//!
//! REAL seconds, because the autopilot's own `elapsed` runs on `Time`, which
//! stops while the game is paused and is clamped on a slow frame. A drill that
//! opens the pause menu would otherwise hold for ever.
//!
//! What a drill claims is structural and is listed in its [`Drill::check`]s: a
//! failed check is recorded, the run goes on, and the process exits non-zero
//! at the end, so one fault does not hide the next. Every drill also carries
//! the engine's own claims: every body's position, velocity and health stays
//! finite for the whole run. Frame times are RECORDED and never asserted.
//!
//! Output goes to `$NOVA_DRILL_OUT`, else `target/drills/<name>/`:
//! `frames.csv` (one row a frame), `census.csv` (one row a second) and
//! `summary.json` (per-act frame statistics, the checks, the marks).
//!
//! Include with `#[path = "../shared/drill/mod.rs"] pub mod drill;` - PUB, for
//! the reason `world_fixture` gives: no drill uses all of it, and a reachable
//! `pub` module is not dead code.

use std::{
    fs::File,
    io::{BufWriter, Write},
    path::PathBuf,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use avian3d::prelude::{AngularVelocity, Collider, LinearVelocity, Position, RigidBody};
use bevy::prelude::*;
use nova_autopilot::completion::DEADLINE_ENV;
use nova_protocol::{nova_debug::harness::AutopilotPlugin, prelude::*};
use nova_world::prelude::SectorRoot;

#[path = "../encounter_range.rs"]
pub mod encounter_range;
pub mod kit;
pub mod screen;

/// The shortest timeline a drill may have: five minutes of acts.
pub const MIN_TIMELINE_SECS: f32 = 300.0;
/// How long a world or a scene may take to come up.
const BOOT_DEADLINE_SECS: f32 = 120.0;
/// Real seconds the run may overrun its timeline before the harness ends it.
const OVERRUN_SECS: f32 = 240.0;
/// The world seed the open-world drills start on: `system_encounters`'s.
pub const DRILL_SEED: u32 = 17;

type EnterFn = Arc<dyn Fn(&mut World) + Send + Sync>;
type EachFn = Arc<dyn Fn(&mut World, Beat) + Send + Sync>;
type CheckFn = Arc<dyn Fn(&mut World) -> Result<String, String> + Send + Sync>;
type SceneFn = Arc<dyn Fn(&World) -> ScenarioConfig + Send + Sync>;

/// Where one frame stands inside its act, in real seconds.
#[derive(Clone, Copy, Debug)]
pub struct Beat {
    /// Seconds since the act began.
    pub t: f32,
    /// Seconds since the previous frame.
    pub dt: f32,
    /// Frames since the act began.
    pub frame: u32,
}

impl Beat {
    /// Whether this frame crosses a multiple of `period` seconds. True on the
    /// act's first frame.
    pub fn every(self, period: f32) -> bool {
        self.frame <= 1 || (self.t / period).floor() > ((self.t - self.dt) / period).floor()
    }

    /// How many whole periods of `period` seconds have passed.
    pub fn count(self, period: f32) -> u32 {
        (self.t / period) as u32
    }
}

/// What a drill boots into.
#[derive(Clone)]
pub enum Boot {
    /// The main menu, untouched.
    Menu,
    /// New Game on `seed` as `role`, docked at its station. With `save`, a
    /// real save folder under the drill's own profile, so sector crossings
    /// write it.
    OpenWorld {
        seed: u32,
        role: &'static str,
        save: bool,
    },
    /// A shipped scenario, by id.
    Shipped(&'static str),
    /// A scenario this drill builds.
    Scene(SceneFn),
}

impl Boot {
    /// The saved open world the player plays, armed.
    pub fn saved_world() -> Self {
        Self::OpenWorld {
            seed: DRILL_SEED,
            role: "base/bounty_hunter",
            save: true,
        }
    }

    /// A scenario this drill builds.
    pub fn scene(build: impl Fn(&World) -> ScenarioConfig + Send + Sync + 'static) -> Self {
        Self::Scene(Arc::new(build))
    }
}

struct Act {
    name: String,
    secs: f32,
    enter: Vec<EnterFn>,
    each: Option<EachFn>,
    checks: Vec<(&'static str, CheckFn)>,
}

/// One soak drill, written as a chain and handed to [`Drill::run`].
pub struct Drill {
    name: &'static str,
    boot: Boot,
    setup: Vec<Box<dyn FnOnce(&mut App)>>,
    acts: Vec<Act>,
}

impl Drill {
    pub fn new(name: &'static str, boot: Boot) -> Self {
        Self {
            name,
            boot,
            setup: Vec::new(),
            acts: Vec::new(),
        }
    }

    /// Add resources, systems or observers of the drill's own.
    pub fn setup(mut self, setup: impl FnOnce(&mut App) + 'static) -> Self {
        self.setup.push(Box::new(setup));
        self
    }

    /// Hold for `secs` real seconds, running `each` on every frame.
    pub fn act(
        mut self,
        name: impl Into<String>,
        secs: f32,
        each: impl Fn(&mut World, Beat) + Send + Sync + 'static,
    ) -> Self {
        self.acts.push(Act {
            name: name.into(),
            secs,
            enter: Vec::new(),
            each: Some(Arc::new(each)),
            checks: Vec::new(),
        });
        self
    }

    /// Hold for `secs` real seconds and touch nothing.
    pub fn hold(self, name: impl Into<String>, secs: f32) -> Self {
        self.act(name, secs, |_, _| {})
    }

    /// Run `enter` once as the act just added begins.
    pub fn enter(mut self, enter: impl Fn(&mut World) + Send + Sync + 'static) -> Self {
        let act = self.acts.last_mut().expect("drill: enter follows an act");
        act.enter.push(Arc::new(enter));
        self
    }

    /// Judge the act just added as it ends: `Ok` and `Err` both carry what was
    /// read. The slug is this claim's `outcome:` marker.
    pub fn check(
        mut self,
        slug: &'static str,
        check: impl Fn(&mut World) -> Result<String, String> + Send + Sync + 'static,
    ) -> Self {
        let act = self.acts.last_mut().expect("drill: check follows an act");
        act.checks.push((slug, Arc::new(check)));
        self
    }

    /// Build the app and play the drill.
    ///
    /// # Panics
    ///
    /// When the acts add up to less than [`MIN_TIMELINE_SECS`].
    pub fn run(self) -> AppExit {
        let timeline: f32 = self.acts.iter().map(|act| act.secs).sum();
        assert!(
            timeline >= MIN_TIMELINE_SECS,
            "drill {}: the acts hold for {timeline} s; a drill holds for at least \
             {MIN_TIMELINE_SECS} s",
            self.name
        );
        // A drill has no hand-played half, so it arms the autopilot itself.
        if std::env::var_os("NOVA_AUTOPILOT").is_none() {
            std::env::set_var("NOVA_AUTOPILOT", "1");
        }
        if std::env::var_os(DEADLINE_ENV).is_none() {
            let deadline = timeline + BOOT_DEADLINE_SECS + OVERRUN_SECS;
            std::env::set_var(DEADLINE_ENV, format!("{deadline}"));
        }
        let out = std::env::var_os("NOVA_DRILL_OUT").map_or_else(
            || {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("target/drills")
                    .join(self.name)
            },
            PathBuf::from,
        );
        std::fs::create_dir_all(&out).expect("drill: the output directory must be writable");
        // The drill's own settings, saves and mods: never the player's.
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("the clock is after 1970")
            .as_nanos();
        let profile = out.join(format!("profile-{}-{stamp}", std::process::id()));
        std::env::set_var(
            nova_assets::mod_cache::MOD_CACHE_ROOT_ENV,
            profile.join("mods"),
        );
        std::env::set_var(nova_assets::storage::CONFIG_ROOT_ENV, profile);

        let mut app = nova_protocol::prelude::editor_app(true, None);
        app.insert_resource(DrillLog::new(self.name, out, timeline));
        app.insert_resource(DrillBoot {
            boot: self.boot.clone(),
            started: false,
        });
        app.add_systems(OnEnter(GameStates::MainMenu), start_the_drill);
        app.add_systems(First, (log_the_frame, take_the_census).chain());
        app.add_systems(FixedFirst, |mut log: ResMut<DrillLog>| log.steps += 1);
        app.add_plugins(screen::plugin);
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        for setup in self.setup {
            setup(&mut app);
        }

        let boot = self.boot;
        let ready: Arc<dyn Fn(&World) -> bool + Send + Sync> =
            Arc::new(move |world: &World| boot_is_ready(world, &boot));
        let mut script = AutopilotPlugin::<GameStates>::new()
            .step("boot the drill")
            .until(ready)
            .deadline(BOOT_DEADLINE_SECS)
            .add();
        for act in self.acts {
            let Act {
                name,
                secs,
                enter,
                each,
                checks,
            } = act;
            let mut step = script
                .step(name.clone())
                .on_enter(move |world: &mut World| {
                    world.resource_mut::<DrillLog>().begin_act(&name);
                });
            for enter in enter {
                step = step.on_enter(move |world: &mut World| enter(world));
            }
            script = step
                .each(move |world: &mut World, _, _| {
                    let dt = world.resource::<Time<Real>>().delta_secs();
                    let beat = {
                        let mut log = world.resource_mut::<DrillLog>();
                        log.act_t += dt;
                        log.act_frame += 1;
                        Beat {
                            t: log.act_t,
                            dt,
                            frame: log.act_frame,
                        }
                    };
                    if beat.t < secs {
                        if let Some(each) = &each {
                            each(world, beat);
                        }
                        return;
                    }
                    // The last frame of the act: judge it once.
                    for (slug, check) in &checks {
                        let verdict = check(world);
                        judge(world, slug, verdict);
                    }
                    world.resource_mut::<DrillLog>().act_done = true;
                })
                .until(Arc::new(|world: &World| {
                    world.resource::<DrillLog>().act_done
                }))
                .add();
        }
        app.add_plugins(
            script
                .step("write the drill down")
                .on_enter(finish_the_drill)
                .add(),
        );
        app.run()
    }
}

/// What the drill boots, and whether it has.
#[derive(Resource)]
struct DrillBoot {
    boot: Boot,
    started: bool,
}

/// Leave the menu for the drill's own world, once.
fn start_the_drill(world: &mut World) {
    let boot = {
        let mut boot = world.resource_mut::<DrillBoot>();
        if boot.started {
            return;
        }
        boot.started = true;
        boot.boot.clone()
    };
    match boot {
        Boot::Menu => {}
        Boot::OpenWorld { seed, role, save } => kit::new_game(world, seed, role, save),
        Boot::Shipped(id) => kit::play_scenario(world, id),
        Boot::Scene(build) => {
            let scenario = build(world);
            let id = scenario.id.clone();
            world
                .resource_mut::<GameScenarios>()
                .insert(id.clone(), scenario);
            kit::play_scenario(world, &id);
        }
    }
}

/// Whether the booted thing stands.
fn boot_is_ready(world: &World, boot: &Boot) -> bool {
    if !world.resource::<DrillBoot>().started {
        return false;
    }
    match boot {
        Boot::Menu => true,
        Boot::OpenWorld { .. } => {
            encounter_range::window_streamed(world)
                && encounter_range::the_player(world)
                    .is_some_and(|player| world.get::<DockedShip>(player).is_some())
        }
        Boot::Shipped(_) | Boot::Scene(_) => {
            *world.resource::<State<GameStates>>().get() == GameStates::Playing
                && world
                    .get_resource::<CurrentScenario>()
                    .is_some_and(|current| current.is_some())
                && !world.resource::<ScenarioLoadGate>().is_held()
        }
    }
}

struct Verdict {
    slug: String,
    held: bool,
    read: String,
}

struct ActLog {
    name: String,
    frames: Vec<f32>,
    steps: u32,
}

/// Everything the drill has seen so far.
#[derive(Resource)]
pub struct DrillLog {
    name: &'static str,
    out: PathBuf,
    timeline: f32,
    acts: Vec<ActLog>,
    act_t: f32,
    act_frame: u32,
    act_done: bool,
    steps: u32,
    frames_csv: BufWriter<File>,
    census_csv: BufWriter<File>,
    next_census: f32,
    verdicts: Vec<Verdict>,
    marks: Vec<(f32, String)>,
    /// The first non-finite reading of the run, if any.
    broken: Option<String>,
}

impl DrillLog {
    fn new(name: &'static str, out: PathBuf, timeline: f32) -> Self {
        let open = |file: &str| {
            BufWriter::new(File::create(out.join(file)).expect("drill: the log must open"))
        };
        let mut frames_csv = open("frames.csv");
        let mut census_csv = open("census.csv");
        writeln!(frames_csv, "t,ms,act,steps,entities").expect("drill: the log must write");
        writeln!(
            census_csv,
            "t,act,entities,bodies,colliders,meshes_drawn,point_lights,nodes,ships,sections,\
             sectors,mesh_assets,material_assets,image_assets,rss_mb"
        )
        .expect("drill: the log must write");
        Self {
            name,
            out,
            timeline,
            acts: vec![ActLog {
                name: "boot".into(),
                frames: Vec::new(),
                steps: 0,
            }],
            act_t: 0.0,
            act_frame: 0,
            act_done: false,
            steps: 0,
            frames_csv,
            census_csv,
            next_census: 0.0,
            verdicts: Vec::new(),
            marks: Vec::new(),
            broken: None,
        }
    }

    fn begin_act(&mut self, name: &str) {
        info!("drill {}: act '{name}'", self.name);
        self.acts.push(ActLog {
            name: name.to_string(),
            frames: Vec::new(),
            steps: 0,
        });
        self.act_t = 0.0;
        self.act_frame = 0;
        self.act_done = false;
    }
}

/// Write one line of evidence into the summary: what the drill did, when.
pub fn mark(world: &mut World, text: impl Into<String>) {
    let now = world.resource::<Time<Real>>().elapsed_secs();
    let text = text.into();
    info!("drill mark: {text}");
    world.resource_mut::<DrillLog>().marks.push((now, text));
}

fn judge(world: &mut World, slug: &str, verdict: Result<String, String>) {
    let (held, read) = match verdict {
        Ok(read) => (true, read),
        Err(read) => (false, read),
    };
    if held {
        info!("drill check held: {slug}: {read}");
        nova_probe::probe_marker(
            world,
            &format!("outcome: {slug}"),
            serde_json::json!({ "read": read }),
        );
    } else {
        error!("drill check FAILED: {slug}: {read}");
    }
    world.resource_mut::<DrillLog>().verdicts.push(Verdict {
        slug: slug.to_string(),
        held,
        read,
    });
}

fn log_the_frame(mut log: ResMut<DrillLog>, real: Res<Time<Real>>, all: Query<()>) {
    let ms = real.delta_secs() * 1000.0;
    let (now, act, steps, entities) = (
        real.elapsed_secs(),
        log.acts.len() - 1,
        log.steps,
        all.iter().len(),
    );
    writeln!(log.frames_csv, "{now:.4},{ms:.3},{act},{steps},{entities}")
        .expect("drill: the log must write");
    log.steps = 0;
    let act = log.acts.last_mut().expect("drill: boot is always an act");
    act.frames.push(ms);
    act.steps += steps;
}

/// Resident memory in MB, or 0 where the platform does not say.
fn resident_mb() -> u64 {
    std::fs::read_to_string("/proc/self/statm")
        .ok()
        .and_then(|statm| statm.split_whitespace().nth(1)?.parse::<u64>().ok())
        .map_or(0, |pages| pages * 4096 / 1_048_576)
}

type BodyRead<'a> = (
    Entity,
    &'a Position,
    Option<&'a LinearVelocity>,
    Option<&'a AngularVelocity>,
);

/// Once a second: how much of everything there is, and whether any of it has
/// stopped being a number.
#[expect(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "one census reads one of everything"
)]
fn take_the_census(
    mut log: ResMut<DrillLog>,
    real: Res<Time<Real>>,
    all: Query<()>,
    bodies: Query<BodyRead, With<RigidBody>>,
    colliders: Query<(), With<Collider>>,
    drawn: Query<&ViewVisibility, With<Mesh3d>>,
    counts: (
        Query<(), With<PointLight>>,
        Query<(), With<Node>>,
        Query<(), With<SpaceshipRootMarker>>,
        Query<(), With<SectionMarker>>,
        Query<(), With<SectorRoot>>,
    ),
    health: Query<(Entity, &Health)>,
    assets: (
        Res<Assets<Mesh>>,
        Res<Assets<StandardMaterial>>,
        Res<Assets<Image>>,
    ),
) {
    let now = real.elapsed_secs();
    if now < log.next_census {
        return;
    }
    log.next_census = now + 1.0;
    let act = log.acts.len() - 1;
    let (lights, nodes, ships, sections, sectors) = counts;
    writeln!(
        log.census_csv,
        "{now:.1},{act},{},{},{},{},{},{},{},{},{},{},{},{},{}",
        all.iter().len(),
        bodies.iter().len(),
        colliders.iter().len(),
        drawn.iter().filter(|seen| seen.get()).count(),
        lights.iter().len(),
        nodes.iter().len(),
        ships.iter().len(),
        sections.iter().len(),
        sectors.iter().len(),
        assets.0.len(),
        assets.1.len(),
        assets.2.len(),
        resident_mb(),
    )
    .expect("drill: the log must write");
    log.frames_csv.flush().expect("drill: the log must write");
    log.census_csv.flush().expect("drill: the log must write");

    if log.broken.is_some() {
        return;
    }
    let body = bodies.iter().find(|(_, position, velocity, spin)| {
        !position.0.is_finite()
            || velocity.is_some_and(|velocity| !velocity.0.is_finite())
            || spin.is_some_and(|spin| !spin.0.is_finite())
    });
    let broken = body
        .map(|(entity, position, velocity, spin)| {
            format!("{now:.1} s: body {entity} at {position:?} moving {velocity:?} {spin:?}")
        })
        .or_else(|| {
            health
                .iter()
                .find(|(_, health)| !health.current.is_finite() || !health.max.is_finite())
                .map(|(entity, health)| format!("{now:.1} s: {entity} holds {health:?}"))
        });
    if let Some(broken) = broken {
        error!("drill: a non-finite value: {broken}");
        log.broken = Some(broken);
    }
}

/// `sorted`'s value at quantile `q`.
fn quantile(sorted: &[f32], q: f32) -> f32 {
    sorted
        .get(((sorted.len() as f32 * q) as usize).min(sorted.len().saturating_sub(1)))
        .copied()
        .unwrap_or(0.0)
}

/// Judge the engine's own claims, write `summary.json` and end the run red if
/// anything failed.
fn finish_the_drill(world: &mut World) {
    let broken = world.resource::<DrillLog>().broken.clone();
    judge(
        world,
        "every body stayed finite",
        broken.map_or(Ok("no non-finite reading".into()), Err),
    );
    let mut log = world.resource_mut::<DrillLog>();
    let acts: Vec<serde_json::Value> = log
        .acts
        .iter()
        .map(|act| {
            let mut sorted = act.frames.clone();
            sorted.sort_by(f32::total_cmp);
            let total: f32 = sorted.iter().sum();
            let over = |ms: f32| sorted.iter().filter(|frame| **frame > ms).count();
            serde_json::json!({
                "act": act.name,
                "frames": sorted.len(),
                "secs": total / 1000.0,
                "mean_ms": total / sorted.len().max(1) as f32,
                "p50_ms": quantile(&sorted, 0.50),
                "p95_ms": quantile(&sorted, 0.95),
                "p99_ms": quantile(&sorted, 0.99),
                "p999_ms": quantile(&sorted, 0.999),
                "max_ms": sorted.last().copied().unwrap_or(0.0),
                "over_16ms": over(16.7),
                "over_33ms": over(33.4),
                "over_100ms": over(100.0),
                "fixed_steps": act.steps,
            })
        })
        .collect();
    let failed = log.verdicts.iter().filter(|verdict| !verdict.held).count();
    let summary = serde_json::json!({
        "drill": log.name,
        "timeline_secs": log.timeline,
        "acts": acts,
        "checks": log.verdicts.iter().map(|verdict| serde_json::json!({
            "slug": verdict.slug, "held": verdict.held, "read": verdict.read,
        })).collect::<Vec<_>>(),
        "marks": log.marks.iter().map(|(at, text)| serde_json::json!({
            "t": at, "text": text,
        })).collect::<Vec<_>>(),
        "failed": failed,
    });
    log.frames_csv.flush().expect("drill: the log must write");
    log.census_csv.flush().expect("drill: the log must write");
    std::fs::write(
        log.out.join("summary.json"),
        serde_json::to_string_pretty(&summary).expect("a summary is plain JSON"),
    )
    .expect("drill: the summary must write");
    info!("drill {}: done, {failed} check(s) failed", log.name);
    if failed > 0 {
        world.write_message(AppExit::error());
    }
}
