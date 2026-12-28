//! A saving open world for tests outside this crate, behind the dev-only
//! `test-support` feature.
//!
//! The fixture arms a world over a small catalog and puts one player ship in
//! it. [`WorldSaveTestPlugin`] runs the production save systems on it, so a
//! [`WorldSaveSession`](crate::WorldSaveSession) snapshots, encodes and
//! writes exactly as in the game. Nothing streams: the window stays empty,
//! and the player is the whole world.

use avian3d::prelude::Rotation;
use bevy::prelude::*;
use bevy_rand::prelude::{GlobalRng, RngSeed, SeedSource, WyRand};
use nova_assets::prelude::{ContentCatalogDigest, LoadedSectionPack, LoadedSectionPacks};
use nova_events::prelude::{EntityId, WorldExtentType};
use nova_gameplay::prelude::{
    CargoCanisterIdAllocator, CargoDesignId, Chart, CivilizationRelations, ClockFreeze,
    DamageMarks, GameCargoTables, GameItems, GoalRecord, JobPostings, Jobs, PlayerSpaceshipMarker,
    PointRotationOutput, RoleIconType, ShipInventory, ShipInventoryStock, ShipRoleType,
    SpentGlobalHandlers, StationVisits,
};
use nova_scenario::prelude::{
    spaceship_scenario_object, AsteroidDesignId, AsteroidKindId, CurrentScenario, GameShipDesigns,
    GameStartRoles, GeneratedMarks, InterfaceFeatureType, KnownAsteroidDesigns, MusicDirector,
    MusicHits, NovaEventWorld, OpenWorldSession, OwnedHullIdAllocator, RockDesigns, RoleGoal,
    RoleGoalStep, ScenarioConfig, ScenarioMusic, ScenarioWorldType, SpaceshipConfig, SpentHandlers,
    StartKit, StartRole, StartRoleDifficultyType,
};
use nova_ship::prelude::{
    targeting_state, BurnPush, ChaseCameraPlugin, ChaseZoom, RcsBudget, ShipStyleConfig,
    SpaceshipCameraController, SpaceshipCameraFreeLookInputMarker, SpaceshipCameraInputMarker,
    SpaceshipCameraNormalInputMarker, SpaceshipCameraTurretInputMarker,
};
use nova_world::prelude::{
    CurrentSector, FrozenSectors, SectorCoord, WorldClock, WorldConfig, WorldObserver,
};

use crate::{
    layered::{CargoInput, CargoRole},
    save, station_archetype, Civilization, CivilizationField, GameStyles, HullSlot,
    NovaLayeredWorld, PlannedShip, ShipPartSnapshot, StationArchetypeType,
    OPEN_WORLD_ACTIVE_RADIUS, OPEN_WORLD_SECTOR_EDGE,
};

/// The exact tables of a generated-world fixture, selected without rolling a pool.
#[derive(Clone, Debug, PartialEq, Eq, Resource)]
pub struct FixtureCargo {
    ships: std::collections::BTreeMap<ShipRoleType, CargoDesignId>,
    stations: std::collections::BTreeMap<StationArchetypeType, CargoDesignId>,
}

/// Select the fixture tables by ship role and station archetype.
/// The test rig and offline authoring fixtures supply their own table values.
pub fn fixture_cargo_slots() -> FixtureCargo {
    use ShipRoleType::{Armored, Civilian, Industrial, Scavenger};
    use StationArchetypeType::{Ring, Spire, Yard};
    FixtureCargo {
        ships: [
            (Civilian, "base/ship_civilian".into()),
            (Industrial, "base/ship_industrial".into()),
            (Armored, "base/ship_armored".into()),
            (Scavenger, "base/ship_scavenger".into()),
        ]
        .into(),
        stations: [
            (Ring, "base/station_ring".into()),
            (Spire, "base/station_spire".into()),
            (Yard, "base/station_yard".into()),
        ]
        .into(),
    }
}

impl FixtureCargo {
    pub(crate) fn table(&self, role: CargoRole, civilization: &Civilization) -> &CargoDesignId {
        match role {
            CargoRole::Ship(role) => &self.ships[&role],
            CargoRole::Station => &self.stations[&station_archetype(civilization)],
        }
    }

