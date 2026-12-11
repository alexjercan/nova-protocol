//! Staging shared by `civilization_fights_sandbox` and
//! `system_civilization_fights`: three pairs of armed AI pickets in a void,
//! each ship flying for a seeded civilization of the open world.
//!
//! Include it with `#[path = "shared/civilization_void.rs"] mod
//! civilization_void;` beside `mod kit;`.
//!
//! The civilizations are real: [`civilization_pairs`] searches the seeds
//! from 1 for six living civilizations whose seeded edges
//! (`CivilizationField::edge`) make one Enemy pair, one Ally pair and one
//! Neutral pair, with no Enemy edge between two civilizations of different
//! pairs. Every pair stands [`PAIR_GAP`] apart, ship from ship, and the pairs
//! [`PAIRS_APART`] apart along X: the hostile pair in the middle, the friendly
//! pair to -X, the neutral pair to +X.
//!
//! DISCLOSED FIXTURE STATE, landed once all six hulls are weighed:
//!
//! - every ship flies the Neutral side, as a civilization Neutral to the
//!   player sets it, so the sides alone make no pair hostile;
//! - every ship wears a `TraderMarket` of its civilization, as the generator
//!   writes one on a generated ship;
//! - the range runs the world layer's own `sync_civilization_hostility`, as
//!   `nova_world_base` does while a world streams: it writes each ship's
//!   `CivilizationHostility`.
//!
//! Nothing streams. The fight is today's AI, sensor pass and guns.

#![allow(
    dead_code,
    reason = "each example uses part of the shared staging, and an include compiles it per example"
)]

use std::collections::{BTreeMap, HashMap};

use bevy::prelude::*;
use nova_protocol::prelude::*;

use super::kit;

/// The armed catalog hull every ship flies: the cleanup group's picket.
pub const HULL: &str = "patrol_picket";

/// The scenario ids, by pair: `[hostile, friendly, neutral]`, two ships each.
pub const SHIP_IDS: [[&str; 2]; 3] = [
    ["hostile_a", "hostile_b"],
    ["friendly_a", "friendly_b"],
    ["neutral_a", "neutral_b"],
];

/// The pairs' labels, in [`SHIP_IDS`] order.
pub const PAIR_LABELS: [&str; 3] = ["hostile", "friendly", "neutral"];

/// The gap between the two ships of a pair, inside the AI's 4 km engage
/// range and 1 km past the default standoff.
pub const PAIR_GAP: Meters = Meters(1_200.0);

/// The gap between pair centres along X. Near enough to share the view, far
/// enough that a stray round of the fight rarely reaches a calm pair.
pub const PAIRS_APART: Meters = Meters(3_000.0);

/// The unarmed catalog hull the hand-played ship flies.
pub const PLAYER_HULL: &str = "light_freighter";

/// Where the hand-played ship starts: on the hostile pair's line, 700 m
/// short of its nearer ship and below it, so the chase camera frames both
/// ships of the fight over the hull. The friendly pair is behind, the neutral
/// pair beyond the fight.
pub const PLAYER_AT: Meters3 = Meters3::new(-1_300.0, -120.0, 300.0);

/// The seeds the pair search tries, from 1.
const SEARCH_SEEDS: u32 = 64;

/// The six civilizations: `[hostile, friendly, neutral]` pairs of
/// civilizations whose seeded edge is Enemy, Ally and Neutral.
#[derive(Resource, Clone, Copy, Debug)]
pub struct CivilizationPairs {
    /// The world seed they belong to.
    pub seed: u32,
    /// The pairs, in [`SHIP_IDS`] order.
    pub pairs: [[CivilizationId; 2]; 3],
}

/// The first seed with an Enemy, an Ally and a Neutral pair of six distinct
/// living civilizations and no Enemy edge across pairs.
///
/// # Panics
///
/// When no seed up to [`SEARCH_SEEDS`] holds one: the edge shares changed.
pub fn civilization_pairs() -> CivilizationPairs {
    for seed in 1..=SEARCH_SEEDS {
        if let Some(pairs) = pairs_of(seed) {
            return CivilizationPairs { seed, pairs };
        }
    }
    panic!("civilization void: no seed up to {SEARCH_SEEDS} holds the three pairs");
}

