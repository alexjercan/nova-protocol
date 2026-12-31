//! Staging shared by `pirate_goal_sandbox` and `system_pirate_raids`: the
//! pirate start role's raider in a void, with a Neutral trader, an Enemy
//! raider and a friendly ship round it.
//!
//! Include it with `#[path = "shared/pirate_goal_void.rs"] mod
//! pirate_goal_void;`.
//!
//! The player flies the `pirate` start role's ship as New Game builds it:
//! the catalog hull, the role's bindings, credits and stock. The three
//! targets are patrol pickets, one per corner of a triangle round the player
//! [`TARGET_RANGE`] out, so no two of them stand inside the AI's 4 km engage
//! range of each other. The civilizations are real: [`civilizations`]
//! searches the seeds from 1 for one living civilization the seed draws
//! Neutral to the player and one it draws Ally.
//!
//! DISCLOSED FIXTURE STATE, landed once all four hulls are weighed:
//!
//! - the Neutral trader flies the Neutral side and wears a `TraderMarket` of
//!   the Neutral civilization, as the generator writes one on a generated
//!   ship;
//! - the Enemy raider flies the Enemy side with no market, as a job's own
//!   raider does;
//! - the friendly ship flies the Player side and wears a `TraderMarket` of
//!   the Ally civilization, as an Ally's crews do.
//!
//! The app is built by [`app`]: the void, then `NovaWorldBasePlugin`, as the
//! default game path installs it after the scenario plugin. The base world
//! owns the raid count (`count_hull_taken`) and the offence record; it
//! streams nothing here, since no scenario of a generated world is live.
//! The pirate's goal line is derived here every frame with the shipped
//! `goal_progress` over the shipped `GoalRecord`: the open world's
//! `track_role_goal` runs only while a world streams.

#![allow(
    dead_code,
    reason = "each example uses part of the shared staging, and an include compiles it per example"
)]

use std::collections::BTreeMap;

use bevy::prelude::*;
use nova_protocol::prelude::*;

/// The start role the player flies.
pub const ROLE: &str = "base/pirate";

/// The armed catalog hull every target flies.
pub const TARGET_HULL: &str = "base/patrol_picket";

/// The scenario id of the player's ship.
pub const PLAYER_ID: &str = "pirate_player";

/// The targets' scenario ids: the Neutral trader, the Enemy raider, the
/// friendly ship.
pub const TARGET_IDS: [&str; 3] = ["neutral_trader", "enemy_raider", "friendly_ship"];

/// The targets' labels, in [`TARGET_IDS`] order.
pub const TARGET_LABELS: [&str; 3] = ["Neutral trader", "Enemy raider", "friendly ship"];

/// How far each target stands from the player: inside the 4 km engage range
/// of the player, and the triangle's sides, 1.73 times this, past it.
pub const TARGET_RANGE: Meters = Meters(2_400.0);

/// The seeds the civilization search tries, from 1.
const SEARCH_SEEDS: u32 = 64;

/// The two civilizations the market targets fly for.
#[derive(Resource, Clone, Copy, Debug)]
pub struct RaidCivilizations {
    /// A living civilization the seed draws Neutral to the player.
    pub neutral: CivilizationId,
    /// A living civilization the seed draws Ally.
    pub ally: CivilizationId,
}

/// The first seed with a living Neutral and a living Ally civilization in
/// the 3x3x3 block round the origin.
///
/// # Panics
///
/// When no seed up to [`SEARCH_SEEDS`] holds both: the relation draw changed.
pub fn civilizations() -> RaidCivilizations {
    for seed in 1..=SEARCH_SEEDS {
        let field = CivilizationField::new(seed);
        let mut found = (None, None);
        for x in -1..=1 {
            for y in -1..=1 {
                for z in -1..=1 {
                    let civilization = field.civilization([x, y, z]);
                    if civilization.status != CivilizationStatusType::Living {
                        continue;
                    }
                    match civilization.relation {
                        RelationType::Neutral => {
                            found.0.get_or_insert(civilization.id);
                        }
                        RelationType::Ally => {
                            found.1.get_or_insert(civilization.id);
                        }
                        RelationType::Enemy => {}
                    }
                }
            }
        }
        if let (Some(neutral), Some(ally)) = found {
            return RaidCivilizations { neutral, ally };
        }
    }
    panic!("pirate goal void: no seed up to {SEARCH_SEEDS} holds a Neutral and an Ally");
}