    /// Use the fixed tables for a fixture world instead of faction pools.
    pub fn install(self, mut world: NovaLayeredWorld) -> NovaLayeredWorld {
        world.fixture_cargo = Some(self);
        world
    }

    /// Plan one ship with the exact fixture stock. Refuses the same generation
    /// faults as a streamed ship, including a missing stock table.
    pub fn plan_ship(
        &self,
        parts: &ShipPartSnapshot,
        items: &GameItems,
        tables: &GameCargoTables,
        civilizations: &CivilizationField,
        seed: u32,
        slot: HullSlot<'_>,
    ) -> Result<PlannedShip, nova_world::prelude::SectorFault> {
        crate::sector_ships::plan_ship(
            parts,
            items,
            CargoInput {
                tables,
                fixture: Some(self),
            },
            civilizations,
            seed,
            slot,
        )
    }
}

/// The rock defaults of the generated-world fixture, under the base ids.
pub fn fixture_rocks() -> RockDesigns {
    let manifest: nova_mod_format::BundleManifest =
        ron::from_str(include_str!("../../../assets/base/base.bundle.ron")).unwrap();
    fixture_asteroids()
        .rock_designs(&manifest.rock_designs.unwrap())
        .expect("the fixture has every shipped natural design")
}

/// The `.nova` asteroids behind [`fixture_rocks`]: each base rock design
/// with its own kind.
pub fn fixture_asteroids() -> KnownAsteroidDesigns {
    KnownAsteroidDesigns::new(["rock", "metal", "ice", "carbon"].map(|kind| {
        (
            AsteroidDesignId(format!("base/{kind}")),
            AsteroidKindId::from(kind),
        )
    }))
}

/// A small, explicit cargo catalog for the generated-world fixture.
pub fn fixture_cargo() -> GameCargoTables {
    use nova_gameplay::prelude::{CargoDesign, CargoItemEntry};
    let slots = fixture_cargo_slots();
    GameCargoTables::new(
        slots
            .ships
            .into_values()
            .chain(slots.stations.into_values())
            .map(|id| CargoDesign {
                id,
                items: vec![CargoItemEntry {
                    item: "base/IronOre".into(),
                    qty: (1, 4),
                    weight: None,
                }],
                credits: Some((100, 100)),
                rolls: 0,
            }),
    )
}

/// The scenario id the fixture's save names.
pub const FIXTURE_SCENARIO_ID: &str = "session";

/// The start role id the fixture's saves name.
pub const FIXTURE_ROLE_ID: &str = "fixture_role";

/// Explicit job definitions used by the world test rigs.
pub fn fixture_job_designs() -> nova_gameplay::prelude::GameJobDesigns {
    use nova_gameplay::prelude::{GameJobDesigns, JobDesign, JobDesignId, JobKind};
    use nova_lang::ast::Expr;
    GameJobDesigns(
        [
            ("test/0_delivery", "Delivery", JobKind::Delivery, 3, 300.0),
            ("test/1_salvage", "Salvage", JobKind::Salvage, 3, 500.0),
            ("test/2_escort", "Escort", JobKind::Escort, 1, 2000.0),
            ("test/3_distress", "Distress", JobKind::Distress, 2, 600.0),
            (
                "base/raider_bounty",
                "Bounties handed in",
                JobKind::Bounty,
                4,
                3000.0,
            ),
            ("test/5_supply", "Supply", JobKind::Supply, 2, 800.0),
            (
                "base/first_station",
                "Stations owned",
                JobKind::OwnStation,
                0,
                10000.0,
            ),
        ]
        .into_iter()
        .map(|(id, name, kind, weight, reward)| {
            let id = JobDesignId::from(id);
            (
                id.clone(),
                JobDesign {
                    id,
                    name: name.into(),
                    kind,
                    weight,
                    player_filter: None,
                    items: Vec::new(),
                    item_category: None,
                    qty: None,
                    targets: Vec::new(),
                    reward_cr: Expr::Number(reward),
                },
            )
        })
        .collect(),
    )
}