fn pairs_of(seed: u32) -> Option<[[CivilizationId; 2]; 3]> {
    let field = CivilizationField::new(seed);
    let mut cache: HashMap<([i32; 3], [i32; 3]), Option<RelationType>> = HashMap::new();
    let mut edge = |a: [i32; 3], b: [i32; 3]| {
        let key = if a <= b { (a, b) } else { (b, a) };
        *cache.entry(key).or_insert_with(|| field.edge(a, b))
    };
    let mut edges: Vec<([i32; 3], [i32; 3], RelationType)> = Vec::new();
    for x in -1..=1 {
        for y in -1..=1 {
            for z in -1..=1 {
                let node = [x, y, z];
                for other in field.neighbours(node) {
                    if node < other.id.node {
                        if let Some(relation) = edge(node, other.id.node) {
                            edges.push((node, other.id.node, relation));
                        }
                    }
                }
            }
        }
    }
    let of = |relation: RelationType| -> Vec<[[i32; 3]; 2]> {
        edges
            .iter()
            .filter(|(_, _, found)| *found == relation)
            .map(|(a, b, _)| [*a, *b])
            .collect()
    };
    let (enemy, ally, neutral) = (
        of(RelationType::Enemy),
        of(RelationType::Ally),
        of(RelationType::Neutral),
    );
    let mut calm = |a: [[i32; 3]; 2], b: [[i32; 3]; 2]| {
        a.iter().all(|x| !b.contains(x))
            && a.iter()
                .all(|x| b.iter().all(|y| edge(*x, *y) != Some(RelationType::Enemy)))
    };
    for hostile in &enemy {
        for friendly in &ally {
            if !calm(*hostile, *friendly) {
                continue;
            }
            for quiet in &neutral {
                if calm(*hostile, *quiet) && calm(*friendly, *quiet) {
                    let id = |node| CivilizationId {
                        world_seed: seed,
                        node,
                    };
                    return Some([*hostile, *friendly, *quiet].map(|pair| pair.map(id)));
                }
            }
        }
    }
    None
}

/// What the range saw of the fight, on the virtual clock.
#[derive(Resource, Default, Debug)]
pub struct FightLog {
    /// Seconds when the fixture landed.
    pub landed_at: Option<f32>,
    /// Seconds when each hostile ship first targeted the other.
    pub targeted_at: [Option<f32>; 2],
    /// Seconds when a hit of one hostile ship first landed on the other.
    pub hit_at: Option<f32>,
    /// Each calm ship that ever targeted something or took an attributed hit,
    /// with what it did.
    pub calm_engaged: BTreeMap<String, String>,
}

/// Add the staging: the void, the fixture, the writer and the watch.
/// `player` adds a hand-played unarmed freighter behind the hostile pair.
pub fn plugin(player: bool) -> impl Fn(&mut App) {
    move |app: &mut App| {
        app.insert_resource(civilization_pairs());
        app.init_resource::<FightLog>();
        app.insert_resource(WithPlayer(player));
        app.add_systems(OnEnter(GameAssetsStates::Loaded), load_the_void);
        app.add_systems(
            Update,
            (
                land_the_fixture,
                sync_civilization_hostility,
                watch_the_fight,
            )
                .chain()
                .run_if(in_state(GameStates::Playing)),
        );
    }
}

#[derive(Resource)]
struct WithPlayer(bool);

/// Where ship `index` of pair `pair` stands.
pub fn ship_at(pair: usize, index: usize) -> Meters3 {
    let centre = [0.0, -PAIRS_APART.0, PAIRS_APART.0][pair];
    let side = if index == 0 { -0.5 } else { 0.5 };
    Meters3::new(centre + side * PAIR_GAP.0, 0.0, 0.0)
}

fn load_the_void(
    mut commands: Commands,
    game_assets: Res<GameAssets>,
    ships: Res<GameShipDesigns>,
    pairs: Res<CivilizationPairs>,
    with_player: Res<WithPlayer>,
) {
    let mut actions = Vec::new();
    for (pair, ids) in SHIP_IDS.iter().enumerate() {
        for (index, id) in ids.iter().enumerate() {
            // Each ship faces the other of its pair: the first, on -X, turns
            // its -Z nose to +X; the second turns it to -X.
            let turn = if index == 0 { -1.0 } else { 1.0 } * std::f32::consts::FRAC_PI_2;
            actions.push(EventActionConfig::SpawnScenarioObject(
                ScenarioObjectConfig {
                    base: BaseScenarioObjectConfig {
                        id: id.to_string(),
                        name: format!("{} ({})", id, pairs.pairs[pair][index].name()),
                        position: ship_at(pair, index),
                        rotation: Quat::from_rotation_y(turn),
                    },
                    kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
                        design: ShipDesignSource::Inline(kit::catalog_ship(&ships, HULL)),
                        controller: SpaceshipController::AI(AIControllerConfig::default()),
                        allegiance: Some(Allegiance::Neutral),
                        ..default()
                    }),
                },
            ));
        }
    }
    if with_player.0 {
        actions.push(EventActionConfig::SpawnScenarioObject(
            ScenarioObjectConfig {
                base: BaseScenarioObjectConfig {
                    id: "player_spaceship".to_string(),
                    name: "Freighter".to_string(),
                    position: PLAYER_AT,
                    // Nose to +X, down the pairs' line.
                    rotation: Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2),
                },
                kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
                    design: ShipDesignSource::Inline(kit::catalog_ship(&ships, PLAYER_HULL)),
                    controller: SpaceshipController::Player(PlayerControllerConfig::default()),
                    ..default()
                }),
            },
        ));
    }
    for pair in 0..SHIP_IDS.len() {
        let centre = ship_at(pair, 0) + Meters3::new(PAIR_GAP.0 * 0.5, 0.0, 0.0);
        actions.extend(ThreePointRig::around(&format!("rig_{pair}"), centre, 1.0).actions());
    }
    let config = ScenarioConfig {
        description: "Three pairs of armed pickets of seeded civilizations in a void.".to_string(),
        events: vec![ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: false,
            filters: vec![],
            actions,
        }],
        ..ScenarioConfig::new(
            "civilization_void".to_string(),
            "Civilization Void".to_string(),
            game_assets.cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    };
    info!(
        "civilization void: seed {}: hostile {} and {}, friendly {} and {}, neutral {} and {}",
        pairs.seed,
        pairs.pairs[0][0].name(),
        pairs.pairs[0][1].name(),
        pairs.pairs[1][0].name(),
        pairs.pairs[1][1].name(),
        pairs.pairs[2][0].name(),
        pairs.pairs[2][1].name(),
    );
    commands.trigger(LoadScenario(config));
}

