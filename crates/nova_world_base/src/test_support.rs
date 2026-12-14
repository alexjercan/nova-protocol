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
    CargoCanisterIdAllocator, Chart, CivilizationRelations, ClockFreeze, DamageMarks,
    GameTradeProfiles, GoalRecord, JobMixType, JobPostings, Jobs, PlayerSpaceshipMarker,
    PointRotationOutput, RoleIconType, ShipInventory, ShipInventoryStock, ShipRoleType,
    StationVisits,
};
use nova_scenario::prelude::{
    spaceship_scenario_object, CurrentScenario, GameShipDesigns, GameStartRoles, GeneratedMarks,
    InterfaceFeatureType, MusicDirector, MusicHits, NovaEventWorld, OpenWorldSession,
    OwnedHullIdAllocator, RoleGoal, RoleGoalStep, RoleGoalType, ScenarioConfig, ScenarioMusic,
    ScenarioWorldType, SpaceshipConfig, SpentHandlers, StartKit, StartRole,
    StartRoleDifficultyType,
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
    role_style_id, save, GameStyles, NovaLayeredWorld, StationArchetypeType,
    OPEN_WORLD_ACTIVE_RADIUS, OPEN_WORLD_SECTOR_EDGE,
};

/// The scenario id the fixture's save names.
pub const FIXTURE_SCENARIO_ID: &str = "session";

/// The start role id the fixture's saves name.
pub const FIXTURE_ROLE_ID: &str = "fixture_role";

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
        kit: StartKit {
            credits: 300,
            stock: ShipInventoryStock::default(),
        },
        jobs: JobMixType::Trade,
        goal: RoleGoal {
            title: "A goal".to_string(),
            steps: vec![
                RoleGoalStep {
                    kind: RoleGoalType::KillList { hulls: 6 },
                    reward_cr: 3_000,
                },
                RoleGoalStep {
                    kind: RoleGoalType::StationsOwned { stations: 1 },
                    reward_cr: 10_000,
                },
            ],
        },
        research_grants: Vec::new(),
        fitted_section_perks: Vec::new(),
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

/// The research tree over the fixture packs
/// ([`ship_layout::fixture::research_tree`](crate::ship_layout::fixture::research_tree)).
pub fn fixture_research() -> nova_gameplay::prelude::GameResearchTree {
    crate::ship_layout::fixture::research_tree(&crate::ship_layout::fixture::packs())
}

/// One style for each role's [`role_style_id`] and each station archetype's
/// [`StationArchetypeType::style_id`], and the fixture palettes a generated
/// hull names.
pub fn fixture_styles() -> GameStyles {
    let mut ids: Vec<&str> = ShipRoleType::ALL.into_iter().map(role_style_id).collect();
    ids.extend(
        StationArchetypeType::ALL
            .into_iter()
            .map(StationArchetypeType::style_id),
    );
    ids.sort_unstable();
    ids.dedup();
    GameStyles::new(
        ids.into_iter()
            .map(|id| ShipStyleConfig {
                id: id.to_string(),
                ..default()
            })
            .collect(),
        crate::ship_layout::fixture::palettes(),
    )
}

/// The production save systems and the transient restore before them, in
/// their production order, with no streaming before them, the end-of-frame
/// snapshot, and the chase sync that solves the player camera a save keeps.
pub struct WorldSaveTestPlugin;

impl Plugin for WorldSaveTestPlugin {
    fn build(&self, app: &mut App) {
        save::contacts_plugin(app);
        app.add_systems(
            Update,
            (
                save::restore_resumed_transients.run_if(resource_exists::<save::ResumedTransients>),
                save::save_systems(),
            )
                .chain(),
        );
        app.add_systems(
            Last,
            (
                save::snapshot_world.run_if(resource_exists::<save::WorldSaveSession>),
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

/// Arm `world` as an open world with one player ship and no live sector:
/// the fixture catalog and start roles, an armed config, the ledger, the
/// canister counter and the player camera. Returns the player ship, which has 300 credits.
///
/// Add [`WorldSaveTestPlugin`] first: the camera's chase state comes from an
/// observer that its chase plugin adds, and without it no save can complete.
pub fn arm_save_fixture(world: &mut World) -> Entity {
    bevy::tasks::IoTaskPool::get_or_init(bevy::tasks::TaskPool::default);
    let loaded = fixture_loaded();
    let items = nova_gameplay::test_support::test_items();
    let generator = NovaLayeredWorld::from_loaded(
        &loaded,
        &fixture_styles(),
        &items,
        &nova_gameplay::prelude::GameConsumables::default(),
        &nova_gameplay::prelude::GameRecipes::default(),
        &crate::test_support::fixture_research(),
        &GameTradeProfiles::default(),
        WorldExtentType::Unbounded,
    )
    .expect("the fixture packs build a snapshot and every role and station archetype has a style");
    // The session New Game would have inserted: the save snapshots its
    // starting station.
    world.insert_resource(OpenWorldSession {
        seed: 42,
        role: FIXTURE_ROLE_ID.into(),
        start: crate::start::starting_station(42, &generator)
            .expect("seed 42 has a living ally station near the origin"),
    });
    world.insert_resource(loaded);
    world.insert_resource(items);
    // The tree the generator was built from: a Load checks each saved
    // station's research against it.
    world.insert_resource(fixture_research());
    world.insert_resource(fixture_roles());
    world.insert_resource(WorldConfig {
        seed: 42,
        sector_edge: OPEN_WORLD_SECTOR_EDGE,
        active_radius: OPEN_WORLD_ACTIVE_RADIUS,
        generator,
    });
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
    world.init_resource::<GameTradeProfiles>();
    // A Load checks each saved craft job against the recipe catalog.
    world.init_resource::<nova_gameplay::prelude::GameRecipes>();
    world.init_resource::<nova_gameplay::prelude::GameConsumables>();
    world.init_resource::<nova_gameplay::prelude::GameEncounters>();
    world.init_resource::<nova_gameplay::prelude::Encounters>();
    world.init_resource::<CivilizationRelations>();
    world.init_resource::<GoalRecord>();
    // The catalog the save names a prototype hull by; the fixture ship is
    // inline, so the save names it by the ship.
    world.init_resource::<GameShipDesigns>();
    // The music a save keeps: the director and the deck the game adds.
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
