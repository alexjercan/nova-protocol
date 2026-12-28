//! What the ship, combat and flight drills share: a body found and placed by
//! its id, triggers pulled by hull, the fire and torpedo tallies, a field of a
//! thousand rocks, and the refit and repair verbs of a docked hull.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use avian3d::prelude::{
    AngularVelocity, ComputedCenterOfMass, LinearVelocity, Position, RigidBody, Rotation,
};
use bevy::{input::mouse::MouseMotion, prelude::*};
use nova_events::prelude::{EventAction, GameEventInfo};
use nova_probe::fixtures::prelude::SectionSpec;
use nova_protocol::{
    nova_events::{self, engine::GameEvent},
    nova_interface::hull::{
        design_section_code,
        prelude::{run_section_add, SectionAddCommand},
    },
    prelude::*,
};

use super::{
    super::{encounter_range::the_player, Beat},
    built_ship, dice, dice_direction, hulls_named, next_number, rock, sh, spawn, torpedo_rack,
};

/// A step longer than this between two frames is a teleport, not a flight.
const LONGEST_STEP: f32 = 400.0;
/// How near its aim a torpedo has to end to count as one that got through.
const REACHED: Meters = Meters(250.0);

/// Whether `beat` is the frame that stands `at` seconds into a round of
/// `round` seconds. A round starts with [`Beat::every`].
pub fn moment(beat: Beat, round: f32, at: f32) -> bool {
    let into = beat.t % round;
    into >= at && into - beat.dt < at
}

/// Move the mouse by `counts`, as the device reports it. The game reads it on
/// the next frame.
pub fn push_the_mouse(world: &mut World, counts: Vec2) {
    world.write_message(MouseMotion { delta: counts });
}

/// Turn the mouse wheel by `lines`, up when positive.
pub fn turn_the_wheel(world: &mut World, lines: f32) {
    nova_autopilot::prelude::scroll_lines(lines)(world);
}

// Bodies.

/// The ship or station root whose id is exactly `id`.
pub fn hull_named(world: &mut World, id: &str) -> Option<Entity> {
    world
        .query_filtered::<(Entity, &EntityId), With<SpaceshipRootMarker>>()
        .iter(world)
        .find(|(_, name)| name.0 == id)
        .map(|(hull, _)| hull)
}

/// Where the centre of mass of `body` is.
pub fn centre_of(world: &World, body: Entity) -> Option<Meters3> {
    let at = world.get::<Position>(body)?.0;
    let arm = match (
        world.get::<Rotation>(body),
        world.get::<ComputedCenterOfMass>(body),
    ) {
        (Some(turn), Some(centre)) => turn.0 * centre.0,
        _ => Vec3::ZERO,
    };
    Some(Meters3::from_engine(at + arm))
}

/// The velocity of `body`, in meters per second.
pub fn velocity_of(world: &World, body: Entity) -> Vec3 {
    world.get::<LinearVelocity>(body).map_or(Vec3::ZERO, |v| {
        Vec3::new(
            Meters::from_engine(v.0.x).get(),
            Meters::from_engine(v.0.y).get(),
            Meters::from_engine(v.0.z).get(),
        )
    })
}

/// The way the nose of `body` points.
pub fn nose_of(world: &World, body: Entity) -> Vec3 {
    world
        .get::<Rotation>(body)
        .map_or(Vec3::NEG_Z, |turn| turn.0 * Vec3::NEG_Z)
}

/// Put `body` at `at`, turned to `turn`, moving at `velocity` and not turning.
pub fn place(world: &mut World, body: Entity, at: Meters3, turn: Quat, velocity: MetersPerSecond3) {
    let engine = at.to_engine();
    let mut body = world.entity_mut(body);
    body.insert((
        Position(engine),
        Rotation(turn),
        LinearVelocity(velocity.to_engine()),
        AngularVelocity::ZERO,
    ));
    if let Some(mut transform) = body.get_mut::<Transform>() {
        transform.translation = engine;
        transform.rotation = turn;
    }
}

/// How far the nose swept from the turn `last` to `now`, and how far the hull
/// rolled about it, in radians.
pub fn swept(last: Quat, now: Quat) -> (f32, f32) {
    let nose = (last * Vec3::NEG_Z).angle_between(now * Vec3::NEG_Z);
    let step = last.inverse() * now;
    let step = if step.w < 0.0 { -step } else { step };
    (nose, (2.0 * step.z.atan2(step.w)).abs())
}

/// Run the scenario action `action` now, through the queue content uses.
pub fn act_out(world: &mut World, action: &impl EventAction<NovaEventWorld>) {
    action.action(
        &mut world.resource_mut::<NovaEventWorld>(),
        &GameEventInfo::default(),
    );
}

/// The live sections of `hull` that carry `M`, in `Entity` order.
pub fn parts_of<M: Component>(world: &mut World, hull: Entity) -> Vec<Entity> {
    let mut parts: Vec<Entity> = world
        .query_filtered::<(Entity, &ChildOf), (With<M>, With<SectionMarker>)>()
        .iter(world)
        .filter(|(_, parent)| parent.parent() == hull)
        .map(|(part, _)| part)
        .collect();
    parts.sort();
    parts
}

/// A chain of `links` sections along X, one behind the other: a flight
/// computer in front and hull behind it. The ids run from `link_000`, the
/// computer, up.
pub fn chain(world: &World, id: &str, position: Meters3, links: usize) -> ScenarioObjectConfig {
    let specs: Vec<SectionSpec> = (0..links)
        .map(|i| {
            let part = if i == 0 {
                "base/basic_controller_section"
            } else {
                "base/reinforced_hull_section"
            };
            let x = i as f32 - (links / 2) as f32;
            SectionSpec::new(format!("link_{i:03}"), part, Vec3::new(x, 0.0, 0.0))
        })
        .collect();
    built_ship(
        world,
        id,
        Allegiance::Neutral,
        SpaceshipController::None,
        position,
        &specs,
    )
}

