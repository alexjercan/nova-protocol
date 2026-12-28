//! drill_armor_range: each damage type on each bare hull type and the armored computer.
//!
//! Seven stacks of plates, one for each hull type and the armored computer,
//! stand on a range seven deep. Kinetic guns fire at the front of a stack,
//! piercing guns at its back, and warheads go off before its front. While the
//! plates are kept whole the hits show what one hit does and how deep it goes;
//! then the plates are left to wear and the hits it takes to break one are
//! counted. The tables stand in the marks.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::BTreeMap;

use avian3d::prelude::LockedAxes;
use bevy::prelude::*;
use drill::{kit, mark, Beat, Boot, Drill};
use nova_probe::fixtures::prelude::SectionSpec;
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_armor_range";
const PLATES: [&str; 7] = [
    "reinforced_hull",
    "light_hull",
    "cargo_hull",
    "tank_hull",
    "truss_hull",
    "capital_bulkhead",
    "armoured_controller",
];
/// Plates in a stack: more than any weapon here goes through.
const DEEP: usize = 7;
const LANE: f32 = 500.0;
/// Where the guns stand, before and behind the stacks.
const RANGE: f32 = 400.0;
/// What the catalog's guns do with one hit.
const KINETIC_HIT: f32 = 4.0;
const PIERCE_HIT: f32 = 2.0;
/// The warhead: its damage, its reach, and how far off the front it goes off.
const BLAST: f32 = 400.0;
const BLAST_REACH: Meters = Meters(100.0);
const BLAST_OFF: f32 = 30.0;

/// What one damage type did to one plate type, by layer from the side it came.
#[derive(Clone, Copy, Default)]
struct Cell {
    hits: [u32; DEEP],
    damage: [f32; DEEP],
}

impl Cell {
    /// The deepest layer that took more than a stray hit, counted from one.
    fn depth(&self) -> usize {
        let all: u32 = self.hits.iter().sum();
        self.hits
            .iter()
            .rposition(|hits| *hits > all / 100)
            .map_or(0, |layer| layer + 1)
    }

    fn per_hit(&self) -> f32 {
        let hits: u32 = self.hits.iter().sum();
        self.damage.iter().sum::<f32>() / hits.max(1) as f32
    }
}