/// When the fixture landed and when each target was neutralized, on the
/// virtual clock, with the raid count the record held then.
#[derive(Resource, Default, Debug)]
pub struct RaidLog {
    /// Seconds when the fixture landed.
    pub landed_at: Option<f32>,
    /// Per target in [`TARGET_IDS`] order: the seconds it was neutralized
    /// and the record's raid count on that frame.
    pub neutralized: [Option<(f32, u32)>; 3],
}

/// The pirate's goal line this frame: step 1's label, have and need, off
/// the shipped `goal_progress`.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct RaidLine(pub Option<(String, u64, u64)>);

/// The example's app: the staging as its game plugins, then the base world.
pub fn app() -> App {
    let mut app = AppBuilder::new().with_game_plugins(plugin).build();
    // An app with its own game plugins does not get the base world, which
    // holds the raid count. Added after `build`, so after the scenario
    // plugin, as the default game path adds it.
    app.add_plugins(NovaWorldBasePlugin);
    app
}

/// Add the staging: the void, the fixture, the goal line and the log.
pub fn plugin(app: &mut App) {
    app.insert_resource(civilizations());
    app.init_resource::<RaidLog>();
    app.init_resource::<RaidLine>();
    app.add_systems(OnEnter(GameAssetsStates::Loaded), load_the_void);
    app.add_systems(
        Update,
        (land_the_fixture, read_the_goal, log_the_raids)
            .chain()
            .run_if(in_state(GameStates::Playing)),
    );
}

/// Where target `index` stands: a corner of the triangle round the origin,
/// the first ahead of the player.
pub fn target_at(index: usize) -> Meters3 {
    let angle = std::f32::consts::TAU * index as f32 / 3.0;
    Meters3::new(
        TARGET_RANGE.0 * angle.sin(),
        0.0,
        -TARGET_RANGE.0 * angle.cos(),
    )
}

/// The pirate's ship, as `SpawnStartRole` builds it.
fn pirate_ship(world: &World) -> (String, SpaceshipConfig) {
    let role = world
        .resource::<GameStartRoles>()
        .get_role(&ROLE.into())
        .unwrap_or_else(|| panic!("pirate goal void: no start role '{ROLE}'"))
        .clone();
    let designs = world.resource::<GameShipDesigns>();
    let sections = world.resource::<GameSections>();
    let name = designs
        .get_design(&role.hull)
        .unwrap_or_else(|| panic!("pirate goal void: no hull '{}'", role.hull))
        .name
        .clone();
    let design = ShipDesignSource::prototype(role.hull.clone());
    let (hull, _) = resolve_ship_design(&design, designs, sections);
    let ship = SpaceshipConfig {
        section_damage: default(),
        look: ShipLook::styled(role.style.clone()),
        design,
        controller: SpaceshipController::Player(PlayerControllerConfig {
            input_mapping: start_role_bindings(&hull),
            docked_at: None,
        }),
        capabilities: default(),
        initial_spin_degrees: Vec3::ZERO,
        initial_velocity: MetersPerSecond3::ZERO,
        allegiance: None,
        inventory: role.kit.stock.clone(),
        lootable: false,
        credits: role.kit.credits,
    };
    (name, ship)
}

fn object(
    id: &str,
    name: String,
    position: Meters3,
    rotation: Quat,
    kind: ScenarioObjectKind,
) -> EventActionConfig {
    EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: id.to_string(),
            name,
            position,
            rotation,
        },
        kind,
    })
}

fn load_the_void(world: &mut World) {
    let (player_name, player) = pirate_ship(world);
    let civilizations = *world.resource::<RaidCivilizations>();
    let sides = [Allegiance::Neutral, Allegiance::Enemy, Allegiance::Player];
    let names = [
        format!("{} trader", civilizations.neutral.name()),
        "Raider".to_string(),
        format!("{} picket", civilizations.ally.name()),
    ];
    let mut actions = vec![object(
        PLAYER_ID,
        player_name,
        Meters3::ZERO,
        Quat::IDENTITY,
        ScenarioObjectKind::Spaceship(player),
    )];
    for (index, id) in TARGET_IDS.iter().enumerate() {
        actions.push(object(
            id,
            names[index].clone(),
            target_at(index),
            // Each faces the player: its -Z nose to the origin.
            Quat::from_rotation_y(
                std::f32::consts::TAU * index as f32 / 3.0 + std::f32::consts::PI,
            ),
            ScenarioObjectKind::Spaceship(SpaceshipConfig {
                design: ShipDesignSource::prototype(TARGET_HULL),
                controller: SpaceshipController::AI(AIControllerConfig::default()),
                allegiance: Some(sides[index]),
                ..default()
            }),
        ));
    }
    actions.extend(ThreePointRig::around("pirate goal", Meters3::ZERO, 20.0).actions());
    let config = ScenarioConfig {
        description: "A pirate start with a Neutral trader, an Enemy raider and a friendly ship."
            .to_string(),
        events: vec![ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: None,
            filters: vec![],
            actions,
        }],
        ..ScenarioConfig::new(
            "pirate_goal_void".to_string(),
            "Pirate Goal Void".to_string(),
            world.resource::<GameAssets>().cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    };
    info!(
        "pirate goal void: the Neutral trader flies for {}, the friendly ship for {}",
        civilizations.neutral.name(),
        civilizations.ally.name()
    );
    world.trigger(LoadScenario::strict(config));
}