/// The section `id` of `body`, a hull or a wreck, while it lives.
pub fn part_named(world: &mut World, body: Entity, id: &str) -> Option<Entity> {
    live_ship_sections(world, body)
        .into_iter()
        .find(|part| world.get::<EntityId>(*part).is_some_and(|own| own.0 == id))
}

/// The pieces that came off the hull with the id `id`, in `Entity` order. A
/// piece off a piece counts too.
pub fn pieces_of(world: &mut World, id: &str) -> Vec<Entity> {
    // A severed piece is named after the body it left.
    let prefix = format!("{id}/wreck/");
    let mut pieces: Vec<Entity> = world
        .query_filtered::<(Entity, &EntityId), With<ShipWreckFragmentMarker>>()
        .iter(world)
        .filter(|(_, own)| own.0.starts_with(&prefix))
        .map(|(piece, _)| piece)
        .collect();
    pieces.sort();
    pieces
}

/// How many live sections `hull` has, and how many of them hang together with
/// the first one by their mates.
pub fn joined_sections(world: &mut World, hull: Entity) -> (usize, usize) {
    let own: BTreeSet<Entity> = live_ship_sections(world, hull).into_iter().collect();
    (own.len(), joined(world, &own))
}

/// The sections of `hull` that can go without cutting another one off.
pub fn spare_sections(world: &mut World, hull: Entity) -> Vec<Entity> {
    let own: BTreeSet<Entity> = live_ship_sections(world, hull).into_iter().collect();
    own.iter()
        .copied()
        .filter(|section| {
            let mut rest = own.clone();
            rest.remove(section);
            joined(world, &rest) == rest.len()
        })
        .collect()
}

/// How many of the sections `own` hang together with the first of them.
fn joined(world: &World, own: &BTreeSet<Entity>) -> usize {
    let Some(first) = own.first() else {
        return 0;
    };
    let mut seen = BTreeSet::from([*first]);
    let mut open = vec![*first];
    while let Some(section) = open.pop() {
        let Some(mates) = world.get::<ConnectedTo>(section) else {
            continue;
        };
        for mate in &mates.0 {
            if own.contains(mate) && seen.insert(*mate) {
                open.push(*mate);
            }
        }
    }
    seen.len()
}

/// Give every live section of `hull` its full health back, and return what it
/// had lost.
pub fn heal(world: &mut World, hull: Entity) -> f32 {
    let mut lost = 0.0;
    for section in live_ship_sections(world, hull) {
        if let Some(mut health) = world.get_mut::<Health>(section) {
            if health.current < health.max {
                lost += health.max - health.current;
                health.current = health.max;
            }
        }
    }
    lost
}

/// Give every live section of `hull` `times` its health, for a hull that has to
/// outlast a fight. [`heal`] alone cannot: a section that falls between two
/// calls is gone.
pub fn toughen(world: &mut World, hull: Entity, times: f32) {
    for section in live_ship_sections(world, hull) {
        if let Some(mut health) = world.get_mut::<Health>(section) {
            health.max *= times;
            health.current = health.max;
        }
    }
}

/// Whether `hull` can still fight: it stands, has not collapsed and is not
/// out of guns or computers.
pub fn fights_on(world: &World, hull: Entity) -> bool {
    world.get_entity(hull).is_ok_and(|hull| {
        !hull.contains::<StructuralCollapseMarker>() && !hull.contains::<NeutralizedMarker>()
    })
}

/// Keep `slots` hulls in a fight. `make` builds the hull of a slot under the
/// id it is given; a slot whose hull is lost or helpless gets a new one, and
/// the helpless hull is taken away. Gives back how many are new.
pub fn refill_the_fight(
    world: &mut World,
    prefix: &str,
    slots: u32,
    make: impl Fn(&World, &str, u32) -> ScenarioObjectConfig,
) -> u32 {
    let mut fresh = 0;
    for slot in 0..slots {
        let own = format!("{prefix}{slot}_");
        let held = hulls_named(world, &own);
        if held.iter().any(|hull| fights_on(world, *hull)) {
            continue;
        }
        world.flush();
        for hull in held {
            world.despawn(hull);
        }
        let id = format!("{own}{}", next_number(world));
        let hull = make(world, &id, slot);
        spawn(world, &hull);
        fresh += 1;
    }
    fresh
}

/// Fill the magazines of every hull whose id starts with `prefix`.
pub fn reload_the_fight(world: &mut World, prefix: &str) {
    for hull in hulls_named(world, prefix) {
        let Some(id) = world.get::<EntityId>(hull).map(|id| id.0.clone()) else {
            continue;
        };
        act_out(world, &RefillAmmoActionConfig { id, section: None });
    }
}

/// What `hull` has to fight with and whom it fights, in words. Its foes are
/// the hulls whose id starts with `foes`.
pub fn fighting_state(world: &mut World, hull: Entity, foes: &str) -> String {
    let guns = parts_of::<TurretSectionMarker>(world, hull);
    let rounds: Vec<Option<u32>> = guns
        .iter()
        .map(|gun| world.get::<SectionAmmo>(*gun).map(|ammo| ammo.rounds))
        .collect();
    let near = hulls_named(world, foes)
        .into_iter()
        .map(|foe| gap_between(world, hull, foe))
        .fold(f32::INFINITY, f32::min);
    let ship = world.entity(hull);
    let behavior = ship.get::<AIBehaviorState>().copied();
    let target = ship
        .get::<AITarget>()
        .and_then(|target| target.0)
        .and_then(|target| world.get::<EntityId>(target))
        .map(|id| id.0.clone());
    format!(
        "{} guns with {rounds:?} rounds, {behavior:?} on {target:?}, nearest foe {near:.0} m, \
         stands down {}, neutralized {}, docked {}",
        guns.len(),
        ship.contains::<AINonCombatant>(),
        ship.contains::<NeutralizedMarker>(),
        ship.contains::<DockedShip>(),
    )
}