/// The start role catalog a fixture save is checked against: one role,
/// [`FIXTURE_ROLE_ID`], whose goal asks six bounties for 3,000 cr, then one
/// owned station for 10,000 cr. Nothing spawns it, so its hull names no
/// design.
pub fn fixture_roles() -> GameStartRoles {
    GameStartRoles(vec![StartRole {
        id: FIXTURE_ROLE_ID.into(),
        name: "Fixture Role".to_string(),
        icon: RoleIconType::Container,
        difficulty: StartRoleDifficultyType::One,
        about: "A role the save fixtures name.".to_string(),
        hull: "fixture_hull".into(),
        style: "civilian_0".to_string(),
        kit: StartKit {
            credits: 300,
            stock: ShipInventoryStock::default(),
        },
        cargo: None,
        goal: RoleGoal {
            title: "A goal".to_string(),
            steps: vec![
                RoleGoalStep {
                    id: "bounties".into(),
                    job: "base/raider_bounty".into(),
                    count: 6,
                },
                RoleGoalStep {
                    id: "station".into(),
                    job: "base/first_station".into(),
                    count: 1,
                },
            ],
        },
        research_grants: Vec::new(),
        lore: String::new(),
    }])
}

/// The ship-layout fixture packs as the content merge would register them,
/// under digest 1: the catalog [`NovaLayeredWorld`] pins in a test.
pub fn fixture_loaded() -> LoadedSectionPacks {
    LoadedSectionPacks {
        packs: crate::ship_layout::fixture::packs()
            .into_iter()
            .map(|pack| LoadedSectionPack {
                id: pack.id,
                dependencies: pack.dependencies,
                sections: pack.sections,
            })
            .collect(),
        digest: ContentCatalogDigest(1),
    }
}

/// Free starting research used by save fixtures.
pub fn fixture_research() -> nova_gameplay::prelude::GameResearchTree {
    use nova_gameplay::prelude::{GameResearchTree, ResearchNodeDesign};
    GameResearchTree::new([ResearchNodeDesign {
        id: "fixture/root".into(),
        name: "Fixture".into(),
        about: "Starting knowledge.".into(),
        needs: vec![],
        costs: vec![],
        effects: vec![],
        repeats: false,
        repeat_scale: None,
    }])
}

/// Start-available assembly recipes for the fixture parts.
pub fn fixture_recipes() -> nova_gameplay::prelude::GameRecipes {
    crate::ship_layout::fixture::section_recipes(&crate::ship_layout::fixture::packs())
}

/// The fixture palettes a generated hull names, one style for each role
/// and station style they name.
pub fn fixture_styles() -> GameStyles {
    let palettes = crate::ship_layout::fixture::palettes();
    let mut ids: Vec<String> = palettes
        .iter()
        .flat_map(|palette| {
            ShipRoleType::ALL
                .into_iter()
                .map(move |role| palette.styles.get(role).to_string())
                .chain([palette.styles.station.clone()])
        })
        .collect();
    ids.sort_unstable();
    ids.dedup();
    GameStyles::new(
        ids.into_iter()
            .map(|id| ShipStyleConfig { id, ..default() })
            .collect(),
        palettes,
    )
}

/// The production save systems, the transient restore, and the thawed-asset
/// watch and sector-fault stop before them, in their production order, with no streaming before
/// them, the end-of-frame snapshot, and the chase sync that solves the player
/// camera a save keeps.
pub struct WorldSaveTestPlugin;