/// The scenario object with this id, off a borrowed world.
pub fn staged(world: &World, id: &str) -> Option<Entity> {
    let mut objects = world.try_query::<(Entity, &EntityId)>()?;
    objects
        .iter(world)
        .find(|(_, entity_id)| entity_id.0 == id)
        .map(|(entity, _)| entity)
}

/// The six ships, in [`SHIP_IDS`] order, once all are up.
pub fn ships(world: &World) -> Option<[[Entity; 2]; 3]> {
    let mut found = [[Entity::PLACEHOLDER; 2]; 3];
    for (pair, ids) in SHIP_IDS.iter().enumerate() {
        for (index, id) in ids.iter().enumerate() {
            found[pair][index] = staged(world, id)?;
        }
    }
    Some(found)
}

/// The market a generated ship of `civilization` carries.
fn market(civilization: CivilizationId) -> TraderMarket {
    TraderMarket {
        cluster: ClusterType::RockOnly,
        civilization,
        role_preference: [0.0, 0.0, 0.0, 1.0],
        target: BTreeMap::new(),
        profile: None,
    }
}

/// Once all six hulls are weighed: each ship's civilization.
fn land_the_fixture(world: &mut World) {
    if world.resource::<FightLog>().landed_at.is_some() {
        return;
    }
    let Some(roots) = ships(world) else {
        return;
    };
    let weighed = roots.iter().flatten().all(|root| {
        world.get::<ShipInventory>(*root).is_some() && world.get::<HullRadius>(*root).is_some()
    });
    if !weighed {
        return;
    }
    let pairs = world.resource::<CivilizationPairs>().pairs;
    for (pair, roots) in roots.iter().enumerate() {
        for (index, root) in roots.iter().enumerate() {
            world.entity_mut(*root).insert(market(pairs[pair][index]));
        }
    }
    let now = world.resource::<Time<Virtual>>().elapsed_secs();
    world.resource_mut::<FightLog>().landed_at = Some(now);
    info!("civilization void: the fixture landed at {now:.1} s");
}

/// Note the hostile pair's first targets and first hit, and anything a calm
/// ship does.
fn watch_the_fight(world: &mut World) {
    if world.resource::<FightLog>().landed_at.is_none() {
        return;
    }
    let Some(roots) = ships(world) else {
        return;
    };
    let now = world.resource::<Time<Virtual>>().elapsed_secs();
    let target = |root: Entity| world.get::<AITarget>(root).and_then(|target| target.0);
    let attacker = |root: Entity| world.get::<LastAttacker>(root).map(|last| last.attacker);
    let [a, b] = roots[0];
    let targeted = [target(a) == Some(b), target(b) == Some(a)];
    let hit = attacker(a) == Some(b) || attacker(b) == Some(a);
    let mut calm = Vec::new();
    for (pair, ids) in SHIP_IDS.iter().enumerate().skip(1) {
        for (index, id) in ids.iter().enumerate() {
            let root = roots[pair][index];
            if let Some(target) = target(root) {
                calm.push((id.to_string(), format!("targeted {target:?} at {now:.1} s")));
            } else if let Some(attacker) = attacker(root) {
                calm.push((id.to_string(), format!("hit by {attacker:?} at {now:.1} s")));
            }
        }
    }
    let mut log = world.resource_mut::<FightLog>();
    for (index, targeted) in targeted.into_iter().enumerate() {
        if targeted && log.targeted_at[index].is_none() {
            log.targeted_at[index] = Some(now);
            info!(
                "civilization void: {} targets {} at {now:.1} s",
                SHIP_IDS[0][index],
                SHIP_IDS[0][1 - index]
            );
        }
    }
    if hit && log.hit_at.is_none() {
        log.hit_at = Some(now);
        info!("civilization void: the first hit between the hostile pair at {now:.1} s");
    }
    for (id, what) in calm {
        log.calm_engaged.entry(id.clone()).or_insert_with(|| {
            warn!("civilization void: calm ship {id} {what}");
            what
        });
    }
}

/// How the AI reads the pair `a`, `b`: [`ship_hostility`] over each ship's
/// side, retaliation and civilization.
pub fn hostility_between(world: &World, a: Entity, b: Entity) -> HostilityType {
    let party = |entity| HostilityParty {
        entity,
        allegiance: world.get::<Allegiance>(entity),
        retaliation: world.get::<RetaliationTarget>(entity),
        civilization: world.get::<CivilizationHostility>(entity),
    };
    ship_hostility(party(a), party(b))
}