/// Put the trigger state `input` on every section that carries `M` of each
/// hull in `hulls`.
pub fn pull<M: Component, T: Bundle + Clone>(world: &mut World, hulls: &[Entity], input: T) {
    for hull in hulls {
        for part in parts_of::<M>(world, *hull) {
            world.entity_mut(part).insert(input.clone());
        }
    }
}

// The way flown.

/// The meters each watched body has flown.
#[derive(Resource, Default)]
pub struct Odometer(BTreeMap<String, (Vec3, f32)>);

impl Odometer {
    /// The meters flown under `key`.
    pub fn flown(&self, key: &str) -> f32 {
        self.0.get(key).map_or(0.0, |(_, flown)| *flown)
    }

    /// The meters flown under every key together.
    pub fn total(&self) -> f32 {
        self.0.values().map(|(_, flown)| flown).sum()
    }
}

/// Add the way `body` went since the last call to `key`. Call it each frame.
pub fn log_the_way(world: &mut World, body: Entity, key: &str) {
    let Some(at) = centre_of(world, body).map(Meters3::get) else {
        return;
    };
    let mut odometer = world.get_resource_or_init::<Odometer>();
    let (last, flown) = odometer.0.entry(key.to_string()).or_insert((at, 0.0));
    let step = at.distance(*last);
    if step < LONGEST_STEP {
        *flown += step;
    }
    *last = at;
}

// Fire.

/// What the weapons did: written by [`keep_the_fire_log`]'s observers.
#[derive(Resource, Default)]
pub struct FireLog {
    /// Weapon hits by damage type.
    pub hits: BTreeMap<&'static str, u32>,
    /// Weapon hits on hull sections.
    pub hull_hits: u32,
    /// Weapon hits on rocks.
    pub rock_hits: u32,
    /// Rocks hit at least once.
    pub rocks_hit: BTreeSet<Entity>,
    /// Rocks shot until no material was left.
    pub rocks_gone: u32,
    /// Sections whose health ran out.
    pub sections_lost: u32,
    /// Hulls that collapsed or can fight no more.
    pub hulls_felled: BTreeSet<Entity>,
    /// Pieces cut off a hull.
    pub pieces: u32,
    /// Gun rounds that left a muzzle.
    pub rounds: u32,
}

impl FireLog {
    /// One line with every tally.
    pub fn read(&self) -> String {
        format!(
            "{} rounds, {} hull hits, {} rock hits on {} rocks, {} rocks gone, \
             {} sections lost, {} hulls felled, {} pieces, by type {:?}",
            self.rounds,
            self.hull_hits,
            self.rock_hits,
            self.rocks_hit.len(),
            self.rocks_gone,
            self.sections_lost,
            self.hulls_felled.len(),
            self.pieces,
            self.hits,
        )
    }
}

/// The name a damage type is tallied under.
pub fn damage_name(kind: DamageType) -> &'static str {
    match kind {
        DamageType::Kinetic => "kinetic",
        DamageType::Pierce => "pierce",
        DamageType::Explosive => "explosive",
    }
}

/// Count hits, rounds, kills and pieces into [`FireLog`].
pub fn keep_the_fire_log(app: &mut App) {
    app.init_resource::<FireLog>();
    app.add_observer(
        |hit: On<SurfaceImpact>,
         mut log: ResMut<FireLog>,
         sections: Query<(), With<SectionMarker>>,
         rocks: Query<(), With<AsteroidMarker>>,
         parents: Query<&ChildOf>| {
            *log.hits.entry(damage_name(hit.kind)).or_default() += 1;
            if sections.contains(hit.entity) {
                log.hull_hits += 1;
            }
            let rock = std::iter::once(hit.entity)
                .chain(parents.iter_ancestors(hit.entity))
                .find(|body| rocks.contains(*body));
            if let Some(rock) = rock {
                log.rock_hits += 1;
                log.rocks_hit.insert(rock);
            }
        },
    );
    app.add_observer(|worked: On<AsteroidRemeshed>, mut log: ResMut<FireLog>| {
        log.rocks_gone += u32::from(worked.exhausted);
    });
    app.add_observer(
        |spent: On<Add<HealthZeroMarker>>,
         mut log: ResMut<FireLog>,
         sections: Query<(), With<SectionMarker>>| {
            log.sections_lost += u32::from(sections.contains(spent.entity));
        },
    );
    app.add_observer(
        |fallen: On<Add<StructuralCollapseMarker>>, mut log: ResMut<FireLog>| {
            log.hulls_felled.insert(fallen.entity);
        },
    );
    app.add_observer(
        |fallen: On<Add<NeutralizedMarker>>, mut log: ResMut<FireLog>| {
            log.hulls_felled.insert(fallen.entity);
        },
    );
    app.add_observer(
        |_: On<Add<ShipWreckFragmentMarker>>, mut log: ResMut<FireLog>| log.pieces += 1,
    );
    app.add_observer(
        |_: On<Add<TurretBulletProjectileMarker>>, mut log: ResMut<FireLog>| log.rounds += 1,
    );
}

// Railguns.

/// The lances of the catalog.
pub const LANCES: [&str; 2] = ["base/railgun_lance_section", "base/heavy_railgun_section"];