#[derive(Resource, Default)]
struct Range {
    /// The damage type that is fired now.
    firing: Option<DamageType>,
    whole: bool,
    table: BTreeMap<(&'static str, usize), Cell>,
    /// Hits on each plate since it was put up.
    worn: BTreeMap<Entity, u32>,
    /// Plates broken at the outer layer: how many, and the hits they took.
    broken: BTreeMap<(&'static str, usize), (u32, u32)>,
    /// Plates broken at every layer, from the side the damage comes from.
    layers: BTreeMap<(&'static str, usize), [u32; DEEP]>,
    stacks: u32,
}

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Range>();
            app.add_systems(FixedFirst, heal_the_range);
            app.add_observer(fix_target_stacks);
            app.add_observer(count_the_damage);
            app.add_observer(count_the_break);
        })
        .hold("the stacks stand", 8.0)
        .enter(|world| {
            pose_camera(
                world,
                Meters3::new(0.0, 900.0, 1_700.0),
                Meters3::new(0.0, 0.0, 0.0),
            );
        })
        .act("kinetic on whole plates", 55.0, |world, _| {
            fire(world, DamageType::Kinetic, true);
        })
        .check("a slug stops in the first plate", |world| {
            read_the_table(world, DamageType::Kinetic, |_, cell| {
                let all: u32 = cell.hits.iter().sum();
                all > 500
                    && cell.hits[0] as f32 > all as f32 * 0.95
                    && (cell.per_hit() / KINETIC_HIT - 1.0).abs() < 0.05
            })
        })
        .act("pierce on whole plates", 55.0, |world, _| {
            fire(world, DamageType::Pierce, true);
        })
        .enter(hold_fire)
        .check("a penetrator goes as deep as its power", |world| {
            read_the_table(world, DamageType::Pierce, |health, cell| {
                let depth = cell.depth() as f32;
                cell.hits[0] > 500
                    && (cell.per_hit() / PIERCE_HIT - 1.0).abs() < 0.05
                    && depth * health >= PIERCE_BASE_POWER * 0.98
                    && (depth - 1.0) * health <= PIERCE_BASE_POWER * 1.02
            })
        })
        .act("warheads", 70.0, warheads)
        .enter(hold_fire)
        .check("every plate type takes the blast", |world| {
            read_the_table(world, DamageType::Explosive, |_, cell| {
                cell.hits[0] >= 8 && cell.damage[0] > cell.damage[DEEP - 1]
            })
        })
        .check("a blast goes deeper through thin plates", |world| {
            let depth = |plate: &str| {
                let i = PLATES.iter().position(|name| *name == plate).unwrap_or(0);
                world
                    .resource::<Range>()
                    .table
                    .get(&(kit::damage_name(DamageType::Explosive), i))
                    .map_or(0, Cell::depth)
            };
            let (light, hull, bulkhead) = (
                depth("light_hull"),
                depth("reinforced_hull"),
                depth("capital_bulkhead"),
            );
            let read = format!("light {light}, reinforced {hull}, bulkhead {bulkhead} plates");
            kit::claim(light > hull && hull > bulkhead && bulkhead >= 1, read)
        })
        .act("kinetic until they break", 60.0, |world, beat| {
            fire(world, DamageType::Kinetic, false);
            if beat.every(0.5) {
                put_up_the_stacks(world, false);
            }
        })
        .enter(begin_the_break_act)
        .check("slugs break a plate by its health", |world| {
            read_the_breaks(world, DamageType::Kinetic, KINETIC_HIT)
        })
        .act("pierce until they break", 60.0, |world, beat| {
            fire(world, DamageType::Pierce, false);
            if beat.every(0.5) {
                put_up_the_stacks(world, false);
            }
        })
        .enter(begin_the_break_act)
        .check("penetrators break a plate by its health", |world| {
            read_the_breaks(world, DamageType::Pierce, PIERCE_HIT)
        })
        .hold("unloaded", 12.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

fn stand(i: usize) -> Meters3 {
    Meters3::new(
        (i as f32 - (PLATES.len() - 1) as f32 / 2.0) * LANE,
        0.0,
        0.0,
    )
}

fn scene(world: &World) -> ScenarioConfig {
    let mut objects = Vec::new();
    for i in 0..PLATES.len() {
        objects.push(stack(world, i, 0));
        objects.push(guns(world, "kinetic", i, RANGE));
        objects.push(guns(world, "pierce", i, -RANGE));
    }
    kit::void_scene(world, NAME, objects)
}

/// A stack of one plate type, its first layer towards +Z.
fn stack(world: &World, i: usize, tag: u32) -> ScenarioObjectConfig {
    let specs: Vec<SectionSpec> = (0..DEEP)
        .map(|layer| {
            SectionSpec::new(
                format!("layer_{layer}"),
                format!("base/{}_section", PLATES[i]),
                Vec3::new(0.0, 0.0, -(layer as f32)),
            )
        })
        .collect();
    kit::built_ship(
        world,
        &format!("stack_{i}_{tag}"),
        Allegiance::Neutral,
        SpaceshipController::None,
        stand(i),
        &specs,
    )
}

/// Keep the test plates on the bore and measure section Integrity without cladding.
fn fix_target_stacks(
    added: On<Add<ShipSkin>>,
    mut ships: Query<(&EntityId, &mut ShipSkin)>,
    mut commands: Commands,
) {
    let Ok((id, mut skin)) = ships.get_mut(added.entity) else {
        return;
    };
    if id.0.starts_with("stack_") {
        skin.0 = false;
        commands.entity(added.entity).insert(LockedAxes::ALL_LOCKED);
    }
}

/// Two mounts of one round type, that look at stack `i` from `off` along Z.
fn guns(world: &World, round: &str, i: usize, off: f32) -> ScenarioObjectConfig {
    let mut specs = Vec::new();
    for mount in 0..2 {
        let x = mount as f32;
        let spine = if mount == 0 {
            "base/basic_controller_section"
        } else {
            "base/reinforced_hull_section"
        };
        specs.push(SectionSpec::new(
            format!("spine_{mount}"),
            spine,
            Vec3::new(x, 0.0, 0.0),
        ));
        specs.push(
            SectionSpec::new(
                format!("mount_{mount}"),
                format!("base/pdc_{round}_turret_section"),
                Vec3::new(x, 0.75, 0.0),
            )
            .unlimited(),
        );
    }
    let at = stand(i) + Meters3::new(0.0, 0.0, off);
    let battery = kit::built_ship(
        world,
        &format!("{round}_{i}"),
        Allegiance::Neutral,
        SpaceshipController::None,
        at,
        &specs,
    );
    kit::turned(battery, kit::guns_towards(at, stand(i), 0.0))
}

/// Fire the guns of `kind` at the stacks.
fn fire(world: &mut World, kind: DamageType, whole: bool) {
    let mut range = world.resource_mut::<Range>();
    range.firing = Some(kind);
    range.whole = whole;
    let stacks = kit::hulls_named(world, "stack_");
    kit::steady(world, &stacks);
    keep_the_batteries(world);
    let prefix = format!("{}_", kit::damage_name(kind));
    let guns = kit::hulls_named(world, &prefix);
    // The names sort by stack, as the guns do.
    let aims: Vec<Option<Vec3>> = guns
        .iter()
        .map(|gun| {
            let at = kit::centre_of(world, *gun)?;
            let i = (0..PLATES.len()).min_by(|a, b| {
                let far = |i: usize| at.distance(stand(i)).get();
                far(*a).total_cmp(&far(*b))
            })?;
            Some(stand(i).to_engine())
        })
        .collect();
    kit::fire_guns(world, &prefix, |gun, _| aims.get(gun).copied().flatten());
}

/// Refill between physics ticks because one frame can contain several ticks.
fn heal_the_range(
    range: Res<Range>,
    ids: Query<&EntityId>,
    mut sections: Query<(&ChildOf, &mut Health), With<SectionMarker>>,
) {
    for (parent, mut health) in &mut sections {
        let Ok(id) = ids.get(parent.parent()) else {
            continue;
        };
        let name = id.0.as_str();
        if name.starts_with("kinetic_")
            || name.starts_with("pierce_")
            || (range.whole && name.starts_with("stack_"))
        {
            health.current = health.max;
        }
    }
}

fn keep_the_batteries(world: &mut World) {
    for battery in ["kinetic_", "pierce_"] {
        let hulls = kit::hulls_named(world, battery);
        kit::steady(world, &hulls);
    }
}

fn begin_the_break_act(world: &mut World) {
    hold_fire(world);
    let mut range = world.resource_mut::<Range>();
    range.worn.clear();
    range.broken.clear();
    range.layers.clear();
    put_up_the_stacks(world, true);
}

fn hold_fire(world: &mut World) {
    for prefix in ["kinetic_", "pierce_"] {
        kit::fire_guns(world, prefix, |_, _| None);
    }
}

/// The names of the sections, and of the hulls they are on.
type Names<'w, 's> = Query<'w, 's, (&'static EntityId, Option<&'static ChildOf>)>;

/// The plate type and the layer, from the front, of a section of a stack.
fn plate_of(names: &Names, section: Entity) -> Option<(usize, usize)> {
    let (own, parent) = names.get(section).ok()?;
    let layer = own.0.strip_prefix("layer_")?.parse().ok()?;
    let (hull, _) = names.get(parent?.parent()).ok()?;
    let (plate, tag) = hull.0.strip_prefix("stack_")?.split_once('_')?;
    tag.parse::<u32>().ok()?;
    Some((plate.parse().ok()?, layer))
}

/// Set off a warhead before every stack, then put up fresh ones.
fn warheads(world: &mut World, beat: Beat) {
    let round = 4.0;
    let mut range = world.resource_mut::<Range>();
    range.firing = Some(DamageType::Explosive);
    range.whole = false;
    if beat.every(round) {
        put_up_the_stacks(world, true);
    }
    let stacks = kit::hulls_named(world, "stack_");
    kit::steady(world, &stacks);
    keep_the_batteries(world);
    if kit::moment(beat, round, 1.5) {
        for i in 0..PLATES.len() {
            // Half a cell from the first plate's centre to its face.
            let at = stand(i) + Meters3::new(0.0, 0.0, 5.0 + BLAST_OFF);
            world.spawn((
                nova_blast(BLAST_REACH.to_engine(), BLAST, DamageType::Explosive),
                Transform::from_translation(at.to_engine()),
            ));
        }
    }
}

/// Replace every stack, or only those whose outer plates are broken.
fn put_up_the_stacks(world: &mut World, all: bool) {
    for i in 0..PLATES.len() {
        let hulls = kit::hulls_named(world, &format!("stack_{i}_"));
        let whole = hulls.iter().any(|hull| {
            let (hull, ends) = (*hull, [0, DEEP - 1]);
            ends.into_iter().all(|layer| {
                kit::part_named(world, hull, &format!("layer_{layer}"))
                    .and_then(|plate| world.get::<Health>(plate))
                    .is_some_and(|health| health.current > 0.0)
            })
        });
        if whole && !all {
            continue;
        }
        for hull in hulls {
            world.despawn(hull);
        }
        let tag = kit::next_number(world);
        let fresh = stack(world, i, tag);
        kit::spawn(world, &fresh);
        world.resource_mut::<Range>().stacks += 1;
    }
    kit::clear_the_lanes(world);
}

/// The layer of a plate seen from the side its damage comes from.
fn from_outside(kind: DamageType, layer: usize) -> usize {
    match kind {
        DamageType::Pierce => DEEP - 1 - layer,
        _ => layer,
    }
}

/// What hurt a plate. A hull that falls to pieces hurts itself too, and that is
/// not counted.
type Rounds<'w, 's> = Query<'w, 's, &'static ProjectileDamage, With<TurretBulletProjectileMarker>>;
type Blasts<'w, 's> = Query<'w, 's, (), With<NovaBlast>>;

fn count_the_damage(
    hit: On<HealthApplyDamage>,
    rounds: Rounds,
    blasts: Blasts,
    names: Names,
    mut range: ResMut<Range>,
) {
    let (Some(kind), Some((plate, layer))) = (range.firing, plate_of(&names, hit.entity)) else {
        return;
    };
    // Rounds of the act before are still in the air when the warheads start.
    let ours = |source| match kind {
        DamageType::Explosive => blasts.contains(source),
        _ => rounds.get(source).is_ok_and(|damage| damage.kind == kind),
    };
    if hit.amount <= 0.0 || !hit.source.is_some_and(ours) {
        return;
    }
    let layer = from_outside(kind, layer);
    let cell = range
        .table
        .entry((kit::damage_name(kind), plate))
        .or_default();
    cell.hits[layer] += 1;
    cell.damage[layer] += hit.amount;
    if !range.whole && kind != DamageType::Explosive {
        *range.worn.entry(hit.entity).or_default() += 1;
    }
}

/// A plate broke. The hits it took are read at the outer layer alone: the ones
/// behind are hit less.
fn count_the_break(spent: On<Add<HealthZeroMarker>>, names: Names, mut range: ResMut<Range>) {
    let (Some(kind), Some((plate, layer))) = (range.firing, plate_of(&names, spent.entity)) else {
        return;
    };
    let Some(hits) = range.worn.remove(&spent.entity) else {
        return;
    };
    let layers = range
        .layers
        .entry((kit::damage_name(kind), plate))
        .or_default();
    layers[from_outside(kind, layer)] += 1;
    if from_outside(kind, layer) == 0 && kind != DamageType::Explosive {
        let broken = range
            .broken
            .entry((kit::damage_name(kind), plate))
            .or_default();
        broken.0 += 1;
        broken.1 += hits;
    }
}

/// The health the catalog gives plate type `i`.
fn health_of(world: &World, i: usize) -> f32 {
    world
        .resource::<GameSections>()
        .get_section(&format!("base/{}_section", PLATES[i]))
        .map_or(0.0, |section| section.base.health)
}

/// The table of one damage type, one line a plate type, each held against
/// `holds` with the plate's health.
fn read_the_table(
    world: &mut World,
    kind: DamageType,
    holds: impl Fn(f32, &Cell) -> bool,
) -> Result<String, String> {
    let mut ok = true;
    let mut read = Vec::new();
    for (i, plate) in PLATES.iter().enumerate() {
        let health = health_of(world, i);
        let key = (kit::damage_name(kind), i);
        let cell = world
            .resource::<Range>()
            .table
            .get(&key)
            .copied()
            .unwrap_or_default();
        ok &= holds(health, &cell);
        read.push(format!(
            "{plate} ({health:.0} hp): {:.1} a hit, {} deep, {:?}",
            cell.per_hit(),
            cell.depth(),
            cell.hits
        ));
    }
    let read = format!("{}: {}", kit::damage_name(kind), read.join("; "));
    mark(world, read.clone());
    kit::claim(ok, read)
}

/// Every plate type broke at least once, after the hits its health is worth.
fn read_the_breaks(world: &mut World, kind: DamageType, a_hit: f32) -> Result<String, String> {
    let mut ok = true;
    let mut read = Vec::new();
    for (i, plate) in PLATES.iter().enumerate() {
        let worth = health_of(world, i) / a_hit;
        let key = (kit::damage_name(kind), i);
        let (broken, hits) = world
            .resource::<Range>()
            .broken
            .get(&key)
            .copied()
            .unwrap_or_default();
        let layers = world
            .resource::<Range>()
            .layers
            .get(&key)
            .copied()
            .unwrap_or_default();
        let each = hits as f32 / broken.max(1) as f32;
        ok &= broken >= 3 && (each / worth - 1.0).abs() < 0.15;
        read.push(format!(
            "{plate} {broken} broken by {each:.1} hits each, worth {worth:.0}, by layer {layers:?}"
        ));
    }
    let read = format!("{}: {}", kit::damage_name(kind), read.join("; "));
    mark(world, read.clone());
    kit::claim(ok, read)
}