impl Plugin for WorldSaveTestPlugin {
    fn build(&self, app: &mut App) {
        save::contacts_plugin(app);
        app.init_resource::<nova_world::prelude::SectorFaultOwner>();
        app.init_resource::<nova_world::prelude::SectorFaults>();
        app.init_resource::<save::ThawedAssets>();
        app.add_message::<nova_world::prelude::SectorThawed>();
        app.add_systems(
            Update,
            (
                save::watch_thawed_assets,
                crate::stop_on_sector_fault
                    .run_if(resource_exists_and_changed::<nova_world::prelude::SectorFaults>),
                save::restore_resumed_transients.run_if(resource_exists::<save::ResumedTransients>),
                save::save_systems(),
            )
                .chain(),
        );
        app.add_systems(
            Last,
            (
                save::snapshot_world.run_if(save::save_wanted),
                save::settle_applied_resume.run_if(resource_exists::<save::WorldResumeApplied>),
                save::release_uncovered_resume
                    .run_if(resource_exists::<save::WorldResumeUncovering>),
            )
                .chain(),
        );
        if !app.is_plugin_added::<ChaseCameraPlugin>() {
            app.add_plugins(ChaseCameraPlugin);
        }
        // The save writes the dock forecasts NovaFlightPlugin keeps, and a
        // fixture without that plugin keeps none.
        if !app.is_plugin_added::<nova_ship::prelude::DockForecastPlugin>() {
            app.add_plugins(nova_ship::prelude::DockForecastPlugin);
        }
        // The save reads the HUD's pulse clock and comms display.
        app.init_resource::<nova_gameplay::prelude::PresentationClock>();
        app.add_plugins(nova_hud::comms_panel::CommsPanelPlugin);
    }
}

/// The armed config of a generated world over the fixture catalog, as a loaded
/// scenario with a generated world leaves it.
pub fn fixture_world_config() -> WorldConfig<NovaLayeredWorld> {
    WorldConfig {
        seed: 42,
        sector_edge: OPEN_WORLD_SECTOR_EDGE,
        active_radius: OPEN_WORLD_ACTIVE_RADIUS,
        generator: fixture_cargo_slots().install(
            NovaLayeredWorld::from_loaded(
                &fixture_loaded(),
                &fixture_styles(),
                &nova_gameplay::test_support::test_items(),
                &fixture_recipes(),
                &fixture_research(),
                &fixture_cargo(),
                &fixture_rocks(),
                WorldExtentType::Unbounded,
            )
            .expect(
                "the fixture packs build a snapshot and every role and station archetype has a \
                 style",
            ),
        ),
    }
}