/// A crewless hull about one lance that never runs dry. It fires along -Z.
pub fn lance_hull(world: &World, id: &str, lance: &str, position: Meters3) -> ScenarioObjectConfig {
    let specs = [
        // Three cells long and centred on its origin.
        SectionSpec::new("lance", lance, Vec3::new(0.0, 0.0, -1.0)).unlimited(),
        SectionSpec::new(
            "controller",
            "base/basic_controller_section",
            Vec3::new(0.0, 0.0, 1.0),
        ),
        SectionSpec::new(
            "thruster",
            "base/basic_thruster_section",
            Vec3::new(0.0, 0.0, 2.0),
        ),
    ];
    built_ship(
        world,
        id,
        Allegiance::Neutral,
        SpaceshipController::None,
        position,
        &specs,
    )
}

/// The power of `lance`, and the most health one of its hits takes, as the
/// catalog has them.
pub fn lance_figures(world: &World, lance: &str) -> (f32, f32) {
    let section = world
        .resource::<GameSections>()
        .get_section(lance)
        .expect("drill: the catalog has the lance");
    let SectionKind::Railgun(config) = &section.kind else {
        unreachable!("a lance is a railgun section");
    };
    let closing = config.slug_speed.to_engine();
    let power = config.slug_power * pierce_power_multiplier(closing);
    (power, config.slug_damage)
}

// Orders.

/// The beacon, rock or planet with this id.
pub fn body_named(world: &mut World, id: &str) -> Option<Entity> {
    world
        .query_filtered::<(Entity, &EntityId), With<BodyRadius>>()
        .iter(world)
        .find(|(_, name)| name.0 == id)
        .map(|(body, _)| body)
}

/// The rigid body whose id is exactly `id`: a ship, a rock, a planet or a
/// beacon.
pub fn body_wearing_id(world: &mut World, id: &str) -> Option<Entity> {
    world
        .query_filtered::<(Entity, &EntityId), With<RigidBody>>()
        .iter(world)
        .find(|(_, name)| name.0 == id)
        .map(|(body, _)| body)
}

/// Meters between the centres of two bodies.
pub fn gap_between(world: &World, one: Entity, other: Entity) -> f32 {
    match (centre_of(world, one), centre_of(world, other)) {
        (Some(one), Some(other)) => one.distance(other).get(),
        _ => f32::INFINITY,
    }
}

/// A nav beacon at `position`.
pub fn beacon(id: &str, position: Meters3) -> ScenarioObjectConfig {
    ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: id.to_string(),
            name: id.to_string(),
            position,
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Beacon(BeaconConfig {
            label: id.to_uppercase(),
            radius: Meters(60.0),
            color: Color::WHITE,
            area_radius: None,
            lock_signature: None,
        }),
    }
}

/// Give `ship` a helm order, as a scenario or a station visit gives it.
pub fn helm(world: &mut World, ship: Entity, key: &str, directive: ShipOrderDirective) {
    cancel_ship_order(world, ship);
    let mut ship = world.entity_mut(ship);
    if !ship.contains::<ShipOrderReports>() {
        ship.insert(ShipOrderReports::default());
    }
    ship.insert((
        ShipHelmOrder::new(key.to_string(), directive),
        ShipOrderHelmAuthority,
    ));
}

/// How the scenario orders of the ships ended.
#[derive(Resource, Default)]
pub struct OrderLog {
    /// Reports by outcome.
    pub outcomes: BTreeMap<&'static str, u32>,
    /// The keys of the orders that were completed.
    pub done: BTreeSet<String>,
    /// The keys of the orders that ended, well or not.
    pub over: BTreeSet<String>,
}

impl OrderLog {
    /// How many reports said `outcome`: `complete`, `interrupted`, `resumed`,
    /// `canceled` or `failed`.
    pub fn of(&self, outcome: &str) -> u32 {
        self.outcomes.get(outcome).copied().unwrap_or(0)
    }

    /// How many completed orders have a key that starts with `prefix`.
    pub fn done_with(&self, prefix: &str) -> usize {
        self.done
            .iter()
            .filter(|key| key.starts_with(prefix))
            .count()
    }
}

/// Write the ship order events the scenario fires into [`OrderLog`].
pub fn keep_the_order_log(app: &mut App) {
    app.init_resource::<OrderLog>();
    app.add_observer(|event: On<GameEvent>, mut log: ResMut<OrderLog>| {
        let outcome = match event.name() {
            "onshipordercomplete" => "complete",
            "onshiporderinterrupted" => "interrupted",
            "onshiporderresumed" => "resumed",
            "onshipordercanceled" => "canceled",
            "onshiporderfailed" => "failed",
            _ => return,
        };
        *log.outcomes.entry(outcome).or_default() += 1;
        let key = event
            .info()
            .data
            .as_ref()
            .and_then(|data| data.get("order"))
            .and_then(|key| key.as_str());
        let Some(key) = key else {
            return;
        };
        if outcome == "complete" {
            log.done.insert(key.to_string());
        }
        if matches!(outcome, "complete" | "canceled" | "failed") {
            log.over.insert(key.to_string());
        }
    });
}

// Torpedoes no catalog has.

/// A torpedo design a drill writes itself.
#[derive(Clone, Copy, Debug)]
pub struct TorpedoDesign {
    /// The name it is tallied under.
    pub name: &'static str,
    /// Full-thrust acceleration.
    pub acceleration: MetersPerSecondSquared,
    /// The damage that shoots it down.
    pub health: f32,
    /// The warhead's damage at its centre.
    pub blast: f32,
    /// The warhead's reach.
    pub reach: Meters,
    /// How hard it steers at its target. The torpedo has no turn rate of its
    /// own; this is what decides its turns.
    pub steer: f32,
    /// How far it weaves off its line, in radians.
    pub weave: f32,
}