/// The scenario root with this id, off a borrowed world.
pub fn staged(world: &World, id: &str) -> Option<Entity> {
    world
        .try_query_filtered::<(Entity, &EntityId), Without<ChildOf>>()?
        .iter(world)
        .find_map(|(entity, entity_id)| (entity_id.0 == id).then_some(entity))
}

/// The player and the three targets, once all are up.
pub fn cast(world: &World) -> Option<(Entity, [Entity; 3])> {
    let player = staged(world, PLAYER_ID)?;
    let mut targets = [Entity::PLACEHOLDER; 3];
    for (index, id) in TARGET_IDS.iter().enumerate() {
        targets[index] = staged(world, id)?;
    }
    Some((player, targets))
}

/// The market a generated ship of `civilization` carries.
fn market(civilization: CivilizationId) -> TraderMarket {
    TraderMarket {
        cluster: ClusterType::RockOnly,
        civilization,
        role_preference: [0.0, 0.0, 0.0, 1.0],
        target: BTreeMap::new(),
    }
}

/// Once all four hulls are weighed: the two markets.
fn land_the_fixture(world: &mut World) {
    if world.resource::<RaidLog>().landed_at.is_some() {
        return;
    }
    let Some((player, targets)) = cast(world) else {
        return;
    };
    let weighed = std::iter::once(player).chain(targets).all(|root| {
        world.get::<ShipInventory>(root).is_some() && world.get::<HullRadius>(root).is_some()
    });
    if !weighed {
        return;
    }
    let civilizations = *world.resource::<RaidCivilizations>();
    world
        .entity_mut(targets[0])
        .insert(market(civilizations.neutral));
    world
        .entity_mut(targets[2])
        .insert(market(civilizations.ally));
    let now = world.resource::<Time<Virtual>>().elapsed_secs();
    world.resource_mut::<RaidLog>().landed_at = Some(now);
    info!("pirate goal void: the fixture landed at {now:.1} s");
}

/// The pirate's step 1 line over the record's raid count.
fn read_the_goal(
    roles: Res<GameStartRoles>,
    designs: Res<GameJobDesigns>,
    record: Res<GoalRecord>,
    mut line: ResMut<RaidLine>,
) {
    let role = roles
        .get_role(&ROLE.into())
        .unwrap_or_else(|| panic!("pirate goal void: no start role '{ROLE}'"));
    let progress = goal_progress(
        &role.name,
        &role.goal,
        &GoalFacts {
            completed: &[],
            owned_stations: 0,
            designs: &designs,
            hulls_taken: u64::from(record.hulls_taken),
        },
    );
    let next = progress
        .steps
        .first()
        .map(|step| (step.line.label.clone(), step.line.have, step.line.need));
    if line.0 != next {
        line.0 = next;
    }
}

/// Note the frame each target is neutralized, with the raid count then.
fn log_the_raids(world: &mut World) {
    if world.resource::<RaidLog>().landed_at.is_none() {
        return;
    }
    let Some((_, targets)) = cast(world) else {
        return;
    };
    let now = world.resource::<Time<Virtual>>().elapsed_secs();
    let raids = world.resource::<GoalRecord>().hulls_taken;
    let down: Vec<bool> = targets
        .iter()
        .map(|target| world.get::<NeutralizedMarker>(*target).is_some())
        .collect();
    let mut log = world.resource_mut::<RaidLog>();
    for (index, down) in down.into_iter().enumerate() {
        if down && log.neutralized[index].is_none() {
            log.neutralized[index] = Some((now, raids));
            info!(
                "pirate goal void: the {} is neutralized at {now:.1} s; raids counted {raids}",
                TARGET_LABELS[index]
            );
        }
    }
}