/// Arm `world` as an open world with one player ship and no live sector:
/// the fixture catalog and start roles, an armed config, the ledger, the
/// canister counter and the player camera. Returns the player ship, which has 300 credits.
///
/// Add [`WorldSaveTestPlugin`] first: the camera's chase state comes from an
/// observer that its chase plugin adds, and without it no save can complete.
pub fn arm_save_fixture(world: &mut World) -> Entity {
    bevy::tasks::IoTaskPool::get_or_init(bevy::tasks::TaskPool::default);
    let config = fixture_world_config();
    // The session New Game would have inserted: the save snapshots its
    // starting station.
    world.insert_resource(OpenWorldSession {
        seed: 42,
        role: FIXTURE_ROLE_ID.into(),
        start: crate::start::starting_station(config.seed, &config.generator)
            .expect("seed 42 has a living ally station near the origin"),
    });
    world.insert_resource(fixture_loaded());
    world.insert_resource(nova_gameplay::test_support::test_items());
    // Retry reads the compiler's item-use rules even in a fixture with no items to use.
    if !world.contains_resource::<nova_gameplay::prelude::GameNovaWorld>() {
        world.insert_resource(nova_gameplay::prelude::GameNovaWorld(
            nova_lang::prelude::compile_world(&[]).expect("the empty fixture catalog compiles"),
        ));
    }
    // The tree the generator was built from: a Load checks each saved
    // station's research against it.
    world.insert_resource(fixture_research());
    world.insert_resource(fixture_roles());
    world.insert_resource(fixture_job_designs());
    world.insert_resource(config);
    world.init_resource::<FrozenSectors>();
    world.init_resource::<WorldClock>();
    world.init_resource::<nova_gameplay::prelude::PresentationClock>();
    world.init_resource::<CargoCanisterIdAllocator>();
    world.init_resource::<OwnedHullIdAllocator>();
    world.init_resource::<Time<Virtual>>();
    world.init_resource::<Time<Real>>();
    // The save writes the predicted path's age on the fixed clock.
    world.init_resource::<Time<bevy::time::Fixed>>();
    world.init_resource::<ClockFreeze>();
    // The save reads avian's contact state, which a rig with no physics
    // step holds empty.
    world.init_resource::<avian3d::collision::contact_types::ContactGraph>();
    world.init_resource::<avian3d::dynamics::solver::constraint_graph::ConstraintGraph>();
    world.init_resource::<avian3d::collider_tree::ColliderTrees>();
    world.init_resource::<avian3d::collider_tree::MovedProxies>();
    // The chase sync reads the generic clock, which `TimePlugin` would add.
    world.init_resource::<Time>();
    // The save names its scenario and takes the scenario state. A rig that
    // loaded a scenario of its own first keeps it; otherwise a bare session
    // scenario with nothing done yet.
    if world
        .get_resource::<CurrentScenario>()
        .is_none_or(|current| current.0.is_none())
    {
        world.insert_resource(CurrentScenario(Some(ScenarioConfig::new(
            FIXTURE_SCENARIO_ID,
            "Session",
            default(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        ))));
    }
    world.init_resource::<NovaEventWorld>();
    world.init_resource::<SpentHandlers>();
    world.init_resource::<SpentGlobalHandlers>();
    world.init_resource::<GeneratedMarks>();
    world.init_resource::<Chart>();
    world.init_resource::<Jobs>();
    world.init_resource::<JobPostings>();
    world.init_resource::<StationVisits>();
    world.init_resource::<crate::StationLedgers>();
    world.insert_resource(nova_gameplay::prelude::PlayerResearch::new(
        &fixture_research(),
        &[],
    ));
    world.insert_resource(fixture_cargo());
    world.insert_resource(fixture_cargo_slots());
    world.insert_resource(fixture_rocks());
    // A Load checks each saved craft job against the recipe catalog.
    if !world.contains_resource::<nova_gameplay::prelude::GameRecipes>() {
        world.insert_resource(fixture_recipes());
    }
    world.init_resource::<nova_gameplay::prelude::GameEncounters>();
    world.init_resource::<nova_gameplay::prelude::Encounters>();
    world.init_resource::<CivilizationRelations>();
    world.init_resource::<GoalRecord>();
    // The catalog the save names a prototype hull by; the fixture ship is
    // inline, so the save names it by the ship.
    world.init_resource::<GameShipDesigns>();
    // The music a save keeps: the director, the deck the game adds, and the
    // track catalog a Load checks the director's tracks against.
    world.init_resource::<nova_scenario::prelude::GameMusicTracks>();
    world.init_resource::<MusicDirector>();
    world.init_resource::<ScenarioMusic>();
    world.init_resource::<MusicHits>();
    world.init_resource::<nova_sound::prelude::MusicDeck>();
    world.insert_resource(CurrentSector(SectorCoord::ORIGIN));
    let player = world
        .spawn((
            spaceship_scenario_object(SpaceshipConfig {
                credits: 300,
                ..default()
            }),
            ShipInventory::default(),
            DamageMarks::default(),
            Transform::from_xyz(5.0, 0.0, -2.0),
            GlobalTransform::from_xyz(5.0, 0.0, -2.0),
            Rotation::default(),
            PlayerSpaceshipMarker,
            WorldObserver,
            EntityId("player".to_string()),
            // The scenario spawn names every ship root, and the save keeps it.
            Name::new("Player"),
            // The scenario spawn gives a player ship its own hull's terms.
            nova_scenario::prelude::FlownTerms(nova_scenario::prelude::FlownTermsType::Own),
            // What the flight and targeting plugins give every player ship
            // root, and the save keeps.
            RcsBudget::default(),
            targeting_state(),
            // The camera plugin requires it on every drive-commanded ship;
            // the save keeps it in the camera view.
            BurnPush::default(),
        ))
        .id();
    // The player camera, as the controller builds it, with no input: its
    // three look rigs, each of which the save keeps. The chase sync of the
    // first frame solves its pose, so the first save waits one frame for it,
    // as in the game.
    world.init_resource::<ChaseZoom>();
    world
        .spawn(SpaceshipCameraController)
        .with_children(|camera| {
            camera.spawn((
                SpaceshipCameraInputMarker,
                SpaceshipCameraNormalInputMarker,
                PointRotationOutput::default(),
            ));
            camera.spawn((
                SpaceshipCameraInputMarker,
                SpaceshipCameraFreeLookInputMarker,
                PointRotationOutput::default(),
            ));
            camera.spawn((
                SpaceshipCameraInputMarker,
                SpaceshipCameraTurretInputMarker,
                PointRotationOutput::default(),
            ));
        });
    // The seeded global stream `EntropyPlugin` spawns, which the save keeps,
    // for an app without that plugin.
    let mut global = world.query_filtered::<(), With<GlobalRng>>();
    if global.iter(world).next().is_none() {
        world.spawn((RngSeed::<WyRand>::from_seed(42u64.to_ne_bytes()), GlobalRng));
    }
    player
}

/// The section prototype a held fixture hull is made of: a hull cube of the
/// fixture `base` pack.
pub const HELD_HULL_SECTION: &str = "cube";

/// A held fixture hull as generation writes one: one
/// [`HELD_HULL_SECTION`] by prototype reference.
fn held_hull() -> nova_scenario::prelude::ShipDesign {
    use nova_scenario::prelude::{SectionSource, ShipDesign, SpaceshipSectionConfig};
    ShipDesign {
        sections: vec![SpaceshipSectionConfig {
            id: "hull".into(),
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            source: SectionSource::prototype(HELD_HULL_SECTION),
        }],
        ..default()
    }
}

/// The market a held fixture body trades by: civilization zero's, in an
/// asteroid-rich cluster, leaning civilian, with no stock targets.
fn held_market() -> nova_gameplay::prelude::TraderMarket {
    use nova_gameplay::prelude::{CivilizationId, ClusterType, TraderMarket};
    TraderMarket {
        cluster: ClusterType::AsteroidRich,
        civilization: CivilizationId {
            world_seed: 0,
            node: [0, 0, 0],
        },
        role_preference: [1.0, 0.0, 0.0, 0.0],
        target: Default::default(),
    }
}

/// The descriptor a frozen record keeps for the generated ship `id` held
/// back from spawning, as generation writes one: a [`held_hull`], a neutral
/// civilian of civilization zero with no controller, trading by
/// [`held_market`] and working for no station.
pub fn held_ship(id: nova_events::prelude::GeneratedBodyId) -> nova_world::prelude::SectorShip {
    use nova_events::prelude::{Meters, Meters3};
    use nova_gameplay::prelude::{Allegiance, CivilizationId};
    use nova_scenario::prelude::ShipDesignSource;

    nova_world::prelude::SectorShip {
        id,
        position: Meters3::ZERO,
        rotation: Quat::IDENTITY,
        clearance: Meters(20.0),
        condition: nova_world::prelude::SectorShipConditionType::Intact,
        civilization: CivilizationId {
            world_seed: 0,
            node: [0, 0, 0],
        },
        role: ShipRoleType::Civilian,
        spawn: SpaceshipConfig {
            design: ShipDesignSource::Inline(held_hull()),
            allegiance: Some(Allegiance::Neutral),
            ..SpaceshipConfig::default()
        },
        market: Some(held_market()),
        assignment: None,
    }
}

/// The descriptor a frozen record keeps for the generated station `id` held
/// back from spawning, as [`held_ship`] does for a ship: a [`held_hull`]
/// holding the [`fixture_research`] root, living, of civilization zero,
/// trading by [`held_market`].
pub fn held_station(
    id: nova_events::prelude::GeneratedBodyId,
) -> nova_world::prelude::SectorStation {
    use nova_events::prelude::{Meters, Meters3, MetersPerSecond3};
    use nova_gameplay::prelude::{Allegiance, CivilizationId};
    use nova_scenario::prelude::{StationConfig, StationDesign, StationDesignSource};

    nova_world::prelude::SectorStation {
        id,
        position: Meters3::ZERO,
        rotation: Quat::IDENTITY,
        clearance: Meters(20.0),
        civilization: CivilizationId {
            world_seed: 0,
            node: [0, 0, 0],
        },
        spawn: StationConfig {
            market: None,
            design: StationDesignSource::Inline(StationDesign {
                hull: held_hull(),
                research: vec!["fixture/root".into()],
            }),
            look: Default::default(),
            advancement: 0.0,
            inventory: ShipInventoryStock::default(),
            credits: 0,
            allegiance: Allegiance::Neutral,
            derelict: false,
            initial_velocity: MetersPerSecond3::ZERO,
        },
        market: Some(held_market()),
    }
}