/// A rack of `side_tubes` by `side_tubes` unlimited tubes that launch
/// `design` along -Z. Turn it with [`super::turned`].
pub fn custom_rack(
    world: &World,
    id: &str,
    position: Meters3,
    side_tubes: usize,
    design: &TorpedoDesign,
) -> ScenarioObjectConfig {
    let mut tube = world
        .resource::<GameSections>()
        .get_section("base/torpedo_section")
        .expect("drill: the catalog has a torpedo tube")
        .clone()
        .without_magazine();
    let SectionKind::Torpedo(config) = &mut tube.kind else {
        unreachable!("a torpedo tube is a torpedo section");
    };
    config.projectile_health = design.health;
    config.blast_damage = design.blast;
    config.blast_radius = design.reach;
    config.nav_constant = design.steer;
    config.torpedo_type.name = design.name.to_string();
    config.torpedo_type.acceleration = design.acceleration;
    config.torpedo_type.weave_angle = design.weave;

    let mut rack = torpedo_rack(world, id, Allegiance::Enemy, position, side_tubes);
    let ScenarioObjectKind::Spaceship(ship) = &mut rack.kind else {
        unreachable!("a rack is a ship");
    };
    let ShipDesignSource::Inline(layout) = &mut ship.design else {
        unreachable!("a built ship is written out");
    };
    for section in &mut layout.sections {
        if section.id.starts_with("tube_") {
            section.source = SectionSource::Inline(tube.clone());
        }
    }
    rack
}

/// How the torpedoes of one design and salvo ended.
#[derive(Clone, Copy, Debug, Default)]
pub struct TorpedoCount {
    /// Left a tube.
    pub launched: u32,
    /// Broken up by rounds or a blast.
    pub shot_down: u32,
    /// Broke up on a body, warhead unfired.
    pub duds: u32,
    /// Escaped the guns: ended at the target.
    pub reached: u32,
    /// Ended anywhere else: ran out of life, or lost the target.
    pub lost: u32,
}

/// Every torpedo's end, by design and salvo.
#[derive(Resource, Default)]
pub struct TorpedoTally {
    /// The salvo that launches count to.
    pub salvo: u32,
    /// The bodies fresh torpedoes are sent at, in turn.
    pub targets: Vec<Entity>,
    counts: BTreeMap<(u32, String), TorpedoCount>,
    flying: HashMap<Entity, (u32, String)>,
}

impl TorpedoTally {
    /// The counts of `design` over every salvo.
    pub fn of_design(&self, design: &str) -> TorpedoCount {
        self.sum(|(_, name)| name == design)
    }

    /// The counts of `salvo` over every design.
    pub fn of_salvo(&self, salvo: u32) -> TorpedoCount {
        self.sum(|(at, _)| *at == salvo)
    }

    /// The counts of every torpedo.
    pub fn all(&self) -> TorpedoCount {
        self.sum(|_| true)
    }

    fn sum(&self, keep: impl Fn(&(u32, String)) -> bool) -> TorpedoCount {
        let mut sum = TorpedoCount::default();
        for (_, count) in self.counts.iter().filter(|(key, _)| keep(key)) {
            sum.launched += count.launched;
            sum.shot_down += count.shot_down;
            sum.duds += count.duds;
            sum.reached += count.reached;
            sum.lost += count.lost;
        }
        sum
    }
}

impl TorpedoCount {
    /// Whether every torpedo launched has ended one way.
    pub fn balances(&self) -> bool {
        self.launched == self.shot_down + self.duds + self.reached + self.lost
    }

    /// One line with every end.
    pub fn read(&self) -> String {
        format!(
            "{} launched, {} shot down, {} escaped to the target, {} duds, {} lost",
            self.launched, self.shot_down, self.reached, self.duds, self.lost
        )
    }
}

/// Send each fresh torpedo at the next of [`TorpedoTally::targets`], and count
/// how each one ends.
pub fn keep_the_torpedo_tally(app: &mut App) {
    app.init_resource::<TorpedoTally>();
    app.add_systems(Update, commit_the_torpedoes);
    app.add_observer(
        |launch: On<TorpedoLaunched>,
         mut tally: ResMut<TorpedoTally>,
         types: Query<&TorpedoType>| {
            let name = types
                .get(launch.torpedo)
                .map_or_else(|_| "unnamed".to_string(), |design| design.name.clone());
            let key = (tally.salvo, name);
            tally.counts.entry(key.clone()).or_default().launched += 1;
            tally.flying.insert(launch.torpedo, key);
        },
    );
    app.add_observer(
        |death: On<TorpedoKilled>, mut tally: ResMut<TorpedoTally>| {
            let Some(key) = tally.flying.remove(&death.torpedo) else {
                return;
            };
            let count = tally.counts.entry(key).or_default();
            match death.death {
                TorpedoDeathType::Damage => count.shot_down += 1,
                TorpedoDeathType::Contact => count.duds += 1,
            }
        },
    );
    app.add_observer(
        |end: On<Remove<TorpedoProjectileMarker>>,
         mut tally: ResMut<TorpedoTally>,
         poses: Query<(&Transform, Option<&TorpedoTargetPosition>)>| {
            let Some(key) = tally.flying.remove(&end.entity) else {
                return;
            };
            let near = poses.get(end.entity).is_ok_and(|(at, aim)| {
                aim.is_some_and(|aim| at.translation.distance(aim.0) < REACHED.to_engine())
            });
            let count = tally.counts.entry(key).or_default();
            if near {
                count.reached += 1;
            } else {
                count.lost += 1;
            }
        },
    );
}

#[expect(
    clippy::type_complexity,
    reason = "a torpedo that no targeting system has spoken for"
)]
fn commit_the_torpedoes(
    mut commands: Commands,
    mut sent: Local<usize>,
    tally: Res<TorpedoTally>,
    bodies: Query<(), With<Position>>,
    fresh: Query<
        Entity,
        (
            With<TorpedoProjectileMarker>,
            Without<TorpedoTargetChosen>,
            Without<TorpedoTargetEntity>,
        ),
    >,
) {
    let live: Vec<Entity> = tally
        .targets
        .iter()
        .copied()
        .filter(|target| bodies.contains(*target))
        .collect();
    if live.is_empty() {
        return;
    }
    for torpedo in &fresh {
        *sent += 1;
        commands.entity(torpedo).insert((
            TorpedoTargetChosen,
            TorpedoTargetEntity(live[*sent % live.len()]),
        ));
    }
}

// Rocks.

/// A block of `size` rocks on a grid of `pitch`, each off its grid point by
/// the dice and drifting at up to `drift` meters per second. No rock stands
/// within `clear` of the origin.
pub fn rock_block(
    world: &World,
    prefix: &str,
    size: IVec3,
    pitch: Meters,
    radius: Meters,
    drift: f32,
    clear: Meters,
) -> Vec<ScenarioObjectConfig> {
    let half = (size - IVec3::ONE).as_vec3() / 2.0;
    let mut rocks = Vec::with_capacity((size.x * size.y * size.z) as usize);
    for i in 0..size.x * size.y * size.z {
        let cell = IVec3::new(i % size.x, i / size.x % size.y, i / (size.x * size.y));
        let n = i as u32;
        let jitter = dice_direction(n) * (0.2 * pitch.get() * dice(n, 7));
        let at = (cell.as_vec3() - half) * pitch.get() + jitter;
        if at.length() < clear.get() {
            continue;
        }
        rocks.push(rock(
            world,
            &format!("{prefix}{i}"),
            Meters3(at),
            Meters(radius.get() * (0.6 + 0.8 * dice(n, 8))),
            MetersPerSecond3(dice_direction(n + 7_919) * drift * dice(n, 9)),
        ));
    }
    rocks
}

// The docked hull.

/// Bring each of `items` in the player's hold up to `least`, by the shell.
/// Keep `least` small: a lot that does not fit the hold is refused whole.
pub fn stock(world: &mut World, items: &[&str], least: u32) {
    sh(world, "cheats enable");
    for item in items {
        let short = least.saturating_sub(on_hand(world, item));
        if short > 0 {
            sh(world, &format!("give @player {item} {short}"));
        }
    }
}

/// How many of `item` the player's hold has.
pub fn on_hand(world: &World, item: &str) -> u32 {
    the_player(world)
        .and_then(|player| world.get::<ShipInventory>(player))
        .map_or(0, |hold| hold.count(&item.into()))
}

/// How `part` goes on: as drawn, but a docking port by the socket that turns
/// its face away from the hull. As drawn it faces along the hull, where no
/// visitor reaches it, and the refit refuses it.
fn mount_pose(world: &mut World, section: &str, point: &str, part: &str) -> MountPose {
    let drawn = MountPose::default();
    let Some(player) = the_player(world) else {
        return drawn;
    };
    let Some(port) = world
        .resource::<GameSections>()
        .get_section(part)
        .filter(|config| matches!(config.kind, SectionKind::Docking(_)))
    else {
        return drawn;
    };
    let Some(outward) = world
        .get::<ShipDesignSections>(player)
        .and_then(|design| design.0.iter().find(|placed| placed.id == section))
        .and_then(|placed| {
            let points = &placed.config.base.link_points;
            let socket = points.iter().find(|socket| socket.id == point)?;
            Some(placed.rotation * socket.normal)
        })
    else {
        return drawn;
    };
    let points = &port.base.link_points;
    (0..points.len())
        .map(|source| MountPose { source, roll: 0 })
        .find(|mount| {
            mount
                .snap(Vec3::ZERO, outward, points)
                .is_some_and(|(_, _, rotation)| (rotation * Vec3::NEG_Z).dot(outward) > 0.99)
        })
        .unwrap_or(drawn)
}

/// Mount `part` on the socket `point` of the player's section `section`, by
/// the Hull pane's own operation, and give back the new section's id.
pub fn mount_part(
    world: &mut World,
    section: &str,
    point: &str,
    part: &str,
) -> Result<String, String> {
    let mount = mount_pose(world, section, point, part);
    let added = run_section_add(
        world,
        SectionAddCommand {
            section: section.to_string(),
            point: point.to_string(),
            prototype: part.to_string(),
            mount,
        },
    );
    // The section spawns in an observer that `run_section_add` only queues.
    world.flush();
    added
}

/// The live section `id` of the player's hull.
pub fn own_section(world: &mut World, id: &str) -> Option<Entity> {
    let player = the_player(world)?;
    part_named(world, player, id)
}

/// The health `id` of the player's hull has now, and the most it can have.
pub fn own_health(world: &mut World, id: &str) -> Option<(f32, f32)> {
    let section = own_section(world, id)?;
    world
        .get::<Health>(section)
        .map(|health| (health.current, health.max))
}

/// Queue the plate repair the Hull pane's Repair verb queues: as many plates
/// as the damage of the player's section `id` takes and the hold has. Gives
/// back how many.
pub fn repair_with_plates(world: &mut World, id: &str) -> Result<u32, String> {
    let player = the_player(world).ok_or("no player ship")?;
    let section = own_section(world, id).ok_or_else(|| format!("'{id}' is gone"))?;
    let prototype = world
        .get::<SectionBuildConfig>(section)
        .map(|config| config.0.base.id.clone())
        .ok_or_else(|| format!("'{id}' has no build config"))?;
    let rule = resolve_repair_rule(&prototype, world.get_resource::<GameHullRepairs>());
    let health = world.get::<Health>(section).cloned();
    let disabled = world.get::<IntegrityDisabledMarker>(section).is_some();
    let held = world
        .get::<ShipInventory>(player)
        .map_or(0, |hold| hold.count(&rule.0));
    let missing = health.as_ref().map_or(0.0, |h| h.max - h.current);
    let plates = ((missing / rule.1).ceil() as u32).min(held);
    plan_plate_repair(health.as_ref(), disabled, plates, held, rule.1)
        .map_err(|refusal| format!("{refusal:?}"))?;
    let code = world
        .get::<ShipDesignSections>(player)
        .and_then(|design| design_section_code(design, id))
        .ok_or_else(|| format!("'{id}' is not in the design"))?;
    let job = RepairJob::plates(id.to_string(), section, code, plates, rule);
    // A hull has a queue from its first job on.
    match world.get_mut::<ShipRepairJobs>(player) {
        Some(jobs) if jobs.get(id).is_some() => {
            return Err(format!("'{id}' is under repair"));
        }
        Some(mut jobs) => jobs.push(job),
        None => {
            world.entity_mut(player).insert(ShipRepairJobs(vec![job]));
        }
    }
    Ok(plates)
}

/// What the repairs of the player's hull did, from the messages they end with.
#[derive(Resource, Default)]
pub struct RepairLog {
    /// Plate jobs that fitted all their plates.
    pub done: u32,
    /// Plate jobs that ended early, by reason.
    pub stopped: BTreeMap<String, u32>,
    /// Plates fitted by all jobs.
    pub plates: u32,
    /// Consumables that started.
    pub started: u32,
    /// Consumables refused, by reason.
    pub refused: BTreeMap<String, u32>,
}

impl RepairLog {
    /// One line with every tally.
    pub fn read(&self) -> String {
        format!(
            "{} jobs done with {} plates, stopped {:?}, {} kits started, refused {:?}",
            self.done, self.plates, self.stopped, self.started, self.refused
        )
    }
}

/// Write the ends of plate jobs and consumable uses into [`RepairLog`].
pub fn keep_the_repair_log(app: &mut App) {
    app.init_resource::<RepairLog>();
    play_by_the_world_rules(app);
    app.add_systems(
        Update,
        |mut ended: MessageReader<RepairJobEnded>,
         mut used: MessageReader<ConsumableUsed>,
         mut log: ResMut<RepairLog>| {
            for job in ended.read() {
                match &job.end {
                    RepairJobEndType::Repaired { plates } => {
                        log.done += 1;
                        log.plates += plates;
                    }
                    RepairJobEndType::RepairStopped { plates, reason } => {
                        log.plates += plates;
                        *log.stopped.entry(format!("{reason:?}")).or_default() += 1;
                    }
                    RepairJobEndType::Cancelled { plates } => {
                        log.plates += plates;
                        *log.stopped.entry("Cancelled".to_string()).or_default() += 1;
                    }
                }
            }
            for used in used.read() {
                match &used.outcome {
                    ConsumableOutcomeType::Started => log.started += 1,
                    ConsumableOutcomeType::Refused(why) => {
                        *log.refused.entry(format!("{why:?}")).or_default() += 1;
                    }
                }
            }
        },
    );
}

// Mining.

/// The kinds of rock that pay, and the ore each pays: one for each corner cut.
pub const ORES: [(&str, &str); 4] = [
    ("rock", "base/StoneOre"),
    ("metal", "base/IronOre"),
    ("ice", "base/WaterIce"),
    ("carbon", "base/CarbonOre"),
];

/// What the mining beams cut, and where the ore went.
#[derive(Resource, Default, Clone)]
pub struct MineLog {
    /// Corners cut, by ship id and kind of rock.
    pub cut: BTreeMap<(String, String), u32>,
    /// Ore cut straight into a hold, by ship id and item.
    pub held: BTreeMap<(String, String), u32>,
    /// Ore that came out in canisters, by item.
    pub crated: BTreeMap<String, u32>,
    /// Pulses on a rock, and those that met none.
    pub pulses: u32,
    pub missed: u32,
}

impl MineLog {
    /// Corners cut off rocks of `kind`.
    pub fn cut_of(&self, kind: &str) -> u32 {
        self.cut
            .iter()
            .filter(|((_, cut), _)| cut == kind)
            .map(|(_, corners)| corners)
            .sum()
    }

    /// Corners the ship `id` cut off rocks of `kind`.
    pub fn cut_by(&self, id: &str, kind: &str) -> u32 {
        let key = (id.to_string(), kind.to_string());
        self.cut.get(&key).copied().unwrap_or(0)
    }

    /// Ore of `item` that went straight into holds.
    pub fn held_of(&self, item: &str) -> u32 {
        self.held
            .iter()
            .filter(|((_, held), _)| held == item)
            .map(|(_, count)| count)
            .sum()
    }
}

/// Give a void scene the rules of the open world.
///
/// Such a scene has no session, so the loader gives it none of them: a cut
/// rock would pay no ore, and no item would do anything when used.
pub fn play_by_the_world_rules(app: &mut App) {
    app.add_systems(
        Update,
        (|nova: Res<GameNovaWorld>, mut rules: ResMut<ActiveEngineRules>| {
            *rules = nova.rules_for("", true);
        })
        .run_if(resource_exists::<GameNovaWorld>.and_then(resource_added::<ActiveEngineRules>)),
    );
}

/// Write every pulse, hold and mined canister into [`MineLog`].
pub fn keep_the_mine_log(app: &mut App) {
    app.init_resource::<MineLog>();
    play_by_the_world_rules(app);
    app.add_observer(|event: On<GameEvent>, mut log: ResMut<MineLog>| {
        if event.name() != "onmined" {
            return;
        }
        let info = event.info();
        let Some(data) = info.data.as_ref() else {
            return;
        };
        let text = |key: &str| {
            let text = data.get(key).and_then(|value| value.as_str());
            text.unwrap_or("?").trim_start_matches("base/").to_string()
        };
        let count = data.get("count").and_then(|count| count.as_u64());
        let key = (text("other_id"), text("asteroid"));
        *log.cut.entry(key).or_default() += count.unwrap_or(0) as u32;
    });
    app.add_observer(|pulse: On<MiningPulse>, mut log: ResMut<MineLog>| {
        if pulse.outcome.is_ok() {
            log.pulses += 1;
        } else {
            log.missed += 1;
        }
    });
    app.add_observer(
        |ore: On<MinedIntoHold>, names: Query<&EntityId>, mut log: ResMut<MineLog>| {
            let Ok(ship) = names.get(ore.entity) else {
                return;
            };
            for (item, count) in &ore.stacks {
                let key = (ship.0.clone(), item.as_str().to_string());
                *log.held.entry(key).or_default() += count;
            }
        },
    );
    app.add_observer(
        |born: On<Add<CargoCanister>>, all: Query<&CargoCanister>, mut log: ResMut<MineLog>| {
            let Ok(canister) = all.get(born.entity) else {
                return;
            };
            for (item, count) in canister.stacks() {
                *log.crated.entry(item.as_str().to_string()).or_default() += count;
            }
        },
    );
}

/// Take everything out of the hold of `hull`: what it held, by item.
pub fn empty_the_hold(world: &mut World, hull: Entity) -> BTreeMap<String, u32> {
    let items = world.resource::<GameItems>().clone();
    let Some(mut hold) = world.get_mut::<ShipInventory>(hull) else {
        return default();
    };
    let held = hold
        .stacks()
        .map(|(item, count)| (item.as_str().to_string(), count))
        .collect();
    let capacity = hold.capacity_g();
    *hold = ShipInventory::restore(&items, capacity, []);
    held
}

// Radar locks.

/// What the radar said of the player's locks.
#[derive(Resource, Default)]
pub struct LockLog {
    /// Locks a new gesture took, and those a held one moved to.
    pub taken: u32,
    pub moved: u32,
    /// Locks the pilot let go of.
    pub cleared: u32,
    /// Combat locks the world took away, by reason.
    pub dropped: BTreeMap<String, u32>,
}

impl LockLog {
    /// How many combat locks went for `reason`.
    pub fn dropped_for(&self, reason: CombatLockDrop) -> u32 {
        let reason = format!("{reason:?}");
        self.dropped.get(&reason).copied().unwrap_or(0)
    }
}

/// Write the radar's messages into [`LockLog`].
pub fn keep_the_lock_log(app: &mut App) {
    app.init_resource::<LockLog>();
    app.add_systems(
        Update,
        |mut taken: MessageReader<RadarLockAcquired>,
         mut moved: MessageReader<RadarRetargeted>,
         mut cleared: MessageReader<LockClearedToast>,
         mut dropped: MessageReader<CombatLockDropped>,
         mut log: ResMut<LockLog>| {
            log.taken += taken.read().count() as u32;
            log.moved += moved.read().count() as u32;
            log.cleared += cleared.read().count() as u32;
            for drop in dropped.read() {
                let reason = format!("{:?}", drop.reason);
                *log.dropped.entry(reason).or_default() += 1;
            }
        },
    );
}

/// One frame of the lock gesture: the middle of the screen on `body`, the
/// radar on while `search`, and the stance up for a combat lock.
pub fn reach_for(world: &mut World, body: Option<Entity>, combat: bool, search: bool) {
    if let Some(at) = body.and_then(|body| centre_of(world, body)) {
        nova_protocol::nova_debug::harness::aim_screen_centre_at(world, at.to_engine());
    }
    super::drive(world, "combat_stance", combat);
    super::drive(world, "radar_hold", search);
}

/// Let go of the radar and lower the weapons.
pub fn rest_the_radar(world: &mut World) {
    for key in ["combat_stance", "radar_hold", "radar_clear"] {
        super::drive(world, key, false);
    }
}

/// The bodies under the player's combat and travel locks.
pub fn the_locks(world: &World) -> (Option<Entity>, Option<Entity>) {
    let Some(player) = the_player(world) else {
        return (None, None);
    };
    (
        world.get::<CombatLock>(player).and_then(|lock| lock.0),
        world.get::<TravelLock>(player).and_then(|lock| lock.0),
    )
}

// Cargo.

/// The mouth of `hull` in the frame of the hull: the middle of its face and
/// the way it looks, engine units.
pub fn mouth(world: &mut World, hull: Entity) -> Option<(Vec3, Vec3)> {
    let intake = *parts_of::<CargoIntakeSectionMarker>(world, hull).first()?;
    let seat = world.get::<Transform>(intake)?;
    let collider = *world.get::<SectionCollider>(intake)?;
    Some(cargo_intake_face(seat.translation, seat.rotation, collider))
}

/// Hold `hull` still with the middle of its mouth at `at`, looking along
/// `way`.
pub fn set_the_mouth(world: &mut World, hull: Entity, at: Meters3, way: Vec3) {
    let Some((face, looks)) = mouth(world, hull) else {
        return;
    };
    let turn = Quat::from_rotation_arc(looks, way);
    let root = at - Meters3::from_engine(turn * face);
    place(world, hull, root, turn, MetersPerSecond3::ZERO);
}
