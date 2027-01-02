//! The saved-world folder: names, locks, refusals and the write order.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    time::Duration,
};

use avian3d::{
    collider_tree::ColliderTrees,
    dynamics::joints::joint_graph::JointGraph,
    prelude::{
        FixedJoint, JointAnchor, JointBasis, JointFrame, LinearVelocity, Position, RigidBody,
        Rotation,
    },
};
use bevy::prelude::*;
use bevy_rand::prelude::WyRand;
use nova_assets::prelude::{ContentCatalogDigest, LoadedSectionPack, LoadedSectionPacks};
use nova_events::prelude::{EntityId, GeneratedBodyId, Meters3};
use nova_gameplay::prelude::{
    nova_blast, resumed_lifetime, station_job_offers, AssetRef, CargoCanister,
    CargoCanisterIdAllocator, CargoCanisterRuntimeId, Chart, CivilizationId, CivilizationRelations,
    ClockFreeze, ClusterType, DamageLevel, DamageMarks, DamageType, Encounters, FreezeOwner,
    FrozenRoundFlight, GameEncounters, GameItems, GameRecipes, GameResearchTree, GoalLine,
    GoalPaidStep, GoalProgress, GoalRecord, GoalStep, GoalStepDesignId, HandlerDesignId, Health,
    ImpactSparkMarker, ImpactSparkPlugin, ImpactSparks, IntegrityDestroyMarker, ItemCategoryType,
    ItemDesign, ItemDesignId, ItemUseRules, Job, JobField, JobId, JobPostings, JobSpawns, JobType,
    Jobs, NeutralizedMarker, OwnedStationMarker, PlayerFleetMarker, PlayerResearch,
    PlayerSpaceshipMarker, PointRotationOutput, PresentationClock, ProjectileDamage,
    ProjectileOwner, RailgunSlugProjectileMarker, RelationType, RoundRake, RunCheats, SavedBodyRef,
    SavedLifetime, SavedOwner, SavedSectionRef, SavedTargetRef, SectionMarker, ShipCredits,
    ShipInventory, SpaceshipRootMarker, StationResearch, StationSummary, StationVisits, TempEntity,
    TorpedoProjectileMarker, TraderMarket, TurretBulletProjectileMarker, Waypoint,
    WaypointTargetType,
};
use nova_scenario::prelude::{
    freeze_asteroid, freeze_fleet, freeze_ore_drop, freeze_ship, freeze_station, restore_music,
    save_music, spaceship_scenario_object, AsteroidDesignId, AsteroidKind, AsteroidKindId,
    AsteroidMarker, AsteroidRadius, AsteroidSeed, AsteroidTexture, CurrentScenario, EventConfig,
    FlownTermsType, FrozenStation, GameMusicTracks, GameScenarios, GameShipDesigns, GameStartRoles,
    MinedCanisterQueue, MinedOre, MinedOreDrop, RoleGoalStep, SavedMusic, ScenarioConfig,
    ScenarioEventConfig, ScenarioWorldType, SpaceshipConfig, StartingStation, StationAdvancement,
    StationKeptPort, StationMarker, StationStorage,
};
use nova_ship::prelude::{
    cargo_canister, docking_section, freeze_canister, freeze_wreck_fragment,
    restore_docking_connection, thaw_round, thaw_torpedo, torpedo_drive, AIFollow, Autopilot,
    AutopilotAction, AutopilotPhase, BaseSectionConfig, BodyRadius, CameraView,
    CargoIntakeEjectionQueue, ChaseZoom, CombatLock, ComponentLock, ComponentLockMode,
    DamageSparkMarker, DamageSparks, DamageSparksPlugin, DestroySound, DockedHelmType, DockedPort,
    DockedShip, DockingConnection, DockingSectionConfig, FrozenRound, FrozenTorpedo,
    HullSectionConfig, LockFocus, LockSignature, NeutralizedBrakeType, OrbitPlan, RcsBudget,
    RoundSourceType, SavedJointFrame, SavedTorpedoTarget, SectionAnimations, SectionBuildConfig,
    SectionConfig, SectionKind, SectionReload, SectionReloadConfig, SensorContacts,
    ShipWreckFragmentMarker, SpaceshipCameraController, SpaceshipCameraFreeLookInputMarker,
    SpaceshipCameraInputMarker, SpaceshipCameraNormalInputMarker, SpaceshipCameraTurretInputMarker,
    SpaceshipTargetingPlugin, SpaceshipTargetingSystems, StationPdcReserve, StationPost,
    SuspendedSectionAmmo, TorpedoArming, TorpedoControllerMarker, TorpedoSectionConfig,
    TorpedoTargetChosen, TorpedoTargetEntity, TorpedoTargetPosition, TorpedoWeave, TravelLock,
};
use nova_world::{
    prelude::{CurrentSector, FrozenBodyType, FrozenSectors, SectorCoord, WorldClock, WorldConfig},
    SectorClusterTypes, SectorPlanetoids, SectorRoot,
};

use super::{
    check_world, create_world, delete_world, list_worlds, open_world, restore_resumed_world,
    resume_world, write_world, FrozenTransient, FrozenTransientType, InterfaceRecord, ReadFault,
    RegisteredScenarios, ResumedInterface, ResumedTransients, SaveContent, SavedAutopilot,
    SavedAutopilotAction, SavedBodyPickType, SavedChart, SavedChartCell, SavedChartMark,
    SavedChartMarkType, SavedComponentLock, SavedControlledShip, SavedControlledType,
    SavedControls, SavedCraftPane, SavedDock, SavedDockHelm, SavedFactionsPane, SavedFleet,
    SavedHullPane, SavedInterface, SavedInterfaceState, SavedInventoryActionType,
    SavedInventoryDraft, SavedInventoryPane, SavedInventoryPickType, SavedInventorySideType,
    SavedInventoryStoreType, SavedJobsPane, SavedJobsPickType, SavedLock, SavedObjective,
    SavedObjectiveLine, SavedObjectiveType, SavedPaneType, SavedPlayer, SavedProductionPane,
    SavedReferenceType, SavedResearchPane, SavedScenario, SavedShipJobFilterType, SavedShipKeyType,
    SavedShipsPane, SavedSlotKey, SavedSlotStateType, SavedStationPickType, SavedStationsPane,
    SavedTableSort, SavedWaypoint, UnresolvedReference, WorldRefusal, WorldResumeProgress,
    WorldResumeRefused, WorldSaveHeader, WorldSaveSession, WorldSaveState, WorldSaveStatus,
    WORLD_SAVE_VERSION,
};
use crate::{
    test_support::{
        fixture_asteroids, fixture_job_designs, fixture_research, fixture_roles, fixture_styles,
        FIXTURE_ROLE_ID, FIXTURE_SCENARIO_ID,
    },
    NovaLayeredWorld,
};

/// The controls of a ship flown by hand: no order, no lock, a full RCS
/// magazine, no dock, no strip.
fn free_flight() -> SavedControls {
    SavedControls {
        refurbishment: None,
        autopilot: None,
        waypoint: None,
        travel_lock: None,
        combat_lock: None,
        focus_seconds: 0.0,
        component_lock: SavedComponentLock {
            section: None,
            pinned_seconds: None,
        },
        radar: None,
        dock: None,
        strip: None,
        berth: None,
        prediction: None,
        presentation: PresentationClock::default(),
        shown: super::shown::SavedShown::default(),
        telemetry: None,
        sound_repeat: Vec::new(),
    }
}

/// A loaded catalog of digest `digest` from the base game and one mod.
fn catalog(digest: u64) -> LoadedSectionPacks {
    // `base` holds the hull a held body's descriptor names.
    let pack = |id: &str| LoadedSectionPack {
        id: id.to_string(),
        dependencies: Vec::new(),
        sections: if id == "base" {
            vec![crate::ship_layout::fixture::cube(
                crate::test_support::HELD_HULL_SECTION,
                100.0,
                0.0,
            )]
        } else {
            Vec::new()
        },
    };
    LoadedSectionPacks {
        packs: vec![pack("base"), pack("extra_hulls")],
        digest: ContentCatalogDigest(digest),
    }
}

/// The content every opened world is read against, with the catalog of
/// digest `digest`.
fn content(digest: u64) -> SaveContent {
    SaveContent {
        packs: catalog(digest),
        roles: roles(),
        items: items(),
        scenarios: scenarios(),
        designs: designs(),
        recipes: recipes(),
        consumables: BTreeMap::new(),
        encounters: GameEncounters::default(),
        research: fixture_research(),
        styles: fixture_styles(),
        asteroids: fixture_asteroids(),
        jobs: fixture_job_designs(),
        music: fixture_music(),
        assets: fixture_assets(),
    }
}

/// The downloaded mod whose song the fixture `mods://` source holds.
const FIXTURE_MOD_SONG: &str = "mods://fixture_mod/music/song.ogg";

/// The asset sources the fixture saves load from, as the game registers
/// them: an asset folder with every file a fixture save names, and a
/// `mods://` source with one downloaded mod's song. Both are memory sources
/// behind a real [`AssetServer`], so a read takes the reader a load takes.
fn fixture_assets() -> super::SaveAssetSources {
    use bevy::asset::io::{
        memory::{Dir, MemoryAssetReader},
        AssetSourceBuilder, AssetSourceId,
    };
    static SERVER: std::sync::OnceLock<AssetServer> = std::sync::OnceLock::new();
    let server = SERVER.get_or_init(|| {
        let folder = Dir::default();
        for file in [
            "asteroid.png",
            "beam.glb",
            "canister.glb",
            "intake.glb",
            "sky.png",
            "close.wav",
            "deny.wav",
            "door.wav",
            "eject.wav",
            "open.wav",
            "pulse.wav",
            "take.wav",
            "music/beat.ogg",
            "music/cruise_a.ogg",
            "music/garbage.wav",
            "music/good.wav",
            "music/theme.ogg",
        ] {
            folder.insert_asset(Path::new(file), Vec::new());
        }
        let mods = Dir::default();
        mods.insert_asset(Path::new("fixture_mod/music/song.ogg"), Vec::new());
        let source = |root: Dir| {
            AssetSourceBuilder::new(move || Box::new(MemoryAssetReader { root: root.clone() }))
        };
        let mut app = App::new();
        app.register_asset_source(AssetSourceId::Default, source(folder))
            .register_asset_source(nova_assets::mod_cache::prelude::MODS_SOURCE, source(mods))
            .add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()));
        app.world().resource::<AssetServer>().clone()
    });
    super::SaveAssetSources::new(server)
}

/// The fixture's one music track, `cruise_a`, which the crossfade save
/// names.
fn fixture_music() -> GameMusicTracks {
    use nova_scenario::prelude::{
        MusicContextType, MusicLicenceType, MusicTrackDesign, MusicTrackDesignId,
    };
    GameMusicTracks::new([MusicTrackDesign {
        id: MusicTrackDesignId::from("cruise_a"),
        sound: AssetRef::from("music/cruise_a.ogg".to_string()),
        contexts: vec![MusicContextType::Cruise],
        title: "Cruise A".to_string(),
        artist: "Artist".to_string(),
        licence: MusicLicenceType::Cc0,
        credit: "Cruise A by Artist, CC0 1.0".to_string(),
    }])
}

/// The item catalog every opened world is checked against.
fn items() -> GameItems {
    nova_gameplay::test_support::test_items()
}

/// The hold of a recovery's own wreck in these tests: two hull plates.
fn own_wreck_hold(_: &JobId) -> Vec<(ItemDesignId, u32)> {
    vec![("base/HullPlate".into(), 2)]
}

/// What a poster of these tests spawns for a job with no field target.
fn job_spawns() -> JobSpawns<'static> {
    JobSpawns {
        raider_sections: &|_| 4,
        item_ask_cr: &|item| item.reference_price().ask_cr,
        wreck_name: "Vell derelict".to_string(),
        wreck_hold: &own_wreck_hold,
        raider_name: "Vell raider".to_string(),
        leg_fits: &any_leg,
    }
}

/// The leg answer of the unbounded world: every leg can be laid.
fn any_leg(_: &Job) -> bool {
    true
}

/// The scenario registry every opened world is checked against: the
/// fixture's session scenario alone.
fn scenarios() -> RegisteredScenarios {
    RegisteredScenarios {
        scenarios: BTreeMap::from([(FIXTURE_SCENARIO_ID.to_string(), BTreeSet::new())]),
        global_once: BTreeSet::new(),
        session_scenarios: BTreeSet::from([FIXTURE_SCENARIO_ID.to_string()]),
    }
}

/// The design catalog every opened world's RCS check resolves a `Prototype`
/// ship design against. Empty: every fixture ship freezes with an `Inline`
/// design, which never looks the catalog up.
fn designs() -> GameShipDesigns {
    GameShipDesigns::default()
}

/// The recipe catalog every opened world is checked against:
/// [`FIXTURE_RECIPE`], a T1 recipe of 8 s a batch, and
/// [`FIXTURE_STATION_RECIPE`], a T2 recipe of 10 s a batch with no fee at a
/// station of advancement 0.25 or more. Both make a hull plate from an iron
/// ore.
fn recipes() -> GameRecipes {
    let recipe = |id: &str, duration_secs| nova_gameplay::prelude::RecipeDesign {
        id: id.into(),
        inputs: vec![("base/IronOre".into(), 1)],
        output: nova_gameplay::prelude::RecipeOutput::Item("base/HullPlate".into(), 1),
        duration_secs: Some(duration_secs),
    };
    GameRecipes::new([
        recipe(FIXTURE_RECIPE, 8.0),
        recipe(FIXTURE_STATION_RECIPE, 10.0),
    ])
}

/// The T1 recipe [`recipes`] holds, which the tests queue on board.
const FIXTURE_RECIPE: &str = "fixture_recipe";

/// The T2 recipe [`recipes`] holds, which the tests queue at a station.
const FIXTURE_STATION_RECIPE: &str = "fixture_station_recipe";

/// A craft queue of one top step of `queued` batches of `recipe`, holding
/// the iron ore every [`recipes`] batch takes: on board for the ship
/// recipe, at the station for the station recipe.
/// The controlled ship of a saved player that flies one.
fn flown(player: &SavedPlayer) -> &SavedControlledShip {
    match &player.controlled {
        SavedControlledType::Ship(ship) => ship,
        SavedControlledType::Station(id) => panic!("the player controls the station {id}"),
    }
}

/// `player` with its controlled ship's record swapped for `ship`.
fn with_ship(mut player: SavedPlayer, ship: nova_scenario::prelude::FrozenShip) -> SavedPlayer {
    match &mut player.controlled {
        SavedControlledType::Ship(flown) => flown.ship = ship,
        SavedControlledType::Station(id) => panic!("the player controls the station {id}"),
    }
    player
}

/// [`flown`], by value.
fn into_flown(player: SavedPlayer) -> SavedControlledShip {
    match player.controlled {
        SavedControlledType::Ship(ship) => *ship,
        SavedControlledType::Station(id) => panic!("the player controls the station {id}"),
    }
}

fn fixture_queue(recipe: &str, queued: u32) -> nova_ship::prelude::ShipCraftQueue {
    nova_ship::prelude::ShipCraftQueue {
        steps: vec![nova_ship::prelude::CraftQueueStep {
            id: 0,
            recipe: recipe.into(),
            mode: if recipe == FIXTURE_STATION_RECIPE {
                nova_gameplay::prelude::CraftModeType::Station
            } else {
                nova_gameplay::prelude::CraftModeType::Ship
            },
            terms: nova_gameplay::prelude::CraftBatchTerms::of(recipes().design(&recipe.into())),
            queued,
            done: 0,
            elapsed_secs: 0.0,
            feeds: Default::default(),
            held: [("base/IronOre".into(), queued.max(1))].into(),
            job: None,
        }],
        next_id: 1,
    }
}

/// The start roles every header is checked against: the fixture's one.
fn roles() -> GameStartRoles {
    fixture_roles()
}

/// The saved scenario state of a world with nothing done in it.
fn saved_scenario() -> SavedScenario {
    SavedScenario {
        scenario_id: FIXTURE_SCENARIO_ID.to_string(),
        ..default()
    }
}

/// The header of generation `generation` of the world `name`.
fn header(name: &str, generation: u64) -> WorldSaveHeader {
    WorldSaveHeader {
        format: WORLD_SAVE_VERSION.to_string(),
        name: name.to_string(),
        seed: 42,
        role: FIXTURE_ROLE_ID.into(),
        game_version: "0.0.0-test".to_string(),
        saved_at_unix: 1_700_000_000,
        generation,
        player_sector: SectorCoord::new(1, 0, -2),
        credits: 750,
        play_seconds: 0.0,
        hull: "Fixture hull".to_string(),
        fleet: SavedFleet::default(),
        objectives: Vec::new(),
        chart: SavedChart::default(),
    }
}

/// The state of generation `generation`: a real frozen ship with `credits`
/// and an empty ledger.
fn state(generation: u64, credits: u32) -> WorldSaveState {
    let mut world = World::new();
    let ship = world
        .spawn((
            spaceship_scenario_object(SpaceshipConfig {
                credits,
                ..default()
            }),
            ShipInventory::default(),
            DamageMarks::default(),
            RcsBudget::default(),
        ))
        .id();
    WorldSaveState {
        format: WORLD_SAVE_VERSION.to_string(),
        generation,
        player: SavedPlayer {
            controlled: SavedControlledType::Ship(Box::new(SavedControlledShip {
                id: EntityId("player".to_string()),
                name: "Player".to_string(),
                transform: Transform::from_xyz(1.5, -2.25, 3.0)
                    .with_rotation(Quat::from_rotation_y(0.3)),
                motion: (Vec3::new(0.1, 0.0, -4.0), Vec3::new(0.0, 0.02, 0.0)),
                ship: freeze_ship(&world, ship).expect("a bare ship is settled"),
                terms: FlownTermsType::Own,
            })),
            view: CameraView {
                anchor: Vec3::new(1.5, 1.75, 15.0),
                steer: Quat::from_rotation_y(0.4),
                free_look: Quat::from_rotation_y(-0.2),
                turret: Quat::from_rotation_x(0.1),
                zoom: 2.0,
                speed_fov: 0.05,
                handback: nova_ship::prelude::SavedCameraHandbackType::Inactive,
            },
            fleet: Vec::new(),
            controls: free_flight(),
            fleet_orders: Vec::new(),
        },
        sectors: FrozenSectors::default(),
        canister_ids_next: 12,
        owned_hull_ids_next: 0,
        transients: Vec::new(),
        combat: Vec::new(),
        ship_orders: Vec::new(),
        ship_legs: Vec::new(),
        dock_forecasts: Vec::new(),
        contacts: super::SavedContacts::default(),
        collider_queries: Default::default(),
        rng: <WyRand as rand::SeedableRng>::from_seed(7u64.to_ne_bytes()),
        scenario: saved_scenario(),
        chart: Chart::default(),
        jobs: Jobs::default(),
        postings: JobPostings::default(),
        station_visits: StationVisits::default(),
        ledgers: crate::StationLedgers::default(),
        research: PlayerResearch::new(&fixture_research(), &[]),
        clock: WorldClock::default(),
        relations: CivilizationRelations::default(),
        goal: GoalRecord::default(),
        start: StartingStation {
            id: GeneratedBodyId::new(SectorCoord::new(1, 0, 0), "cluster_1_0_0_station", 0),
            position: Meters3::new(40_000.0, 0.0, 0.0),
            spawn: Meters3::new(41_000.0, 0.0, 0.0),
        },
        encounters: Encounters::default(),
        cheats: RunCheats::default(),
        music: SavedMusic::default(),
        interface: SavedInterface::default(),
        hull_section_codes: Vec::new(),
    }
}

#[test]
fn a_world_requires_exact_section_code_rows_and_refuses_bad_checkpoints_without_rewrite() {
    use nova_scenario::prelude::{
        SectionSource, ShipDesign, ShipDesignSource, SpaceshipSectionConfig,
    };
    use nova_ship::prelude::{HullSectionConfig, SectionConfig, SectionKind};

    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Codes").unwrap();
    drop(lock);
    let open = || open_world(root.path(), "codes", &content(7)).map(|_| ());
    let check = || super::check_world(root.path(), "codes", &content(7));
    let row = |id: &str, codes: &[(&str, u32)]| super::SavedHullSectionCodes {
        hull: SavedBodyRef(EntityId(id.to_string())),
        sections: codes
            .iter()
            .map(|(section, index)| (section.to_string(), *index))
            .collect(),
    };
    let mut snapshot = state(1, 0);
    let design = ShipDesign {
        sections: ["bow", "stern"]
            .map(|id| SpaceshipSectionConfig {
                id: id.to_string(),
                position: Vec3::ZERO,
                rotation: Quat::IDENTITY,
                source: SectionSource::Inline(SectionConfig {
                    base: default(),
                    kind: SectionKind::Hull(HullSectionConfig::default()),
                }),
            })
            .into(),
        ..default()
    };
    let mut world = World::new();
    let hull = world
        .spawn((
            spaceship_scenario_object(SpaceshipConfig {
                design: ShipDesignSource::Inline(design),
                ..default()
            }),
            ShipInventory::default(),
            DamageMarks::default(),
            RcsBudget::default(),
        ))
        .id();
    snapshot.player = with_ship(snapshot.player, freeze_ship(&world, hull).unwrap());
    let state_path = folder.path.join("state.1.ron");
    let header_path = folder.path.join(super::HEADER_FILE);
    let head = header("Codes", 1);
    let good = || row("player", &[("bow", 2), ("stern", 4)]);
    snapshot.hull_section_codes = vec![good()];
    write_world(&folder, &head, &snapshot).unwrap();
    assert_eq!((open(), check()), (Ok(()), Ok(())));

    let refused = |why: &str| {
        let before = std::fs::read(&state_path).unwrap();
        let header_before = std::fs::read(&header_path).unwrap();
        let results = [check(), open()];
        for result in results {
            assert!(
                matches!(result, Err(WorldRefusal::Unreadable(ref reason)) if reason.contains(why)),
                "{why}: {result:?}"
            );
        }
        assert_eq!(std::fs::read(&state_path).unwrap(), before);
        assert_eq!(std::fs::read(&header_path).unwrap(), header_before);
    };
    for (rows, why) in [
        (vec![good(), good()], "repeated hull row"),
        (vec![row("ghost", &[])], "not a saved ship or station"),
        (
            vec![row("player", &[("bow", 2), ("bow", 4)])],
            "unknown or repeated section 'bow'",
        ),
        (
            vec![row("player", &[("bow", 2), ("removed", 4)])],
            "unknown or repeated section 'removed'",
        ),
        (
            vec![row("player", &[("bow", 2)])],
            "section 'stern' has no held code",
        ),
        (
            vec![row("player", &[("bow", 0), ("stern", 4)])],
            "code 'HULL-0'",
        ),
        (
            vec![row("player", &[("bow", 2), ("stern", 2)])],
            "code 'HULL-2'",
        ),
    ] {
        snapshot.hull_section_codes = rows;
        write_world(&folder, &head, &snapshot).unwrap();
        refused(why);
    }
    snapshot.hull_section_codes.clear();
    write_world(&folder, &head, &snapshot).unwrap();
    let text = std::fs::read_to_string(&state_path).unwrap();
    assert_eq!(text.matches(",hull_section_codes:[]").count(), 1);
    std::fs::write(&state_path, text.replace(",hull_section_codes:[]", "")).unwrap();
    refused(&format!(
        "does not match the {WORLD_SAVE_VERSION} layout of this build"
    ));
}

#[test]
fn a_world_requires_well_formed_prior_collider_queries_without_rewrite() {
    use nova_gameplay::prelude::{
        PriorColliderQuery, PriorColliderScale, SavedPathStep, SavedTargetRef,
    };

    use super::{
        collider_queries::{ColliderKey, SavedColliderQuery},
        contacts::SavedContactSiteType,
    };

    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Queries").unwrap();
    drop(lock);
    macro_rules! inspect_save {
        ($method:path) => {
            $method(root.path(), "queries", &content(7))
        };
    }
    let inspect = |open| {
        if open {
            inspect_save!(open_world).map(|_| ())
        } else {
            inspect_save!(super::check_world)
        }
    };
    let head = header("Queries", 1);
    let path = folder.path.join("state.1.ron");
    let main = folder.path.join(super::HEADER_FILE);
    let refused = |why: &str| {
        let before = (std::fs::read(&path).unwrap(), std::fs::read(&main).unwrap());
        for open in [false, true] {
            let result = inspect(open);
            assert!(
                matches!(result, Err(WorldRefusal::Unreadable(ref problem)) if problem.contains(why)),
                "{why}: {result:?}"
            );
        }
        assert_eq!(
            (std::fs::read(&path).unwrap(), std::fs::read(&main).unwrap()),
            before
        );
    };
    let mut snapshot = state(1, 0);
    let good = SavedColliderQuery {
        key: ColliderKey {
            body: SavedTargetRef::Body(SavedBodyRef(EntityId("player".into()))),
            path: vec![SavedPathStep::Id(EntityId("bow".into()))],
            site: SavedContactSiteType::Collider,
        },
        state: PriorColliderQuery {
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            scale: PriorColliderScale::Placed,
            proxy_min: -Vec3::ONE,
            proxy_max: Vec3::ONE,
        },
    };
    snapshot.collider_queries.rows = vec![good.clone()];
    write_world(&folder, &head, &snapshot).unwrap();
    assert_eq!(inspect(false), Ok(()));
    assert_eq!(inspect(true), Ok(()));
    for (break_row, why) in [
        (
            (|row: &mut SavedColliderQuery| row.key.body = SavedTargetRef::Transient(999))
                as fn(&mut SavedColliderQuery),
            "is not saved",
        ),
        (|row| row.key.path.clear(), "invalid child path"),
        (
            |row| row.state.rotation = Quat::from_xyzw(0., 0., 0., 0.),
            "invalid pose",
        ),
        (|row| row.state.position.x = f32::NAN, "invalid pose"),
        (
            |row| row.state.proxy_max = -Vec3::splat(2.0),
            "invalid proxy bounds",
        ),
        (
            |row| row.state.scale = PriorColliderScale::Exact(Vec3::ZERO),
            "invalid exact scale",
        ),
    ] {
        let mut row = good.clone();
        break_row(&mut row);
        snapshot.collider_queries.rows = vec![row];
        write_world(&folder, &head, &snapshot).unwrap();
        refused(why);
    }
    snapshot.collider_queries.rows = vec![good.clone(), good];
    write_world(&folder, &head, &snapshot).unwrap();
    refused("duplicate key");
    snapshot.collider_queries.rows.clear();
    snapshot.collider_queries.live_sectors = vec![SectorCoord::new(1, 0, 0)];
    write_world(&folder, &head, &snapshot).unwrap();
    refused("duplicate or unsaved live sector");
    snapshot.collider_queries.live_sectors.clear();
    write_world(&folder, &head, &snapshot).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let field = ",collider_queries:(live_sectors:[],rows:[])";
    assert_eq!(text.matches(field).count(), 1);
    std::fs::write(&path, text.replace(field, "")).unwrap();
    refused(&format!(
        "does not match the {WORLD_SAVE_VERSION} layout of this build"
    ));
}

/// The names of the files in `dir`, sorted.
fn files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// A name outside the rule is refused before anything is made on disk.
#[test]
fn create_refuses_an_empty_long_or_unsafe_name_and_makes_nothing() {
    let root = tempfile::tempdir().unwrap();
    for name in ["   ", &"a".repeat(33), "a/b", "..", "dot.name"] {
        assert!(
            matches!(
                create_world(root.path(), name),
                Err(WorldRefusal::InvalidName(_))
            ),
            "{name:?} must be refused"
        );
    }
    assert!(
        files(root.path()).is_empty(),
        "a refused name makes nothing"
    );
}

/// Two names with the same folder name are one world: the second is refused
/// and the first world is untouched.
#[test]
fn create_refuses_a_name_whose_folder_exists() {
    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "  Deep Field ").unwrap();
    assert_eq!(folder.slug, "deep-field");
    write_world(&folder, &header("Deep Field", 1), &state(1, 750)).unwrap();
    drop(lock);

    assert_eq!(
        create_world(root.path(), "deep field").unwrap_err(),
        WorldRefusal::NameTaken
    );
    assert_eq!(
        files(&folder.path),
        ["state.1.ron", "world.lock", "world.ron"]
    );
}

/// While one game holds a world, a second open of it is refused; once the
/// lock drops, the world opens.
#[test]
fn a_world_another_game_holds_open_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Held").unwrap();
    write_world(&folder, &header("Held", 1), &state(1, 750)).unwrap();

    assert_eq!(
        open_world(root.path(), "held", &content(7)).unwrap_err(),
        WorldRefusal::Locked
    );
    drop(lock);
    assert!(open_world(root.path(), "held", &content(7)).is_ok());
}

/// The Load list shows why each world cannot load: a header with a schema
/// tag other than the current one refuses as another format by its tag, before its
/// layout is read, whether an older schema tag such as `v1` or a development
/// tag such as `v0.19.0`. A header whose tag is no string, or that has no
/// tag, is bad data. Changed content is no refusal: a world opens under a
/// catalog of another digest. Open refuses the same headers and leaves their
/// files as they were.
#[test]
fn the_list_shows_why_each_refused_world_cannot_load() {
    let root = tempfile::tempdir().unwrap();
    for name in ["Good", "Numbered", "Released", "Development"] {
        let (folder, _lock) = create_world(root.path(), name).unwrap();
        write_world(&folder, &header(name, 1), &state(1, 750)).unwrap();
    }
    let retag = |slug: &str, tag: &str| {
        let path = root.path().join(slug).join("world.ron");
        let text = std::fs::read_to_string(&path).unwrap().replacen(
            &format!("format: \"{WORLD_SAVE_VERSION}\","),
            tag,
            1,
        );
        std::fs::write(&path, text).unwrap();
    };
    // A numbered tag, with a field this build does not know.
    retag("numbered", "format: 30, weather: \"rain\",");
    retag("released", "format: \"v1\",");
    retag("development", "format: \"v0.19.0\",");
    let refused_bytes = |slug: &str| -> Vec<(String, Vec<u8>)> {
        let folder = root.path().join(slug);
        files(&folder)
            .into_iter()
            .map(|name| {
                let bytes = std::fs::read(folder.join(&name)).unwrap();
                (name, bytes)
            })
            .collect()
    };
    let refused = ["development", "numbered", "released"];
    let before = refused.map(refused_bytes);
    drop(create_world(root.path(), "Empty").unwrap());
    std::fs::create_dir(root.path().join("Hand Made")).unwrap();

    let listed = list_worlds(root.path(), &roles()).unwrap();
    let shown: Vec<(&str, Result<&str, &WorldRefusal>)> = listed
        .iter()
        .map(|listing| {
            (
                listing.folder.slug.as_str(),
                listing.header.as_ref().map(|header| header.name.as_str()),
            )
        })
        .collect();
    assert_eq!(shown.len(), 6);
    assert_eq!(shown[0].0, "Hand Made");
    assert!(matches!(shown[0].1, Err(WorldRefusal::InvalidName(_))));
    assert_eq!(
        shown[1],
        (
            "development",
            Err(&WorldRefusal::Format {
                found: "v0.19.0".to_string()
            })
        )
    );
    assert_eq!(shown[2].0, "empty");
    assert!(matches!(shown[2].1, Err(WorldRefusal::Unreadable(_))));
    assert_eq!(shown[3], ("good", Ok("Good")));
    assert_eq!(shown[4].0, "numbered");
    assert!(
        matches!(shown[4].1, Err(WorldRefusal::Unreadable(reason)) if reason.starts_with("world.ron: ")),
        "{:?}",
        shown[4].1
    );
    assert_eq!(
        shown[5],
        (
            "released",
            Err(&WorldRefusal::Format {
                found: "v1".to_string()
            })
        )
    );
    assert_eq!(
        shown[5].1.unwrap_err().to_string(),
        format!("save format v1; this build reads {WORLD_SAVE_VERSION}")
    );

    for digest in [7, 8] {
        let (_, _lock, opened, _) = open_world(root.path(), "good", &content(digest))
            .unwrap_or_else(|refusal| panic!("the world opens under digest {digest}: {refusal}"));
        assert_eq!(opened, header("Good", 1));
    }
    for (slug, found) in [("development", "v0.19.0"), ("released", "v1")] {
        assert!(matches!(
            open_world(root.path(), slug, &content(7)),
            Err(WorldRefusal::Format { found: refused }) if refused == found
        ));
    }
    assert!(matches!(
        open_world(root.path(), "numbered", &content(7)),
        Err(WorldRefusal::Unreadable(_))
    ));
    assert_eq!(refused.map(refused_bytes), before);
    assert!(matches!(
        open_world(root.path(), "../good", &content(7)),
        Err(WorldRefusal::InvalidName(_))
    ));
    // The same header under content with no such start role.
    let roleless = list_worlds(root.path(), &GameStartRoles::default()).unwrap();
    assert_eq!(
        roleless[3].header,
        Err(WorldRefusal::Role {
            saved: FIXTURE_ROLE_ID.into()
        })
    );
}

/// No root yet is no worlds; a root that cannot be read is an error, not an
/// empty list.
#[test]
fn a_missing_root_lists_nothing_and_an_unreadable_root_is_an_error() {
    let root = tempfile::tempdir().unwrap();
    assert!(list_worlds(&root.path().join("worlds"), &roles())
        .unwrap()
        .is_empty());
    let file = root.path().join("not-a-folder");
    std::fs::write(&file, "").unwrap();
    assert!(matches!(
        list_worlds(&file, &roles()),
        Err(WorldRefusal::Io(_))
    ));
}

/// A later save replaces the earlier one, both files name the release it
/// was saved by, and the state opens exactly as it was written: the same
/// file encodes again byte for byte.
#[test]
fn a_written_world_opens_as_it_was_saved() {
    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Round Trip").unwrap();
    write_world(&folder, &header("Round Trip", 1), &state(1, 750)).unwrap();
    write_world(&folder, &header("Round Trip", 2), &state(2, 990)).unwrap();
    assert_eq!(
        files(&folder.path),
        ["state.2.ron", "world.lock", "world.ron"]
    );
    let on_disk = |file: &str| std::fs::read_to_string(folder.path.join(file)).unwrap();
    assert!(
        on_disk("world.ron").starts_with(&format!("(\n    format: \"{WORLD_SAVE_VERSION}\",\n"))
    );
    assert!(on_disk("state.2.ron").starts_with(&format!("(format:\"{WORLD_SAVE_VERSION}\",")));
    drop(lock);

    let (opened, _lock, read, saved) = open_world(root.path(), "round-trip", &content(7)).unwrap();
    assert_eq!(opened, folder);
    assert_eq!(read, header("Round Trip", 2));
    assert_eq!(saved.generation, 2);
    assert_eq!(saved.canister_ids_next, 12);
    assert_eq!(
        flown(&saved.player).transform,
        flown(&state(2, 990).player).transform
    );
    assert_eq!(
        ron::to_string(&saved).unwrap(),
        std::fs::read_to_string(folder.path.join("state.2.ron")).unwrap()
    );
    assert_eq!(
        ron::to_string(&saved).unwrap(),
        ron::to_string(&state(2, 990)).unwrap()
    );
}

/// A state file of another release than its header is refused as
/// unreadable, naming both, and is left on disk.
#[test]
fn a_state_of_another_release_than_its_header_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Mixed").unwrap();
    write_world(&folder, &header("Mixed", 1), &state(1, 750)).unwrap();
    drop(lock);
    let path = folder.path.join("state.1.ron");
    let text = std::fs::read_to_string(&path).unwrap().replacen(
        &format!("format:\"{WORLD_SAVE_VERSION}\""),
        "format:\"v1\"",
        1,
    );
    std::fs::write(&path, &text).unwrap();

    let Err(WorldRefusal::Unreadable(reason)) = open_world(root.path(), "mixed", &content(7))
    else {
        panic!("a mixed-release world opened");
    };
    assert_eq!(
        reason,
        format!("state.1.ron is schema v1 generation 1; world.ron names schema {WORLD_SAVE_VERSION} generation 1")
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
}

/// A saved run lists a spent handler by its authored `once` id: a scenario
/// handler by a spendable `once` id of the saved scenario (not `OnResume`'s),
/// a global handler by a `once` id of the loaded `.nova` global handlers.
/// An id the loaded content lacks, or a state written before the run kept the
/// list, is refused as unreadable and left on disk; listed ids open, the same
/// after the handlers are reordered and a new one is inserted.
#[test]
fn a_saved_spent_handler_id_must_name_a_loaded_once_handler() {
    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Spent").unwrap();
    let mut written = state(1, 750);
    written.scenario.spent_handlers = vec!["first_trade".into()];
    written.scenario.spent_global_handlers = vec!["demo/collapse".into()];
    write_world(&folder, &header("Spent", 1), &written).unwrap();
    drop(lock);
    let open = |scenarios: &RegisteredScenarios| {
        open_world(
            root.path(),
            "spent",
            &SaveContent {
                scenarios: scenarios.clone(),
                ..content(7)
            },
        )
    };
    let path = folder.path.join("state.1.ron");
    let text = std::fs::read_to_string(&path).unwrap();
    let header_text = std::fs::read_to_string(folder.path.join("world.ron")).unwrap();

    // The loaded content: `order` lists the scenario's handlers and the
    // global handlers, each a repeating one or `once` with its id.
    let registered = |scenario: &[(EventConfig, Option<&str>)], globals: &[Option<&str>]| {
        let handler = |(name, once): &(EventConfig, Option<&str>)| ScenarioEventConfig {
            label: None,
            position: None,
            name: *name,
            once: once.map(HandlerDesignId::from),
            filters: vec![],
            actions: vec![],
        };
        let scenarios = GameScenarios(
            [(
                FIXTURE_SCENARIO_ID.to_string(),
                ScenarioConfig {
                    events: scenario.iter().map(handler).collect(),
                    ..ScenarioConfig::new(
                        FIXTURE_SCENARIO_ID,
                        "Session",
                        default(),
                        ScenarioWorldType::Generated(
                            nova_scenario::prelude::GeneratedWorldConfig {
                                loot_table: None,
                                seed: None,
                                bounds: None,
                                extent: nova_events::prelude::WorldExtentType::Unbounded,
                                interface: nova_gameplay::prelude::InterfaceFeatureType::ALL
                                    .to_vec(),
                            },
                        ),
                    )
                },
            )]
            .into_iter()
            .collect(),
        );
        let source = globals
            .iter()
            .map(|once| {
                let once = once.map_or_else(String::new, |id| format!("once {id} "));
                format!(
                    "on OnDamage {once}{{\n  filter entity(type = ship, id = \"raider\"), \
                     expr(hp_fraction < 0.5)\n  destroy_ship(id = \"raider\")\n}}\n"
                )
            })
            .collect::<String>();
        let nova = nova_gameplay::prelude::GameNovaWorld(
            nova_lang::compile::compile_world(&[nova_lang::compile::ModPackage {
                id: "demo".into(),
                namespace: "demo".into(),
                dependencies: vec![],
                external: Vec::new(),
                files: vec![
                    nova_lang::parser::parse_nova(&format!("world {{\n{source}}}")).unwrap(),
                ],
            }])
            .unwrap(),
        );
        RegisteredScenarios::new(&scenarios, Some(&nova))
    };
    let refused = |scenarios: &RegisteredScenarios, expected: UnresolvedReference| {
        assert_eq!(
            open(scenarios).map(drop),
            Err(WorldRefusal::Reference(expected)),
            "a save spending a handler the content lacks is refused"
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        assert_eq!(
            std::fs::read_to_string(folder.path.join("world.ron")).unwrap(),
            header_text
        );
    };

    let shipped = registered(
        &[
            (EventConfig::OnStart, Some("start")),
            (EventConfig::OnResume, Some("resume")),
            (EventConfig::OnJobDone, Some("first_trade")),
            (EventConfig::OnJobDone, None),
        ],
        &[None, Some("demo/collapse")],
    );
    assert_eq!(
        shipped.scenarios[FIXTURE_SCENARIO_ID],
        BTreeSet::from(["start".into(), "first_trade".into()]),
        "an `OnResume` handler is never spent"
    );
    assert_eq!(
        shipped.global_once,
        BTreeSet::from(["demo/collapse".into()])
    );
    let (_, lock, _, saved) = open(&shipped).expect("listed once ids open");
    drop(lock);
    assert_eq!(saved.scenario.spent_handlers, vec!["first_trade".into()]);
    assert_eq!(
        saved.scenario.spent_global_handlers,
        vec!["demo/collapse".into()]
    );

    let mut fixed_seed = shipped.clone();
    fixed_seed.session_scenarios.clear();
    refused(
        &fixed_seed,
        UnresolvedReference {
            family: SavedReferenceType::GlobalHandler,
            id: "demo/collapse".to_string(),
            holder: "the spent global handlers".to_string(),
        },
    );

    // A new handler ahead of the others, and the rest reordered: the saved
    // ids still name their handlers.
    let edited = registered(
        &[
            (EventConfig::OnJobDone, Some("bonus")),
            (EventConfig::OnJobDone, Some("first_trade")),
            (EventConfig::OnStart, Some("start")),
        ],
        &[Some("demo/warning"), Some("demo/collapse"), None],
    );
    let (_, lock, _, saved) = open(&edited).expect("an edit that keeps the ids opens");
    drop(lock);
    assert_eq!(saved.scenario.spent_handlers, vec!["first_trade".into()]);

    refused(
        &registered(
            &[(EventConfig::OnStart, Some("start"))],
            &[Some("demo/collapse")],
        ),
        UnresolvedReference {
            family: SavedReferenceType::ScenarioHandler,
            id: "first_trade".to_string(),
            holder: "the spent handlers of scenario 'session'".to_string(),
        },
    );
    refused(
        &registered(
            &[(EventConfig::OnJobDone, Some("first_trade"))],
            &[None, Some("demo/collapse_2")],
        ),
        UnresolvedReference {
            family: SavedReferenceType::GlobalHandler,
            id: "demo/collapse".to_string(),
            holder: "the spent global handlers".to_string(),
        },
    );
    // A once id whose handler turned repeating is no longer spendable.
    refused(
        &registered(&[(EventConfig::OnJobDone, Some("first_trade"))], &[None]),
        UnresolvedReference {
            family: SavedReferenceType::GlobalHandler,
            id: "demo/collapse".to_string(),
            holder: "the spent global handlers".to_string(),
        },
    );

    let older = text.replacen(r#"spent_global_handlers:["demo/collapse"],"#, "", 1);
    assert_ne!(older, text, "the state names its spent global handlers");
    std::fs::write(&path, &older).unwrap();
    assert!(matches!(open(&shipped), Err(WorldRefusal::Unreadable(_))));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), older);
}

/// A fleet escort saves in the player's record and opens as it was frozen:
/// its id, name, pose, motion, slot and ship. A save whose two escorts hold
/// one slot is refused on open.
#[test]
fn a_saved_fleet_opens_as_it_was_frozen_and_a_doubled_slot_is_refused() {
    let mut world = World::new();
    let leader = world.spawn_empty().id();
    let pose = Transform::from_xyz(40.0, 1.0, -7.5).with_rotation(Quat::from_rotation_y(0.4));
    let escort = world
        .spawn((
            spaceship_scenario_object(SpaceshipConfig {
                credits: 0,
                ..default()
            }),
            ShipInventory::default(),
            DamageMarks::default(),
            RcsBudget::default(),
            EntityId("c_0_0_0_cluster_station_0_escort_1".to_string()),
            Name::new("Vel scavenger escort 2"),
        ))
        .id();
    // The record reads the physics pose, as a live escort's.
    world.entity_mut(escort).insert((
        pose,
        Position(pose.translation),
        Rotation(pose.rotation),
        LinearVelocity(Vec3::new(0.5, 0.0, -2.0)),
        PlayerFleetMarker,
        AIFollow {
            leader,
            side: Vec3::NEG_X,
        },
    ));
    let fleet = freeze_fleet(&mut world).expect("a bare escort is settled");
    assert_eq!(fleet.len(), 1);
    let mut saved = state(1, 750);
    saved.player.fleet = fleet;

    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Fleet").unwrap();
    write_world(&folder, &header("Fleet", 1), &saved).unwrap();
    drop(lock);
    let (_, lock, _, opened) = open_world(root.path(), "fleet", &content(7)).unwrap();
    drop(lock);
    let [escort] = opened.player.fleet.as_slice() else {
        panic!("one escort was saved, {} opened", opened.player.fleet.len());
    };
    assert_eq!(escort.id.0, "c_0_0_0_cluster_station_0_escort_1");
    assert_eq!(escort.name, "Vel scavenger escort 2");
    assert_eq!(escort.transform, pose);
    assert_eq!(escort.motion.0, Vec3::new(0.5, 0.0, -2.0));
    assert_eq!(escort.side, Vec3::NEG_X);
    assert_eq!(
        ron::to_string(&opened).unwrap(),
        ron::to_string(&saved).unwrap()
    );

    let path = folder.path.join("state.1.ron");
    let current = std::fs::read_to_string(&path).unwrap();
    let header_bytes = std::fs::read(folder.path.join("world.ron")).unwrap();
    for (field, old_field) in [("look:", "old_look:"), ("voice:", "presentation:")] {
        let old_layout = current.replacen(field, old_field, 1);
        assert_ne!(old_layout, current, "the current save writes {field}");
        std::fs::write(&path, &old_layout).unwrap();
        let Err(WorldRefusal::Unreadable(reason)) = open_world(root.path(), "fleet", &content(7))
        else {
            panic!("a record without {field} opened")
        };
        assert!(reason.contains(field.trim_end_matches(':')), "{reason}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), old_layout);
        assert_eq!(
            std::fs::read(folder.path.join("world.ron")).unwrap(),
            header_bytes
        );
    }

    let mut doubled = state(2, 750);
    let mut twin = saved.player.fleet[0].clone();
    twin.id = EntityId("c_0_0_0_cluster_station_0_escort_2".to_string());
    doubled.player.fleet = vec![saved.player.fleet[0].clone(), twin];
    write_world(&folder, &header("Fleet", 2), &doubled).unwrap();
    let refusal = open_world(root.path(), "fleet", &content(7))
        .map(|_| ())
        .unwrap_err();
    assert!(
        matches!(&refusal, WorldRefusal::Unreadable(reason) if reason.contains("another escort holds")),
        "{refusal:?}"
    );
}

/// A write that fails leaves the last good save as the one that opens.
#[test]
fn a_failed_write_leaves_the_last_good_save() {
    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Kept").unwrap();
    write_world(&folder, &header("Kept", 1), &state(1, 750)).unwrap();
    // The next state file cannot be renamed into place.
    std::fs::create_dir(folder.path.join("state.2.ron")).unwrap();
    assert!(write_world(&folder, &header("Kept", 2), &state(2, 990)).is_err());
    drop(lock);

    let (_, _lock, read, saved) = open_world(root.path(), "kept", &content(7)).unwrap();
    assert_eq!(read.generation, 1);
    assert_eq!(
        ron::to_string(&saved).unwrap(),
        ron::to_string(&state(1, 750)).unwrap()
    );
}

#[test]
fn opening_leaves_the_save_folder_untouched_until_the_next_commit() {
    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Swept").unwrap();
    write_world(&folder, &header("Swept", 1), &state(1, 750)).unwrap();
    drop(lock);
    std::fs::write(folder.path.join("state.3.ron"), "uncommitted").unwrap();
    std::fs::write(folder.path.join(".world.ron.123.tmp"), "partial").unwrap();
    std::fs::write(folder.path.join("state.notes.ron"), "mine").unwrap();
    let before = files(&folder.path);

    let (_, _lock, opened, _) = open_world(root.path(), "swept", &content(7)).unwrap();
    assert_eq!(opened.generation, 1, "only the named state opens");
    assert_eq!(files(&folder.path), before, "live resume can still refuse");

    write_world(&folder, &header("Swept", 2), &state(2, 750)).unwrap();
    assert_eq!(
        files(&folder.path),
        ["state.2.ron", "state.notes.ron", "world.lock", "world.ron"]
    );
}

/// Delete removes every file the game writes and the folder, for a world
/// that loads and for one whose header is corrupt; other worlds stay.
#[test]
fn delete_removes_the_save_files_and_folder_of_a_good_or_corrupt_world() {
    let root = tempfile::tempdir().unwrap();
    let (good, lock) = create_world(root.path(), "Good").unwrap();
    write_world(&good, &header("Good", 1), &state(1, 750)).unwrap();
    write_world(&good, &header("Good", 2), &state(2, 990)).unwrap();
    drop(lock);
    std::fs::write(good.path.join("state.1.ron"), "old").unwrap();
    std::fs::write(good.path.join(".state.3.ron.123.tmp"), "half").unwrap();
    std::fs::write(good.path.join(".world.ron.123.tmp"), "half").unwrap();
    let (corrupt, lock) = create_world(root.path(), "Corrupt").unwrap();
    drop(lock);
    std::fs::write(corrupt.path.join("world.ron"), "not ron").unwrap();
    let (kept, lock) = create_world(root.path(), "Kept").unwrap();
    write_world(&kept, &header("Kept", 1), &state(1, 750)).unwrap();
    drop(lock);

    delete_world(root.path(), "good").unwrap();
    delete_world(root.path(), "corrupt").unwrap();

    assert_eq!(files(root.path()), ["kept"]);
    assert_eq!(
        files(&kept.path),
        ["state.1.ron", "world.lock", "world.ron"]
    );
}

/// While another game holds a world, Delete is refused and removes nothing.
#[test]
fn delete_refuses_a_world_another_game_holds_open_and_removes_nothing() {
    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Held").unwrap();
    write_world(&folder, &header("Held", 1), &state(1, 750)).unwrap();

    assert_eq!(
        delete_world(root.path(), "held").unwrap_err(),
        WorldRefusal::Locked
    );
    assert_eq!(
        files(&folder.path),
        ["state.1.ron", "world.lock", "world.ron"]
    );
    drop(lock);
}

/// Delete refuses a missing folder, a folder no world name gives, and a
/// folder that holds a file or folder the game did not write or a link, and
/// removes nothing then. A link is never followed: what it points at stays.
#[test]
fn delete_refuses_a_folder_with_a_foreign_file_or_link_and_removes_nothing() {
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("world.ron"), "theirs").unwrap();

    assert!(matches!(
        delete_world(root.path(), "gone"),
        Err(WorldRefusal::Io(_))
    ));
    std::fs::create_dir(root.path().join("Hand Made")).unwrap();
    assert!(matches!(
        delete_world(root.path(), "Hand Made"),
        Err(WorldRefusal::InvalidName(_))
    ));

    // A folder the game never made gets no lock file either.
    std::fs::create_dir(root.path().join("stranger")).unwrap();
    std::fs::write(root.path().join("stranger").join("notes.txt"), "mine").unwrap();
    assert!(matches!(
        delete_world(root.path(), "stranger"),
        Err(WorldRefusal::Foreign(_))
    ));
    assert_eq!(files(&root.path().join("stranger")), ["notes.txt"]);

    let (notes, lock) = create_world(root.path(), "Notes").unwrap();
    write_world(&notes, &header("Notes", 1), &state(1, 750)).unwrap();
    drop(lock);
    std::fs::write(notes.path.join("notes.txt"), "mine").unwrap();
    let (nested, lock) = create_world(root.path(), "Nested").unwrap();
    write_world(&nested, &header("Nested", 1), &state(1, 750)).unwrap();
    drop(lock);
    std::fs::create_dir(nested.path.join("state.2.ron")).unwrap();
    for (slug, folder, extra) in [
        ("notes", &notes, "notes.txt"),
        ("nested", &nested, "state.2.ron"),
    ] {
        assert!(
            matches!(
                delete_world(root.path(), slug),
                Err(WorldRefusal::Foreign(_))
            ),
            "{slug} must be refused"
        );
        let mut expected = vec![extra, "state.1.ron", "world.lock", "world.ron"];
        expected.sort_unstable();
        assert_eq!(files(&folder.path), expected, "{slug} must be untouched");
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;

        let (linked_file, lock) = create_world(root.path(), "Linked File").unwrap();
        drop(lock);
        symlink(
            outside.path().join("world.ron"),
            linked_file.path.join("world.ron"),
        )
        .unwrap();
        symlink(outside.path(), root.path().join("linked-folder")).unwrap();
        let (linked_lock, lock) = create_world(root.path(), "Linked Lock").unwrap();
        drop(lock);
        std::fs::remove_file(linked_lock.path.join("world.lock")).unwrap();
        symlink(
            outside.path().join("world.ron"),
            linked_lock.path.join("world.lock"),
        )
        .unwrap();
        for slug in ["linked-file", "linked-folder", "linked-lock"] {
            assert!(
                matches!(
                    delete_world(root.path(), slug),
                    Err(WorldRefusal::Foreign(_))
                ),
                "{slug} must be refused"
            );
        }
        assert_eq!(files(&linked_file.path), ["world.lock", "world.ron"]);
        assert_eq!(files(&linked_lock.path), ["world.lock"]);
        assert!(root.path().join("linked-folder").is_symlink());
    }

    assert_eq!(files(outside.path()), ["world.ron"]);
    assert_eq!(
        std::fs::read_to_string(outside.path().join("world.ron")).unwrap(),
        "theirs"
    );
}

/// An armed open world with its player ship and the session of a world
/// created under `root`. [`frame`] runs it through the app's schedules: the
/// save systems in `Update`, then the chase sync in `PostUpdate`.
fn armed_session(root: &Path) -> (World, Entity) {
    let mut app = App::new();
    app.add_plugins(crate::test_support::WorldSaveTestPlugin);
    let mut world = std::mem::take(app.world_mut());
    let player = crate::test_support::arm_save_fixture(&mut world);
    let (folder, lock) = create_world(root, "Session").unwrap();
    world.insert_resource(WorldSaveSession::created(
        folder,
        lock,
        "Session".to_string(),
        42,
        FIXTURE_ROLE_ID.into(),
    ));
    (world, player)
}

/// Run one frame of [`armed_session`]'s world.
fn frame(world: &mut World) {
    world.run_schedule(Main);
}

/// Run frames until the session is idle, with a cap.
fn run_until_idle(world: &mut World) {
    for _ in 0..2_000 {
        frame(world);
        if world.resource::<WorldSaveSession>().is_idle() {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    panic!("the session never went idle");
}

/// The arming save writes a new world, and a leave asked while that write
/// runs saves it again: the session goes idle and saved only with the leave
/// save on disk, and it reads back with the player as it stood.
#[test]
fn the_first_frame_and_a_leave_each_write_a_save() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, player) = armed_session(root.path());
    assert_eq!(
        world.resource::<WorldSaveSession>().status(),
        &WorldSaveStatus::Unsaved
    );
    // The first frame's chase sync solves the camera after the save
    // systems ran, so the arming save starts on the second frame.
    frame(&mut world);
    frame(&mut world);
    assert_eq!(
        world.resource::<WorldSaveSession>().status(),
        &WorldSaveStatus::Writing
    );

    world.entity_mut(player).insert(ShipCredits(410));
    world
        .resource_mut::<WorldSaveSession>()
        .request_leave()
        .expect("no leave save is live");
    assert!(!world.resource::<WorldSaveSession>().is_idle());
    run_until_idle(&mut world);
    assert_eq!(
        world.resource::<WorldSaveSession>().status(),
        &WorldSaveStatus::Saved { generation: 2 }
    );
    let digest = world.resource::<LoadedSectionPacks>().digest.0;
    world.remove_resource::<WorldSaveSession>();
    let (_, _lock, header, state) = open_world(root.path(), "session", &content(digest)).unwrap();
    assert_eq!((header.generation, header.credits), (2, 410));
    assert_eq!(flown(&state.player).id.0, "player");
}

/// A copy of the open world is the world of now, not of its last save, and the
/// world's own save files and session do not change.
#[test]
fn a_copy_of_the_open_world_opens_and_leaves_its_save_alone() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, player) = armed_session(root.path());
    frame(&mut world);
    frame(&mut world);
    run_until_idle(&mut world);
    let before = file_bytes(&root.path().join("session"));

    world.entity_mut(player).insert(ShipCredits(77));
    let (header, state) = crate::copy_open_world(&mut world)
        .expect("a world is open")
        .unwrap();
    let copies = tempfile::tempdir().unwrap();
    let folder = copies.path().join("session");
    std::fs::create_dir(&folder).unwrap();
    for (name, text) in crate::encode_world(&header, &state).unwrap() {
        std::fs::write(folder.join(name), text).unwrap();
    }
    let digest = world.resource::<LoadedSectionPacks>().digest.0;
    let (_, _lock, header, _) = open_world(copies.path(), "session", &content(digest)).unwrap();
    assert_eq!(header.credits, 77);

    assert!(world.resource::<WorldSaveSession>().is_idle());
    assert_eq!(
        world.resource::<WorldSaveSession>().status(),
        &WorldSaveStatus::Saved { generation: 1 }
    );
    assert_eq!(before, file_bytes(&root.path().join("session")));

    world.resource_mut::<WorldSaveSession>().stop_saving();
    assert!(crate::copy_open_world(&mut world).is_none());
}

/// Each file of `dir` by name, with its bytes.
fn file_bytes(dir: &Path) -> Vec<(String, Vec<u8>)> {
    files(dir)
        .into_iter()
        .map(|name| {
            let bytes = std::fs::read(dir.join(&name)).unwrap();
            (name, bytes)
        })
        .collect()
}

/// The fault a worker returns for `coord` when its manifest names another
/// cell.
fn misplaced_cell(coord: SectorCoord) -> nova_world::prelude::SectorFault {
    nova_world::prelude::SectorFault::Manifest {
        id: coord.slug(),
        field: "coord",
        value: format!("(9, 9, 9), not the requested {coord}"),
    }
}

/// A sector that faults with no Load cover stops the session before that
/// frame's save request and snapshot: the crossing of the fault's frame and
/// every later one write nothing, the Load is not refused, and the menu gets
/// the cell and the cause.
#[test]
fn a_sector_fault_after_handback_stops_saving_before_the_next_snapshot() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, _player) = armed_session(root.path());
    world.init_resource::<nova_world::prelude::SectorFaults>();
    frame(&mut world);
    frame(&mut world);
    run_until_idle(&mut world);
    assert_eq!(
        world.resource::<WorldSaveSession>().status(),
        &WorldSaveStatus::Saved { generation: 1 }
    );
    let folder = root.path().join("session");
    let before = file_bytes(&folder);

    let cell = SectorCoord::new(1, 0, 0);
    let fault = misplaced_cell(cell);
    world
        .resource_mut::<nova_world::prelude::SectorFaults>()
        .0
        .insert(cell, fault.clone());
    world.insert_resource(CurrentSector(cell));
    frame(&mut world);

    let session = world.resource::<WorldSaveSession>();
    assert!(session.is_spent(), "the fault spends the session");
    assert!(session.is_idle(), "the fault's crossing is not wanted");
    assert_eq!(
        world.get_resource::<super::WorldSectorFaulted>(),
        Some(&super::WorldSectorFaulted {
            slug: "session".to_string(),
            name: "Session".to_string(),
            coord: cell,
            cause: fault.to_string(),
        })
    );
    assert!(world.get_resource::<WorldResumeRefused>().is_none());

    for x in 2..5 {
        world.insert_resource(CurrentSector(SectorCoord::new(x, 0, 0)));
        frame(&mut world);
    }
    let after = file_bytes(&folder);
    assert_eq!(before, after, "nothing is written after the fault");
    assert_eq!(
        world.resource::<WorldSaveSession>().status(),
        &WorldSaveStatus::Saved { generation: 1 }
    );
}

/// A world with no save session has no owner to end it on a sector fault:
/// the fault fails loudly with the cell and the cause.
#[test]
#[should_panic(
    expected = "the sector (1, 0, 0) could not be prepared: sector object 'sector_1_0_0'"
)]
fn a_sector_fault_without_a_world_save_session_panics_with_the_cell() {
    let mut world = World::new();
    let cell = SectorCoord::new(1, 0, 0);
    let mut faults = nova_world::prelude::SectorFaults::default();
    faults.0.insert(cell, misplaced_cell(cell));
    world.insert_resource(faults);
    bevy::ecs::system::RunSystemOnce::run_system_once(&mut world, crate::stop_on_sector_fault)
        .expect("the stop runs");
}

/// The body `id` a saved control points at, standing where the window
/// streams it back: a plain rigid body with no sector parent.
fn spawn_target(world: &mut World, id: &str) -> Entity {
    world
        .spawn((
            EntityId(id.to_string()),
            RigidBody::Dynamic,
            Transform::from_xyz(10.0, 0.0, -30.0),
        ))
        .id()
}

/// Save `world`'s session with a leave save and return the catalog digest.
fn leave_and_save(world: &mut World) -> u64 {
    world
        .resource_mut::<WorldSaveSession>()
        .request_leave()
        .expect("no leave save is live");
    run_until_idle(world);
    assert!(
        matches!(
            world.resource::<WorldSaveSession>().status(),
            WorldSaveStatus::Saved { .. }
        ),
        "the save writes: {:?}",
        world.resource::<WorldSaveSession>().status()
    );
    world.resource::<LoadedSectionPacks>().digest.0
}

/// The player ship of a loaded world.
fn loaded_player(world: &mut World) -> Entity {
    world
        .query_filtered::<Entity, With<PlayerSpaceshipMarker>>()
        .single(world)
        .unwrap()
}

/// A GOTO order, both locks with their held range floors, the focus dwell,
/// and a pinned component choice all come back on the Load's release frame,
/// on the respawned target, and the targeting pass of the next frames keeps
/// the locks. The Load holds them until the target is in the window.
///
/// The player ship's RCS magazine round-trips through `FrozenShip` now, not
/// `SavedControls`: `nova_scenario`'s own
/// `a_frozen_ship_keeps_its_rcs_and_terminal_brake_through_freeze_and_thaw`
/// covers it through the real thaw, which this crate's fixture does not run
/// (`arm_save_fixture` spawns the player fresh rather than thawing
/// `ResumedSpaceship`).
#[test]
fn a_load_restores_the_goto_order_locks_and_focus() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, player) = armed_session(root.path());
    run_until_idle(&mut world);
    world.insert_resource(ledger(&[(SectorCoord::new(1, 0, 0), &["target"])]));
    let target = spawn_target(&mut world, "target");
    let now = world.resource::<Time>().elapsed_secs();
    let mut ship = world.entity_mut(player);
    ship.insert((
        Autopilot {
            action: AutopilotAction::Goto { target },
            phase: AutopilotPhase::Burn,
            detour: Some(Vec3::new(1.0, 2.0, 3.0)),
        },
        TravelLock(Some(target)),
        CombatLock(Some(target)),
        LockFocus {
            target: Some(target),
            seconds: 0.75,
        },
        ComponentLock {
            section: None,
            mode: ComponentLockMode::Pinned { until: now + 1.5 },
        },
    ));
    ship.get_mut::<SensorContacts>()
        .unwrap()
        .hold_floor(target, 42.0);
    let digest = leave_and_save(&mut world);
    drop(world);
    let saved = saved_autopilot(root.path(), digest);

    // The production targeting pass, ordered before the restore as the
    // game orders it; its line-of-sight check reads the collider trees.
    let mut app = App::new();
    app.add_plugins(SpaceshipTargetingPlugin)
        .init_resource::<ColliderTrees>()
        .configure_sets(
            Update,
            SpaceshipTargetingSystems.before(super::restore_resumed_transients),
        );
    let mut world = load_in(app, root.path(), digest, &roles());
    world.spawn((
        SectorRoot(SectorCoord::ORIGIN),
        SectorClusterTypes(Vec::new()),
        SectorPlanetoids(Vec::new()),
    ));
    frame(&mut world);
    assert!(
        world.contains_resource::<ResumedTransients>(),
        "the Load waits while the GOTO target is not in the window"
    );
    let player = loaded_player(&mut world);
    assert_eq!(world.get::<Autopilot>(player), None);

    let target = spawn_target(&mut world, "target");
    frame(&mut world);
    assert!(!world.contains_resource::<ResumedTransients>());
    assert_eq!(
        world.get::<Autopilot>(player),
        Some(&Autopilot {
            action: AutopilotAction::Goto { target },
            phase: AutopilotPhase::Burn,
            detour: Some(Vec3::new(1.0, 2.0, 3.0)),
        }),
        "the leg flies the same detour corner, not a replanned one"
    );
    assert_eq!(world.get::<TravelLock>(player).unwrap().0, Some(target));
    assert_eq!(world.get::<CombatLock>(player).unwrap().0, Some(target));
    let focus = world.get::<LockFocus>(player).unwrap();
    assert_eq!((focus.target, focus.seconds), (Some(target), 0.75));
    assert_eq!(
        world
            .get::<SensorContacts>(player)
            .unwrap()
            .held_floor(target),
        Some(42.0)
    );
    let now = world.resource::<Time>().elapsed_secs();
    assert_eq!(
        world.get::<ComponentLock>(player).unwrap(),
        &ComponentLock {
            section: None,
            mode: ComponentLockMode::Pinned { until: now + 1.5 },
        }
    );
    for _ in 0..3 {
        frame(&mut world);
    }
    assert!(
        world
            .get::<SensorContacts>(player)
            .unwrap()
            .in_sight(target),
        "the sensor pass ran and sees the target"
    );
    assert_eq!(world.get::<TravelLock>(player).unwrap().0, Some(target));
    assert_eq!(world.get::<CombatLock>(player).unwrap().0, Some(target));
    assert_eq!(
        world
            .get::<SensorContacts>(player)
            .unwrap()
            .held_floor(target),
        Some(42.0),
        "the targeting pass keeps the restored floor of a held lock"
    );
    assert_eq!(world.get::<LockFocus>(player).unwrap().target, Some(target));
    leave_and_save(&mut world);
    drop(world);
    assert_eq!(
        saved_autopilot(root.path(), digest),
        saved,
        "a save of the loaded world writes the same order and corner"
    );
}

/// A run whose cheats were armed loads armed and marked: the Load carries
/// the same attempt on, and the scenario load's new run does not clear it.
#[test]
fn a_load_keeps_the_run_s_armed_cheats_and_mark() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, _) = armed_session(root.path());
    run_until_idle(&mut world);
    let mut cheats = RunCheats::default();
    cheats.arm();
    world.insert_resource(cheats);
    let digest = leave_and_save(&mut world);
    drop(world);

    let mut app = App::new();
    app.init_resource::<RunCheats>();
    let mut world = load_in(app, root.path(), digest, &roles());
    frame(&mut world);
    assert_eq!(*world.resource::<RunCheats>(), cheats);
}

/// The saved player autopilot of the world under `root`, as text.
fn saved_autopilot(root: &Path, digest: u64) -> String {
    let (_, lock, _, state) = open_world(root, "session", &content(digest)).unwrap();
    drop(lock);
    format!("{:#?}", state.player.controls.autopilot)
}

/// STOP, an ORBIT with its insertion plan, a held velocity and a MATCH each
/// come back as saved, the well and the matched body on their respawned body.
#[test]
fn a_load_restores_a_stop_an_orbit_a_held_velocity_and_a_match() {
    let orders: [fn(Entity) -> AutopilotAction; 4] = [
        |_| AutopilotAction::Stop,
        |well| AutopilotAction::Orbit {
            well,
            plan: Some(OrbitPlan {
                radius: 120.0,
                normal: Vec3::Y,
            }),
        },
        |_| AutopilotAction::MatchVelocity {
            velocity: Vec3::new(1.0, 0.0, -2.0),
            facing: Some(Dir3::NEG_Z),
            rcs: true,
        },
        |target| AutopilotAction::MatchTarget { target },
    ];
    for order in orders {
        let root = tempfile::tempdir().unwrap();
        let (mut world, player) = armed_session(root.path());
        run_until_idle(&mut world);
        world.insert_resource(ledger(&[(SectorCoord::new(1, 0, 0), &["well"])]));
        let well = spawn_target(&mut world, "well");
        world.entity_mut(player).insert(Autopilot {
            action: order(well),
            phase: AutopilotPhase::Hold,
            detour: None,
        });
        let digest = leave_and_save(&mut world);
        drop(world);

        let mut world = load(root.path(), digest);
        world.spawn((
            SectorRoot(SectorCoord::ORIGIN),
            SectorClusterTypes(Vec::new()),
            SectorPlanetoids(Vec::new()),
        ));
        let well = spawn_target(&mut world, "well");
        frame(&mut world);
        let player = loaded_player(&mut world);
        assert_eq!(
            world.get::<Autopilot>(player),
            Some(&Autopilot {
                action: order(well),
                phase: AutopilotPhase::Hold,
                detour: None,
            })
        );
    }
}

/// A chart GOTO's waypoint comes back with its order: a cell's with the
/// `GotoPos` at the cell centre, a station's after the hand-off with the
/// `Goto` of the respawned station.
#[test]
fn a_load_restores_the_chart_goto_waypoint_with_its_order() {
    let east = SectorCoord::new(1, 0, 0);
    let station = GeneratedBodyId::new(east, "cluster_1_0_0_station", 0);
    let station_key = station.to_string();
    let orders: [(WaypointTargetType, fn(Entity) -> AutopilotAction); 2] = [
        (
            WaypointTargetType::Sector(SectorCoord::new(-3, 0, 2)),
            |_| AutopilotAction::GotoPos {
                position: Vec3::new(-9_600.0, 0.0, 6_400.0),
            },
        ),
        (WaypointTargetType::Station(station.clone()), |target| {
            AutopilotAction::Goto { target }
        }),
    ];
    let mark = Vec3::new(-9_600.0, 0.0, 6_400.0);
    for (target, order) in orders {
        let root = tempfile::tempdir().unwrap();
        let (mut world, player) = armed_session(root.path());
        run_until_idle(&mut world);
        world
            .resource_mut::<Chart>()
            .find_station(&station, false, false, None, 0.0);
        world.insert_resource(ledger(&[(east, &[station_key.as_str()])]));
        let live = spawn_target(&mut world, &station_key);
        let waypoint = Waypoint {
            target: target.clone(),
            mark,
        };
        world.entity_mut(player).insert((
            Autopilot {
                action: order(live),
                phase: AutopilotPhase::Burn,
                detour: None,
            },
            waypoint.clone(),
        ));
        let digest = leave_and_save(&mut world);
        drop(world);

        let mut world = load(root.path(), digest);
        world.spawn((
            SectorRoot(SectorCoord::ORIGIN),
            SectorClusterTypes(Vec::new()),
            SectorPlanetoids(Vec::new()),
        ));
        let live = spawn_target(&mut world, &station_key);
        frame(&mut world);
        let player = loaded_player(&mut world);
        assert_eq!(
            world
                .get::<Autopilot>(player)
                .map(|autopilot| autopilot.action),
            Some(order(live)),
            "{target:?}"
        );
        assert_eq!(world.get::<Waypoint>(player), Some(&waypoint), "{target:?}");
    }
}

/// A save holds a waypoint the order no longer flies until the waypoint
/// pass drops it, and a world whose waypoint names a station the chart
/// lacks, a mark that is not finite, or a mark the order does not fly is
/// refused on open.
#[test]
fn a_world_whose_waypoint_the_chart_or_the_order_does_not_hold_is_refused_on_open() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, player) = armed_session(root.path());
    run_until_idle(&mut world);
    world.entity_mut(player).insert((
        Autopilot::engage(AutopilotAction::Stop),
        Waypoint {
            target: WaypointTargetType::Sector(SectorCoord::new(2, 0, 0)),
            mark: Vec3::X,
        },
    ));
    world
        .resource_mut::<WorldSaveSession>()
        .request_leave()
        .expect("no leave save is live");
    for _ in 0..3 {
        frame(&mut world);
    }
    assert!(
        matches!(
            world.resource::<WorldSaveSession>().status(),
            WorldSaveStatus::Waiting(reason) if reason.contains("the waypoint")
        ),
        "a stale waypoint holds the save: {:?}",
        world.resource::<WorldSaveSession>().status()
    );
    drop(world);

    let (folder, lock) = create_world(root.path(), "Waypoint").unwrap();
    drop(lock);
    let cell = SectorCoord::new(-3, 0, 2);
    let station = GeneratedBodyId::new(SectorCoord::new(1, 0, 0), "cluster_1_0_0_station", 0);
    let goto_pos = |position: Vec3| {
        Some(SavedAutopilot {
            action: SavedAutopilotAction::GotoPos { position },
            phase: AutopilotPhase::Align,
            detour: None,
        })
    };
    let cases: [(SavedControls, String); 3] = [
        (
            SavedControls {
                autopilot: goto_pos(Vec3::X),
                waypoint: Some(SavedWaypoint {
                    target: WaypointTargetType::Station(station.clone()),
                    mark: Vec3::X,
                }),
                ..free_flight()
            },
            format!("the waypoint's station '{station}' is not in the chart"),
        ),
        (
            SavedControls {
                autopilot: goto_pos(Vec3::X),
                waypoint: Some(SavedWaypoint {
                    target: WaypointTargetType::Sector(cell),
                    mark: Vec3::new(f32::NAN, 0.0, 0.0),
                }),
                ..free_flight()
            },
            "the waypoint's mark is not finite".to_string(),
        ),
        (
            SavedControls {
                autopilot: goto_pos(Vec3::Y),
                waypoint: Some(SavedWaypoint {
                    target: WaypointTargetType::Sector(cell),
                    mark: Vec3::X,
                }),
                ..free_flight()
            },
            "the autopilot does not fly the waypoint".to_string(),
        ),
    ];
    let open = || open_world(root.path(), "waypoint", &content(7)).map(|_| ());
    for (generation, (controls, expected)) in (1..).zip(cases) {
        let mut state = state(generation, 750);
        state.player.controls = controls;
        write_world(&folder, &header("Waypoint", generation), &state).unwrap();
        assert_eq!(
            open(),
            Err(WorldRefusal::Unreadable(format!(
                "state.{generation}.ron: {expected}"
            ))),
            "case at generation {generation}"
        );
    }

    let generation = 4;
    let mut state = state(generation, 750);
    state.player.controls = SavedControls {
        autopilot: goto_pos(Vec3::X),
        waypoint: Some(SavedWaypoint {
            target: WaypointTargetType::Sector(cell),
            mark: Vec3::X,
        }),
        ..free_flight()
    };
    write_world(&folder, &header("Waypoint", generation), &state).unwrap();
    assert_eq!(open(), Ok(()));
}

/// A GOTO or lock on a live body with no durable key fails the save
/// visibly: the save writes nothing rather than drop the order.
#[test]
fn a_save_whose_goto_or_lock_names_a_body_with_no_id_fails() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, player) = armed_session(root.path());
    run_until_idle(&mut world);
    let waypoint = world
        .spawn(GlobalTransform::from(Transform::from_xyz(0.0, 0.0, -50.0)))
        .id();
    world.entity_mut(player).insert((
        Autopilot::engage(AutopilotAction::Goto { target: waypoint }),
        TravelLock(Some(waypoint)),
    ));
    world
        .resource_mut::<WorldSaveSession>()
        .request_leave()
        .expect("no leave save is live");
    run_until_idle(&mut world);
    let WorldSaveStatus::Failed(reason) = world.resource::<WorldSaveSession>().status() else {
        panic!(
            "the save fails, not {:?}",
            world.resource::<WorldSaveSession>().status()
        );
    };
    assert!(
        reason.contains("the autopilot's GOTO target") && reason.contains("no durable id"),
        "{reason}"
    );
}

/// A ship that flies a DOCK approach and leaves the world between two fixed
/// ticks, as a retiring sector freezes its ships on a crossing frame, does
/// not fail that frame's save: its held forecast goes with it, and the save
/// keeps no forecast.
#[test]
fn a_save_on_the_frame_a_docking_ship_is_despawned_writes_and_keeps_no_forecast() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, _player) = armed_session(root.path());
    run_until_idle(&mut world);
    let station = spawn_target(&mut world, "station");
    let visitor = world
        .spawn((
            spaceship_scenario_object(SpaceshipConfig::default()),
            EntityId("visitor".to_string()),
        ))
        .id();
    // A held forecast as the autopilot leaves it, with no path bodies.
    let forecast: nova_ship::prelude::DockForecast<SavedTargetRef> = ron::from_str(
        "(station: Transient(0), age: 0.5, rotation: (0.0, 0.0, 0.0, 1.0), \
         spin: (0.0, 0.0, 0.0), paths: [])",
    )
    .unwrap();
    let forecast = forecast
        .try_map(|_| Ok::<_, std::convert::Infallible>(station))
        .unwrap();
    world
        .resource_mut::<nova_ship::prelude::DockForecasts>()
        .insert(visitor, forecast);

    world.entity_mut(visitor).despawn();
    let digest = leave_and_save(&mut world);
    world.remove_resource::<WorldSaveSession>();
    let (.., state) = open_world(root.path(), "session", &content(digest)).unwrap();
    assert!(
        state.dock_forecasts.is_empty(),
        "{:?}",
        state.dock_forecasts
    );
}

/// A docking port section `id` on `ship`, as a design assembles it.
fn spawn_port(world: &mut World, ship: Entity, id: &str) -> Entity {
    world
        .spawn((
            SectionMarker,
            EntityId(id.to_string()),
            Health::new(100.0),
            SectionAnimations::new(Vec::new()),
            SectionBuildConfig(SectionConfig {
                base: BaseSectionConfig {
                    id: "port".to_string(),
                    ..default()
                },
                kind: SectionKind::Docking(DockingSectionConfig::default()),
            }),
            docking_section(DockingSectionConfig::default()),
            Transform::default(),
            ChildOf(ship),
        ))
        .id()
}

/// The dock partner `tender`, a scenario ship in no cell yet, with its port
/// `tender_port`. A save freezes it as an arrival.
fn spawn_tender(world: &mut World) -> (Entity, Entity) {
    let tender = world
        .spawn((
            spaceship_scenario_object(SpaceshipConfig::default()),
            ShipInventory::default(),
            DamageMarks::default(),
            RcsBudget::default(),
            EntityId("tender".to_string()),
            Rotation::default(),
            Transform::from_xyz(5.0, 0.0, -12.0),
        ))
        .id();
    (tender, spawn_port(world, tender, "tender_port"))
}

/// A saved dock stays docked: the Load rebuilds the one connection with the
/// saved partner, ports, helm and joint frames, both hulls docked and both
/// ports held, and no second joint. A Load whose port is taken is refused
/// rather than undocked.
#[test]
fn a_load_restores_the_player_s_dock_and_refuses_one_whose_port_is_taken() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, player) = armed_session(root.path());
    run_until_idle(&mut world);
    // The joint's collision filter reads the graph physics keeps.
    world.init_resource::<JointGraph>();
    let player_port = spawn_port(&mut world, player, "player_port");
    let (tender, tender_port) = spawn_tender(&mut world);
    let frames = [
        JointFrame {
            anchor: JointAnchor::Local(Vec3::new(0.0, 0.0, -2.5)),
            basis: JointBasis::Local(Quat::from_rotation_y(0.2)),
        },
        JointFrame {
            anchor: JointAnchor::Local(Vec3::new(0.0, 1.0, 3.0)),
            basis: JointBasis::Local(Quat::from_rotation_x(0.1)),
        },
    ];
    let record = DockingConnection {
        first_ship: tender,
        first_section: tender_port,
        second_ship: player,
        second_section: player_port,
        helm: DockedHelmType::Held(player),
        measurement_fault: false,
    };
    restore_docking_connection(&mut world, record, frames);
    let digest = leave_and_save(&mut world);
    drop(world);

    let resumed = |taken: bool| {
        let mut world = load(root.path(), digest);
        world.init_resource::<JointGraph>();
        let player = loaded_player(&mut world);
        // The thaw's sections and the window's tender, by hand: the fixture
        // spawns neither.
        let player_port = spawn_port(&mut world, player, "player_port");
        let (tender, tender_port) = spawn_tender(&mut world);
        if taken {
            let other = world.spawn_empty().id();
            world.entity_mut(tender_port).insert(DockedPort(other));
        }
        world.spawn((
            SectorRoot(SectorCoord::ORIGIN),
            SectorClusterTypes(Vec::new()),
            SectorPlanetoids(Vec::new()),
        ));
        frame(&mut world);
        (world, player, player_port, tender, tender_port)
    };

    let (mut world, player, player_port, tender, tender_port) = resumed(false);
    let connections: Vec<(Entity, DockingConnection, FixedJoint)> = world
        .query::<(Entity, &DockingConnection, &FixedJoint)>()
        .iter(&world)
        .map(|(entity, record, joint)| (entity, *record, joint.clone()))
        .collect();
    let [(connection, record, joint)] = &connections[..] else {
        panic!("one connection, not {}", connections.len());
    };
    assert_eq!(
        *record,
        DockingConnection {
            first_ship: tender,
            first_section: tender_port,
            second_ship: player,
            second_section: player_port,
            helm: DockedHelmType::Held(player),
            measurement_fault: false,
        }
    );
    assert_eq!((joint.body1, joint.body2), (tender, player));
    assert_eq!((joint.frame1, joint.frame2), (frames[0], frames[1]));
    for ship in [tender, player] {
        assert_eq!(
            world.get::<DockedShip>(ship).unwrap().connection,
            *connection
        );
    }
    for port in [tender_port, player_port] {
        assert_eq!(world.get::<DockedPort>(port).unwrap().0, *connection);
    }

    // The open world holds the folder's lock.
    drop(world);
    let (mut world, ..) = resumed(true);
    let refused = world.resource::<WorldResumeRefused>();
    assert!(
        refused
            .reason
            .contains("the dock port 'tender_port' of 'tender' is taken"),
        "{}",
        refused.reason
    );
    assert!(world
        .query::<&DockingConnection>()
        .iter(&world)
        .next()
        .is_none());
}

/// The player's saved hull strip, as the save under `root` writes it.
fn saved_strip(root: &Path, digest: u64) -> String {
    let (_, _lock, _, state) = open_world(root, "session", &content(digest)).unwrap();
    ron::to_string(&state.player.controls.strip).unwrap()
}

/// A hull strip saved mid-section loads on the restored dock at the same
/// section and timer, with the totals its closing note sums and the Salvage
/// Recovery it paid: a Load must not restart the running section, forget
/// what the strip took, or pay a taken section again. A second save equals
/// the first.
#[test]
fn a_hull_strip_saved_mid_section_loads_at_the_same_section_and_timer() {
    use nova_gameplay::prelude::{LootTake, StripRecovery};
    use nova_ship::prelude::{HullStripJob, HullStripStep};

    let root = tempfile::tempdir().unwrap();
    let (mut world, player) = armed_session(root.path());
    run_until_idle(&mut world);
    world.init_resource::<JointGraph>();
    let player_port = spawn_port(&mut world, player, "player_port");
    let (tender, tender_port) = spawn_tender(&mut world);
    let hull = spawn_port(&mut world, tender, "tender_hull");
    let frame_at = JointFrame {
        anchor: JointAnchor::Local(Vec3::ZERO),
        basis: JointBasis::Local(Quat::IDENTITY),
    };
    let dock = |player, player_port, tender, tender_port| DockingConnection {
        first_ship: tender,
        first_section: tender_port,
        second_ship: player,
        second_section: player_port,
        helm: DockedHelmType::Held(player),
        measurement_fault: false,
    };
    restore_docking_connection(
        &mut world,
        dock(player, player_port, tender, tender_port),
        [frame_at, frame_at],
    );
    let iron = ItemDesignId::from("base/IronOre");
    let plate = ItemDesignId::from("base/HullPlate");
    let job = |partner, section| HullStripJob {
        partner,
        step: Some(HullStripStep {
            section,
            section_id: "tender_hull".to_string(),
            code: "DCK-2".to_string(),
            elapsed_secs: 3.5,
            duration_secs: 10.0,
        }),
        done_secs: 12.0,
        total_secs: 40.0,
        paused: None,
        taken: 2,
        looted: LootTake {
            taken: [(iron.clone(), 3)].into(),
            taken_cr: 25,
            ..LootTake::default()
        },
        yielded: [(plate.clone(), 4)].into(),
        recovery: StripRecovery {
            share: 0.19,
            lost: [(plate.clone(), 18)].into(),
            paid: [(plate.clone(), 3)].into(),
        },
    };
    world.entity_mut(player).insert(job(tender, hull));
    let digest = leave_and_save(&mut world);
    drop(world);
    let saved = saved_strip(root.path(), digest);

    let mut world = load(root.path(), digest);
    world.init_resource::<JointGraph>();
    let player = loaded_player(&mut world);
    // The thaw's sections and the window's tender, by hand: the fixture
    // spawns neither.
    spawn_port(&mut world, player, "player_port");
    let (tender, _) = spawn_tender(&mut world);
    let hull = spawn_port(&mut world, tender, "tender_hull");
    world.spawn((
        SectorRoot(SectorCoord::ORIGIN),
        SectorClusterTypes(Vec::new()),
        SectorPlanetoids(Vec::new()),
    ));
    frame(&mut world);

    assert!(
        world.get::<DockedShip>(player).is_some(),
        "the strip's dock loads"
    );
    assert_eq!(
        world.get::<HullStripJob>(player),
        Some(&job(tender, hull)),
        "the strip loads on the same section with the same timer and totals"
    );
    // The save's own controls freeze, on the loaded world: the rig's
    // by-hand tender cannot go through a whole second save.
    let resaved =
        super::controls::freeze_controls(&world, player, &std::collections::HashMap::new())
            .expect("the loaded strip freezes");
    assert_eq!(
        ron::to_string(&resaved.strip).unwrap(),
        saved,
        "a second save equals the first"
    );
}

/// A craft queue survives a save and Load as it was saved: a station step
/// saved docked thaws before its dock is rebuilt, waits over those frames,
/// then finishes its batch at the station from its saved clock and held
/// inputs.
#[test]
fn a_craft_queue_round_trips_a_save_and_a_station_step_finishes_after_load() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, player) = armed_session(root.path());
    run_until_idle(&mut world);
    world.insert_resource(recipes());
    world.init_resource::<JointGraph>();
    let player_port = spawn_port(&mut world, player, "player_port");
    let (tender, tender_port) = spawn_tender(&mut world);
    let frame_at = JointFrame {
        anchor: JointAnchor::Local(Vec3::ZERO),
        basis: JointBasis::Local(Quat::IDENTITY),
    };
    restore_docking_connection(
        &mut world,
        DockingConnection {
            first_ship: tender,
            first_section: tender_port,
            second_ship: player,
            second_section: player_port,
            helm: DockedHelmType::Held(player),
            measurement_fault: false,
        },
        [frame_at, frame_at],
    );
    let iron = ItemDesignId::from("base/IronOre");
    let plate = ItemDesignId::from("base/HullPlate");
    world
        .entity_mut(player)
        .insert(ShipInventory::new(&items(), 100_000, []));
    // A station step part run, and a ship step queued behind it.
    let mut saved_job = fixture_queue(FIXTURE_STATION_RECIPE, 1);
    saved_job.steps[0].elapsed_secs = 6.0;
    saved_job.push(
        &[nova_gameplay::prelude::CraftPlanStep {
            recipe: FIXTURE_RECIPE.into(),
            terms: nova_gameplay::prelude::CraftBatchTerms::of(
                recipes().design(&FIXTURE_RECIPE.into()),
            ),
            mode: nova_gameplay::prelude::CraftModeType::Ship,
            batches: 1,
            feeds: Default::default(),
            held: [(iron.clone(), 1)].into(),
            bought: Default::default(),
        }],
        None,
    );
    world.entity_mut(player).insert(saved_job.clone());
    let digest = leave_and_save(&mut world);
    drop(world);

    // The production tick and undock stop. The tick runs before the restore,
    // so the first frame it sees the job on a ship with no dock yet, as the
    // game does over the frames until `apply_controls` rebuilds the dock.
    let mut app = App::new();
    app.insert_resource(recipes())
        .add_message::<nova_ship::prelude::CraftJobEnded>()
        .add_systems(
            Update,
            nova_ship::prelude::advance_ship_craft_queues.before(super::restore_resumed_transients),
        );
    let mut world = load_in(app, root.path(), digest, &roles());
    world.init_resource::<JointGraph>();
    let player = loaded_player(&mut world);
    // The thaw's job, hold and sections and the window's tender, by hand:
    // the fixture spawns none of them. The scenario spawn thaws the job off the
    // resumed ship the same way, before the dock is back.
    let resumed_job = world
        .resource::<nova_scenario::prelude::ResumedSpaceship>()
        .ship
        .craft_queue()
        .cloned()
        .expect("the save kept the queue");
    world
        .entity_mut(player)
        .insert((resumed_job, ShipInventory::new(&items(), 100_000, [])));
    spawn_port(&mut world, player, "player_port");
    let (tender, _) = spawn_tender(&mut world);
    world.spawn((
        SectorRoot(SectorCoord::ORIGIN),
        SectorClusterTypes(Vec::new()),
        SectorPlanetoids(Vec::new()),
    ));
    frame(&mut world);
    assert!(
        world.get::<DockedShip>(player).is_some(),
        "the dock is back"
    );
    assert_eq!(
        world.get::<nova_ship::prelude::ShipCraftQueue>(player),
        Some(&saved_job),
        "the queue resumed as it was saved"
    );

    // The tender is a living station with access to the saved recipe. The
    // tree keeps the fixture start the loaded player holds: the craft tick
    // reads the player's craft speed from every held node.
    let start = fixture_research();
    let spine = nova_gameplay::test_support::test_spine_tree();
    world.insert_resource(nova_gameplay::prelude::GameResearchTree::new(
        start.iter().chain(spine.iter()).cloned(),
    ));
    world.entity_mut(tender).insert((
        StationMarker,
        nova_gameplay::test_support::test_spine_research(1),
        StationAdvancement(0.25),
        StationKeptPort("port".to_string()),
        ShipCredits(0),
        nova_gameplay::prelude::ShipInventoryReports::default(),
    ));
    world
        .entity_mut(player)
        .insert(nova_gameplay::prelude::ShipInventoryReports::default());
    // One tick alone: a whole frame would run the arming save, which the
    // fixture's hand-spawned tender cannot satisfy.
    world
        .resource_mut::<Time>()
        .advance_by(Duration::from_secs(4));
    bevy::ecs::system::RunSystemOnce::run_system_once(
        &mut world,
        nova_ship::prelude::advance_ship_craft_queues,
    )
    .unwrap();
    let left: Vec<u32> = world
        .get::<nova_ship::prelude::ShipCraftQueue>(player)
        .expect("the ship step waits behind the station step")
        .steps
        .iter()
        .map(|step| step.id)
        .collect();
    assert_eq!(left, [1]);
    let hold = world.get::<ShipInventory>(player).unwrap();
    assert_eq!((hold.count(&iron), hold.count(&plate)), (0, 1));
    let ends: Vec<_> = world
        .resource_mut::<bevy::ecs::message::Messages<nova_ship::prelude::CraftJobEnded>>()
        .drain()
        .map(|ended| ended.end)
        .collect();
    assert_eq!(
        ends,
        [nova_ship::prelude::CraftJobEndType::Crafted { batches: 1 }]
    );
}

/// A save whose controls name what it does not keep, or hold a reading no
/// session wrote, is refused on open rather than loaded without them. A
/// lock on a body the generator mints is kept: the window regenerates it.
#[test]
fn a_world_whose_saved_controls_name_what_it_does_not_keep_is_refused_on_open() {
    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Controls").unwrap();
    drop(lock);
    let east = SectorCoord::new(1, 0, 0);
    let on = |target: SavedTargetRef| {
        Some(SavedLock {
            target,
            floor: None,
        })
    };
    let body = |id: &str| SavedTargetRef::Body(SavedBodyRef(EntityId(id.to_string())));
    let dock = SavedDock {
        partner: SavedBodyRef(EntityId("rock_1".to_string())),
        ship_first: true,
        ship_port: EntityId("port".to_string()),
        partner_port: EntityId("port".to_string()),
        helm: SavedDockHelm::Neutral,
        ship_frame: SavedJointFrame {
            anchor: Vec3::ZERO,
            basis: Quat::IDENTITY,
        },
        partner_frame: SavedJointFrame {
            anchor: Vec3::ZERO,
            basis: Quat::IDENTITY,
        },
    };
    let cases: [(SavedControls, &str); 6] = [
        (
            SavedControls {
                combat_lock: on(body("ghost")),
                ..free_flight()
            },
            "the combat lock's 'ghost' is not saved",
        ),
        (
            SavedControls {
                travel_lock: on(SavedTargetRef::Canister(CargoCanisterRuntimeId(7))),
                ..free_flight()
            },
            "the travel lock's canister 7 is not saved",
        ),
        (
            SavedControls {
                autopilot: Some(SavedAutopilot {
                    action: SavedAutopilotAction::Goto {
                        target: SavedTargetRef::Transient(0),
                    },
                    phase: AutopilotPhase::Align,
                    detour: None,
                }),
                ..free_flight()
            },
            "the autopilot's GOTO target transient 0 is not one of the 0 saved",
        ),
        (
            SavedControls {
                combat_lock: on(body("rock_1")),
                component_lock: SavedComponentLock {
                    section: Some(EntityId("bridge".to_string())),
                    pinned_seconds: None,
                },
                ..free_flight()
            },
            "the component lock's section 'bridge' of 'rock_1' is not saved",
        ),
        (
            SavedControls {
                dock: Some(dock.clone()),
                ..free_flight()
            },
            "the player ship's dock port 'port' is not saved",
        ),
        (
            SavedControls {
                dock: Some(SavedDock {
                    ship_frame: SavedJointFrame {
                        anchor: Vec3::ZERO,
                        basis: Quat::from_xyzw(0.0, 0.0, 0.0, 2.0),
                    },
                    ..dock
                }),
                ..free_flight()
            },
            "the dock with 'rock_1' has a joint frame no dock built",
        ),
    ];
    let open = || open_world(root.path(), "controls", &content(7)).map(|_| ());
    for (generation, (controls, expected)) in (1..).zip(cases) {
        let mut state = WorldSaveState {
            sectors: ledger(&[(east, &["rock_1"])]),
            ..state(generation, 750)
        };
        state.player.controls = controls;
        write_world(&folder, &header("Controls", generation), &state).unwrap();
        assert_eq!(
            open(),
            Err(WorldRefusal::Unreadable(format!(
                "state.{generation}.ron: {expected}"
            ))),
            "case at generation {generation}"
        );
    }

    let generation = 8;
    let planet = GeneratedBodyId::new(east, "planet", 0).to_string();
    let mut state = WorldSaveState {
        sectors: ledger(&[(east, &["rock_1"])]),
        ..state(generation, 750)
    };
    state.player.controls = SavedControls {
        travel_lock: on(body(&planet)),
        combat_lock: on(body("rock_1")),
        ..free_flight()
    };
    write_world(&folder, &header("Controls", generation), &state).unwrap();
    assert_eq!(open(), Ok(()));
}

/// A save's header carries what the Load list and details show without the
/// state file: the play time, the hull's name, the fleet counts, the open
/// objectives with the goal's current step only, and the chart's cells
/// and marks.
#[test]
fn a_save_header_carries_the_play_time_hull_fleet_open_objectives_and_chart() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, player) = armed_session(root.path());
    world.entity_mut(player).insert(Name::new("Fixture hull"));
    world.resource_mut::<WorldClock>().play_seconds = 90.0;
    let station = GeneratedBodyId::new(SectorCoord::new(1, 0, 0), "cluster_1_0_0_station", 0);
    {
        let mut chart = world.resource_mut::<Chart>();
        chart.visit(SectorCoord::ORIGIN, vec![ClusterType::RockOnly], 2, 10.0);
        chart.visit(SectorCoord::new(1, 0, 0), Vec::new(), 0, 40.0);
        chart.find_station(&station, false, true, None, 45.0);
    }
    world.insert_resource(GoalProgress {
        role: "Hauler".to_string(),
        title: "Cargo runs".to_string(),
        steps: vec![
            GoalStep {
                id: "bounties".into(),
                line: GoalLine::new("Cargo runs", 1, 3),
                reward_cr: 3_000,
            },
            GoalStep {
                id: "station".into(),
                line: GoalLine::new("Stations owned", 1, 1),
                reward_cr: 10_000,
            },
        ],
    });
    frame(&mut world);
    frame(&mut world);
    world
        .resource_mut::<WorldSaveSession>()
        .request_leave()
        .expect("no leave save is live");
    run_until_idle(&mut world);
    assert!(matches!(
        world.resource::<WorldSaveSession>().status(),
        WorldSaveStatus::Saved { .. }
    ));
    let digest = world.resource::<LoadedSectionPacks>().digest.0;
    world.remove_resource::<WorldSaveSession>();
    let (_, _lock, header, _) = open_world(root.path(), "session", &content(digest)).unwrap();
    assert_eq!(header.play_seconds, 90.0);
    assert_eq!(header.hull, "Fixture hull");
    assert_eq!(
        header.fleet,
        SavedFleet {
            owned_ships: 0,
            escorts: 0,
            owned_stations: 1,
        }
    );
    assert_eq!(
        header.objectives,
        vec![SavedObjective {
            kind: SavedObjectiveType::Goal,
            title: "Cargo runs".to_string(),
            lines: vec![SavedObjectiveLine {
                label: "Cargo runs".to_string(),
                have: 1,
                need: 3,
            }],
        }]
    );
    assert_eq!(
        header.chart,
        SavedChart {
            cells: vec![
                SavedChartCell {
                    at: SectorCoord::ORIGIN,
                    clusters: vec![ClusterType::RockOnly],
                    planetoids: 2,
                },
                SavedChartCell {
                    at: SectorCoord::new(1, 0, 0),
                    clusters: Vec::new(),
                    planetoids: 0,
                },
            ],
            marks: vec![SavedChartMark {
                at: SectorCoord::new(1, 0, 0),
                kind: SavedChartMarkType::Station {
                    dead: false,
                    owned: true,
                },
            }],
        }
    );
}

/// The header's chart marks what the Map's Sectors view marks: every found
/// station, and one mark per cell for the held jobs there, never a found
/// wreck.
#[test]
fn a_save_header_s_chart_marks_stations_and_one_job_mark_per_cell_and_no_wreck() {
    let near = GeneratedBodyId::new(SectorCoord::ORIGIN, "near", 0);
    let far = GeneratedBodyId::new(SectorCoord::new(2, 0, 0), "far", 0);
    let mut chart = Chart::default();
    chart.find_station(&near, false, false, None, 1.0);
    chart.find_wreck(
        &GeneratedBodyId::new(SectorCoord::new(1, 0, 0), "wreck", 0),
        2.0,
    );
    let mut jobs = Jobs::default();
    for (index, target) in [&near, &near, &far].into_iter().enumerate() {
        jobs.accept(Job {
            job_id: None,
            item_ask_cr: 0,
            target_sections: 0,
            id: JobId::slot(target.clone(), 0, index as u32),
            kind: JobType::Delivery {
                item: "base/IronOre".into(),
                count: 2,
            },
            target: target.clone(),
            leg_m: 0,
            threat: 0,
            reward: nova_gameplay::prelude::JobReward::flat(40),
        });
    }
    assert_eq!(jobs.held().len(), 3);

    assert_eq!(
        SavedChart::of(&chart, &jobs).marks,
        [
            SavedChartMark {
                at: SectorCoord::ORIGIN,
                kind: SavedChartMarkType::Station {
                    dead: false,
                    owned: false,
                },
            },
            SavedChartMark {
                at: SectorCoord::ORIGIN,
                kind: SavedChartMarkType::Job,
            },
            SavedChartMark {
                at: SectorCoord::new(2, 0, 0),
                kind: SavedChartMarkType::Job,
            },
        ]
    );
}

/// A met goal is not an open objective: the header lists none for it.
#[test]
fn a_met_goal_is_not_listed_among_a_save_header_s_open_objectives() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, _player) = armed_session(root.path());
    world.resource_mut::<WorldClock>().play_seconds = 90.0;
    world.insert_resource(GoalProgress {
        role: "Hauler".to_string(),
        title: "Cargo runs".to_string(),
        steps: vec![
            GoalStep {
                id: "bounties".into(),
                line: GoalLine::new("Cargo runs", 3, 3),
                reward_cr: 3_000,
            },
            GoalStep {
                id: "station".into(),
                line: GoalLine::new("Stations owned", 1, 1),
                reward_cr: 10_000,
            },
        ],
    });
    world.resource_mut::<GoalRecord>().paid = vec![
        GoalPaidStep {
            step: "bounties".into(),
            at: 30.0,
        },
        GoalPaidStep {
            step: "station".into(),
            at: 60.0,
        },
    ];
    frame(&mut world);
    frame(&mut world);
    world
        .resource_mut::<WorldSaveSession>()
        .request_leave()
        .expect("no leave save is live");
    run_until_idle(&mut world);
    let digest = world.resource::<LoadedSectionPacks>().digest.0;
    world.remove_resource::<WorldSaveSession>();
    let (_, _lock, header, _) = open_world(root.path(), "session", &content(digest)).unwrap();
    assert!(header.objectives.is_empty(), "{:?}", header.objectives);
}

/// The play-time clock a session has seen is written with a leave save and
/// comes back on a Load: a world resumed after 123.5 s of play reads 123.5 s.
#[test]
fn a_saved_clock_resumes_at_the_play_time_it_was_written_with() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, _player) = armed_session(root.path());
    frame(&mut world);
    frame(&mut world);
    run_until_idle(&mut world);

    world.insert_resource(WorldClock {
        play_seconds: 123.5,
    });
    world
        .resource_mut::<WorldSaveSession>()
        .request_leave()
        .expect("no leave save is live");
    run_until_idle(&mut world);
    assert_eq!(
        world.resource::<WorldSaveSession>().status(),
        &WorldSaveStatus::Saved { generation: 2 }
    );
    let digest = world.resource::<LoadedSectionPacks>().digest.0;
    world.remove_resource::<WorldSaveSession>();
    let (_, lock, _, state) = open_world(root.path(), "session", &content(digest)).unwrap();
    assert_eq!(
        state.clock,
        WorldClock {
            play_seconds: 123.5
        },
        "the leave save wrote the clock"
    );
    drop(lock);

    let resumed = load(root.path(), digest);
    assert_eq!(
        *resumed.resource::<WorldClock>(),
        WorldClock {
            play_seconds: 123.5
        },
        "the Load restored the clock on the arming frame"
    );
}

/// The player's relation table is written with a leave save, comes back on a
/// Load, and a stamp ahead of the saved clock is a save the Load refuses.
#[test]
fn a_saved_relation_table_resumes_and_a_stamp_ahead_of_the_clock_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, _player) = armed_session(root.path());
    frame(&mut world);
    frame(&mut world);
    run_until_idle(&mut world);

    let robbed = CivilizationId {
        world_seed: 7,
        node: [1, -2, 0],
    };
    world.insert_resource(WorldClock {
        play_seconds: 200.0,
    });
    world
        .resource_mut::<CivilizationRelations>()
        .provoke(robbed, RelationType::Neutral, 150.0);
    world
        .resource_mut::<WorldSaveSession>()
        .request_leave()
        .expect("no leave save is live");
    run_until_idle(&mut world);
    assert_eq!(
        world.resource::<WorldSaveSession>().status(),
        &WorldSaveStatus::Saved { generation: 2 }
    );
    let digest = world.resource::<LoadedSectionPacks>().digest.0;
    world.remove_resource::<WorldSaveSession>();
    let (_, lock, _, state) = open_world(root.path(), "session", &content(digest)).unwrap();
    assert_eq!(
        state
            .relations
            .effective(&robbed, RelationType::Neutral, 200.0),
        RelationType::Enemy,
        "the leave save wrote the provocation"
    );
    drop(lock);

    let resumed = load(root.path(), digest);
    assert_eq!(
        resumed.resource::<CivilizationRelations>().effective(
            &robbed,
            RelationType::Neutral,
            200.0
        ),
        RelationType::Enemy,
        "the Load restored the table on the arming frame"
    );
    drop(resumed);

    // A stamp after the saved clock is one no session wrote.
    let mut state = state;
    state
        .relations
        .provoke(robbed, RelationType::Neutral, 250.0);
    let text = ron::to_string(&state).unwrap();
    std::fs::write(root.path().join("session/state.2.ron"), text).unwrap();
    let refused = open_world(root.path(), "session", &content(digest));
    assert!(
        matches!(refused, Err(WorldRefusal::Unreadable(ref reason)) if reason.contains("relation stamp")),
        "a stamp ahead of the clock refuses the save: {refused:?}"
    );
}

/// A save mid-war resumes the Factions pane exactly: an Enemy by events with
/// its decay running, offences in the window, a provocation running, and a
/// charted station of the keeper all come back on a Load, so every relation,
/// Clears time and Ceasefire gate reads the same, and the times keep running
/// from the saved clock.
#[test]
fn a_save_mid_war_resumes_every_relation_clears_time_and_ceasefire_gate() {
    use crate::prelude::{
        apply_offence, civilization_relation, seeded_relation, CivilizationField,
        CivilizationStatusType,
    };

    // A living keeper at the origin of a seed, with a seeded-Neutral living
    // neighbour to make Enemy by events and another to provoke.
    let (keeper, warring, provoked) = (0..256u32)
        .find_map(|seed| {
            let field = CivilizationField::new(seed);
            let keeper = field.civilization([0, 0, 0]);
            if keeper.status != CivilizationStatusType::Living
                || keeper.relation == RelationType::Enemy
            {
                return None;
            }
            let neutrals: Vec<CivilizationId> = field
                .neighbours([0, 0, 0])
                .into_iter()
                .filter(|neighbour| neighbour.relation == RelationType::Neutral)
                .map(|neighbour| neighbour.id)
                .collect();
            (neutrals.len() >= 2).then(|| (keeper.id, neutrals[0], neutrals[1]))
        })
        .expect("a seed in [0, 256) holds a keeper with two Neutral neighbours");

    let root = tempfile::tempdir().unwrap();
    let (mut world, _player) = armed_session(root.path());
    frame(&mut world);
    frame(&mut world);
    run_until_idle(&mut world);

    let now = 500.0;
    let station = GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_0_0_0_station", 0);
    world.insert_resource(WorldClock { play_seconds: now });
    world
        .resource_mut::<Chart>()
        .find_station(&station, false, false, Some(keeper), 120.0);
    {
        let mut relations = world.resource_mut::<CivilizationRelations>();
        relations.set(
            warring,
            seeded_relation(&warring),
            RelationType::Enemy,
            300.0,
        );
        assert!(apply_offence(&mut relations, warring, 420.0).is_empty());
        assert!(apply_offence(&mut relations, keeper, 450.0).is_empty());
        relations.provoke(provoked, seeded_relation(&provoked), 480.0);
    }
    // Met by a found station alone, with no record to carry it.
    let found = CivilizationId {
        world_seed: keeper.world_seed,
        node: [9, 9, 9],
    };
    world.resource_mut::<CivilizationRelations>().meet(found);
    let civilizations = [keeper, warring, provoked];
    let read = |world: &World, at: f64| {
        let relations = world.resource::<CivilizationRelations>();
        civilizations
            .iter()
            .map(|civilization| civilization_relation(relations, civilization, at))
            .collect::<Vec<_>>()
    };
    let before = read(&world, now);
    let offences = |world: &World, civilization: &CivilizationId| {
        world
            .resource::<CivilizationRelations>()
            .record(civilization)
            .map_or(0, |record| record.offences.len())
    };
    assert_eq!(
        offences(&world, &keeper),
        1,
        "the keeper's offence is recorded"
    );
    assert_eq!(before[1].table, RelationType::Enemy);
    assert_eq!(
        offences(&world, &warring),
        1,
        "the war's offence is recorded"
    );
    assert!(before[1].decay_left.is_some(), "the war's decay is running");
    assert!(
        before[2].provoked_left.is_some(),
        "the provocation is running"
    );
    let saved_relations = world.resource::<CivilizationRelations>().clone();
    let saved_chart = world.resource::<Chart>().clone();

    world
        .resource_mut::<WorldSaveSession>()
        .request_leave()
        .expect("no leave save is live");
    run_until_idle(&mut world);
    assert_eq!(
        world.resource::<WorldSaveSession>().status(),
        &WorldSaveStatus::Saved { generation: 2 }
    );
    let digest = world.resource::<LoadedSectionPacks>().digest.0;
    world.remove_resource::<WorldSaveSession>();

    let mut resumed = load(root.path(), digest);
    assert_eq!(
        *resumed.resource::<WorldClock>(),
        WorldClock { play_seconds: now },
        "the Load resumes the saved clock"
    );
    assert_eq!(
        *resumed.resource::<CivilizationRelations>(),
        saved_relations,
        "the Load restores the whole relation table"
    );
    assert_eq!(
        resumed
            .resource::<CivilizationRelations>()
            .met()
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>(),
        [keeper, warring, provoked, found].into_iter().collect(),
        "the Load restores every civilization met, a record or not"
    );
    assert_eq!(
        resumed.resource::<Chart>().stations(),
        saved_chart.stations(),
        "the Load restores the charted stations and their keepers"
    );
    assert_eq!(
        read(&resumed, now),
        before,
        "every relation reads as before the save"
    );

    // The times keep running from the saved clock: both worlds a minute on
    // read the same, a minute less.
    let later = now + 60.0;
    world.insert_resource(WorldClock {
        play_seconds: later,
    });
    resumed.insert_resource(WorldClock {
        play_seconds: later,
    });
    let after = read(&resumed, later);
    assert_eq!(read(&resumed, later), read(&world, later));
    assert_eq!(
        after[1].decay_left,
        before[1].decay_left.map(|left| left - 60.0),
        "the war's decay runs on from the saved clock"
    );
    assert_eq!(
        after[2].provoked_left,
        before[2].provoked_left.map(|left| left - 60.0),
        "the provocation runs on from the saved clock"
    );
}

/// A ship's pending station visit is written with the world and comes back
/// on a Load under the same id. A visit at a station the save lacks, a visit
/// bound after the saved clock,
/// a visit job its visit never posted, and a state without the visit table (a save of an earlier build under the
/// same format) are saves the Load refuses.
#[test]
fn a_pending_station_visit_resumes_and_a_bad_station_clock_or_layout_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Session").unwrap();
    drop(lock);
    let coord = SectorCoord::new(3, 0, 0);
    let ship = GeneratedBodyId::new(coord, "cluster_3_0_0_hull", 0);
    let station = GeneratedBodyId::new(coord, "cluster_3_0_0_station", 0);
    let mut station_visits = StationVisits::default();
    let id = station_visits
        .bind(ship.clone(), station.clone(), 100.0)
        .unwrap();
    // Held bodies: a pending visit binds the ids, not the bodies' state.
    let ledger = |bodies: &[FrozenBodyType]| -> FrozenSectors {
        let transform = ron::to_string(&Transform::IDENTITY).unwrap();
        let entries: Vec<String> = bodies
            .iter()
            .map(|body| {
                let id = match body {
                    FrozenBodyType::PendingShip(ship) => ship.id.to_string(),
                    FrozenBodyType::PendingStation(station) => station.id.to_string(),
                    _ => unreachable!("the fixture holds bodies back only"),
                };
                format!(
                    "(id: Some({}), name: None, transform: {transform}, visibility: None, \
                     motion: None, body: {}, frozen_at: 0.0)",
                    ron::to_string(&id).unwrap(),
                    ron::to_string(body).unwrap()
                )
            })
            .collect();
        ron::from_str(&format!(
            "{{{}: Visited((cluster_types: [], planets: [], bodies: [{}]))}}",
            ron::to_string(&coord).unwrap(),
            entries.join(", ")
        ))
        .unwrap()
    };
    let held_ship =
        FrozenBodyType::PendingShip(Box::new(crate::test_support::held_ship(ship.clone())));
    let held_station = FrozenBodyType::PendingStation(Box::new(crate::test_support::held_station(
        station.clone(),
    )));
    let saved = |generation: u64, bodies: &[FrozenBodyType], play_seconds: f64| WorldSaveState {
        sectors: ledger(bodies),
        station_visits: station_visits.clone(),
        clock: WorldClock { play_seconds },
        ..state(generation, 750)
    };
    let open = || open_world(root.path(), "session", &content(7)).map(|_| ());

    write_world(
        &folder,
        &header("Session", 1),
        &saved(1, &[held_ship.clone(), held_station.clone()], 200.0),
    )
    .unwrap();
    let resumed = load(root.path(), 7);
    let visits = resumed.resource::<StationVisits>();
    assert_eq!(*visits, station_visits, "the Load restored the visit table");
    assert_eq!(
        visits.pending(&ship).map(|visit| &visit.id),
        Some(&id),
        "the visit resumed under its id"
    );
    drop(resumed);

    write_world(
        &folder,
        &header("Session", 2),
        &saved(2, std::slice::from_ref(&held_ship), 200.0),
    )
    .unwrap();
    assert_eq!(
        open(),
        Err(WorldRefusal::Unreadable(format!(
            "state.2.ron: the station visit '{id}' is pending at '{station}', which is no saved \
             station"
        ))),
        "a visit at a station the save lacks"
    );

    write_world(
        &folder,
        &header("Session", 3),
        &saved(3, &[held_ship.clone(), held_station.clone()], 50.0),
    )
    .unwrap();
    let refused = open();
    assert!(
        matches!(refused, Err(WorldRefusal::Unreadable(ref reason)) if reason.contains("bound at")),
        "a visit bound after the saved clock: {refused:?}"
    );

    let empty = WorldSaveState {
        station_visits: StationVisits::default(),
        ..saved(6, &[], 200.0)
    };
    write_world(&folder, &header("Session", 6), &empty).unwrap();
    let text = std::fs::read_to_string(root.path().join("session/state.6.ron")).unwrap();
    let table = "station_visits:(ships:{}),";
    assert_eq!(text.matches(table).count(), 1, "the table is written once");
    std::fs::write(
        root.path().join("session/state.6.ron"),
        text.replace(table, ""),
    )
    .unwrap();
    let refused = open();
    assert!(
        matches!(
            refused,
            Err(WorldRefusal::Unreadable(ref reason))
                if reason.starts_with(&format!(
                    "state.6.ron does not match the {WORLD_SAVE_VERSION} layout of this build"
                )) && reason.contains("station_visits")
        ),
        "a state of an earlier build: {refused:?}"
    );
}

/// A standing hail offer and its live encounter are written with a save and
/// come back on a Load; a live record whose body the save lacks and a state
/// with no encounter record are refused, and one under a design the loaded
/// content lacks is refused as a missing encounter design, save untouched.
#[test]
fn a_pending_hail_offer_and_its_live_encounter_resume_and_a_bad_record_is_refused() {
    use nova_gameplay::prelude::{
        plan_hail_offer, EncounterDesign, EncounterLive, EncounterOffer, EncounterPlayerType,
        EncounterType, HailJobType,
    };

    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Session").unwrap();
    drop(lock);
    let coord = SectorCoord::new(3, 0, 0);
    let caller = GeneratedBodyId::new(coord, "encounter_2_caller", 0);
    let designs_ = GameEncounters::new([EncounterDesign {
        id: "fixture/hail".into(),
        weight: 1,
        player: EncounterPlayerType::Any,
        kind: EncounterType::Hail {
            job: HailJobType::Distress,
            line: "Mayday.".to_string(),
        },
    }]);
    let job = plan_hail_offer(42, HailJobType::Distress, &caller, 2, 6_000, 0.5, &items())
        .expect("a distress hail needs no item");
    let encounters = Encounters {
        fired: 3,
        travel_seconds: 12.5,
        offer: Some(EncounterOffer {
            job,
            expires_at: 450.0,
        }),
        live: Some(EncounterLive {
            design: "fixture/hail".into(),
            name: "Vell civilian".to_string(),
            bodies: vec![caller.clone()],
            started_at: 150.0,
        }),
        retry_seconds: 2.5,
        look_seconds: 0.75,
    };
    // A held body: the record binds the id, not the hull's state.
    let ledger = |ids: &[&GeneratedBodyId]| -> FrozenSectors {
        let transform = ron::to_string(&Transform::IDENTITY).unwrap();
        let entries: Vec<String> = ids
            .iter()
            .map(|id| {
                let body = FrozenBodyType::PendingShip(Box::new(crate::test_support::held_ship(
                    (*id).clone(),
                )));
                format!(
                    "(id: Some({}), name: None, transform: {transform}, visibility: None, \
                     motion: None, body: {}, frozen_at: 0.0)",
                    ron::to_string(&id.to_string()).unwrap(),
                    ron::to_string(&body).unwrap()
                )
            })
            .collect();
        ron::from_str(&format!(
            "{{{}: Visited((cluster_types: [], planets: [], bodies: [{}]))}}",
            ron::to_string(&coord).unwrap(),
            entries.join(", ")
        ))
        .unwrap()
    };
    let saved =
        |generation: u64, ids: &[&GeneratedBodyId], encounters: &Encounters| WorldSaveState {
            sectors: ledger(ids),
            encounters: encounters.clone(),
            clock: WorldClock {
                play_seconds: 200.0,
            },
            ..state(generation, 750)
        };
    let open = |designs_: &GameEncounters| {
        open_world(
            root.path(),
            "session",
            &SaveContent {
                encounters: designs_.clone(),
                ..content(7)
            },
        )
    };

    write_world(
        &folder,
        &header("Session", 1),
        &saved(1, &[&caller], &encounters),
    )
    .unwrap();
    let (opened, lock, header_, state_) = open(&designs_).unwrap();
    assert_eq!(state_.encounters, encounters, "the save holds the record");
    let mut app = App::new();
    app.add_plugins(crate::test_support::WorldSaveTestPlugin);
    let mut world = std::mem::take(app.world_mut());
    crate::test_support::arm_save_fixture(&mut world);
    let config = world
        .remove_resource::<WorldConfig<NovaLayeredWorld>>()
        .unwrap();
    resume_world(&mut world, opened, lock, &header_, state_);
    world.insert_resource(config);
    restore_resumed_world(&mut world);
    assert_eq!(
        *world.resource::<Encounters>(),
        encounters,
        "the Load restored the offer and the live encounter"
    );
    drop(world);

    write_world(&folder, &header("Session", 2), &saved(2, &[], &encounters)).unwrap();
    assert_eq!(
        open(&designs_).map(drop),
        Err(WorldRefusal::Unreadable(format!(
            "state.2.ron: the live encounter 'fixture/hail' names the body '{caller}', which is \
             no ship the save holds"
        ))),
        "a live encounter whose body the save lacks"
    );

    assert_eq!(
        read_refs(
            root.path(),
            &saved(3, &[&caller], &encounters),
            &SaveContent {
                encounters: GameEncounters::default(),
                ..content(7)
            },
        ),
        Err(WorldRefusal::Reference(UnresolvedReference {
            family: SavedReferenceType::EncounterDesign,
            id: "fixture/hail".to_string(),
            holder: "the live encounter".to_string(),
        })),
        "a live encounter of a design the loaded content lacks"
    );

    let quiet = saved(4, &[], &Encounters::default());
    write_world(&folder, &header("Session", 4), &quiet).unwrap();
    let text = std::fs::read_to_string(root.path().join("session/state.4.ron")).unwrap();
    let record = "encounters:(fired:0,travel_seconds:0.0,offer:None,live:None,retry_seconds:0.0,\
                  look_seconds:0.0)";
    assert_eq!(
        text.matches(record).count(),
        1,
        "the record is written once"
    );
    // The music record follows it.
    std::fs::write(
        root.path().join("session/state.4.ron"),
        text.replace(&format!("{record},"), ""),
    )
    .unwrap();
    let refused = open(&designs_).map(drop);
    assert!(
        matches!(
            refused,
            Err(WorldRefusal::Unreadable(ref reason)) if reason.contains("encounters")
        ),
        "a state with no encounter record: {refused:?}"
    );
}

/// A fight in progress saves: with one raider of a live ambush destroyed
/// and the other standing, the leave save writes, its record names the
/// raider that stands and no other, and a Load restores that record.
#[test]
fn a_save_in_a_fight_keeps_the_raider_that_stands_and_not_the_one_destroyed() {
    use nova_gameplay::prelude::{
        EncounterDesign, EncounterLive, EncounterPlayerType, EncounterType,
    };

    let root = tempfile::tempdir().unwrap();
    let (mut world, _) = armed_session(root.path());
    let designs_ = GameEncounters::new([EncounterDesign {
        id: "fixture/ambush".into(),
        weight: 1,
        player: EncounterPlayerType::Armed,
        kind: EncounterType::Ambush(nova_gameplay::prelude::EncounterSpawnOverrides::default()),
    }]);
    world.insert_resource(designs_.clone());
    let cell = world
        .spawn((
            SectorRoot(SectorCoord::ORIGIN),
            SectorClusterTypes(Vec::new()),
            SectorPlanetoids(Vec::new()),
        ))
        .id();
    let raiders =
        [0, 1].map(|index| GeneratedBodyId::new(SectorCoord::ORIGIN, "encounter_0_raider", index));
    let [destroyed, _standing] = [&raiders[0], &raiders[1]].map(|id| {
        world
            .spawn((
                spaceship_scenario_object(SpaceshipConfig::default()),
                ShipInventory::default(),
                DamageMarks::default(),
                RcsBudget::default(),
                id.clone(),
                EntityId(id.to_string()),
                Rotation::default(),
                Transform::from_xyz(400.0, 0.0, -120.0),
                ChildOf(cell),
            ))
            .id()
    });
    let fight = Encounters {
        fired: 1,
        live: Some(EncounterLive {
            design: "fixture/ambush".into(),
            name: "Vell raider".to_string(),
            bodies: raiders.to_vec(),
            started_at: 0.0,
        }),
        ..Encounters::default()
    };
    *world.resource_mut::<Encounters>() = fight.clone();
    // The encounter plugin's frame cleanup, which this fixture does not add.
    world
        .resource_mut::<Schedules>()
        .add_systems(Update, crate::encounters::drop_lost_bodies);
    // A destroyed hull leaves the world with its root.
    world.despawn(destroyed);

    let digest = leave_and_save(&mut world);
    let left = Encounters {
        live: Some(EncounterLive {
            bodies: vec![raiders[1].clone()],
            ..fight.live.clone().unwrap()
        }),
        ..fight
    };
    assert_eq!(
        *world.resource::<Encounters>(),
        left,
        "the record names the raider that stands"
    );
    world.remove_resource::<WorldSaveSession>();
    drop(world);

    let (opened, lock, header_, state_) = open_world(
        root.path(),
        "session",
        &SaveContent {
            encounters: designs_.clone(),
            ..content(digest)
        },
    )
    .unwrap();
    assert_eq!(state_.encounters, left, "the save holds the record");
    let mut app = App::new();
    app.add_plugins(crate::test_support::WorldSaveTestPlugin);
    let mut world = std::mem::take(app.world_mut());
    crate::test_support::arm_save_fixture(&mut world);
    let config = world
        .remove_resource::<WorldConfig<NovaLayeredWorld>>()
        .unwrap();
    resume_world(&mut world, opened, lock, &header_, state_);
    world.insert_resource(config);
    restore_resumed_world(&mut world);
    assert_eq!(
        *world.resource::<Encounters>(),
        left,
        "the Load restored the fight with its one raider"
    );
}

/// A recovery and a neutralize that put their own target in the world keep
/// it through a save: the ledger holds the wreck and the raider under the
/// ids the jobs name, and the Load restores both held jobs.
#[test]
fn a_job_s_own_wreck_and_raider_ride_the_save_and_load_with_their_jobs() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, _) = armed_session(root.path());
    let poster = GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_0_0_0_station", 0);
    // The first recovery and the first neutralize a board of the raid mix
    // posts with nothing in its field: each names its own target.
    let offers: Vec<Job> = (0..40)
        .flat_map(|posting| {
            let ids: Vec<JobId> = (0..3)
                .map(|slot| JobId::slot(poster.clone(), slot, posting))
                .collect();
            station_job_offers(
                7,
                &ids,
                &[],
                0.5,
                &items(),
                &crate::test_support::fixture_job_designs(),
                &JobField::default(),
                &job_spawns(),
                &[],
                None,
                nova_gameplay::prelude::JobHullFit::default(),
            )
        })
        .collect();
    let recover = offers
        .iter()
        .find(|job| matches!(job.kind, JobType::Salvage { .. }))
        .expect("the raid mix posts a recovery")
        .clone();
    let neutralize = offers
        .iter()
        .find(|job| matches!(job.kind, JobType::Bounty { .. }))
        .expect("the raid mix posts a neutralize")
        .clone();
    let cell = world
        .spawn((
            SectorRoot(SectorCoord::ORIGIN),
            SectorClusterTypes(Vec::new()),
            SectorPlanetoids(Vec::new()),
        ))
        .id();
    let mut targets = Vec::new();
    for (job, at) in [(&recover, 900.0), (&neutralize, -1_100.0)] {
        assert!(job.spawns_target(), "'{}' names its own target", job.id);
        let id = job.spawned_bodies()[0].clone();
        world.spawn((
            spaceship_scenario_object(SpaceshipConfig::default()),
            ShipInventory::default(),
            DamageMarks::default(),
            RcsBudget::default(),
            id.clone(),
            EntityId(id.to_string()),
            Rotation::default(),
            Transform::from_xyz(at, 0.0, -120.0),
            ChildOf(cell),
        ));
        targets.push(id.to_string());
        world.resource_mut::<Jobs>().accept(job.clone());
    }
    let held = world.resource::<Jobs>().clone();

    let digest = leave_and_save(&mut world);
    world.remove_resource::<WorldSaveSession>();
    drop(world);
    let (opened, lock, header_, state_) =
        open_world(root.path(), "session", &content(digest)).unwrap();
    assert_eq!(state_.jobs, held, "the save holds both jobs");
    let frozen: Vec<String> = state_
        .sectors
        .iter()
        .flat_map(|(_, sector)| sector.bodies())
        .filter_map(|body| body.id().map(str::to_string))
        .filter(|id| targets.contains(id))
        .collect();
    assert_eq!(
        frozen.iter().collect::<BTreeSet<_>>(),
        targets.iter().collect::<BTreeSet<_>>(),
        "the ledger holds the wreck and the raider under the ids the jobs name"
    );

    let mut app = App::new();
    app.add_plugins(crate::test_support::WorldSaveTestPlugin);
    let mut world = std::mem::take(app.world_mut());
    crate::test_support::arm_save_fixture(&mut world);
    let config = world
        .remove_resource::<WorldConfig<NovaLayeredWorld>>()
        .unwrap();
    resume_world(&mut world, opened, lock, &header_, state_);
    world.insert_resource(config);
    restore_resumed_world(&mut world);
    assert_eq!(
        *world.resource::<Jobs>(),
        held,
        "the Load restored the jobs that name the frozen targets"
    );
}

/// A held hail job needs its live encounter: with no record, or a record
/// that does not name the job's caller, the save fails and writes nothing,
/// and a world written that way is refused on open.
#[test]
fn a_held_hail_job_with_no_live_encounter_fails_the_save_and_is_refused_on_open() {
    use nova_gameplay::prelude::{plan_hail_offer, HailJobType};

    let caller = GeneratedBodyId::new(SectorCoord::new(3, 0, 0), "encounter_2_caller", 0);
    let job = plan_hail_offer(42, HailJobType::Distress, &caller, 2, 6_000, 0.5, &items())
        .expect("a distress hail needs no item");
    let mut held = Jobs::default();
    held.accept(job.clone());
    let refusal = format!(
        "the hail job '{}' is held but no live encounter names its caller '{caller}'",
        job.id
    );

    let root = tempfile::tempdir().unwrap();
    let (mut world, _) = armed_session(root.path());
    *world.resource_mut::<Jobs>() = held.clone();
    world
        .resource_mut::<WorldSaveSession>()
        .request_leave()
        .expect("no leave save is live");
    run_until_idle(&mut world);
    assert_eq!(
        world.resource::<WorldSaveSession>().status(),
        &WorldSaveStatus::Failed(refusal.clone()),
        "the save check refuses the job"
    );
    assert!(
        !root.path().join("session/state.1.ron").exists(),
        "a refused save writes no state"
    );
    drop(world);

    let written = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(written.path(), "Session").unwrap();
    drop(lock);
    let saved = WorldSaveState {
        jobs: held,
        ..state(1, 750)
    };
    write_world(&folder, &header("Session", 1), &saved).unwrap();
    assert_eq!(
        open_world(written.path(), "session", &content(7)).map(drop),
        Err(WorldRefusal::Unreadable(format!("state.1.ron: {refusal}"))),
        "a Load refuses the job"
    );
}

/// The role goal's record is written with a leave save and comes back on a
/// Load with both paid steps, by id, and the met stamp. A role whose goal
/// gained a step and changed its order opens the same record: the paid ids
/// still name their steps, and the new step is the current one. A record of
/// an older shape, a step paid twice and a step stamped ahead of the saved
/// clock are saves the Load refuses as unreadable; a paid id the role's
/// goal lacks refuses as a missing goal step. Each refusal leaves the save
/// on disk.
#[test]
fn paid_goal_steps_and_the_met_stamp_survive_a_load_and_a_forged_record_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, _player) = armed_session(root.path());
    frame(&mut world);
    frame(&mut world);
    run_until_idle(&mut world);

    world.insert_resource(WorldClock {
        play_seconds: 200.0,
    });
    let paid = GoalRecord {
        paid: vec![
            GoalPaidStep {
                step: "bounties".into(),
                at: 100.0,
            },
            GoalPaidStep {
                step: "station".into(),
                at: 150.0,
            },
        ],
        hulls_taken: 2,
    };
    *world.resource_mut::<GoalRecord>() = paid.clone();
    world
        .resource_mut::<WorldSaveSession>()
        .request_leave()
        .expect("no leave save is live");
    run_until_idle(&mut world);
    assert_eq!(
        world.resource::<WorldSaveSession>().status(),
        &WorldSaveStatus::Saved { generation: 2 }
    );
    let digest = world.resource::<LoadedSectionPacks>().digest.0;
    world.remove_resource::<WorldSaveSession>();
    let open_with = |root: &Path, roles: &GameStartRoles| {
        open_world(
            root,
            "session",
            &SaveContent {
                roles: roles.clone(),
                ..content(digest)
            },
        )
    };
    let open = |root: &Path| open_with(root, &roles());
    let (_, lock, _, state) = open(root.path()).unwrap();
    assert_eq!(state.goal, paid, "the leave save wrote the record");
    drop(lock);

    let resumed = load(root.path(), digest);
    assert_eq!(
        *resumed.resource::<GoalRecord>(),
        paid,
        "the Load restored the record on the arming frame"
    );
    let steps = |roles: &GameStartRoles| -> Vec<GoalStepDesignId> {
        roles.0[0]
            .goal
            .steps
            .iter()
            .map(|step| step.id.clone())
            .collect()
    };
    assert_eq!(
        resumed.resource::<GoalRecord>().met_at(&steps(&roles())),
        Some(150.0),
        "the fixture role's two steps are paid: the goal is met"
    );
    drop(resumed);

    // The role's goal gains a step before the others and swaps their
    // order: the record opens unchanged, both paid steps stay paid, and
    // the new step is the one the player is on.
    let mut edited = roles();
    let goal = &mut edited.0[0].goal;
    goal.steps.reverse();
    goal.steps.insert(
        0,
        RoleGoalStep {
            id: "patrols".into(),
            job: "base/raider_bounty".into(),
            count: 2,
        },
    );
    let (_, lock, _, state) = open_with(root.path(), &edited).unwrap();
    drop(lock);
    assert_eq!(state.goal, paid, "an edited goal keeps the paid ids");
    assert_eq!(state.goal.current(&steps(&edited)), 0);
    assert_eq!(state.goal.met_at(&steps(&edited)), None);
    assert_eq!(state.goal.paid_at(&"station".into()), Some(150.0));

    let path = root.path().join("session/state.2.ron");
    let text = ron::to_string(&state).unwrap();
    const PAID: &str = r#"paid:[(step:"bounties",at:100.0),(step:"station",at:150.0)]"#;
    assert!(
        text.contains(PAID),
        "the state names the paid steps: {text}"
    );
    let refuse = |forged: String, expected: &str| {
        assert_ne!(forged, text);
        std::fs::write(&path, &forged).unwrap();
        let refused = open(root.path());
        assert!(
            matches!(refused, Err(WorldRefusal::Unreadable(ref reason)) if reason.contains(expected)),
            "expected a refusal naming {expected:?}: {refused:?}"
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), forged);
    };

    // Records of the shapes that kept one met stamp or stamps by position
    // are refused, not migrated.
    refuse(text.replace(PAID, "met_at:Some(150.0)"), "met_at");
    refuse(text.replace(PAID, "paid_at:[100.0,150.0]"), "paid_at");
    // The removed role step leaves a paid id no step of the goal has: a
    // missing goal step, by its record, in preview and open alike, and the
    // committed pair stays as written.
    let forged = text.replace(r#"step:"station""#, r#"step:"outpost""#);
    std::fs::write(&path, &forged).unwrap();
    let header_path = root.path().join("session/world.ron");
    let header_bytes = std::fs::read(&header_path).unwrap();
    let missing = Err(WorldRefusal::Reference(UnresolvedReference {
        family: SavedReferenceType::GoalStep,
        id: "outpost".to_string(),
        holder: format!("the goal record of role '{FIXTURE_ROLE_ID}'"),
    }));
    let preview = check_world(
        root.path(),
        "session",
        &SaveContent {
            roles: roles(),
            ..content(digest)
        },
    );
    assert_eq!(preview, missing, "preview");
    assert_eq!(open(root.path()).map(drop), missing, "open");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), forged);
    assert_eq!(std::fs::read(&header_path).unwrap(), header_bytes);
    // One step paid twice is a second reward no session paid.
    refuse(
        text.replace(r#"step:"station""#, r#"step:"bounties""#),
        "the goal record pays the step 'bounties' twice",
    );
    // A step stamped after the saved clock is one no session wrote.
    refuse(
        text.replace("at:150.0", "at:250.0"),
        "goal step 'station' is stamped paid at 250",
    );
}

/// A station's slot postings and their offers are written with a leave
/// save and come back on a Load; a held job behind its slot's posting opens,
/// as a held job outlives its offer's window and its slot's renewal; a
/// posted offer naming an item the catalog lacks is a save the Load refuses.
#[test]
fn a_saved_posting_record_resumes_with_its_offers_and_a_held_job_outlives_its_slot() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, _player) = armed_session(root.path());
    frame(&mut world);
    frame(&mut world);
    run_until_idle(&mut world);

    let poster = GeneratedBodyId::new(SectorCoord::new(1, 0, 0), "cluster_1_0_0_station", 0);
    let draw = |posting: u32, slots: &[u32], standing: &[Job]| {
        let ids: Vec<JobId> = slots
            .iter()
            .map(|&slot| JobId::slot(poster.clone(), slot, posting))
            .collect();
        station_job_offers(
            7,
            &ids,
            &[],
            0.0,
            &items(),
            &crate::test_support::fixture_job_designs(),
            &JobField::default(),
            &job_spawns(),
            standing,
            None,
            nova_gameplay::prelude::JobHullFit::default(),
        )
    };
    let offers = draw(0, &[0, 1, 2], &[]);
    // A procurement: it is held with no body or leg of its own in the world.
    let held_slot = offers
        .iter()
        .position(|job| matches!(job.kind, JobType::Delivery { .. }))
        .expect("the trade mix posts a procurement on this board");
    let held = offers[held_slot].clone();
    world.insert_resource(WorldClock {
        play_seconds: 200.0,
    });
    world
        .resource_mut::<JobPostings>()
        .post(offers.clone(), 50.0);
    world.resource_mut::<Jobs>().accept(held.clone());
    world
        .resource_mut::<WorldSaveSession>()
        .request_leave()
        .expect("no leave save is live");
    run_until_idle(&mut world);
    assert_eq!(
        world.resource::<WorldSaveSession>().status(),
        &WorldSaveStatus::Saved { generation: 2 }
    );
    let digest = world.resource::<LoadedSectionPacks>().digest.0;
    let postings = world.resource::<JobPostings>().clone();
    world.remove_resource::<WorldSaveSession>();
    let (_, lock, _, state) = open_world(root.path(), "session", &content(digest)).unwrap();
    assert_eq!(
        state.postings, postings,
        "the leave save wrote the postings"
    );
    let saved: Vec<&Job> = state
        .postings
        .board(&poster)
        .expect("the save holds the poster's board")
        .iter()
        .map(|slot| &slot.offer)
        .collect();
    assert_eq!(
        saved,
        offers.iter().collect::<Vec<_>>(),
        "the save holds each offer as posted"
    );
    drop(lock);

    let resumed = load(root.path(), digest);
    assert_eq!(
        *resumed.resource::<JobPostings>(),
        postings,
        "the Load restored the postings on the arming frame"
    );
    assert!(
        resumed.resource::<Jobs>().holds(&held.id),
        "the Load restored the held job"
    );
    drop(resumed);

    let write = |state: &WorldSaveState| {
        let text = ron::to_string(state).unwrap();
        std::fs::write(root.path().join("session/state.2.ron"), text).unwrap();
        open_world(root.path(), "session", &content(digest))
    };
    let mut state = state;
    let board = state.postings.clone();
    let standing: Vec<Job> = offers
        .iter()
        .filter(|job| job.id != held.id)
        .cloned()
        .collect();
    state
        .postings
        .post(draw(1, &[held_slot as u32], &standing), 100.0);
    let (_, lock, _, opened) = write(&state).unwrap_or_else(|refusal| {
        panic!("a held job behind its slot's posting opens: {refusal:?}")
    });
    assert!(opened.jobs.holds(&held.id));
    assert!(opened.postings.slot(&held.id).is_none());
    drop(lock);

    let offer = board.board(&poster).unwrap()[0].offer.clone();
    state.postings = JobPostings::default();
    state.postings.post(
        std::iter::once(Job {
            job_id: None,
            item_ask_cr: 0,
            target_sections: 0,
            kind: JobType::Delivery {
                item: ItemDesignId::from("Unobtainium"),
                count: 2,
            },
            ..offer
        })
        .chain(
            board.board(&poster).unwrap()[1..]
                .iter()
                .map(|slot| slot.offer.clone()),
        )
        .collect(),
        50.0,
    );
    assert_eq!(
        write(&state).map(|_| ()),
        Err(WorldRefusal::Reference(UnresolvedReference {
            family: SavedReferenceType::Item,
            id: "Unobtainium".to_string(),
            holder: "a posted offer".to_string(),
        })),
        "a posted offer naming an unknown item refuses the save"
    );
}

/// A scenario's postings are written with a leave save and come back on a
/// Load, the open one and the held one. A record with none writes no
/// `scenario` field and reads without one, so a save written before
/// scenarios could post opens as it did. A scenario posting naming an item
/// the catalog lacks is a save the Load refuses.
#[test]
fn a_scenario_posting_is_saved_and_a_load_restores_it_and_a_save_without_one_reads_as_before() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, _player) = armed_session(root.path());
    frame(&mut world);
    frame(&mut world);
    run_until_idle(&mut world);

    let poster = GeneratedBodyId::new(SectorCoord::new(1, 0, 0), "cluster_1_0_0_station", 0);
    let job = |key: &str, item: &str| Job {
        job_id: None,
        item_ask_cr: 0,
        target_sections: 0,
        id: JobId::scenario(poster.clone(), key),
        kind: JobType::Delivery {
            item: ItemDesignId::from(item),
            count: 2,
        },
        target: poster.clone(),
        leg_m: 0,
        threat: 0,
        reward: nova_gameplay::prelude::JobReward::flat(40),
    };
    let (open, held) = (job("open", "base/IronOre"), job("held", "base/IronOre"));
    world.insert_resource(WorldClock {
        play_seconds: 200.0,
    });
    for offer in [&open, &held] {
        world
            .resource_mut::<JobPostings>()
            .post_scenario(offer.clone(), 50.0);
    }
    world.resource_mut::<Jobs>().accept(held.clone());
    world
        .resource_mut::<WorldSaveSession>()
        .request_leave()
        .expect("no leave save is live");
    run_until_idle(&mut world);
    assert_eq!(
        world.resource::<WorldSaveSession>().status(),
        &WorldSaveStatus::Saved { generation: 2 }
    );
    let digest = world.resource::<LoadedSectionPacks>().digest.0;
    let postings = world.resource::<JobPostings>().clone();
    world.remove_resource::<WorldSaveSession>();
    let open_saved = || open_world(root.path(), "session", &content(digest));
    let (_, lock, _, state) = open_saved().unwrap();
    assert_eq!(
        state.postings, postings,
        "the leave save wrote the postings"
    );
    assert!(state.postings.scenario_posting(&open.id).is_some());
    assert!(state.postings.scenario_posting(&held.id).is_some());
    drop(lock);

    let resumed = load(root.path(), digest);
    assert_eq!(
        *resumed.resource::<JobPostings>(),
        postings,
        "the Load restored the postings on the arming frame"
    );
    assert!(resumed.resource::<Jobs>().holds(&held.id));
    drop(resumed);

    let none = JobPostings::default();
    let written = ron::to_string(&none).unwrap();
    assert!(
        !written.contains("scenario"),
        "a record with no scenario posting writes the fields it always wrote: {written}"
    );
    assert_eq!(
        ron::from_str::<JobPostings>("(boards:{})").unwrap(),
        none,
        "a record written before scenarios could post reads"
    );

    let mut state = state;
    state.postings = JobPostings::default();
    state
        .postings
        .post_scenario(job("open", "Unobtainium"), 50.0);
    let text = ron::to_string(&state).unwrap();
    std::fs::write(root.path().join("session/state.2.ron"), text).unwrap();
    assert_eq!(
        open_saved().map(|_| ()),
        Err(WorldRefusal::Reference(UnresolvedReference {
            family: SavedReferenceType::Item,
            id: "Unobtainium".to_string(),
            holder: "a posted offer".to_string(),
        })),
        "a scenario posting naming an unknown item refuses the save"
    );
}

/// A dropped job's id outlives the save, so the posting it retired is never
/// offered again.
#[test]
fn a_dropped_job_id_is_saved_and_load_restores_it() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, _player) = armed_session(root.path());
    frame(&mut world);
    frame(&mut world);
    run_until_idle(&mut world);

    let poster = GeneratedBodyId::new(SectorCoord::new(1, 0, 0), "cluster_1_0_0_station", 0);
    let draw = |posting: u32, slots: &[u32], standing: &[Job]| {
        let ids: Vec<JobId> = slots
            .iter()
            .map(|&slot| JobId::slot(poster.clone(), slot, posting))
            .collect();
        station_job_offers(
            7,
            &ids,
            &[],
            0.0,
            &items(),
            &crate::test_support::fixture_job_designs(),
            &JobField::default(),
            &job_spawns(),
            standing,
            None,
            nova_gameplay::prelude::JobHullFit::default(),
        )
    };
    let offers = draw(0, &[0, 1, 2], &[]);
    let held = offers[1].clone();
    world.insert_resource(WorldClock {
        play_seconds: 200.0,
    });
    world
        .resource_mut::<JobPostings>()
        .post(offers.clone(), 50.0);
    world.resource_mut::<Jobs>().accept(held.clone());
    world.resource_mut::<Jobs>().drop(&held.id);
    assert!(world.resource::<Jobs>().is_dropped(&held.id));
    assert!(!world.resource::<Jobs>().holds(&held.id));
    world
        .resource_mut::<WorldSaveSession>()
        .request_leave()
        .expect("no leave save is live");
    run_until_idle(&mut world);
    assert_eq!(
        world.resource::<WorldSaveSession>().status(),
        &WorldSaveStatus::Saved { generation: 2 }
    );
    let digest = world.resource::<LoadedSectionPacks>().digest.0;
    world.remove_resource::<WorldSaveSession>();
    let (_, lock, _, state) = open_world(root.path(), "session", &content(digest)).unwrap();
    assert!(
        state.jobs.is_dropped(&held.id),
        "the leave save wrote the dropped id"
    );
    assert!(
        !state.jobs.holds(&held.id),
        "the save no longer holds the dropped job"
    );
    drop(lock);

    let resumed = load(root.path(), digest);
    assert!(
        resumed.resource::<Jobs>().is_dropped(&held.id),
        "the Load restored the dropped id on the arming frame"
    );
    drop(resumed);
}

/// The jobs the world under `root` saved.
fn saved_jobs(root: &Path, digest: u64) -> Jobs {
    let (_, _lock, _, state) = open_world(root, "session", &content(digest)).unwrap();
    state.jobs
}

/// The units a held recovery took off its wreck ride the save: the Load
/// restores the count exactly, and a save of the loaded world writes it
/// again.
#[test]
fn a_recovery_s_taken_count_is_saved_and_a_load_restores_it_exactly() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, _) = armed_session(root.path());
    run_until_idle(&mut world);
    let poster = GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_0_0_0_station", 0);
    // The first recovery a board of the raid mix posts with nothing in its
    // field names its own wreck.
    let recover = (0..40)
        .flat_map(|posting| {
            let ids: Vec<JobId> = (0..3)
                .map(|slot| JobId::slot(poster.clone(), slot, posting))
                .collect();
            station_job_offers(
                7,
                &ids,
                &[],
                0.5,
                &items(),
                &crate::test_support::fixture_job_designs(),
                &JobField::default(),
                &job_spawns(),
                &[],
                None,
                nova_gameplay::prelude::JobHullFit::default(),
            )
        })
        .find(|job| matches!(job.kind, JobType::Salvage { .. }))
        .expect("the raid mix posts a recovery");
    let cell = world
        .spawn((
            SectorRoot(SectorCoord::ORIGIN),
            SectorClusterTypes(Vec::new()),
            SectorPlanetoids(Vec::new()),
        ))
        .id();
    let wreck = recover.spawned_bodies()[0].clone();
    world
        .spawn((
            spaceship_scenario_object(SpaceshipConfig::default()),
            ShipInventory::default(),
            DamageMarks::default(),
            RcsBudget::default(),
            wreck.clone(),
            EntityId(wreck.to_string()),
            Rotation::default(),
            Transform::from_xyz(900.0, 0.0, -120.0),
            ChildOf(cell),
        ))
        // The fixture streams no cell, so the Load never thaws the wreck: it
        // draws no eased pose the save would wait to put back.
        .remove::<(
            bevy_transform_interpolation::TranslationEasingState,
            bevy_transform_interpolation::RotationEasingState,
        )>();
    {
        let mut jobs = world.resource_mut::<Jobs>();
        jobs.accept(recover.clone());
        jobs.count_wreck_transfer(
            &recover.id,
            nova_gameplay::prelude::ItemTransferType::Take,
            2,
        );
    }
    let held = world.resource::<Jobs>().clone();
    assert_eq!(held.taken(&recover.id), 2);

    let digest = leave_and_save(&mut world);
    drop(world);
    assert_eq!(
        saved_jobs(root.path(), digest),
        held,
        "the save holds the taken count"
    );

    let mut world = load(root.path(), digest);
    assert_eq!(
        *world.resource::<Jobs>(),
        held,
        "the Load restores the taken count exactly"
    );
    // The resume holds the saved cell's transients until its root stands.
    world.spawn((
        SectorRoot(SectorCoord::ORIGIN),
        SectorClusterTypes(Vec::new()),
        SectorPlanetoids(Vec::new()),
    ));
    frame(&mut world);
    let digest = leave_and_save(&mut world);
    drop(world);
    assert_eq!(
        saved_jobs(root.path(), digest),
        held,
        "a save of the loaded world writes the same count"
    );
}

/// Once the world it armed with arms again from the seed - disarmed and
/// re-armed, or its scenario reloaded under the same config - the session
/// never writes: a crossing after the re-arm leaves the last good save as it
/// was, and a leave fails visibly.
#[test]
fn a_world_that_disarms_and_rearms_never_overwrites_its_save() {
    for scenario_reload in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let (mut world, player) = armed_session(root.path());
        run_until_idle(&mut world);
        assert_eq!(
            world.resource::<WorldSaveSession>().status(),
            &WorldSaveStatus::Saved { generation: 1 }
        );
        let saved = std::fs::read(root.path().join("session/state.1.ron")).unwrap();

        world.entity_mut(player).insert(ShipCredits(410));
        if scenario_reload {
            world.resource_mut::<CurrentScenario>().set_changed();
        } else {
            let config = world
                .remove_resource::<WorldConfig<NovaLayeredWorld>>()
                .unwrap();
            frame(&mut world);
            world.insert_resource(config);
        }
        world.insert_resource(CurrentSector(SectorCoord::ORIGIN.offset(1, 0, 0)));
        for _ in 0..10 {
            frame(&mut world);
        }
        assert!(world.resource::<WorldSaveSession>().is_idle());
        assert_eq!(
            std::fs::read(root.path().join("session/state.1.ron")).unwrap(),
            saved,
            "scenario reload: {scenario_reload}"
        );
        assert_eq!(
            files(&root.path().join("session")),
            ["state.1.ron", "world.lock", "world.ron"]
        );

        world
            .resource_mut::<WorldSaveSession>()
            .request_leave()
            .expect("no leave save is live");
        run_until_idle(&mut world);
        assert!(matches!(
            world.resource::<WorldSaveSession>().status(),
            WorldSaveStatus::Failed(_)
        ));
        let digest = world.resource::<LoadedSectionPacks>().digest.0;
        world.remove_resource::<WorldSaveSession>();
        let (_, _lock, header, _) = open_world(root.path(), "session", &content(digest)).unwrap();
        assert_eq!((header.generation, header.credits), (1, 300));
    }
}

/// A New Game that starts in the sector the last world ended in never changes
/// `CurrentSector`, and its first armed frame still saves it.
#[test]
fn a_new_world_in_the_last_worlds_sector_wants_its_first_save() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, _) = armed_session(root.path());
    run_until_idle(&mut world);
    assert_eq!(
        world.resource::<WorldSaveSession>().status(),
        &WorldSaveStatus::Saved { generation: 1 }
    );

    // Back to Main Menu ends the session and the world; `CurrentSector` stays.
    world.remove_resource::<WorldSaveSession>();
    let config = world
        .remove_resource::<WorldConfig<NovaLayeredWorld>>()
        .unwrap();
    frame(&mut world);
    let sector = world.resource::<CurrentSector>().0;

    let (folder, lock) = create_world(root.path(), "Second").unwrap();
    world.insert_resource(WorldSaveSession::created(
        folder,
        lock,
        "Second".to_string(),
        42,
        FIXTURE_ROLE_ID.into(),
    ));
    world.insert_resource(config);
    run_until_idle(&mut world);
    assert_eq!(world.resource::<CurrentSector>().0, sector);
    assert_eq!(
        world.resource::<WorldSaveSession>().status(),
        &WorldSaveStatus::Saved { generation: 1 }
    );
    assert_eq!(
        files(&root.path().join("second")),
        ["state.1.ron", "world.lock", "world.ron"]
    );
}

/// With no player ship there is nothing to save: a crossing writes nothing
/// and keeps the status, and a leave goes idle FAILED, never saved.
#[test]
fn with_no_player_a_crossing_writes_nothing_and_a_leave_fails() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, player) = armed_session(root.path());
    world.entity_mut(player).despawn();
    run_until_idle(&mut world);
    assert_eq!(
        world.resource::<WorldSaveSession>().status(),
        &WorldSaveStatus::Unsaved
    );
    assert_eq!(files(&root.path().join("session")), ["world.lock"]);

    world
        .resource_mut::<WorldSaveSession>()
        .request_leave()
        .expect("no leave save is live");
    run_until_idle(&mut world);
    assert!(matches!(
        world.resource::<WorldSaveSession>().status(),
        WorldSaveStatus::Failed(_)
    ));
    assert_eq!(files(&root.path().join("session")), ["world.lock"]);
}

/// A leave save waits for a body that cannot freeze yet, counting only the
/// frames on which virtual time advanced, and fails visibly past the bound.
#[test]
fn a_leave_save_that_never_settles_fails_at_the_bound() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, player) = armed_session(root.path());
    run_until_idle(&mut world);
    world.entity_mut(player).insert(IntegrityDestroyMarker);
    world
        .resource_mut::<WorldSaveSession>()
        .request_leave()
        .expect("no leave save is live");
    let advance = |world: &mut World, by: Duration| {
        world.resource_mut::<Time<Virtual>>().advance_by(by);
        frame(world);
    };
    for _ in 0..100 {
        advance(&mut world, Duration::ZERO);
    }
    for _ in 0..600 {
        advance(&mut world, Duration::from_millis(16));
    }
    assert!(matches!(
        world.resource::<WorldSaveSession>().status(),
        WorldSaveStatus::Waiting(_)
    ));
    advance(&mut world, Duration::from_millis(16));
    let session = world.resource::<WorldSaveSession>();
    assert!(session.is_idle());
    let WorldSaveStatus::Failed(reason) = session.status() else {
        panic!(
            "the 601st advancing frame fails the save, not {:?}",
            session.status()
        );
    };
    assert!(reason.contains("did not settle"), "{reason}");
    assert_eq!(
        files(&root.path().join("session")),
        ["state.1.ron", "world.lock", "world.ron"],
        "the last good save is untouched"
    );
}

/// A wanted save waits for a player camera, then writes its solved pose once
/// the controller has produced one.
#[test]
fn a_save_waits_visibly_until_the_player_camera_is_ready() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, _) = armed_session(root.path());
    let camera = {
        let mut cameras = world.query_filtered::<Entity, With<SpaceshipCameraController>>();
        cameras.single(&world).expect("fixture camera")
    };
    world.entity_mut(camera).despawn();

    frame(&mut world);
    let WorldSaveStatus::Waiting(reason) = world.resource::<WorldSaveSession>().status() else {
        panic!(
            "a missing camera must wait, got {:?}",
            world.resource::<WorldSaveSession>().status()
        );
    };
    assert!(reason.contains("player camera"), "{reason}");
    assert_eq!(files(&root.path().join("session")), ["world.lock"]);

    let normal_steer = Quat::from_rotation_y(0.6);
    let free_look = Quat::from_rotation_x(-0.3);
    let turret_look = Quat::from_rotation_y(-1.1);
    let camera = world
        .spawn(SpaceshipCameraController)
        .with_child((
            SpaceshipCameraInputMarker,
            SpaceshipCameraNormalInputMarker,
            PointRotationOutput(normal_steer),
        ))
        .with_child((
            SpaceshipCameraInputMarker,
            SpaceshipCameraFreeLookInputMarker,
            PointRotationOutput(free_look),
        ))
        .with_child((
            SpaceshipCameraInputMarker,
            SpaceshipCameraTurretInputMarker,
            PointRotationOutput(turret_look),
        ))
        .id();
    frame(&mut world);
    let camera_transform = *world
        .get::<Transform>(camera)
        .expect("solved camera transform");
    let expected_view = CameraView {
        anchor: camera_transform.translation,
        steer: normal_steer,
        free_look,
        turret: turret_look,
        zoom: world.resource::<ChaseZoom>().manual(),
        speed_fov: 0.0,
        handback: nova_ship::prelude::SavedCameraHandbackType::Inactive,
    };

    run_until_idle(&mut world);
    assert_eq!(
        world.resource::<WorldSaveSession>().status(),
        &WorldSaveStatus::Saved { generation: 1 }
    );
    let digest = world.resource::<LoadedSectionPacks>().digest.0;
    world.remove_resource::<WorldSaveSession>();
    let (_, _lock, _, saved) = open_world(root.path(), "session", &content(digest)).unwrap();
    assert_eq!(saved.player.view, expected_view);
}

/// A turret round in flight, saved with the owner `owner`.
fn round(owner: SavedOwner) -> FrozenRound {
    FrozenRound {
        flight: FrozenRoundFlight {
            translation: Vec3::new(3.0, 0.0, -10.0),
            rotation: Quat::IDENTITY,
            velocity: Vec3::new(0.0, 0.0, -80.0),
            damage: ProjectileDamage {
                amount: 20.0,
                power: 0.0,
                kind: DamageType::Kinetic,
            },
            allegiance: None,
            owner,
            rake: None,
        },
        source: RoundSourceType::Turret { render_mesh: None },
    }
}

/// Spawn a turret round fired by `owner` as a Load spawns one, with 1.5 s
/// left of a 2 s lifetime.
fn spawn_round(world: &mut World, owner: Entity) -> Entity {
    let round = round(SavedOwner::Gone);
    let mut commands = world.commands();
    let entity = thaw_round(&mut commands, &round, owner);
    commands
        .entity(entity)
        .insert(resumed_lifetime(SavedLifetime {
            total: 2.0,
            remaining: 1.5,
        }));
    world.flush();
    entity
}

/// The world saved under `root` with one round in flight from its player,
/// Loaded by [`load`].
fn loaded_with_a_round(root: &Path) -> World {
    let (mut saved, player) = armed_session(root);
    spawn_round(&mut saved, player);
    saved
        .resource_mut::<WorldSaveSession>()
        .request_leave()
        .expect("no leave save is live");
    run_until_idle(&mut saved);
    assert_eq!(
        saved.resource::<WorldSaveSession>().status(),
        &WorldSaveStatus::Saved { generation: 1 }
    );
    let digest = saved.resource::<LoadedSectionPacks>().digest.0;
    drop(saved);
    let world = load(root, digest);
    assert_eq!(
        world.resource::<ResumedTransients>().transients.len(),
        1,
        "the save holds the round"
    );
    world
}

/// The world saved under `root`, Loaded into a fresh fixture whose window is
/// the origin sector alone. It is armed, as on the frame the scenario arms
/// it, and no sector is live.
fn load(root: &Path, digest: u64) -> World {
    load_as(root, digest, &roles())
}

/// [`load`] against the start role catalog `roles`.
fn load_as(root: &Path, digest: u64, roles: &GameStartRoles) -> World {
    load_in(App::new(), root, digest, roles)
}

/// [`load`] in `app`, which may hold the systems a test runs beside the
/// restore.
fn load_in(app: App, root: &Path, digest: u64, roles: &GameStartRoles) -> World {
    load_edited_in(app, root, digest, roles, |_| {})
}

/// [`load_in`], with `edit` applied to the state the open read before the
/// world resumes it: a state the read accepts, then changed in memory.
fn load_edited_in(
    mut app: App,
    root: &Path,
    digest: u64,
    roles: &GameStartRoles,
    edit: impl FnOnce(&mut WorldSaveState),
) -> World {
    app.add_plugins(crate::test_support::WorldSaveTestPlugin);
    let mut world = std::mem::take(app.world_mut());
    crate::test_support::arm_save_fixture(&mut world);
    let mut config = world
        .remove_resource::<WorldConfig<NovaLayeredWorld>>()
        .unwrap();
    config.active_radius = 0;
    let (folder, lock, header, state) = open_world(
        root,
        "session",
        &SaveContent {
            roles: roles.clone(),
            ..content(digest)
        },
    )
    .unwrap();
    let mut state = state;
    edit(&mut state);
    resume_world(&mut world, folder, lock, &header, state);
    world.insert_resource(config);
    restore_resumed_world(&mut world);
    world
}

/// The live turret rounds.
fn rounds(world: &mut World) -> Vec<Entity> {
    world
        .query_filtered::<Entity, With<TurretBulletProjectileMarker>>()
        .iter(world)
        .collect()
}

/// The live torpedoes.
fn torpedoes(world: &mut World) -> Vec<Entity> {
    world
        .query_filtered::<Entity, With<TorpedoProjectileMarker>>()
        .iter(world)
        .collect()
}

/// A torpedo in flight, saved with the owner `owner`, the launching bay
/// `section`, and tracking `target`.
fn torpedo(
    owner: SavedOwner,
    section: Option<SavedSectionRef>,
    target: SavedTorpedoTarget,
) -> FrozenTorpedo {
    FrozenTorpedo {
        fuel: 2.25,
        config: TorpedoSectionConfig::default(),
        owner,
        section,
        translation: Vec3::new(1.0, 0.0, -5.0),
        rotation: Quat::IDENTITY,
        linear: Vec3::new(0.0, 0.0, -40.0),
        angular: Vec3::ZERO,
        allegiance: None,
        arming: TorpedoArming::new(0.5, 50.0, Vec3::ZERO, 0.0),
        cold: None,
        target,
        steering: Vec3::NEG_Z,
        weave: TorpedoWeave::new(0.0, 0.0, Vec3::NEG_Z, 0.0),
        ignited: true,
        controller_health: 10.0,
        thruster_health: 10.0,
        thruster_hum: None,
        thruster_presentation_throttle: None,
    }
}

#[test]
fn an_old_torpedo_record_gets_a_finite_burn() {
    let record = torpedo(SavedOwner::Gone, None, SavedTorpedoTarget::DumbFire);
    let mut old = ron::to_string(&record).unwrap();
    // v0.19.0 stored a cap and damping but never stored a fuel countdown.
    for (field, replacement) in [
        ("fuel:", ""),
        ("acceleration:", "max_speed:350.0,"),
        ("burn_time:", ""),
    ] {
        let start = old.find(field).unwrap();
        let end = start + old[start..].find(',').unwrap() + 1;
        old.replace_range(start..end, replacement);
    }
    old = old.replacen("nav_constant:", "linear_damping:0.8,nav_constant:", 1);
    let restored: FrozenTorpedo = ron::from_str(&old).unwrap();
    assert_eq!(restored.linear, record.linear);
    assert_eq!(restored.fuel, restored.config.torpedo_type.burn_time);
    assert!(restored.fuel.is_finite() && restored.fuel > 0.0);

    let spent = FrozenTorpedo {
        fuel: 0.0,
        ..restored
    };
    let loaded: FrozenTorpedo = ron::from_str(&ron::to_string(&spent).unwrap()).unwrap();
    assert_eq!(loaded.fuel, 0.0, "a saved coast must not restart the motor");
}

/// Spawn a torpedo fired by `owner` from bay `section`, as a Load spawns
/// one, with 3 s left of a 4 s lifetime and no target locked yet. The
/// caller inserts `TorpedoTargetEntity`/`TorpedoTargetChosen` itself for a
/// tracking fixture, the same way a live targeting system would have
/// before the save.
fn spawn_torpedo_fixture(world: &mut World, owner: Entity, section: Option<Entity>) -> Entity {
    let record = torpedo(SavedOwner::Gone, None, SavedTorpedoTarget::Unchosen);
    let mut commands = world.commands();
    let entity = thaw_torpedo(&mut commands, &record, owner, section);
    commands
        .entity(entity)
        .insert(resumed_lifetime(SavedLifetime {
            total: 4.0,
            remaining: 3.0,
        }));
    world.flush();
    entity
}

/// A Load holds the clocks while its window is not the exact desired set,
/// even with as many live sectors as desired ones, and spawns its saved
/// round, with its owner and remaining lifetime, on the frame the set is
/// live. The clocks run from that frame.
#[test]
fn a_load_holds_the_world_until_every_saved_sector_is_live() {
    let root = tempfile::tempdir().unwrap();
    let mut world = loaded_with_a_round(root.path());
    let held = |world: &World| {
        world
            .resource::<ClockFreeze>()
            .is_held_by(FreezeOwner::WorldResume)
            && world.resource::<Time<Virtual>>().is_paused()
    };
    assert!(held(&world), "the Load holds the clocks from the start");
    assert_eq!(
        world.get_resource::<WorldResumeProgress>(),
        Some(&WorldResumeProgress {
            live: 0,
            desired: 0
        }),
        "the Loading screen has a line from the start"
    );

    frame(&mut world);
    assert!(held(&world));
    assert!(rounds(&mut world).is_empty());
    assert_eq!(
        world.get_resource::<WorldResumeProgress>(),
        Some(&WorldResumeProgress {
            live: 0,
            desired: 1
        })
    );

    // One live sector for one desired, but not the desired one.
    world.spawn((
        SectorRoot(SectorCoord::ORIGIN.offset(1, 0, 0)),
        SectorClusterTypes(Vec::new()),
        SectorPlanetoids(Vec::new()),
    ));
    frame(&mut world);
    assert!(
        held(&world),
        "a live count equal to the window is not the window"
    );
    assert!(rounds(&mut world).is_empty());

    world.spawn((
        SectorRoot(SectorCoord::ORIGIN),
        SectorClusterTypes(Vec::new()),
        SectorPlanetoids(Vec::new()),
    ));
    frame(&mut world);
    assert!(!held(&world), "the clocks run once the window is live");
    assert!(world.get_resource::<WorldResumeProgress>().is_none());
    assert!(!world.contains_resource::<ResumedTransients>());
    let [round] = rounds(&mut world)[..] else {
        panic!("the saved round spawns once");
    };
    let player = world
        .query_filtered::<Entity, With<PlayerSpaceshipMarker>>()
        .single(&world)
        .unwrap();
    assert_eq!(
        world.get::<ProjectileOwner>(round).map(|owner| owner.0),
        Some(player),
        "the saved owner id resolves to the live player"
    );
    assert_eq!(
        SavedLifetime::of(&world, round),
        Some(SavedLifetime {
            total: 2.0,
            remaining: 1.5
        })
    );
}

/// The arming frame of a Load wants a save. While the saved round is not
/// back, that save waits and writes nothing, so no save without the round
/// replaces the one with it. After the restore the save writes the round.
#[test]
fn a_load_saves_nothing_until_its_transients_are_back() {
    let root = tempfile::tempdir().unwrap();
    let mut world = loaded_with_a_round(root.path());
    let folder = root.path().join("session");
    let saved = std::fs::read(folder.join("state.1.ron")).unwrap();
    for _ in 0..50 {
        world
            .resource_mut::<Time<Virtual>>()
            .advance_by(Duration::from_millis(16));
        frame(&mut world);
    }
    let WorldSaveStatus::Waiting(reason) = world.resource::<WorldSaveSession>().status() else {
        panic!(
            "the arming save waits, not {:?}",
            world.resource::<WorldSaveSession>().status()
        );
    };
    assert!(reason.contains("still resuming"), "{reason}");
    assert_eq!(files(&folder), ["state.1.ron", "world.lock", "world.ron"]);
    assert_eq!(std::fs::read(folder.join("state.1.ron")).unwrap(), saved);

    world.spawn((
        SectorRoot(SectorCoord::ORIGIN),
        SectorClusterTypes(Vec::new()),
        SectorPlanetoids(Vec::new()),
    ));
    run_until_idle(&mut world);
    assert_eq!(
        world.resource::<WorldSaveSession>().status(),
        &WorldSaveStatus::Saved { generation: 2 }
    );
    let digest = world.resource::<LoadedSectionPacks>().digest.0;
    world.remove_resource::<WorldSaveSession>();
    let (_, _lock, header, state) = open_world(root.path(), "session", &content(digest)).unwrap();
    assert_eq!(header.generation, 2);
    assert_eq!(state.transients.len(), 1, "the new save keeps the round");
}

/// A save waits while a blast resolves and while a torpedo part is at zero
/// health awaiting its destruction markers, and writes once both are done:
/// a raking slug is in the record and the blast and the torpedo are not.
#[test]
fn a_save_waits_out_a_live_blast_and_a_dying_torpedo_part() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, player) = armed_session(root.path());
    run_until_idle(&mut world);
    let folder = root.path().join("session");
    let saved_before_leave = std::fs::read(folder.join("state.1.ron")).unwrap();
    let blast = world
        .spawn((
            nova_blast(3.0, 100.0, DamageType::Explosive),
            Transform::from_xyz(0.0, 0.0, -20.0),
        ))
        .id();
    let slug = spawn_round(&mut world, player);
    world
        .entity_mut(slug)
        .remove::<TurretBulletProjectileMarker>();
    world
        .entity_mut(slug)
        .insert((RailgunSlugProjectileMarker, RoundRake::new(0.5)));
    world
        .resource_mut::<WorldSaveSession>()
        .request_leave()
        .expect("no leave save is live");
    let waiting = |world: &mut World| {
        frame(world);
        match world.resource::<WorldSaveSession>().status() {
            WorldSaveStatus::Waiting(reason) => reason.clone(),
            status => panic!("the save waits, not {status:?}"),
        }
    };

    assert!(waiting(&mut world).contains("a blast is resolving"));
    world.entity_mut(blast).despawn();

    // A controller part at zero, the window before its destruction markers
    // land (see `freeze_torpedo`'s `part_health`), waits the same way.
    let torpedo = spawn_torpedo_fixture(&mut world, player, None);
    let children: Vec<Entity> = world
        .get::<Children>(torpedo)
        .expect("thaw_torpedo spawns a controller and a thruster child")
        .iter()
        .collect();
    let controller = children
        .into_iter()
        .find(|&child| world.get::<TorpedoControllerMarker>(child).is_some())
        .expect("the torpedo has a controller child");
    world.get_mut::<Health>(controller).unwrap().current = 0.0;
    assert!(waiting(&mut world).contains("a torpedo part is being destroyed"));
    assert_eq!(
        files(&folder),
        ["state.1.ron", "world.lock", "world.ron"],
        "no new save while the torpedo part waits"
    );
    assert_eq!(
        std::fs::read(folder.join("state.1.ron")).unwrap(),
        saved_before_leave,
        "the last good save is untouched while the torpedo part waits"
    );
    world.entity_mut(torpedo).despawn();

    run_until_idle(&mut world);
    assert_eq!(
        world.resource::<WorldSaveSession>().status(),
        &WorldSaveStatus::Saved { generation: 2 }
    );
    let digest = world.resource::<LoadedSectionPacks>().digest.0;
    world.remove_resource::<WorldSaveSession>();
    let (_, _lock, _, state) = open_world(root.path(), "session", &content(digest)).unwrap();
    let [FrozenTransient {
        body: FrozenTransientType::Round(round),
        ..
    }] = &state.transients[..]
    else {
        panic!("the record holds the slug alone");
    };
    assert!(matches!(round.source, RoundSourceType::Railgun));
    assert_eq!(
        round.flight.rake.as_ref().map(|rake| rake.radius),
        Some(0.5)
    );
}

/// A section throws a real kinematic damage spark; the save must accept
/// that visual effect without trying to record it.
#[test]
fn a_damage_spark_does_not_fail_the_save() {
    let root = tempfile::tempdir().unwrap();
    let mut app = App::new();
    app.add_plugins(crate::test_support::WorldSaveTestPlugin);
    app.insert_resource(Assets::<Mesh>::default());
    app.insert_resource(Assets::<StandardMaterial>::default());
    app.add_plugins(DamageSparksPlugin);
    let mut world = std::mem::take(app.world_mut());
    crate::test_support::arm_save_fixture(&mut world);
    let (folder, lock) = create_world(root.path(), "Sparking").unwrap();
    world.insert_resource(WorldSaveSession::created(
        folder,
        lock,
        "Sparking".to_string(),
        42,
        FIXTURE_ROLE_ID.into(),
    ));
    world.spawn((
        DamageSparks::default(),
        DamageLevel(0.9),
        GlobalTransform::IDENTITY,
    ));

    frame(&mut world);
    assert!(
        world
            .query_filtered::<(), (With<TempEntity>, With<DamageSparkMarker>)>()
            .iter(&world)
            .count()
            > 0,
        "the failing section actually threw a damage spark"
    );

    world
        .resource_mut::<WorldSaveSession>()
        .request_leave()
        .expect("no leave save is live");
    run_until_idle(&mut world);
    assert!(
        matches!(
            world.resource::<WorldSaveSession>().status(),
            WorldSaveStatus::Saved { .. }
        ),
        "a live damage spark must not fail the save: {:?}",
        world.resource::<WorldSaveSession>().status()
    );
    let digest = world.resource::<LoadedSectionPacks>().digest.0;
    world.remove_resource::<WorldSaveSession>();
    let (_, _, _, saved) = open_world(root.path(), "sparking", &content(digest)).unwrap();
    assert!(
        saved.transients.is_empty(),
        "a visual spark has no save record"
    );
}

/// A real impact burst throws kinematic sparks; the freeze skips their
/// physics bodies without making a saved record.
#[test]
fn live_impact_sparks_have_no_frozen_records() {
    let mut app = App::new();
    app.insert_resource(Assets::<Mesh>::default());
    app.insert_resource(Assets::<StandardMaterial>::default());
    app.insert_resource(CurrentSector(SectorCoord::ORIGIN));
    app.add_plugins(ImpactSparkPlugin);
    app.world_mut().trigger(ImpactSparks {
        at: Vec3::ZERO,
        count: 2,
        force: 1.0,
    });
    app.update();
    let mut sparks = app
        .world_mut()
        .query_filtered::<(), With<ImpactSparkMarker>>();
    assert_eq!(
        sparks.iter(app.world()).count(),
        2,
        "the burst spawned sparks"
    );
    assert!(
        super::transients::freeze_transients(app.world_mut())
            .unwrap()
            .0
            .is_empty(),
        "visual sparks leave no save records"
    );
}

/// The field `field` of `slug`'s rake, through its reflection: the fields
/// are private to the sweep.
fn rake_field<T: Clone + 'static>(world: &World, slug: Entity, field: &str) -> T {
    let rake = world.get::<RoundRake>(slug).expect("the slug rakes");
    let bevy::reflect::ReflectRef::Struct(rake) = rake.reflect_ref() else {
        unreachable!("RoundRake is a struct");
    };
    rake.field(field)
        .and_then(|value| value.try_downcast_ref::<T>())
        .unwrap_or_else(|| panic!("RoundRake reflects its {field}"))
        .clone()
}

/// Set the field `field` of `slug`'s rake to `value`, through its
/// reflection.
fn set_rake_field<T: 'static>(world: &mut World, slug: Entity, field: &str, value: T) {
    let mut rake = world.get_mut::<RoundRake>(slug).unwrap();
    let bevy::reflect::ReflectMut::Struct(rake) = rake.reflect_mut() else {
        unreachable!("RoundRake is a struct");
    };
    *rake
        .field_mut(field)
        .and_then(|value| value.try_downcast_mut::<T>())
        .unwrap_or_else(|| panic!("RoundRake reflects its {field}")) = value;
}

/// A hull the rake can stand in: the section `hull` hung off `ship`, with
/// two plates of one name bolted on it, each a collider of `ship`'s body as
/// the physics hierarchy attaches it. Returns the section and the plates.
fn spawn_rake_hull(world: &mut World, ship: Entity) -> [Entity; 3] {
    use avian3d::prelude::{Collider, ColliderOf};

    let hull = world
        .spawn((
            ChildOf(ship),
            EntityId("hull".to_string()),
            Name::new("Hull"),
            Collider::cuboid(1.0, 1.0, 1.0),
            ColliderOf { body: ship },
        ))
        .id();
    let plate = |world: &mut World| {
        world
            .spawn((
                ChildOf(hull),
                Name::new("Plate"),
                Collider::cuboid(0.5, 0.1, 0.5),
                ColliderOf { body: ship },
            ))
            .id()
    };
    let first = plate(world);
    let second = plate(world);
    [hull, first, second]
}

/// The saved transients of the world under `root`, as RON.
fn saved_transients(root: &Path, digest: u64) -> String {
    let (_, _lock, _, state) = open_world(root, "session", &content(digest)).unwrap();
    ron::to_string(&state.transients).unwrap()
}

/// A railgun slug saved while it rakes through a hull writes on that
/// frame. The Load gives it the same rake: the same flight clock, armed
/// against the same ship from the same instant, with the same section and
/// plate already charged, so it never charges them again. A save of the
/// loaded world writes the same slug again.
#[test]
fn a_raking_slug_saved_mid_body_loads_with_its_clock_armed_and_charged_sets() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, player) = armed_session(root.path());
    run_until_idle(&mut world);
    let [hull, _, second_plate] = spawn_rake_hull(&mut world, player);
    let slug = spawn_round(&mut world, player);
    world
        .entity_mut(slug)
        .remove::<TurretBulletProjectileMarker>();
    world
        .entity_mut(slug)
        .insert((RailgunSlugProjectileMarker, RoundRake::new(0.5)));
    set_rake_field(&mut world, slug, "clock", 0.25_f32);
    set_rake_field(&mut world, slug, "armed", vec![(player, 0.1_f32)]);
    set_rake_field(&mut world, slug, "charged", vec![hull, second_plate]);
    let digest = leave_and_save(&mut world);
    drop(world);
    let first = saved_transients(root.path(), digest);

    let mut world = load(root.path(), digest);
    let player = loaded_player(&mut world);
    let [hull, _, second_plate] = spawn_rake_hull(&mut world, player);
    world.spawn((
        SectorRoot(SectorCoord::ORIGIN),
        SectorClusterTypes(Vec::new()),
        SectorPlanetoids(Vec::new()),
    ));
    frame(&mut world);
    assert!(
        !world.contains_resource::<ResumedTransients>(),
        "the slug is back"
    );
    let [slug] = rounds_and_slugs(&mut world)[..] else {
        panic!("one slug is back");
    };
    assert_eq!(rake_field::<f32>(&world, slug, "radius"), 0.5);
    assert_eq!(rake_field::<f32>(&world, slug, "clock"), 0.25);
    assert_eq!(
        rake_field::<Vec<(Entity, f32)>>(&world, slug, "armed"),
        vec![(player, 0.1)],
        "armed against the loaded player from the same instant"
    );
    assert_eq!(
        rake_field::<Vec<Entity>>(&world, slug, "charged"),
        vec![hull, second_plate],
        "with the same section and the same plate charged"
    );

    let digest = leave_and_save(&mut world);
    drop(world);
    assert_eq!(
        saved_transients(root.path(), digest),
        first,
        "a save of the loaded world writes the same slug"
    );
}

/// The live turret rounds and railgun slugs.
fn rounds_and_slugs(world: &mut World) -> Vec<Entity> {
    world
        .query_filtered::<Entity, Or<(
            With<TurretBulletProjectileMarker>,
            With<RailgunSlugProjectileMarker>,
        )>>()
        .iter(world)
        .collect()
}

/// A saved round or torpedo keeps who fired it. A live shooter with an id
/// is that id and resolves to that ship on Load. A shooter that died is
/// `Gone` and thaws to a handle that names no entity, as the live round or
/// torpedo held - and a dead-owner torpedo's arming then reads that
/// launcher as gone the same way a live one does. A live shooter with no
/// id fails the save visibly and keeps the last good save. When two live
/// ships have the shooter's id, or two live sections of its ship have the
/// bay's id, the Load cannot tell which one fired: it is refused by name on
/// its first restore frame, nothing spawns, the clocks run, and the save on
/// disk is untouched.
#[test]
fn a_resumed_shot_still_belongs_to_its_shooter() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, player) = armed_session(root.path());
    let fallen = world.spawn(Name::new("Fallen Raider")).id();
    spawn_round(&mut world, player);
    spawn_round(&mut world, fallen);
    spawn_torpedo_fixture(&mut world, player, None);
    spawn_torpedo_fixture(&mut world, fallen, None);
    world.entity_mut(fallen).despawn();
    world
        .resource_mut::<WorldSaveSession>()
        .request_leave()
        .expect("no leave save is live");
    run_until_idle(&mut world);
    assert_eq!(
        world.resource::<WorldSaveSession>().status(),
        &WorldSaveStatus::Saved { generation: 1 }
    );
    let digest = world.resource::<LoadedSectionPacks>().digest.0;
    drop(world);

    let mut world = load(root.path(), digest);
    let mut saved: Vec<String> = world
        .resource::<ResumedTransients>()
        .transients
        .iter()
        .map(|transient| {
            let owner = match &transient.body {
                FrozenTransientType::Round(round) => &round.flight.owner,
                FrozenTransientType::Torpedo(torpedo) => &torpedo.owner,
                other => panic!("only rounds and torpedoes are in flight here, not {other:?}"),
            };
            match owner {
                SavedOwner::Ship(id) => id.0.clone(),
                SavedOwner::Gone => "gone".to_string(),
            }
        })
        .collect();
    saved.sort();
    assert_eq!(saved, ["gone", "gone", "player", "player"]);
    world.spawn((
        SectorRoot(SectorCoord::ORIGIN),
        SectorClusterTypes(Vec::new()),
        SectorPlanetoids(Vec::new()),
    ));
    frame(&mut world);
    let player = world
        .query_filtered::<Entity, With<PlayerSpaceshipMarker>>()
        .single(&world)
        .unwrap();
    let mut owners: Vec<Entity> = rounds(&mut world)
        .into_iter()
        .chain(torpedoes(&mut world))
        .map(|entity| world.get::<ProjectileOwner>(entity).unwrap().0)
        .collect();
    owners.sort();
    let mut expected = vec![player, Entity::PLACEHOLDER, player, Entity::PLACEHOLDER];
    expected.sort();
    assert_eq!(owners, expected);

    let dead_owner_torpedo = torpedoes(&mut world)
        .into_iter()
        .find(|&torpedo| world.get::<ProjectileOwner>(torpedo).unwrap().0 == Entity::PLACEHOLDER)
        .expect("the fallen owner's torpedo resumes with a placeholder owner");
    assert_eq!(
        world.get::<ProjectileOwner>(dead_owner_torpedo).unwrap().0,
        Entity::PLACEHOLDER
    );
    assert!(
        world.get_entity(Entity::PLACEHOLDER).is_err(),
        "update_torpedo_arming reads the launcher live off ProjectileOwner; \
         nothing lives at the placeholder handle, so it reads as gone the \
         same way TorpedoArming::tick treats a None launcher (see \
         nova_ship::sections::torpedo_section::mod::tests::\
         a_launcher_that_died_leaves_nothing_for_its_salvo_to_clear)"
    );

    run_until_idle(&mut world);
    let folder = root.path().join("session");
    let saved = std::fs::read(folder.join("state.2.ron")).unwrap();
    let drone = world.spawn(Name::new("Unnamed Drone")).id();
    spawn_round(&mut world, drone);
    world
        .resource_mut::<WorldSaveSession>()
        .request_leave()
        .expect("no leave save is live");
    run_until_idle(&mut world);
    let WorldSaveStatus::Failed(reason) = world.resource::<WorldSaveSession>().status() else {
        panic!(
            "a shooter with no id fails the save, not {:?}",
            world.resource::<WorldSaveSession>().status()
        );
    };
    assert!(
        reason.contains("owner 'Unnamed Drone' has no durable id"),
        "{reason}"
    );
    assert_eq!(files(&folder), ["state.2.ron", "world.lock", "world.ron"]);
    assert_eq!(std::fs::read(folder.join("state.2.ron")).unwrap(), saved);
    drop(world);

    let player_id = || EntityId("player".to_string());
    for (case, expected) in [
        ("ships", "2 live ships have the id 'player'"),
        (
            "sections",
            "2 live sections of the ship 'player' have the id 'bay'",
        ),
    ] {
        // Each Load reopens the folder, so the last one released its lock.
        let mut world = load(root.path(), digest);
        let player = world
            .query_filtered::<Entity, With<PlayerSpaceshipMarker>>()
            .single(&world)
            .unwrap();
        // The saved player has no sections, and a file whose bay ref names
        // none is refused at open. The records go to the held list instead,
        // past the open check, to reach the restore-time resolve.
        let body = if case == "ships" {
            world.spawn((SpaceshipRootMarker, player_id()));
            FrozenTransientType::Round(round(SavedOwner::Ship(player_id())))
        } else {
            world.spawn((EntityId("bay".to_string()), ChildOf(player)));
            world.spawn((EntityId("bay".to_string()), ChildOf(player)));
            FrozenTransientType::Torpedo(Box::new(torpedo(
                SavedOwner::Ship(player_id()),
                Some(SavedSectionRef {
                    ship: player_id(),
                    section: EntityId("bay".to_string()),
                }),
                SavedTorpedoTarget::DumbFire,
            )))
        };
        world
            .resource_mut::<ResumedTransients>()
            .transients
            .push(FrozenTransient {
                lifetime: SavedLifetime {
                    total: 2.0,
                    remaining: 1.5,
                },
                body,
            });
        world.spawn((
            SectorRoot(SectorCoord::ORIGIN),
            SectorClusterTypes(Vec::new()),
            SectorPlanetoids(Vec::new()),
        ));
        frame(&mut world);
        assert_eq!(
            world
                .get_resource::<WorldResumeRefused>()
                .map(|refused| refused.reason.as_str()),
            Some(expected),
            "{case}: refused on the first restore frame, not after the wait"
        );
        assert!(
            rounds(&mut world).is_empty() && torpedoes(&mut world).is_empty(),
            "{case}: nothing spawns"
        );
        assert!(
            !world
                .resource::<ClockFreeze>()
                .is_held_by(FreezeOwner::WorldResume)
                && !world.resource::<Time<Virtual>>().is_paused(),
            "{case}: the clocks run"
        );
        drop(world);
        assert_eq!(files(&folder), ["state.2.ron", "world.lock", "world.ron"]);
        assert_eq!(std::fs::read(folder.join("state.2.ron")).unwrap(), saved);
    }
}

/// The drive of a burning torpedo can own a sound loop. It has no id of its
/// own, so the save names it by its torpedo; any other loose child still has
/// no name a save can keep.
#[test]
fn a_burning_torpedos_drive_sound_is_saved_by_its_torpedo() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, player) = armed_session(root.path());
    let torpedo = spawn_torpedo_fixture(&mut world, player, None);
    let drive = torpedo_drive(&world, torpedo);
    let target = |_: &str, body: Entity| {
        assert_eq!(body, torpedo, "the save names the torpedo, not its part");
        Ok(SavedTargetRef::Transient(0))
    };
    let saved = super::shown::saved_loop_owner(&world, drive, &target).unwrap();
    assert!(
        matches!(
            saved,
            super::shown::SavedLoopOwner::TorpedoDrive(SavedTargetRef::Transient(0))
        ),
        "{saved:?}"
    );

    let loose = world.spawn(ChildOf(torpedo)).id();
    assert!(matches!(
        super::shown::saved_loop_owner(&world, loose, &target),
        Err(nova_world::prelude::SectorSnapshotError::NoDurableId { .. })
    ));
}

/// A torpedo that tracks a moving severed wreck survives a save and Load
/// together: the wreck's minted `<ship>/wreck/<section>` id is the body the
/// record names, and the restore frame links the torpedo straight to the
/// wreck once both are back, on the same frame, with no extra tick.
///
/// This fixture streams no sectors, and the sever path that mints a wreck id
/// lives in `nova_ship`'s integrity systems with no public entry point this
/// crate can call to build one for real. The wreck here is a hand-spawned
/// stand-in - an `EntityId` of that shape, a `RigidBody` and a velocity -
/// for the live body a real sever and a real window would put in the
/// window; it is not a real wreck fragment.
#[test]
fn a_moving_wreck_and_the_torpedo_tracking_it_come_back_together() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, player) = armed_session(root.path());
    run_until_idle(&mut world);

    let wreck_id = "carrier/wreck/hull";
    let east = SectorCoord::new(1, 0, 0);
    world.insert_resource(ledger(&[(east, &[wreck_id])]));
    let wreck = world
        .spawn((
            EntityId(wreck_id.to_string()),
            RigidBody::Dynamic,
            Transform::from_xyz(10.0, 0.0, -30.0),
            LinearVelocity(Vec3::new(1.0, 0.0, 0.0)),
        ))
        .id();
    let torpedo = spawn_torpedo_fixture(&mut world, player, None);
    world
        .entity_mut(torpedo)
        .insert((TorpedoTargetChosen, TorpedoTargetEntity(wreck)));

    world
        .resource_mut::<WorldSaveSession>()
        .request_leave()
        .expect("no leave save is live");
    run_until_idle(&mut world);
    assert_eq!(
        world.resource::<WorldSaveSession>().status(),
        &WorldSaveStatus::Saved { generation: 2 }
    );
    let digest = world.resource::<LoadedSectionPacks>().digest.0;
    drop(world);

    let mut world = load(root.path(), digest);
    {
        let transients = &world.resource::<ResumedTransients>().transients;
        let [FrozenTransient {
            body: FrozenTransientType::Torpedo(frozen),
            ..
        }] = &transients[..]
        else {
            panic!("the record holds the torpedo alone");
        };
        assert_eq!(
            frozen.fuel, 2.25,
            "a save must preserve the partly spent motor"
        );
        match &frozen.target {
            SavedTorpedoTarget::Tracking {
                target: SavedTargetRef::Body(SavedBodyRef(id)),
                ..
            } => assert_eq!(id.0, wreck_id),
            other => panic!("expected a Tracking Body target, got {other:?}"),
        }
    }

    // The window streaming the wreck back in, by hand (see this test's doc).
    let wreck = world
        .spawn((
            EntityId(wreck_id.to_string()),
            RigidBody::Dynamic,
            Transform::from_xyz(11.0, 0.0, -30.0),
            LinearVelocity(Vec3::new(1.0, 0.0, 0.0)),
        ))
        .id();
    world.spawn((
        SectorRoot(SectorCoord::ORIGIN),
        SectorClusterTypes(Vec::new()),
        SectorPlanetoids(Vec::new()),
    ));
    frame(&mut world);

    let [torpedo] = torpedoes(&mut world)[..] else {
        panic!("the saved torpedo spawns once");
    };
    assert_eq!(
        world.get::<TorpedoTargetEntity>(torpedo).map(|t| t.0),
        Some(wreck),
        "the restore frame links the torpedo to the wreck with no extra tick"
    );
}

/// A torpedo that tracks another saved torpedo keeps that link by the
/// tracked torpedo's index in the saved list, across the RON round trip,
/// and resumes tracking the respawned torpedo once the Load's window is
/// live. When the tracked torpedo then dies, a leave save writes the
/// tracker on its last known position without waiting for guidance.
#[test]
fn a_torpedo_tracking_a_torpedo_resumes_on_it() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, player) = armed_session(root.path());
    run_until_idle(&mut world);

    let b = spawn_torpedo_fixture(&mut world, player, None);
    let a = spawn_torpedo_fixture(&mut world, player, None);
    world
        .entity_mut(a)
        .insert((TorpedoTargetChosen, TorpedoTargetEntity(b)));

    world
        .resource_mut::<WorldSaveSession>()
        .request_leave()
        .expect("no leave save is live");
    run_until_idle(&mut world);
    assert_eq!(
        world.resource::<WorldSaveSession>().status(),
        &WorldSaveStatus::Saved { generation: 2 }
    );
    let digest = world.resource::<LoadedSectionPacks>().digest.0;
    drop(world);

    let mut world = load(root.path(), digest);
    {
        let transients = &world.resource::<ResumedTransients>().transients;
        assert_eq!(transients.len(), 2, "both torpedoes are saved");
        let tracking = transients.iter().find_map(|transient| {
            let FrozenTransientType::Torpedo(torpedo) = &transient.body else {
                panic!("only torpedoes are in flight here");
            };
            match &torpedo.target {
                SavedTorpedoTarget::Tracking {
                    target: SavedTargetRef::Transient(tracked),
                    ..
                } => Some(*tracked),
                _ => None,
            }
        });
        let Some(tracked) = tracking else {
            panic!("A's record must track B by index");
        };
        let FrozenTransientType::Torpedo(b_record) = &transients[tracked].body else {
            unreachable!("only torpedoes are in flight here");
        };
        assert!(
            matches!(b_record.target, SavedTorpedoTarget::Unchosen),
            "the index A names must be B, which tracks nothing itself"
        );
    }

    world.spawn((
        SectorRoot(SectorCoord::ORIGIN),
        SectorClusterTypes(Vec::new()),
        SectorPlanetoids(Vec::new()),
    ));
    frame(&mut world);

    let live = torpedoes(&mut world);
    assert_eq!(live.len(), 2, "both torpedoes spawn");
    let a = live
        .iter()
        .copied()
        .find(|&t| world.get::<TorpedoTargetEntity>(t).is_some())
        .expect("A resolves its target to a live entity");
    let b = live
        .into_iter()
        .find(|&t| t != a)
        .expect("B is the other live torpedo");
    assert_eq!(
        world.get::<TorpedoTargetEntity>(a).map(|t| t.0),
        Some(b),
        "A's target resolves to the respawned B with no extra tick"
    );

    // B dies before guidance drops A's link. No guidance runs here, as none
    // runs under the pause gate while a leave save settles, so the save
    // cannot wait for that pass. It writes the state the pass leaves: A on
    // its last known position, not retargeted, and with its live pose.
    let last = Vec3::new(4.0, 0.0, -30.0);
    world.entity_mut(a).insert(TorpedoTargetPosition(last));
    world.despawn(b);
    let translation = world.get::<Transform>(a).unwrap().translation;
    let linear = world.get::<LinearVelocity>(a).unwrap().0;
    world
        .resource_mut::<WorldSaveSession>()
        .request_leave()
        .expect("no leave save is live");
    run_until_idle(&mut world);
    assert!(
        matches!(
            world.resource::<WorldSaveSession>().status(),
            WorldSaveStatus::Saved { .. }
        ),
        "the leave save does not wait for a dropped link: {:?}",
        world.resource::<WorldSaveSession>().status()
    );
    drop(world);

    let mut world = load(root.path(), digest);
    {
        let transients = &world.resource::<ResumedTransients>().transients;
        let [FrozenTransient {
            body: FrozenTransientType::Torpedo(record),
            ..
        }] = &transients[..]
        else {
            panic!("A alone is saved");
        };
        assert!(
            matches!(record.target, SavedTorpedoTarget::Frozen(position) if position == last),
            "A is saved on its last known position, got {:?}",
            record.target
        );
        assert_eq!(record.translation, translation);
        assert_eq!(record.linear, linear);
    }
    world.spawn((
        SectorRoot(SectorCoord::ORIGIN),
        SectorClusterTypes(Vec::new()),
        SectorPlanetoids(Vec::new()),
    ));
    frame(&mut world);
    let [a] = torpedoes(&mut world)[..] else {
        panic!("A spawns once");
    };
    assert!(world.get::<TorpedoTargetEntity>(a).is_none());
    assert_eq!(
        world.get::<TorpedoTargetPosition>(a).map(|p| p.0),
        Some(last)
    );
}

/// A shed fixture or detached piece that wears a style or palette the loaded
/// styles lack is refused by that id at preview and at open, read back from
/// the written save, which neither rewrites. A piece with no style on a game
/// with no render resources opens, then is refused under the cover by the
/// missing resource's name before any transient spawns, and the clocks run.
#[test]
fn a_load_whose_piece_wears_an_unknown_style_or_palette_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Session").unwrap();
    drop(lock);
    let zero = ron::to_string(&Vec3::ZERO).unwrap();
    let identity = ron::to_string(&Quat::IDENTITY).unwrap();
    let pose = ron::to_string(&Transform::IDENTITY).unwrap();
    let physics = ron::to_string(&nova_gameplay::prelude::FrozenPhysicsBody {
        carry: Vec3::ZERO,
        still_for: 0.0,
        asleep: false,
        mass: nova_gameplay::prelude::FrozenMass {
            inverse_mass: 1.0,
            center_of_mass: Vec3::ZERO,
            inverse_inertia: [1.0, 0.0, 0.0, 1.0, 0.0, 1.0],
        },
    })
    .unwrap();
    let transient = |body: String| -> FrozenTransient {
        ron::from_str(&format!(
            "(lifetime: (total: 2.0, remaining: 1.5), body: {body})"
        ))
        .unwrap()
    };
    let shed = |style: &str| {
        transient(format!(
            "ShedFixture((fixture: (kind: Decor(name: \"vent\", model: \"vent.glb\", \
             tint: Hull, collider_size: (1.0, 1.0, 1.0)), pose: {pose}, health: (current: 5.0, max: 5.0), \
             children: []), style: {style}, translation: {zero}, rotation: {identity}, \
             linear: {zero}, angular: {zero}, physics: {physics}, center_of_mass: {zero}, \
             shed_from: None, zeroed_by: NoSource))"
        ))
    };
    let piece = |style: &str| {
        transient(format!(
            "DetachedPiece((name: \"hull\", translation: {zero}, rotation: {identity}, \
             linear: {zero}, angular: {zero}, center_of_mass: {zero}, \
             collider: Cuboid(size: (1.0, 1.0, 1.0)), grace: None, style: {style}, nodes: []))"
        ))
    };
    let lost_style = "(style: Some(\"lost_style\"), palette: None)";
    let lost_palette = "(style: None, palette: Some((id: \"lost_palette\", role: Industrial)))";
    let cases = [
        (shed(lost_style), "style:lost_style"),
        (piece(lost_style), "style:lost_style"),
        (shed(lost_palette), "faction palette:lost_palette"),
        (piece(lost_palette), "faction palette:lost_palette"),
        (
            piece("(style: None, palette: None)"),
            "this game has no AssetServer to rebuild the saved transients with",
        ),
    ];
    for (generation, (record, expected)) in (1..).zip(cases) {
        let state = WorldSaveState {
            transients: vec![
                FrozenTransient {
                    lifetime: SavedLifetime {
                        total: 2.0,
                        remaining: 1.5,
                    },
                    body: FrozenTransientType::Round(round(SavedOwner::Gone)),
                },
                record,
            ],
            ..state(generation, 750)
        };
        write_world(&folder, &header("Session", generation), &state).unwrap();
        if !expected.contains("AssetServer") {
            let files = [
                folder.path.join("world.ron"),
                folder.path.join(format!("state.{generation}.ron")),
            ];
            let written = files.each_ref().map(|file| std::fs::read(file).unwrap());
            let preview = check_world(root.path(), "session", &content(7));
            let (family, id) = expected.split_once(':').unwrap();
            assert!(
                matches!(&preview, Err(WorldRefusal::Reference(reference))
                    if reference.family.to_string() == family
                        && reference.id == id
                        && reference.holder == "transient 1"),
                "case at generation {generation}: {preview:?}"
            );
            let opened = open_world(root.path(), "session", &content(7)).map(drop);
            assert_eq!(opened, preview);
            assert_eq!(
                files.each_ref().map(|file| std::fs::read(file).unwrap()),
                written
            );
            continue;
        }
        let mut world = load(root.path(), 7);
        world.spawn((
            SectorRoot(SectorCoord::ORIGIN),
            SectorClusterTypes(Vec::new()),
            SectorPlanetoids(Vec::new()),
        ));
        frame(&mut world);
        assert_eq!(
            world
                .get_resource::<WorldResumeRefused>()
                .map(|refused| refused.reason.as_str()),
            Some(expected),
            "case at generation {generation}"
        );
        assert!(
            rounds(&mut world).is_empty(),
            "no transient spawns with a refused one"
        );
        assert!(!world.contains_resource::<ResumedTransients>());
        assert!(
            !world
                .resource::<ClockFreeze>()
                .is_held_by(FreezeOwner::WorldResume)
                && !world.resource::<Time<Virtual>>().is_paused(),
            "the clocks run after a refusal"
        );
    }
}

/// A ledger whose cells each hold a bare frozen ship for each of their ids.
/// It is built through the record's RON form, which is the only way to make
/// a ledger body outside `nova_world`.
fn ledger(cells: &[(SectorCoord, &[&str])]) -> FrozenSectors {
    let ship = ron::to_string(&flown(&state(1, 0).player).ship).unwrap();
    let transform = ron::to_string(&Transform::IDENTITY).unwrap();
    let cells: Vec<String> = cells
        .iter()
        .map(|(coord, ids)| {
            let bodies: Vec<String> = ids
                .iter()
                .map(|id| {
                    format!(
                        "(id: Some({id:?}), name: None, transform: {transform}, \
                         visibility: None, motion: None, body: Ship({ship}), frozen_at: 0.0)"
                    )
                })
                .collect();
            format!(
                "{}: Visited((cluster_types: [], planets: [], bodies: [{}]))",
                ron::to_string(coord).unwrap(),
                bodies.join(", ")
            )
        })
        .collect();
    ron::from_str(&format!("{{{}}}", cells.join(", "))).unwrap()
}

/// A save whose ids break the rule fails visibly and writes nothing: two
/// bodies with one id across cells or against the player, an id with a `/`
/// that is not a minted wreck id, or a round whose owner the save does not
/// keep. A round whose owner died and a wreck of a wreck save.
#[test]
fn a_save_with_a_duplicate_id_fails_and_keeps_the_last_save() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, player) = armed_session(root.path());
    run_until_idle(&mut world);
    assert_eq!(
        world.resource::<WorldSaveSession>().status(),
        &WorldSaveStatus::Saved { generation: 1 }
    );
    let folder = root.path().join("session");
    let saved = std::fs::read(folder.join("state.1.ron")).unwrap();
    let refused = |world: &mut World, expected: &str| {
        world
            .resource_mut::<WorldSaveSession>()
            .request_leave()
            .expect("no leave save is live");
        run_until_idle(world);
        let WorldSaveStatus::Failed(reason) = world.resource::<WorldSaveSession>().status() else {
            panic!(
                "'{expected}' fails the save, not {:?}",
                world.resource::<WorldSaveSession>().status()
            );
        };
        assert!(reason.contains(expected), "{reason}");
        assert_eq!(files(&folder), ["state.1.ron", "world.lock", "world.ron"]);
        assert_eq!(std::fs::read(folder.join("state.1.ron")).unwrap(), saved);
    };
    let east = SectorCoord::new(1, 0, 0);
    let south = SectorCoord::new(0, 0, -1);

    world.insert_resource(ledger(&[(east, &["player"])]));
    refused(&mut world, "two saved bodies have the id 'player'");
    world.insert_resource(ledger(&[(east, &["rock_1"]), (south, &["rock_1"])]));
    refused(&mut world, "two saved bodies have the id 'rock_1'");
    world.insert_resource(ledger(&[(east, &["rock_1/wreck/hull/plate"])]));
    refused(
        &mut world,
        "the id 'rock_1/wreck/hull/plate' has a '/' but is not a minted wreck id",
    );

    world.insert_resource(FrozenSectors::default());
    let ghost = world
        .spawn((Name::new("Ghost"), EntityId("ghost".to_string())))
        .id();
    let shot = spawn_round(&mut world, ghost);
    refused(&mut world, "transient 0: its owner 'ghost' is not saved");

    world.entity_mut(shot).despawn();
    let stray = world
        .spawn((Name::new("Stray"), EntityId("stray".to_string())))
        .id();
    let tracker = spawn_torpedo_fixture(&mut world, player, None);
    world
        .entity_mut(tracker)
        .insert((TorpedoTargetChosen, TorpedoTargetEntity(stray)));
    refused(&mut world, "transient 0: its target 'stray' is not saved");
    world.entity_mut(tracker).despawn();
    world.entity_mut(stray).despawn();

    world.entity_mut(ghost).despawn();
    spawn_round(&mut world, ghost);
    world.insert_resource(ledger(&[(east, &["rock_1/wreck/hull/wreck/plate"])]));
    world
        .resource_mut::<WorldSaveSession>()
        .request_leave()
        .expect("no leave save is live");
    run_until_idle(&mut world);
    assert_eq!(
        world.resource::<WorldSaveSession>().status(),
        &WorldSaveStatus::Saved { generation: 2 }
    );
}

/// A saved world whose ids break the rule is refused on open with the state
/// file and the reason. A round whose owner died, a round of the player and
/// a wreck of a wreck open.
#[test]
fn a_world_with_a_duplicate_id_is_refused_on_open() {
    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Ids").unwrap();
    drop(lock);
    let east = SectorCoord::new(1, 0, 0);
    let south = SectorCoord::new(0, 0, -1);
    let shot = |owner: SavedOwner| FrozenTransient {
        lifetime: SavedLifetime {
            total: 2.0,
            remaining: 1.5,
        },
        body: FrozenTransientType::Round(round(owner)),
    };
    let fish = |target: SavedTorpedoTarget, section: Option<SavedSectionRef>| FrozenTransient {
        lifetime: SavedLifetime {
            total: 4.0,
            remaining: 3.0,
        },
        body: FrozenTransientType::Torpedo(Box::new(torpedo(
            SavedOwner::Ship(EntityId("player".to_string())),
            section,
            target,
        ))),
    };
    let cases: [(FrozenSectors, Vec<FrozenTransient>, &str); 9] = [
        (
            ledger(&[(east, &["player"])]),
            Vec::new(),
            "two saved bodies have the id 'player'",
        ),
        (
            ledger(&[(east, &["rock_1"]), (south, &["rock_1"])]),
            Vec::new(),
            "two saved bodies have the id 'rock_1'",
        ),
        (
            ledger(&[(east, &["rock_1/wreck/hull/plate"])]),
            Vec::new(),
            "the id 'rock_1/wreck/hull/plate' has a '/' but is not a minted wreck id",
        ),
        (
            FrozenSectors::default(),
            vec![
                shot(SavedOwner::Gone),
                shot(SavedOwner::Ship(EntityId("ghost".to_string()))),
            ],
            "transient 1: its owner 'ghost' is not saved",
        ),
        (
            // A torpedo's Body target that names no saved body.
            FrozenSectors::default(),
            vec![fish(
                SavedTorpedoTarget::Tracking {
                    target: SavedTargetRef::Body(SavedBodyRef(EntityId(
                        "missing_body".to_string(),
                    ))),
                    last: None,
                },
                None,
            )],
            "transient 0: its target 'missing_body' is not saved",
        ),
        (
            // A bay ref whose ship is saved (the player) but whose section
            // is not: the bare fixture ship has no sections.
            FrozenSectors::default(),
            vec![fish(
                SavedTorpedoTarget::DumbFire,
                Some(SavedSectionRef {
                    ship: EntityId("player".to_string()),
                    section: EntityId("missing_section".to_string()),
                }),
            )],
            "transient 0: its bay 'missing_section' of the ship 'player' is not saved",
        ),
        (
            // A Canister target with no matching canister anywhere saved.
            FrozenSectors::default(),
            vec![fish(
                SavedTorpedoTarget::Tracking {
                    target: SavedTargetRef::Canister(CargoCanisterRuntimeId(7)),
                    last: None,
                },
                None,
            )],
            "transient 0: its target canister 7 is not saved",
        ),
        (
            // Transient(self): the only transient names its own index.
            FrozenSectors::default(),
            vec![fish(
                SavedTorpedoTarget::Tracking {
                    target: SavedTargetRef::Transient(0),
                    last: None,
                },
                None,
            )],
            "transient 0: its target transient 0 is not another of the 1 saved",
        ),
        (
            // Transient(out of range): the only transient names an index
            // past the one-element saved list.
            FrozenSectors::default(),
            vec![fish(
                SavedTorpedoTarget::Tracking {
                    target: SavedTargetRef::Transient(5),
                    last: None,
                },
                None,
            )],
            "transient 0: its target transient 5 is not another of the 1 saved",
        ),
    ];
    let refusal_count = cases.len() as u64;
    for (generation, (sectors, transients, expected)) in (1..).zip(cases) {
        let state = WorldSaveState {
            sectors,
            transients,
            ..state(generation, 750)
        };
        write_world(&folder, &header("Ids", generation), &state).unwrap();
        assert_eq!(
            open_world(root.path(), "ids", &content(7)).map(|_| ()),
            Err(WorldRefusal::Unreadable(format!(
                "state.{generation}.ron: {expected}"
            ))),
            "case at generation {generation}"
        );
    }

    // Open-time successes: a `Frozen` target is never checked against the
    // saved ids, and a `Body` target that names a ledger id that IS saved
    // resolves.
    let frozen_generation = refusal_count + 1;
    let frozen_target = WorldSaveState {
        sectors: FrozenSectors::default(),
        transients: vec![fish(
            SavedTorpedoTarget::Frozen(Vec3::new(0.0, 0.0, -50.0)),
            None,
        )],
        ..state(frozen_generation, 750)
    };
    write_world(&folder, &header("Ids", frozen_generation), &frozen_target).unwrap();
    {
        let (_, _lock, _, saved) = open_world(root.path(), "ids", &content(7)).unwrap();
        assert_eq!(saved.transients.len(), 1);
    }

    let saved_body_generation = frozen_generation + 1;
    let body_target_saved = WorldSaveState {
        sectors: ledger(&[(east, &["rock_1"])]),
        transients: vec![fish(
            SavedTorpedoTarget::Tracking {
                target: SavedTargetRef::Body(SavedBodyRef(EntityId("rock_1".to_string()))),
                last: None,
            },
            None,
        )],
        ..state(saved_body_generation, 750)
    };
    write_world(
        &folder,
        &header("Ids", saved_body_generation),
        &body_target_saved,
    )
    .unwrap();
    {
        let (_, _lock, _, saved) = open_world(root.path(), "ids", &content(7)).unwrap();
        assert_eq!(saved.transients.len(), 1);
    }

    let final_generation = saved_body_generation + 1;
    let state = WorldSaveState {
        sectors: ledger(&[(east, &["rock_1/wreck/hull/wreck/plate"])]),
        transients: vec![
            shot(SavedOwner::Gone),
            shot(SavedOwner::Ship(EntityId("player".to_string()))),
        ],
        ..state(final_generation, 750)
    };
    write_world(&folder, &header("Ids", final_generation), &state).unwrap();
    let (_, _lock, _, saved) = open_world(root.path(), "ids", &content(7)).unwrap();
    assert_eq!(saved.transients.len(), 2);
    assert_eq!(saved.sectors.len(), 1);
}

/// A ledger whose cells each hold a real frozen canister for each of their
/// canister ids, built through the record's RON form like [`ledger`].
fn canister_ledger(cells: &[(SectorCoord, &[u64])]) -> FrozenSectors {
    let mut world = World::new();
    let items = nova_gameplay::test_support::test_items();
    let transform = ron::to_string(&Transform::IDENTITY).unwrap();
    let cells: Vec<String> = cells
        .iter()
        .map(|(coord, ids)| {
            let bodies: Vec<String> = ids
                .iter()
                .map(|&id| {
                    let canister = world
                        .spawn((
                            cargo_canister(
                                CargoCanister::new(&items, &ItemDesignId::from("base/IronOre"), 1),
                                Transform::IDENTITY,
                                Vec3::ZERO,
                                AssetRef::from("canister.glb#Scene0"),
                            ),
                            CargoCanisterRuntimeId(id),
                        ))
                        .id();
                    let frozen = freeze_canister(&world, canister).expect("a whole canister");
                    format!(
                        "(id: None, name: None, transform: {transform}, \
                         visibility: None, motion: None, body: Canister({}), frozen_at: 0.0)",
                        ron::to_string(&frozen).unwrap()
                    )
                })
                .collect();
            format!(
                "{}: Visited((cluster_types: [], planets: [], bodies: [{}]))",
                ron::to_string(coord).unwrap(),
                bodies.join(", ")
            )
        })
        .collect();
    ron::from_str(&format!("{{{}}}", cells.join(", "))).unwrap()
}

/// A saved world with two canisters of one id, or a canister id at or past
/// the saved next canister id, is refused on open: a resumed allocator would
/// mint that id again. Distinct canister ids below it open.
#[test]
fn a_world_with_a_duplicate_or_unminted_canister_is_refused_on_open() {
    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Canisters").unwrap();
    drop(lock);
    let east = SectorCoord::new(1, 0, 0);
    let cases: [(&[u64], &str); 2] = [
        (&[3, 3], "two saved canisters have the id 3"),
        (
            &[12],
            "the saved canister 12 was never minted: the next canister id is 12",
        ),
    ];
    for (generation, (ids, expected)) in (1..).zip(cases) {
        let state = WorldSaveState {
            sectors: canister_ledger(&[(east, ids)]),
            ..state(generation, 750)
        };
        assert_eq!(state.canister_ids_next, 12);
        write_world(&folder, &header("Canisters", generation), &state).unwrap();
        assert_eq!(
            open_world(root.path(), "canisters", &content(7)).map(|_| ()),
            Err(WorldRefusal::Unreadable(format!(
                "state.{generation}.ron: {expected}"
            ))),
            "case at generation {generation}"
        );
    }

    let state = WorldSaveState {
        sectors: canister_ledger(&[(east, &[3, 11])]),
        ..state(3, 750)
    };
    write_world(&folder, &header("Canisters", 3), &state).unwrap();
    let (_, _lock, _, saved) = open_world(root.path(), "canisters", &content(7)).unwrap();
    assert_eq!(saved.sectors.len(), 1);
}

/// A save whose ledger holds two canisters of one id, or a canister id the
/// allocator never minted, fails visibly and keeps the last save.
#[test]
fn a_save_with_a_duplicate_or_unminted_canister_fails_and_keeps_the_last_save() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, _) = armed_session(root.path());
    run_until_idle(&mut world);
    assert_eq!(
        world.resource::<WorldSaveSession>().status(),
        &WorldSaveStatus::Saved { generation: 1 }
    );
    let folder = root.path().join("session");
    let saved = std::fs::read(folder.join("state.1.ron")).unwrap();
    let refused = |world: &mut World, expected: &str| {
        world
            .resource_mut::<WorldSaveSession>()
            .request_leave()
            .expect("no leave save is live");
        run_until_idle(world);
        let WorldSaveStatus::Failed(reason) = world.resource::<WorldSaveSession>().status() else {
            panic!(
                "'{expected}' fails the save, not {:?}",
                world.resource::<WorldSaveSession>().status()
            );
        };
        assert!(reason.contains(expected), "{reason}");
        assert_eq!(files(&folder), ["state.1.ron", "world.lock", "world.ron"]);
        assert_eq!(std::fs::read(folder.join("state.1.ron")).unwrap(), saved);
    };
    let east = SectorCoord::new(1, 0, 0);

    assert_eq!(
        world.resource::<CargoCanisterIdAllocator>().next_unminted(),
        CargoCanisterRuntimeId(0)
    );
    world.insert_resource(canister_ledger(&[(east, &[0])]));
    refused(
        &mut world,
        "the saved canister 0 was never minted: the next canister id is 0",
    );

    for _ in 0..5 {
        world.resource_mut::<CargoCanisterIdAllocator>().mint();
    }
    world.insert_resource(canister_ledger(&[(east, &[3, 3])]));
    refused(&mut world, "two saved canisters have the id 3");
}

/// The catalog [`items`] plus one item, `lost_core`, that no base fixture
/// defines: a loaded catalog a saved item can fall outside of.
fn items_with_lost_core() -> GameItems {
    let mut designs: Vec<ItemDesign> = items().iter().cloned().collect();
    designs.push(ItemDesign {
        id: ItemDesignId::from("lost_core"),
        name: "Lost core".to_string(),
        about: "Lost core for tests.".to_string(),
        category: ItemCategoryType::Parts,
        mass_g: 5_000,
        target_price_cr: 52,
    });
    GameItems::new(designs)
}

/// The state of generation `generation`, like [`state`], except the
/// player's hold carries one of `item`: built against
/// [`items_with_lost_core`] so `freeze_ship` can build an inventory the base
/// catalog lacks.
fn state_with_player_item(generation: u64, item: &ItemDesignId) -> WorldSaveState {
    let extended = items_with_lost_core();
    let mut world = World::new();
    let ship = world
        .spawn((
            spaceship_scenario_object(SpaceshipConfig {
                credits: 750,
                ..default()
            }),
            ShipInventory::new(&extended, 10_000, [(item.clone(), 1)]),
            DamageMarks::default(),
            RcsBudget::default(),
        ))
        .id();
    WorldSaveState {
        player: with_ship(
            state(generation, 750).player,
            freeze_ship(&world, ship).expect("a bare ship is settled"),
        ),
        ..state(generation, 750)
    }
}

/// A ledger cell at `coord` holding one ship `id` whose hold carries `item`,
/// built through the record's RON form like [`ledger`], from a real frozen
/// ship over [`items_with_lost_core`].
fn ledger_with_item(id: &str, coord: SectorCoord, item: &ItemDesignId) -> FrozenSectors {
    let extended = items_with_lost_core();
    let mut world = World::new();
    let ship = world
        .spawn((
            spaceship_scenario_object(SpaceshipConfig::default()),
            ShipInventory::new(&extended, 10_000, [(item.clone(), 1)]),
            DamageMarks::default(),
            RcsBudget::default(),
        ))
        .id();
    let frozen = freeze_ship(&world, ship).expect("a bare ship is settled");
    let transform = ron::to_string(&Transform::IDENTITY).unwrap();
    ron::from_str(&format!(
        "{{{}: Visited((cluster_types: [], planets: [], bodies: [(id: Some({id:?}), name: None, \
         transform: {transform}, visibility: None, motion: None, body: Ship({}), \
         frozen_at: 0.0)]))}}",
        ron::to_string(&coord).unwrap(),
        ron::to_string(&frozen).unwrap()
    ))
    .unwrap()
}

/// A ledger cell at `coord` holding one canister `id` whose contents carry
/// `item`, built through the record's RON form like [`canister_ledger`],
/// from a real frozen canister over [`items_with_lost_core`].
fn canister_ledger_with_item(coord: SectorCoord, id: u64, item: &ItemDesignId) -> FrozenSectors {
    let extended = items_with_lost_core();
    let mut world = World::new();
    let transform = ron::to_string(&Transform::IDENTITY).unwrap();
    let canister = world
        .spawn((
            cargo_canister(
                CargoCanister::new(&extended, item, 1),
                Transform::IDENTITY,
                Vec3::ZERO,
                AssetRef::from("canister.glb#Scene0"),
            ),
            CargoCanisterRuntimeId(id),
        ))
        .id();
    let frozen = freeze_canister(&world, canister).expect("a whole canister");
    ron::from_str(&format!(
        "{{{}: Visited((cluster_types: [], planets: [], bodies: [(id: None, name: None, \
         transform: {transform}, visibility: None, motion: None, body: Canister({}), \
         frozen_at: 0.0)]))}}",
        ron::to_string(&coord).unwrap(),
        ron::to_string(&frozen).unwrap()
    ))
    .unwrap()
}

/// A ledger cell at `coord` holding `body` under `id`, built through the
/// record's RON form like [`ledger`].
fn ledger_holding(coord: SectorCoord, id: Option<&str>, body: &FrozenBodyType) -> FrozenSectors {
    ledger_holding_at(coord, id, body, 0.0)
}

/// [`ledger_holding`] with the body stamped as frozen at `frozen_at` play
/// seconds.
fn ledger_holding_at(
    coord: SectorCoord,
    id: Option<&str>,
    body: &FrozenBodyType,
    frozen_at: f64,
) -> FrozenSectors {
    let transform = ron::to_string(&Transform::IDENTITY).unwrap();
    ron::from_str(&format!(
        "{{{}: Visited((cluster_types: [], planets: [], bodies: [(id: {}, name: None, \
         transform: {transform}, visibility: None, motion: None, body: {}, \
         frozen_at: {})]))}}",
        ron::to_string(&coord).unwrap(),
        ron::to_string(&id).unwrap(),
        ron::to_string(body).unwrap(),
        ron::to_string(&frozen_at).unwrap()
    ))
    .unwrap()
}

/// Every frozen body field that can hold or name an item (a trader's market
/// target names one), each naming `item` in that one field only, frozen by the production `freeze_*` paths over
/// [`items_with_lost_core`]: `(saved id, body, the holder a refusal names)`.
/// The mined ore, the mined canister queue and a filled station storage have
/// no public constructor, so they are read from RON, as a load reads them.
fn frozen_item_holders(
    item: &ItemDesignId,
    ejection: Option<CargoCanister>,
) -> Vec<(Option<&'static str>, FrozenBodyType, String)> {
    let extended = items_with_lost_core();
    let mut world = World::new();
    let canister = || CargoCanister::new(&extended, item, 1);
    let reload = || {
        SectionReload::from_config(
            SectionReloadConfig {
                delay: 1.0,
                amount: 1,
            },
            item.clone(),
        )
    };
    let section = |world: &mut World, parent: Entity, held: &dyn Fn(&mut EntityWorldMut)| {
        let mut section = world.spawn((
            SectionMarker,
            EntityId("section".to_string()),
            Health::new(100.0),
            SectionAnimations::new(Vec::new()),
            SectionBuildConfig(SectionConfig {
                base: BaseSectionConfig {
                    id: "hull".to_string(),
                    ..default()
                },
                kind: SectionKind::Hull(HullSectionConfig::default()),
            }),
            ChildOf(parent),
        ));
        held(&mut section);
    };
    let ship = |world: &mut World, held: &dyn Fn(&mut EntityWorldMut)| {
        let ship = world
            .spawn((
                spaceship_scenario_object(SpaceshipConfig::default()),
                ShipInventory::new(&extended, 10_000, []),
                DamageMarks::default(),
                RcsBudget::default(),
            ))
            .id();
        section(world, ship, held);
        FrozenBodyType::Ship(Box::new(
            freeze_ship(world, ship).expect("a bare ship is settled"),
        ))
    };
    let rock = |world: &mut World, node: &dyn Fn(&mut EntityWorldMut)| {
        let rock = world
            .spawn((
                AsteroidMarker,
                AsteroidSeed(1),
                AsteroidRadius(1.0),
                AsteroidKind(AsteroidKindId::from("rock")),
                AsteroidDesignId::from("base/rock"),
                AsteroidTexture(AssetRef::from("asteroid.png".to_string())),
                DestroySound(None),
                LockSignature(1.0),
                BodyRadius(1.0),
            ))
            .id();
        node(&mut world.spawn((DamageMarks::default(), ChildOf(rock))));
        FrozenBodyType::Asteroid(freeze_asteroid(world, rock).expect("a bare rock is settled"))
    };
    let mined_queue = || -> MinedCanisterQueue {
        ron::from_str(&format!(
            "(waiting: [(canister: {}, at: (0.0, 0.0, 0.0), normal: (1.0, 0.0, 0.0))])",
            ron::to_string(&canister()).unwrap()
        ))
        .unwrap()
    };
    let east = SectorCoord::new(1, 0, 0);

    let reload_ship = ship(&mut world, &|section| {
        section.insert(reload());
    });
    let suspended_ship = ship(&mut world, &|section| {
        section.insert(SuspendedSectionAmmo {
            capacity: 1,
            reload: Some(reload()),
        });
    });
    let ejecting_ship = ship(&mut world, &|section| {
        section.insert(CargoIntakeEjectionQueue(
            [ejection.clone().unwrap_or_else(&canister)].into(),
        ));
    });
    let trader = world
        .spawn((
            spaceship_scenario_object(SpaceshipConfig::default()),
            ShipInventory::new(&extended, 10_000, []),
            DamageMarks::default(),
            RcsBudget::default(),
            TraderMarket {
                target: [(item.clone(), 1)].into(),
                ..station_market()
            },
        ))
        .id();
    section(&mut world, trader, &|_| {});
    let trading_ship = FrozenBodyType::Ship(Box::new(
        freeze_ship(&world, trader).expect("a bare trader is settled"),
    ));
    let fragment = world.spawn(ShipWreckFragmentMarker).id();
    section(&mut world, fragment, &|section| {
        section.insert(reload());
    });
    let fragment = FrozenBodyType::WreckFragment(
        freeze_wreck_fragment(&world, fragment).expect("a bare wreck is settled"),
    );
    let mined_rock = rock(&mut world, &|node| {
        node.insert(
            ron::from_str::<MinedOre>(&format!(
                "(stock: {{{}: 1}}, at: (0.0, 0.0, 0.0), normal: (1.0, 0.0, 0.0))",
                ron::to_string(item).unwrap()
            ))
            .unwrap(),
        );
    });
    let queued_rock = rock(&mut world, &|node| {
        node.insert(mined_queue());
    });
    let drop = world.spawn((MinedOreDrop, mined_queue())).id();
    let drop = FrozenBodyType::OreDrop(freeze_ore_drop(&world, drop));
    let station = world
        .spawn((
            spaceship_scenario_object(SpaceshipConfig::default()),
            ShipInventory::new(&extended, 10_000, []),
            DamageMarks::default(),
            RcsBudget::default(),
            StationMarker,
            StationPost::Fixed {
                position: Vec3::ZERO,
            },
            rooted(),
            StationAdvancement(0.0),
            StationKeptPort("port".to_string()),
            station_market(),
            StationPdcReserve::full(),
            ron::from_str::<StationStorage>(&format!(
                "(cap_g: 10000, bonus_percent: 0, items: {{{}: 1}})",
                ron::to_string(item).unwrap()
            ))
            .unwrap(),
        ))
        .id();
    section(&mut world, station, &|_| {});
    // The post is written bare, as v0.19.0 wrote it, and a station no tick has
    // posted yet leaves it out.
    let posted = freeze_station(&world, station).expect("a bare station is settled");
    let text = ron::to_string(&posted).unwrap();
    assert!(text.contains("post:Fixed("), "{text}");
    let read: FrozenStation = ron::from_str(&text).unwrap();
    assert_eq!(read.post(), posted.post());
    let post = world.entity_mut(station).take::<StationPost>().unwrap();
    let text = ron::to_string(&freeze_station(&world, station).unwrap()).unwrap();
    assert!(!text.contains("post:"), "{text}");
    assert_eq!(ron::from_str::<FrozenStation>(&text).unwrap().post(), None);
    world.entity_mut(station).insert(post);
    let storing_station = FrozenBodyType::Station(
        Box::new(freeze_station(&world, station).expect("a bare station is settled")),
        Vec::new(),
    );

    let quoted = |id: &str| format!("'{id}'");
    vec![
        (Some("reload_ship"), reload_ship, quoted("reload_ship")),
        (
            Some("suspended_ship"),
            suspended_ship,
            quoted("suspended_ship"),
        ),
        (
            Some("ejecting_ship"),
            ejecting_ship,
            quoted("ejecting_ship"),
        ),
        (Some("trading_ship"), trading_ship, quoted("trading_ship")),
        (None, fragment, format!("a body in sector {east}")),
        (Some("mined_rock"), mined_rock, quoted("mined_rock")),
        (Some("queued_rock"), queued_rock, quoted("queued_rock")),
        (None, drop, format!("a body in sector {east}")),
        (
            Some("storing_station"),
            storing_station,
            quoted("storing_station"),
        ),
    ]
}

/// A saved world that holds an item the loaded catalog lacks is refused by
/// the Load list's check and by open, with the item and its holder, in every
/// holder class and in a chart summary; the check takes no lock. Neither
/// refusal rewrites the save. The same world opens once the catalog holds
/// the item.
#[test]
fn a_world_holding_an_item_the_catalog_lacks_is_refused_by_check_and_open() {
    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Items").unwrap();
    let extended = items_with_lost_core();
    let item = ItemDesignId::from("lost_core");
    let east = SectorCoord::new(1, 0, 0);
    let refused = |_generation: u64, owner: &str| {
        Err(WorldRefusal::Reference(UnresolvedReference {
            family: SavedReferenceType::Item,
            id: "lost_core".to_string(),
            holder: owner.to_string(),
        }))
    };

    // Each generation's state file replaces the last (write_world removes
    // the previous one), so only the just-written case opens; check and open
    // for it before moving to the next.
    write_world(
        &folder,
        &header("Items", 1),
        &state_with_player_item(1, &item),
    )
    .unwrap();
    let saved_files = || {
        std::fs::read_dir(&folder.path)
            .unwrap()
            .map(|entry| entry.unwrap())
            .filter(|entry| entry.file_name() != "world.lock")
            .map(|entry| (entry.file_name(), std::fs::read(entry.path()).unwrap()))
            .collect::<BTreeMap<_, _>>()
    };
    let before = saved_files();
    // check_world takes no lock: it still answers while `lock` is held.
    assert_eq!(
        check_world(root.path(), "items", &content(7)),
        refused(1, "the player ship 'player'")
    );
    drop(lock);
    assert_eq!(
        open_world(root.path(), "items", &content(7)).map(|_| ()),
        refused(1, "the player ship 'player'")
    );
    assert_eq!(saved_files(), before, "refusal leaves the save intact");

    let mut cases: Vec<(FrozenSectors, String)> = vec![
        (
            ledger_with_item("held_ship", east, &item),
            "'held_ship'".to_string(),
        ),
        (
            canister_ledger_with_item(east, 5, &item),
            "the canister 5".to_string(),
        ),
    ];
    cases.extend(
        frozen_item_holders(&item, None)
            .into_iter()
            .map(|(id, body, owner)| (ledger_holding(east, id, &body), owner)),
    );
    let chart_generation = 2 + cases.len() as u64;
    let last = chart_generation;
    for (generation, (sectors, owner)) in (2..).zip(cases) {
        let saved_state = WorldSaveState {
            sectors,
            ..state(generation, 750)
        };
        write_world(&folder, &header("Items", generation), &saved_state).unwrap();
        assert_eq!(
            check_world(root.path(), "items", &content(7)),
            refused(generation, &owner),
            "check_world at generation {generation}"
        );
        assert_eq!(
            open_world(root.path(), "items", &content(7)).map(|_| ()),
            refused(generation, &owner),
            "open_world at generation {generation}"
        );
    }

    // A station summary on the chart names its stock and storage by id.
    let mut chart = Chart::default();
    chart.record_station(
        &GeneratedBodyId::new(east, "cluster_1_0_0_station", 0),
        false,
        false,
        None,
        StationSummary {
            name: "Test station".to_string(),
            stock: vec![(item.clone(), 2)],
            stored: Vec::new(),
        },
        0.0,
    );
    let saved_state = WorldSaveState {
        chart,
        ..state(chart_generation, 750)
    };
    write_world(&folder, &header("Items", chart_generation), &saved_state).unwrap();
    let chart_refused = refused(chart_generation, "the chart");
    assert_eq!(
        check_world(root.path(), "items", &content(7)),
        chart_refused
    );
    assert_eq!(
        open_world(root.path(), "items", &content(7)).map(|_| ()),
        chart_refused
    );

    let (_, _lock, _, saved) = open_world(
        root.path(),
        "items",
        &SaveContent {
            items: extended.clone(),
            ..content(7)
        },
    )
    .unwrap();
    assert_eq!(
        saved.generation, last,
        "the extended catalog opens the last case"
    );
}

/// A save whose state holds an item the armed catalog lacks fails visibly
/// and writes nothing, so the last good save stays.
#[test]
fn a_save_holding_an_item_the_catalog_lacks_fails_and_keeps_the_last_save() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, player) = armed_session(root.path());
    run_until_idle(&mut world);
    assert_eq!(
        world.resource::<WorldSaveSession>().status(),
        &WorldSaveStatus::Saved { generation: 1 }
    );
    let folder = root.path().join("session");
    let saved = std::fs::read(folder.join("state.1.ron")).unwrap();

    let extended = items_with_lost_core();
    let item = ItemDesignId::from("lost_core");
    world
        .entity_mut(player)
        .insert(ShipInventory::new(&extended, 10_000, [(item, 1)]));
    world
        .resource_mut::<WorldSaveSession>()
        .request_leave()
        .expect("no leave save is live");
    run_until_idle(&mut world);
    let WorldSaveStatus::Failed(reason) = world.resource::<WorldSaveSession>().status() else {
        panic!(
            "an item the catalog lacks fails the save, not {:?}",
            world.resource::<WorldSaveSession>().status()
        );
    };
    assert!(reason.contains("the item 'lost_core'"), "{reason}");
    assert_eq!(files(&folder), ["state.1.ron", "world.lock", "world.ron"]);
    assert_eq!(std::fs::read(folder.join("state.1.ron")).unwrap(), saved);
}

/// A live top-level transient with a physics body and no save record fails
/// the save visibly and writes nothing, so the last good save stays; the
/// game keeps running.
#[test]
fn a_save_over_a_physics_transient_with_no_record_fails_and_keeps_the_last_save() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, _player) = armed_session(root.path());
    run_until_idle(&mut world);
    assert_eq!(
        world.resource::<WorldSaveSession>().status(),
        &WorldSaveStatus::Saved { generation: 1 }
    );
    let folder = root.path().join("session");
    let saved = std::fs::read(folder.join("state.1.ron")).unwrap();

    world.spawn((
        Name::new("Mystery Debris"),
        TempEntity(5.0),
        RigidBody::Dynamic,
        Transform::IDENTITY,
    ));
    world
        .resource_mut::<WorldSaveSession>()
        .request_leave()
        .expect("no leave save is live");
    run_until_idle(&mut world);
    let WorldSaveStatus::Failed(reason) = world.resource::<WorldSaveSession>().status() else {
        panic!(
            "a transient with no record fails the save, not {:?}",
            world.resource::<WorldSaveSession>().status()
        );
    };
    assert!(
        reason.contains("'Mystery Debris' is a transient with a physics body and no save record"),
        "{reason}"
    );
    assert_eq!(files(&folder), ["state.1.ron", "world.lock", "world.ron"]);
    assert_eq!(std::fs::read(folder.join("state.1.ron")).unwrap(), saved);
}

/// An owned station's books, including remembered stock and price targets,
/// round-trip. Invalid ownership, item IDs, clocks and stock counts refuse.
#[test]
fn an_owned_stations_books_resume_and_a_ledger_without_its_station_or_catalog_is_refused() {
    use crate::{station_ledger::MarketMemory, StationLedger, StationLedgers};
    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Books").unwrap();
    drop(lock);
    let east = SectorCoord::new(1, 0, 0);
    let station_id = GeneratedBodyId::new(east, "cluster_1_0_0_station", 0);
    let owned_station = |owned: bool| {
        let mut world = World::new();
        let station = world
            .spawn((
                spaceship_scenario_object(SpaceshipConfig::default()),
                ShipInventory::new(&items(), 10_000, []),
                DamageMarks::default(),
                RcsBudget::default(),
                StationMarker,
                StationPost::Fixed {
                    position: Vec3::ZERO,
                },
                rooted(),
                StationAdvancement(0.0),
                StationKeptPort("port".to_string()),
                station_market(),
                StationPdcReserve::full(),
                StationStorage::default(),
            ))
            .id();
        if owned {
            world.entity_mut(station).insert(OwnedStationMarker);
        }
        let frozen = freeze_station(&world, station).expect("a bare station is settled");
        ledger_holding(
            east,
            Some(&station_id.to_string()),
            &FrozenBodyType::Station(Box::new(frozen), Vec::new()),
        )
    };
    let market_id = GeneratedBodyId::new(east, "cluster_1_0_0_station", 1);
    let iron = ItemDesignId::from("base/IronOre");
    let books = |item: ItemDesignId, settled_at: f64, market_count: u32| {
        let mut ledgers = StationLedgers::default();
        let mut ledger = StationLedger::open(settled_at);
        ledger.keep = BTreeMap::from([(item, 3)]);
        let mut market = station_market();
        market.target.insert(iron.clone(), 0);
        ledger.markets.insert(
            market_id.clone(),
            MarketMemory {
                market,
                lawful: true,
                stock: BTreeMap::from([(iron.clone(), market_count)]),
            },
        );
        ledger.slots[0].make = Some(FIXTURE_RECIPE.into());
        ledgers.open(station_id.clone(), ledger);
        ledgers
    };
    let saved = |generation: u64, sectors: FrozenSectors, ledgers: StationLedgers| WorldSaveState {
        sectors,
        research: PlayerResearch::new(&fixture_research(), &[]),
        ledgers,
        clock: WorldClock {
            play_seconds: 100.0,
        },
        ..state(generation, 750)
    };
    let open = || open_world(root.path(), "books", &content(7)).map(|_| ());
    let kept = books(iron.clone(), 40.0, 3);
    write_world(
        &folder,
        &header("Books", 1),
        &saved(1, owned_station(true), kept.clone()),
    )
    .unwrap();
    let (_, lock, _, state) = open_world(root.path(), "books", &content(7))
        .expect("an owned station with its books opens");
    drop(lock);
    assert_eq!(state.ledgers, kept, "the books come back as written");
    assert_eq!(
        state.research,
        PlayerResearch::new(&fixture_research(), &[]),
        "the player's research comes back as written"
    );

    let unreadable = |generation: u64, fault: String| {
        WorldRefusal::Unreadable(format!("state.{generation}.ron: {fault}"))
    };
    let cases = [
        (
            saved(2, FrozenSectors::default(), kept.clone()),
            unreadable(2, format!("the ledger of '{station_id}' books no saved station the player owns")),
        ),
        (
            saved(3, owned_station(false), kept.clone()),
            unreadable(3, format!("the ledger of '{station_id}' books no saved station the player owns")),
        ),
        (
            saved(4, owned_station(true), StationLedgers::default()),
            unreadable(4, format!("the station '{station_id}' is the player's but has no ledger")),
        ),
        (
            saved(5, owned_station(true), books("lost_item".into(), 40.0, 3)),
            WorldRefusal::Reference(UnresolvedReference {
                family: SavedReferenceType::Item,
                id: "lost_item".to_string(),
                holder: format!("the ledger of '{station_id}'"),
            }),
        ),
        (
            saved(6, owned_station(true), books(iron.clone(), 150.0, 3)),
            unreadable(6, format!("the ledger of '{station_id}' is settled to 150 s, past the clock's 100 s")),
        ),
        (
            saved(7, owned_station(true), books(iron.clone(), 40.0, 0)),
            unreadable(7, format!("the market '{market_id}' remembered by '{station_id}' holds a zero count of '{iron}'")),
        ),
    ];
    for (state, expected) in cases {
        let generation = state.generation;
        write_world(&folder, &header("Books", generation), &state).unwrap();
        assert_eq!(open(), Err(expected), "case at generation {generation}");
    }
}

/// The ore an owned station's books keep for a worker on Idle comes back
/// as written; one the catalog lacks refuses the open.
#[test]
fn a_kept_ore_on_idle_resumes_and_one_the_catalog_lacks_is_refused_on_open() {
    use nova_gameplay::prelude::{MineOreType, StationAssignment, WorkerRunType};

    use crate::{StationLedger, StationLedgers, WorkerRecord};
    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Miner").unwrap();
    drop(lock);
    let east = SectorCoord::new(1, 0, 0);
    let station_id = GeneratedBodyId::new(east, "cluster_1_0_0_station", 0);
    let miner_id = GeneratedBodyId::new(east, "cluster_1_0_0_station_miner", 0).to_string();
    // One cell: a station the player owns and its worker on Idle.
    let cell = || -> FrozenSectors {
        let mut world = World::new();
        let station = world
            .spawn((
                spaceship_scenario_object(SpaceshipConfig::default()),
                ShipInventory::new(&items(), 10_000, []),
                DamageMarks::default(),
                RcsBudget::default(),
                StationMarker,
                StationPost::Fixed {
                    position: Vec3::ZERO,
                },
                rooted(),
                StationAdvancement(0.0),
                StationKeptPort("port".to_string()),
                station_market(),
                StationPdcReserve::full(),
                StationStorage::default(),
                OwnedStationMarker,
            ))
            .id();
        let miner = world
            .spawn((
                spaceship_scenario_object(SpaceshipConfig::default()),
                ShipInventory::new(&items(), 10_000, []),
                DamageMarks::default(),
                RcsBudget::default(),
                StationAssignment {
                    station: station_id.clone(),
                    run: WorkerRunType::Idle,
                },
            ))
            .id();
        let station = FrozenBodyType::Station(
            Box::new(freeze_station(&world, station).expect("a bare station is settled")),
            Vec::new(),
        );
        let miner = FrozenBodyType::Ship(Box::new(
            freeze_ship(&world, miner).expect("a bare ship is settled"),
        ));
        let transform = ron::to_string(&Transform::IDENTITY).unwrap();
        let entry = |id: &str, body: &FrozenBodyType| {
            format!(
                "(id: Some({}), name: None, transform: {transform}, visibility: None, \
                 motion: None, body: {}, frozen_at: 0.0)",
                ron::to_string(id).unwrap(),
                ron::to_string(body).unwrap()
            )
        };
        ron::from_str(&format!(
            "{{{}: Visited((cluster_types: [], planets: [], bodies: [{}, {}]))}}",
            ron::to_string(&east).unwrap(),
            entry(&station_id.to_string(), &station),
            entry(&miner_id, &miner)
        ))
        .unwrap()
    };
    // Its books keep `ore` for the worker.
    let books = |ore: ItemDesignId| {
        let mut ledgers = StationLedgers::default();
        let mut ledger = StationLedger::open(0.0);
        ledger.workers.insert(
            miner_id.parse().expect("a generated id"),
            WorkerRecord {
                ore: MineOreType::Ore(ore),
                ..WorkerRecord::new()
            },
        );
        ledgers.open(station_id.clone(), ledger);
        ledgers
    };
    let open = || open_world(root.path(), "miner", &content(7));

    let research = PlayerResearch::new(&fixture_research(), &[]);
    let kept = WorldSaveState {
        sectors: cell(),
        ledgers: books(ItemDesignId::from("base/IronOre")),
        research: research.clone(),
        ..state(1, 750)
    };
    write_world(&folder, &header("Miner", 1), &kept).unwrap();
    let (_, lock, _, loaded) = open().expect("a kept ore the catalog holds opens");
    drop(lock);
    assert_eq!(
        loaded.ledgers, kept.ledgers,
        "the kept ore comes back as written"
    );

    let lost = WorldSaveState {
        sectors: cell(),
        ledgers: books("ghost_ore".into()),
        research,
        ..state(2, 750)
    };
    write_world(&folder, &header("Miner", 2), &lost).unwrap();
    assert_eq!(
        open().map(|_| ()),
        Err(WorldRefusal::Reference(UnresolvedReference {
            family: SavedReferenceType::Item,
            id: "ghost_ore".to_string(),
            holder: format!("the ledger of '{station_id}'"),
        }))
    );
}

#[test]
fn saved_stock_keeps_counts_and_caps_but_refuses_zero_count_stacks() {
    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Stock").unwrap();
    drop(lock);
    let far = SectorCoord::new(30, 0, 0);
    let item = ItemDesignId::from("base/IronOre");
    let iron = ron::to_string(&item).unwrap();
    // These records exercise save validation, not live admission.
    let player_with_hold = |count: u32, capacity_g: u32| {
        let mut world = World::new();
        let ship = world
            .spawn((
                spaceship_scenario_object(SpaceshipConfig::default()),
                ron::from_str::<ShipInventory>(&format!(
                    "(capacity_g: {capacity_g}, stacks: {{{iron}: {count}}})"
                ))
                .unwrap(),
                DamageMarks::default(),
                RcsBudget::default(),
            ))
            .id();
        with_ship(
            state(1, 750).player,
            freeze_ship(&world, ship).expect("a bare ship is settled"),
        )
    };
    let canister_holding = |ore: u32| {
        let mut world = World::new();
        let canister = world
            .spawn((
                cargo_canister(
                    ron::from_str::<CargoCanister>(&format!("(stacks: {{{iron}: {ore}}})"))
                        .unwrap(),
                    Transform::IDENTITY,
                    Vec3::ZERO,
                    AssetRef::from("canister.glb#Scene0"),
                ),
                CargoCanisterRuntimeId(5),
            ))
            .id();
        let frozen = freeze_canister(&world, canister).expect("a whole canister");
        ledger_holding(far, None, &FrozenBodyType::Canister(frozen))
    };
    let station_storing = |ore: u32, cap_g: u32| {
        let mut world = World::new();
        let station = world
            .spawn((
                spaceship_scenario_object(SpaceshipConfig::default()),
                ShipInventory::new(&items(), 10_000, []),
                DamageMarks::default(),
                RcsBudget::default(),
                StationMarker,
                StationPost::Fixed {
                    position: Vec3::ZERO,
                },
                rooted(),
                StationAdvancement(0.0),
                StationKeptPort("port".to_string()),
                station_market(),
                StationPdcReserve::full(),
                ron::from_str::<StationStorage>(&format!(
                    "(cap_g: {cap_g}, bonus_percent: 0, items: {{{iron}: {ore}}})"
                ))
                .unwrap(),
            ))
            .id();
        let frozen = freeze_station(&world, station).expect("a bare station is settled");
        ledger_holding(
            far,
            Some("post"),
            &FrozenBodyType::Station(Box::new(frozen), Vec::new()),
        )
    };

    let check = || check_world(root.path(), "stock", &content(7));
    let open = || open_world(root.path(), "stock", &content(7));

    // The distant storage is over its saved cap. A wreck canister can also
    // exceed the jettison cap. Neither changes the saved count or capacity.
    for (generation, sectors) in [(1, station_storing(2, 15_000)), (2, canister_holding(400))] {
        let checkpoint = WorldSaveState {
            player: player_with_hold(1, 5_000),
            sectors,
            ..state(generation, 750)
        };
        write_world(&folder, &header("Stock", generation), &checkpoint).unwrap();
        check().unwrap();
        let (_, _lock, _, saved) = open().unwrap();
        let hold = saved.player.controlled_ship().unwrap().1.inventory();
        assert_eq!(hold.capacity_g(), 5_000);
        assert_eq!(hold.stacks().collect::<Vec<_>>(), [(&item, 1)]);
        let bodies: Vec<_> = saved
            .sectors
            .iter()
            .flat_map(|(_, record)| record.each_body())
            .collect();
        match bodies.as_slice() {
            [body] => match body.body() {
                FrozenBodyType::Station(station, _) if generation == 1 => {
                    assert_eq!(station.storage().cap_g(), 15_000);
                    assert_eq!(station.storage().stacks().collect::<Vec<_>>(), [(&item, 2)]);
                }
                FrozenBodyType::Canister(canister) if generation == 2 => {
                    assert_eq!(
                        canister.contents().stacks().collect::<Vec<_>>(),
                        [(&item, 400)]
                    );
                }
                other => panic!("unexpected stock owner: {other:?}"),
            },
            _ => panic!("expected one distant stock owner"),
        }
    }

    let waiting = ron::from_str::<CargoCanister>(&format!("(stacks: {{{iron}: 0}})")).unwrap();
    let (id, body, _) = frozen_item_holders(&item, Some(waiting))
        .into_iter()
        .find(|(id, _, _)| *id == Some("ejecting_ship"))
        .unwrap();
    let malformed = [
        (
            player_with_hold(0, 5_000),
            FrozenSectors::default(),
            "the player ship 'player'",
        ),
        (
            player_with_hold(1, 5_000),
            station_storing(0, 15_000),
            "storage at 'post'",
        ),
        (
            player_with_hold(1, 5_000),
            canister_holding(0),
            "the canister 5",
        ),
        (
            player_with_hold(1, 5_000),
            ledger_holding(far, id, &body),
            "an ejection canister on 'ejecting_ship'",
        ),
    ];
    for (generation, (player, sectors, owner)) in (3..).zip(malformed) {
        let checkpoint = WorldSaveState {
            player,
            sectors,
            ..state(generation, 750)
        };
        write_world(&folder, &header("Stock", generation), &checkpoint).unwrap();
        let path = folder.path.join(super::state_file(generation));
        let state_bytes = std::fs::read(&path).unwrap();
        let header_path = folder.path.join(super::HEADER_FILE);
        let header_bytes = std::fs::read(&header_path).unwrap();
        let refusal = WorldRefusal::Unreadable(format!(
            "state.{generation}.ron: {owner} holds a zero count of '{item}'"
        ));
        assert_eq!(check(), Err(refusal.clone()));
        assert_eq!(open().map(|_| ()), Err(refusal));
        assert_eq!(std::fs::read(&path).unwrap(), state_bytes);
        assert_eq!(std::fs::read(&header_path).unwrap(), header_bytes);
    }
}

/// Every living saved station prices a visit by its market, so a Load
/// refuses one with no market, or with role preferences that
/// price nothing, before a visit could dock there; the same station with a
/// valid market opens.
#[test]
fn a_load_refuses_a_living_station_with_no_market_or_an_unpriceable_one() {
    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Market").unwrap();
    drop(lock);
    let east = SectorCoord::new(1, 0, 0);
    let trading_station = |market: Option<TraderMarket>| {
        let mut world = World::new();
        let station = world
            .spawn((
                spaceship_scenario_object(SpaceshipConfig::default()),
                ShipInventory::new(&items(), 10_000, []),
                DamageMarks::default(),
                RcsBudget::default(),
                StationMarker,
                StationPost::Fixed {
                    position: Vec3::ZERO,
                },
                rooted(),
                StationAdvancement(0.0),
                StationKeptPort("port".to_string()),
                StationPdcReserve::full(),
                StationStorage::default(),
            ))
            .id();
        if let Some(market) = market {
            world.entity_mut(station).insert(market);
        }
        let frozen = freeze_station(&world, station).expect("a bare station is settled");
        ledger_holding(
            east,
            Some("post"),
            &FrozenBodyType::Station(Box::new(frozen), Vec::new()),
        )
    };
    let market = |role_preference: [f32; 4]| TraderMarket {
        cluster: ClusterType::RockOnly,
        civilization: CivilizationId {
            world_seed: 1,
            node: [0, 0, 0],
        },
        role_preference,
        target: BTreeMap::new(),
    };
    let open = || open_world(root.path(), "market", &content(7));
    let cases = [
        (
            trading_station(None),
            "the living station 'post' prices by no market",
        ),
        (
            trading_station(Some(market([0.0; 4]))),
            "'post' prices by role preferences [0.0, 0.0, 0.0, 0.0]; each finite and at least \
             0, summing above 0",
        ),
    ];
    for (generation, (sectors, expected)) in (1..).zip(cases) {
        let saved_state = WorldSaveState {
            sectors,
            ..state(generation, 750)
        };
        write_world(&folder, &header("Market", generation), &saved_state).unwrap();
        assert_eq!(
            open().map(|_| ()),
            Err(WorldRefusal::Unreadable(format!(
                "state.{generation}.ron: {expected}"
            ))),
            "case at generation {generation}"
        );
    }
    let priced = WorldSaveState {
        sectors: trading_station(Some(market([1.0, 0.0, 0.0, 0.0]))),
        ..state(3, 750)
    };
    write_world(&folder, &header("Market", 3), &priced).unwrap();
    let (_, lock, _, saved) = open().expect("a station with a valid market opens");
    assert_eq!(saved.generation, 3);
    drop(lock);
}

/// A clock reading the play-time clock never wrote: not finite, or below
/// zero. The clock starts at zero and only advances, so every stamp in the
/// save reads against it.
#[test]
fn a_world_whose_clock_is_not_finite_or_negative_is_refused_on_open() {
    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Clock").unwrap();
    drop(lock);
    for (generation, play_seconds) in (1..).zip([f64::NAN, f64::INFINITY, -1.0]) {
        let saved_state = WorldSaveState {
            clock: WorldClock { play_seconds },
            ..state(generation, 750)
        };
        write_world(&folder, &header("Clock", generation), &saved_state).unwrap();
        assert_eq!(
            open_world(root.path(), "clock", &content(7)).map(|_| ()),
            Err(WorldRefusal::Unreadable(format!(
                "state.{generation}.ron: the clock reads {play_seconds} s of play, which no \
                 session wrote"
            ))),
            "case at generation {generation}"
        );
    }
}

/// A ledger body stamped as frozen after the saved clock, or at a reading
/// no clock wrote, is a save no session produced: its thaw would read a
/// negative elapsed time.
#[test]
fn a_world_whose_body_froze_ahead_of_the_clock_is_refused_on_open() {
    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Stamp").unwrap();
    drop(lock);
    let east = SectorCoord::new(1, 0, 0);
    let ship = FrozenBodyType::Ship(Box::new(into_flown(state(1, 0).player).ship));
    for (generation, frozen_at) in (1..).zip([5.0, f64::NAN, -1.0]) {
        let saved_state = WorldSaveState {
            sectors: ledger_holding_at(east, Some("hauler"), &ship, frozen_at),
            clock: WorldClock { play_seconds: 2.0 },
            ..state(generation, 750)
        };
        write_world(&folder, &header("Stamp", generation), &saved_state).unwrap();
        assert_eq!(
            open_world(root.path(), "stamp", &content(7)).map(|_| ()),
            Err(WorldRefusal::Unreadable(format!(
                "state.{generation}.ron: 'hauler' froze at {frozen_at} s of play, which the \
                 clock at 2 s never wrote"
            ))),
            "case at generation {generation}"
        );
    }

    let within = WorldSaveState {
        sectors: ledger_holding_at(east, Some("hauler"), &ship, 2.0),
        clock: WorldClock { play_seconds: 2.0 },
        ..state(4, 750)
    };
    write_world(&folder, &header("Stamp", 4), &within).unwrap();
    let (_, lock, _, saved) = open_world(root.path(), "stamp", &content(7)).unwrap();
    assert_eq!(saved.generation, 4, "a body frozen at the clock opens");
    drop(lock);
}

/// A frozen trader whose role preferences sum to nothing, or hold a value
/// the generator never draws, would panic at its first price: the open
/// refuses it instead.
#[test]
fn a_world_whose_trader_has_no_role_preference_is_refused_on_open() {
    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Trader").unwrap();
    drop(lock);
    let east = SectorCoord::new(1, 0, 0);
    let trader_preferring = |role_preference: [f32; 4]| {
        let mut world = World::new();
        let ship = world
            .spawn((
                spaceship_scenario_object(SpaceshipConfig::default()),
                ShipInventory::default(),
                DamageMarks::default(),
                RcsBudget::default(),
                TraderMarket {
                    cluster: ClusterType::RockOnly,
                    civilization: CivilizationId {
                        world_seed: 42,
                        node: [1, 0, 0],
                    },
                    role_preference,
                    target: BTreeMap::new(),
                },
            ))
            .id();
        let frozen = freeze_ship(&world, ship).expect("a bare ship is settled");
        ledger_holding(
            east,
            Some("trader"),
            &FrozenBodyType::Ship(Box::new(frozen)),
        )
    };
    let cases = [[0.0; 4], [1.0, f32::NAN, 0.0, 0.0], [2.0, -1.0, 0.0, 0.0]];
    for (generation, role_preference) in (1..).zip(cases) {
        let saved_state = WorldSaveState {
            sectors: trader_preferring(role_preference),
            ..state(generation, 750)
        };
        write_world(&folder, &header("Trader", generation), &saved_state).unwrap();
        assert_eq!(
            open_world(root.path(), "trader", &content(7)).map(|_| ()),
            Err(WorldRefusal::Unreadable(format!(
                "state.{generation}.ron: 'trader' prices by role preferences \
                 {role_preference:?}; each finite and at least 0, summing above 0"
            ))),
            "case at generation {generation}"
        );
    }

    let within = WorldSaveState {
        sectors: trader_preferring([1.0, 1.0, 0.0, 0.0]),
        ..state(4, 750)
    };
    write_world(&folder, &header("Trader", 4), &within).unwrap();
    let (_, lock, _, saved) = open_world(root.path(), "trader", &content(7)).unwrap();
    assert_eq!(saved.generation, 4, "a trader with a preference opens");
    drop(lock);
}

/// A station's PDC reserve opens as it froze, and one no session could
/// write - above its capacity, or with a fraction of a round outside
/// `[0, 1)` - is refused rather than clamped.
#[test]
fn a_saved_station_pdc_reserve_opens_as_it_froze_and_a_malformed_one_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Reserve").unwrap();
    drop(lock);
    let east = SectorCoord::new(1, 0, 0);
    let station_holding = |reserve: StationPdcReserve| {
        let mut world = World::new();
        let station = world
            .spawn((
                spaceship_scenario_object(SpaceshipConfig::default()),
                ShipInventory::new(&items(), 10_000, []),
                DamageMarks::default(),
                RcsBudget::default(),
                StationMarker,
                StationPost::Fixed {
                    position: Vec3::ZERO,
                },
                rooted(),
                StationAdvancement(0.0),
                StationKeptPort("port".to_string()),
                station_market(),
                StationStorage::new(0),
                reserve,
            ))
            .id();
        let frozen = freeze_station(&world, station).expect("a bare station is settled");
        ledger_holding(
            east,
            Some("post"),
            &FrozenBodyType::Station(Box::new(frozen), Vec::new()),
        )
    };
    let reserve = |rounds, progress| StationPdcReserve { rounds, progress };
    let cases = [
        (
            reserve(10_001, 0.0),
            "the PDC reserve holds 10001 rounds, above its capacity of 10000".to_string(),
        ),
        (
            reserve(0, 1.0),
            "the PDC reserve's next round is 1 recharged, outside [0, 1)".to_string(),
        ),
        (
            reserve(0, -0.5),
            "the PDC reserve's next round is -0.5 recharged, outside [0, 1)".to_string(),
        ),
        (
            reserve(0, f64::NAN),
            "the PDC reserve's next round is NaN recharged, outside [0, 1)".to_string(),
        ),
    ];
    for (generation, (bad, fault)) in (1..).zip(cases) {
        let saved_state = WorldSaveState {
            sectors: station_holding(bad),
            ..state(generation, 750)
        };
        write_world(&folder, &header("Reserve", generation), &saved_state).unwrap();
        assert_eq!(
            open_world(root.path(), "reserve", &content(7)).map(|_| ()),
            Err(WorldRefusal::Unreadable(format!(
                "state.{generation}.ron: 'post': {fault}"
            ))),
            "case at generation {generation}"
        );
    }

    let depleted = reserve(1_234, 0.25);
    let within = WorldSaveState {
        sectors: station_holding(depleted),
        ..state(5, 750)
    };
    write_world(&folder, &header("Reserve", 5), &within).unwrap();
    let (_, lock, _, saved) = open_world(root.path(), "reserve", &content(7)).unwrap();
    let reserves: Vec<StationPdcReserve> = saved
        .sectors
        .iter()
        .flat_map(|(_, sector)| sector.bodies())
        .filter_map(|body| match body.body() {
            FrozenBodyType::Station(station, _) => Some(*station.pdc_reserve()),
            _ => None,
        })
        .collect();
    assert_eq!(reserves, [depleted], "the reserve opens as it froze");
    drop(lock);
}

/// A saved repair job or rescue call that names a section the ship's
/// design lacks, and a craft queue with a recipe the catalog lacks, a step
/// past its batch count, over the batch cap or holding too little input,
/// refuses the load, naming the ship and the fault, rather than drop the
/// job. A free ship step of a recipe whose node the saved player research
/// does not hold loads: the research opened it at Craft. A recipe the
/// catalog lacks, an item a step's
/// accepted terms name that the catalog lacks, and a section the loaded
/// catalog design lacks, refuse as a missing recipe, item or design
/// section by holder, in preview and open alike, with the save left as
/// written; a section an inline design lacks stays unreadable.
#[test]
fn a_saved_job_on_a_section_the_design_lacks_or_of_an_unknown_recipe_is_refused_on_open() {
    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Jobs").unwrap();
    drop(lock);
    // A plate job on `ghost`, a section entity the empty design never
    // spawned, the rescue call `call` and the craft queue `craft`, on the
    // inline empty design or the empty catalog design `test/hull`.
    let player_on = |catalog: bool,
                     plate_job: bool,
                     call: Option<nova_ship::prelude::ShipRescueCall>,
                     craft: Option<nova_ship::prelude::ShipCraftQueue>| {
        let mut world = World::new();
        let ghost = world.spawn(EntityId("ghost".to_string())).id();
        let config = if catalog {
            SpaceshipConfig {
                design: nova_scenario::prelude::ShipDesignSource::Prototype {
                    id: "test/hull".into(),
                    section_patches: default(),
                },
                ..default()
            }
        } else {
            SpaceshipConfig::default()
        };
        let mut ship = world.spawn((
            spaceship_scenario_object(config),
            ShipInventory::new(&items(), 10_000, []),
            DamageMarks::default(),
            RcsBudget::default(),
        ));
        if plate_job {
            ship.insert(nova_ship::prelude::ShipRepairJobs(vec![
                nova_ship::prelude::RepairJob::plates(
                    "ghost".to_string(),
                    ghost,
                    "HULL-9".to_string(),
                    1,
                    ("base/HullPlate".into(), 20.0, 4.0),
                ),
            ]));
        }
        if let Some(call) = call {
            ship.insert(call);
        }
        if let Some(craft) = craft {
            ship.insert(craft);
        }
        let ship = ship.id();
        with_ship(
            state(1, 750).player,
            freeze_ship(&world, ship).expect("a bare ship is settled"),
        )
    };
    let player_with = |plate_job: bool,
                       call: Option<nova_ship::prelude::ShipRescueCall>,
                       craft: Option<nova_ship::prelude::ShipCraftQueue>| {
        player_on(false, plate_job, call, craft)
    };
    let call = nova_ship::prelude::ShipRescueCall::new(
        GeneratedBodyId::new(SectorCoord::new(1, 0, 0), "cluster_station", 0),
        CivilizationId {
            world_seed: 1,
            node: [0, 0, 0],
        },
        Meters3::ZERO,
        vec![nova_ship::prelude::RescueRebuild {
            section: "ghost".to_string(),
            code: "DOCK-1".to_string(),
        }],
    );
    let queue_with = |edit: &dyn Fn(&mut nova_ship::prelude::CraftQueueStep)| {
        let mut queue = fixture_queue(FIXTURE_RECIPE, 2);
        edit(&mut queue.steps[0]);
        Some(queue)
    };
    let queue_fault = |fault: &str| {
        format!("the player ship 'player' has a craft queue no session wrote: {fault}")
    };
    let past = queue_fault("craft step 0 has 2 of 2 batches done");
    let over_max = queue_fault(&format!(
        "craft step 0 has 0 of {} batches done",
        nova_gameplay::prelude::CRAFT_BATCHES_MAX + 1
    ));
    let short =
        queue_fault("craft step 0 holds 0 and is owed 0 of 'base/IronOre' but its batches take 2");
    let cases = [
        (
            player_with(true, None, None),
            "the player ship 'player' runs repair job HULL-9 on section 'ghost', which its \
             design lacks",
        ),
        (
            player_with(false, Some(call.clone()), None),
            "the player ship 'player' carries a rescue call rebuilding section 'ghost', which \
             its design lacks",
        ),
        (
            player_with(false, None, queue_with(&|step| step.done = 2)),
            past.as_str(),
        ),
        (
            player_with(
                false,
                None,
                queue_with(&|step| {
                    step.queued = nova_gameplay::prelude::CRAFT_BATCHES_MAX + 1;
                    step.held = [("base/IronOre".into(), step.queued)].into();
                }),
            ),
            over_max.as_str(),
        ),
        (
            player_with(false, None, queue_with(&|step| step.held.clear())),
            short.as_str(),
        ),
    ];
    for (generation, (player, fault)) in (1..).zip(cases) {
        let saved_state = WorldSaveState {
            player,
            ..state(generation, 750)
        };
        write_world(&folder, &header("Jobs", generation), &saved_state).unwrap();
        assert_eq!(
            open_world(root.path(), "jobs", &content(7)).map(|_| ()),
            Err(WorldRefusal::Unreadable(format!(
                "state.{generation}.ron: {fault}"
            ))),
            "case at generation {generation}"
        );
    }

    let catalog = SaveContent {
        designs: GameShipDesigns(vec![nova_scenario::prelude::ShipDesignPrototype {
            id: "test/hull".into(),
            name: "Test hull".to_string(),
            design: default(),
        }]),
        ..content(7)
    };
    let missing = |family, id: &str, holder: &str| {
        Err(WorldRefusal::Reference(UnresolvedReference {
            family,
            id: id.to_string(),
            holder: holder.to_string(),
        }))
    };
    let typed = [
        (
            player_on(
                false,
                false,
                None,
                queue_with(&|step| step.recipe = "base/refine".into()),
            ),
            missing(
                SavedReferenceType::Recipe,
                "base/refine",
                "craft step 0 of the player ship 'player'",
            ),
        ),
        (
            player_on(
                false,
                false,
                None,
                queue_with(&|step| step.terms.output = "base/Gone".into()),
            ),
            missing(
                SavedReferenceType::Item,
                "base/Gone",
                "the player ship 'player'",
            ),
        ),
        (
            player_on(true, true, None, None),
            missing(
                SavedReferenceType::DesignSection,
                "ghost",
                "repair job HULL-9 of the player ship 'player', design 'test/hull'",
            ),
        ),
        (
            player_on(true, false, Some(call.clone()), None),
            missing(
                SavedReferenceType::DesignSection,
                "ghost",
                "the rescue call of the player ship 'player', design 'test/hull'",
            ),
        ),
    ];
    for (generation, (player, expected)) in (200..).zip(typed) {
        let saved_state = WorldSaveState {
            player,
            ..state(generation, 750)
        };
        assert_eq!(
            read_refs(root.path(), &saved_state, &catalog),
            expected,
            "typed case at generation {generation}"
        );
    }
    // A node now opens the recipe, and the saved player does not hold it:
    // the free ship step of the saved queue loads as it was saved, still a
    // ship step, not a paid station step.
    let mut nodes: Vec<_> = fixture_research().iter().cloned().collect();
    let spine = fixture_research()
        .starting_nodes()
        .next()
        .cloned()
        .expect("the fixture tree has a root");
    nodes.push(nova_gameplay::prelude::ResearchNodeDesign {
        id: "fixture_gate".into(),
        needs: vec![spine.id.clone()],
        effects: vec![nova_gameplay::prelude::ResearchEffectType::UnlockRecipe(
            FIXTURE_RECIPE.into(),
        )],
        ..spine
    });
    let gated = nova_gameplay::prelude::GameResearchTree::new(nodes);
    let generation = 100;
    let saved_state = WorldSaveState {
        player: player_with(false, None, queue_with(&|_| {})),
        ..state(generation, 750)
    };
    write_world(&folder, &header("Jobs", generation), &saved_state).unwrap();
    let (_, _, _, opened) = open_world(
        root.path(),
        "jobs",
        &SaveContent {
            research: gated.clone(),
            ..content(7)
        },
    )
    .expect("a ship step the research no longer opens on board loads");
    assert_eq!(
        flown(&opened.player).ship.craft_queue(),
        flown(&saved_state.player).ship.craft_queue()
    );
}

/// A dev save with a field rebuild job, a variant this build does not have,
/// is refused as another layout and left on disk as it was: no migration
/// drops or rewrites the job.
#[test]
fn a_saved_field_rebuild_job_is_refused_on_open_and_left_on_disk() {
    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Jobs").unwrap();
    let mut world = World::new();
    let ghost = world.spawn(EntityId("ghost".to_string())).id();
    let ship = world
        .spawn((
            spaceship_scenario_object(SpaceshipConfig::default()),
            ShipInventory::new(&items(), 10_000, []),
            DamageMarks::default(),
            RcsBudget::default(),
            nova_ship::prelude::ShipRepairJobs(vec![nova_ship::prelude::RepairJob::plates(
                "ghost".to_string(),
                ghost,
                "HULL-9".to_string(),
                1,
                ("base/HullPlate".into(), 20.0, 4.0),
            )]),
        ))
        .id();
    let saved_state = WorldSaveState {
        player: with_ship(
            state(1, 750).player,
            freeze_ship(&world, ship).expect("a bare ship is settled"),
        ),
        ..state(1, 750)
    };
    write_world(&folder, &header("Jobs", 1), &saved_state).unwrap();
    drop(lock);
    let path = folder.path.join("state.1.ron");
    let written = std::fs::read_to_string(&path).unwrap();
    let plates = "Plates(queued:1,spent:0,elapsed_secs:0.0)";
    assert_eq!(written.matches(plates).count(), 1, "{written}");
    let old = written.replacen(
        plates,
        "FieldRebuild(parts:{\"Panel\":1},duration_secs:20.0)",
        1,
    );
    std::fs::write(&path, &old).unwrap();
    let names = files(&folder.path);

    let Err(WorldRefusal::Unreadable(reason)) =
        open_world(root.path(), "jobs", &content(7)).map(|_| ())
    else {
        panic!("a save with a field rebuild job opened");
    };
    assert!(
        reason.starts_with(&format!(
            "state.1.ron does not match the {WORLD_SAVE_VERSION} layout"
        )) && reason.contains("FieldRebuild"),
        "{reason}"
    );
    assert_eq!(files(&folder.path), names);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), old);
}

/// A saved consumable effect of an item no consumable takes, or a clock
/// below zero, refuses the load, naming the ship and the item.
#[test]
fn a_saved_consumable_effect_unknown_or_below_zero_is_refused_on_open() {
    use nova_gameplay::prelude::RepairOnUse;
    use nova_ship::prelude::ShipConsumableEffect;

    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Effects").unwrap();
    drop(lock);
    let consumables = ItemUseRules::from([(
        nova_lang::ast::SlashId::new("base/RepairKit"),
        RepairOnUse {
            health: 80.0,
            duration_secs: 10.0,
        },
    )]);
    let player_with = |item: &str, elapsed_secs: f32| {
        let mut world = World::new();
        let ship = world
            .spawn((
                spaceship_scenario_object(SpaceshipConfig::default()),
                ShipInventory::new(&items(), 10_000, []),
                DamageMarks::default(),
                RcsBudget::default(),
                ShipConsumableEffect {
                    item: item.into(),
                    elapsed_secs,
                },
            ))
            .id();
        with_ship(
            state(1, 750).player,
            freeze_ship(&world, ship).expect("a bare ship is settled"),
        )
    };
    let cases = [
        (
            player_with("base/Medkit", 1.0),
            WorldRefusal::Reference(UnresolvedReference {
                family: SavedReferenceType::Consumable,
                id: "base/Medkit".to_string(),
                holder: "the running effect of the player ship 'player'".to_string(),
            }),
        ),
        (
            player_with("base/RepairKit", -1.0),
            WorldRefusal::Unreadable(
                "state.2.ron: the player ship 'player' runs a consumable effect of \
                 'base/RepairKit' at -1 s of 10 s, which no session wrote"
                    .to_string(),
            ),
        ),
    ];
    for (generation, (player, fault)) in (1..).zip(cases) {
        let saved_state = WorldSaveState {
            player,
            ..state(generation, 750)
        };
        write_world(&folder, &header("Effects", generation), &saved_state).unwrap();
        assert_eq!(
            open_world(
                root.path(),
                "effects",
                &SaveContent {
                    consumables: BTreeMap::from([(
                        FIXTURE_SCENARIO_ID.to_string(),
                        consumables.clone()
                    )]),
                    ..content(7)
                }
            )
            .map(|_| ()),
            Err(fault),
            "case at generation {generation}"
        );
    }
    let saved_state = WorldSaveState {
        player: player_with("base/RepairKit", 4.0),
        ..state(3, 750)
    };
    write_world(&folder, &header("Effects", 3), &saved_state).unwrap();
    let (_, _, _, read_back) = open_world(
        root.path(),
        "effects",
        &SaveContent {
            consumables: BTreeMap::from([(FIXTURE_SCENARIO_ID.to_string(), consumables.clone())]),
            ..content(7)
        },
    )
    .expect("a running repair on the same loaded rule opens");
    assert_eq!(
        flown(&read_back.player).ship.consumable_effect(),
        Some(&ShipConsumableEffect {
            item: "base/RepairKit".into(),
            elapsed_secs: 4.0,
        })
    );
}

/// Every frozen ship's RCS magazine is a reading a session wrote: finite,
/// not negative, idle not negative, and spent at most its hull's own
/// capacity for the design it froze with. A neutralized sector ship carries
/// its brake state. A load refuses one that reading could not have, naming the
/// ship.
#[test]
fn a_saved_ships_rcs_magazine_overspent_negative_non_finite_or_brakeless_is_refused_on_open() {
    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Rcs").unwrap();
    drop(lock);
    let capacity = RcsBudget::capacity_for_sections(0);
    let player_with_rcs = |spent: f32, idle: f32| {
        let mut world = World::new();
        let ship = world
            .spawn((
                spaceship_scenario_object(SpaceshipConfig::default()),
                ShipInventory::new(&items(), 10_000, []),
                DamageMarks::default(),
                RcsBudget {
                    capacity,
                    spent,
                    idle,
                    applied: 0.0,
                },
            ))
            .id();
        with_ship(
            state(1, 750).player,
            freeze_ship(&world, ship).expect("a bare ship is settled"),
        )
    };
    let cases = [
        (
            player_with_rcs(capacity + 1.0, 0.0),
            format!(
                "the player ship 'player' spent {} of an RCS magazine of {capacity}",
                capacity + 1.0
            ),
        ),
        (
            player_with_rcs(-1.0, 0.0),
            "the player ship 'player' carries an RCS magazine spent -1 idle 0 s, which no \
             session wrote"
                .to_string(),
        ),
        (
            player_with_rcs(0.0, f32::NAN),
            "the player ship 'player' carries an RCS magazine spent 0 idle NaN s, which no \
             session wrote"
                .to_string(),
        ),
    ];
    for (generation, (player, fault)) in (1..).zip(cases) {
        let saved_state = WorldSaveState {
            player,
            ..state(generation, 750)
        };
        write_world(&folder, &header("Rcs", generation), &saved_state).unwrap();
        assert_eq!(
            open_world(root.path(), "rcs", &content(7)).map(|_| ()),
            Err(WorldRefusal::Unreadable(format!(
                "state.{generation}.ron: {fault}"
            ))),
            "case at generation {generation}"
        );
    }

    let within = WorldSaveState {
        player: player_with_rcs(capacity - 1.0, 2.0),
        ..state(4, 750)
    };
    write_world(&folder, &header("Rcs", 4), &within).unwrap();
    let (_, lock, _, saved) = open_world(root.path(), "rcs", &content(7)).unwrap();
    assert_eq!(
        (
            flown(&saved.player).ship.rcs_spent(),
            flown(&saved.player).ship.rcs_idle(),
        ),
        (capacity - 1.0, 2.0),
        "an RCS magazine within capacity opens as it froze"
    );
    drop(lock);

    // No `nova_ship` observer runs here, so the brake is whatever the test
    // inserts beside the marker.
    let east = SectorCoord::new(1, 0, 0);
    let neutralized_hauler = |brake: Option<NeutralizedBrakeType>| {
        let mut world = World::new();
        let ship = world
            .spawn((
                spaceship_scenario_object(SpaceshipConfig::default()),
                ShipInventory::default(),
                DamageMarks::default(),
                RcsBudget::default(),
                NeutralizedMarker,
            ))
            .id();
        if let Some(brake) = brake {
            world.entity_mut(ship).insert(brake);
        }
        let frozen = freeze_ship(&world, ship).expect("a bare ship is settled");
        ledger_holding(
            east,
            Some("hauler"),
            &FrozenBodyType::Ship(Box::new(frozen)),
        )
    };
    let brakeless = WorldSaveState {
        sectors: neutralized_hauler(None),
        ..state(5, 750)
    };
    write_world(&folder, &header("Rcs", 5), &brakeless).unwrap();
    assert_eq!(
        open_world(root.path(), "rcs", &content(7)).map(|_| ()),
        Err(WorldRefusal::Unreadable(
            "state.5.ron: 'hauler' froze neutralized with no RCS brake state, so a thaw would \
             restart its brake"
                .to_string()
        )),
    );

    let rested = WorldSaveState {
        sectors: neutralized_hauler(Some(NeutralizedBrakeType::Rested)),
        ..state(6, 750)
    };
    write_world(&folder, &header("Rcs", 6), &rested).unwrap();
    let (_, lock, _, saved) = open_world(root.path(), "rcs", &content(7)).unwrap();
    let brakes: Vec<_> = saved
        .sectors
        .iter()
        .flat_map(|(_, sector)| sector.bodies())
        .filter_map(|body| match body.body() {
            FrozenBodyType::Ship(ship) => Some(ship.brake()),
            _ => None,
        })
        .collect();
    assert_eq!(
        brakes,
        [Some(NeutralizedBrakeType::Rested)],
        "a neutralized sector ship opens with the brake state it froze with"
    );
    drop(lock);
}

/// A real DOCK between the player and a living station - captured through
/// `DockingConnectionRequest`/`DockingHelmRequest`, not a hand-built
/// `DockingConnection` - saved, and Loaded back through the production
/// resume path (`apply_controls` -> `restore_docking_connection` +
/// `echo_restored_dock`). The first real `FixedUpdate` tick after the
/// restore runs avian's own solver against real colliders on both hulls: the
/// assembly pass measures the restored pair and drives it, no panic, no
/// `UndockSeparation`, one connection.
///
/// `echo_restored_dock`'s own contract - a restored dock fires no
/// `OnDocked` - is proven directly in `nova_scenario::loader::trackers`
/// (`a_restored_dock_reports_no_capture_and_one_release`): the tracker system
/// and its `DockEcho` marker are private to that crate's `loader` module, so
/// this test cannot independently recount `OnDocked` from `nova_world_base`.
#[test]
fn a_load_restores_a_real_station_dock_through_a_real_physics_tick() {
    use avian3d::prelude::{Collider, ColliderDensity};
    use nova_ship::prelude::{
        DockedAssembly, DockedStation, DockingConnectionRequest, DockingSectionPlugin,
        UndockSeparation,
    };

    /// A hull's own collider, under its root: what avian needs to compute a
    /// mass, and what a contact fault would need to find. `HullRadius` is
    /// normally published by the section pass this fixture does not run; the
    /// assembly measure reads it as `NaN` without one, which is a fault, not
    /// a docked pair.
    fn hull_collider(world: &mut World, ship: Entity) {
        world.spawn((
            ChildOf(ship),
            Transform::default(),
            Collider::cuboid(1.0, 1.0, 1.0),
            ColliderDensity(1.0),
        ));
        world
            .entity_mut(ship)
            .insert(nova_ship::prelude::HullRadius(1.0));
    }

    /// A living station named `id`, nose to nose with the fixture's player
    /// (`Transform::from_xyz(5.0, 0.0, -2.0)`, `Rotation::IDENTITY`) half a
    /// cell further down -Z, facing back: well inside the shipped 10 m
    /// capture distance.
    fn spawn_station(world: &mut World, id: &str) -> (Entity, Entity) {
        let position = Vec3::new(5.0, 0.0, -3.5);
        let station = world
            .spawn((
                spaceship_scenario_object(SpaceshipConfig::default()),
                StationMarker,
                ShipInventory::default(),
                DamageMarks::default(),
                RcsBudget::default(),
                EntityId(id.to_string()),
                Transform::from_translation(position)
                    .with_rotation(Quat::from_rotation_y(std::f32::consts::PI)),
                // `derive_station_post` is the production source, from the
                // section-build pass this fixture does not run; a save
                // refuses a living station with no post, so the fixture
                // supplies the one that pass would derive for a parked hull.
                StationPost::Fixed { position },
                rooted(),
                StationAdvancement(0.0),
                StationKeptPort("port".to_string()),
                station_market(),
                StationStorage::new(0),
                StationPdcReserve::full(),
            ))
            .id();
        hull_collider(world, station);
        (station, spawn_port(world, station, "station_port"))
    }

    /// The real physics and docking stack, over the production save systems,
    /// unfinished: avian defers resources (`SpatialQueryDiagnostics`) to
    /// `finish()`, which the caller must run once every plugin is added.
    fn unfinished_physics_app() -> App {
        let mut app = nova_gameplay::test_support::unfinished_integrity_physics_app();
        app.add_plugins(DockingSectionPlugin { render: false });
        // The Load restores the dock forecasts NovaFlightPlugin keeps; this
        // rig skips `WorldSaveTestPlugin`, which adds them.
        app.add_plugins(nova_ship::prelude::DockForecastPlugin);
        app
    }

    /// [`load_in`] with the physics stack finished before the world is taken
    /// out of the app: `load_in` adds `WorldSaveTestPlugin` itself and never
    /// finishes, which plain `App::add_plugins` after avian's own `finish()`
    /// would panic on.
    fn load_physics(mut app: App, root: &Path, digest: u64, roles: &GameStartRoles) -> World {
        // No `WorldSaveTestPlugin` here: `request_world_save` arms the
        // session and wants a save the instant `WorldConfig` is first seen,
        // on this very frame - before anything could drop it. This
        // fixture's restored station is spawned by hand rather than thawed
        // through a real materialize, so that save would double-freeze it
        // over the (0, 0, 0) record `restore_resumed_world` just restored.
        // `restore_resumed_transients` runs directly instead of through
        // `Update`, which this test's own `frame()` call still carries
        // through `FixedUpdate` for the real physics tick.
        app.finish();
        let mut world = std::mem::take(app.world_mut());
        crate::test_support::arm_save_fixture(&mut world);
        let mut config = world
            .remove_resource::<WorldConfig<NovaLayeredWorld>>()
            .unwrap();
        config.active_radius = 0;
        let (folder, lock, header, state) = open_world(
            root,
            "session",
            &SaveContent {
                roles: roles.clone(),
                ..content(digest)
            },
        )
        .unwrap();
        resume_world(&mut world, folder, lock, &header, state);
        world.insert_resource(config);
        restore_resumed_world(&mut world);
        world
    }

    let root = tempfile::tempdir().unwrap();
    let mut app = unfinished_physics_app();
    app.add_plugins(crate::test_support::WorldSaveTestPlugin);
    app.finish();
    let mut world = std::mem::take(app.world_mut());
    let player = crate::test_support::arm_save_fixture(&mut world);
    let (folder, lock) = create_world(root.path(), "Session").unwrap();
    world.insert_resource(WorldSaveSession::created(
        folder,
        lock,
        "Session".to_string(),
        42,
        FIXTURE_ROLE_ID.into(),
    ));
    run_until_idle(&mut world);

    // A station is resident content, never a drifting arrival: give it the
    // real `SectorRoot` production ties it to a cell with, or the save's
    // retirement path refuses to close the window around it.
    let home_root = world
        .spawn((
            SectorRoot(SectorCoord::ORIGIN),
            Transform::default(),
            SectorClusterTypes(Vec::new()),
            SectorPlanetoids(Vec::new()),
        ))
        .id();
    hull_collider(&mut world, player);
    let player_port = spawn_port(&mut world, player, "player_port");
    let (station, station_port) = spawn_station(&mut world, "station");
    world.entity_mut(station).insert(ChildOf(home_root));

    for _ in 0..4 {
        frame(&mut world);
    }
    world.trigger(DockingConnectionRequest {
        entity: player,
        target: station,
    });
    // One extra frame past capture clears `measurement_fault`: the assembly
    // pass needs one `FixedUpdate` to read the pair's avian mass properties.
    for _ in 0..4 {
        frame(&mut world);
    }

    let connections: Vec<(Entity, DockingConnection)> = world
        .query::<(Entity, &DockingConnection)>()
        .iter(&world)
        .map(|(entity, record)| (entity, *record))
        .collect();
    let [(connection, record)] = connections[..] else {
        panic!(
            "a real DOCK makes one connection, not {}",
            connections.len()
        );
    };
    assert_eq!(
        record,
        DockingConnection {
            first_ship: player,
            first_section: player_port,
            second_ship: station,
            second_section: station_port,
            helm: DockedHelmType::Station(station),
            measurement_fault: false,
        },
        "a living station owns the helm of its own pair at capture; HELM is refused"
    );
    assert!(world.get::<DockedShip>(player).is_some());
    assert!(world.get::<DockedStation>(station).is_some());
    let joint = world
        .get::<FixedJoint>(connection)
        .expect("the connection holds its fixed joint")
        .clone();

    let digest = leave_and_save(&mut world);
    drop(world);

    let mut world = load_physics(unfinished_physics_app(), root.path(), digest, &roles());
    let load_root = world
        .spawn((
            SectorRoot(SectorCoord::ORIGIN),
            Transform::default(),
            SectorClusterTypes(Vec::new()),
            SectorPlanetoids(Vec::new()),
        ))
        .id();
    let player = loaded_player(&mut world);
    hull_collider(&mut world, player);
    let player_port = spawn_port(&mut world, player, "player_port");
    let (station, station_port) = spawn_station(&mut world, "station");
    world.entity_mut(station).insert(ChildOf(load_root));

    // The restore frame: `apply_controls` rebuilds the connection from the
    // saved record and the saved joint frames, called directly rather than
    // through `Update` (see `load_physics`'s doc comment). The hold drops at
    // the end of that apply frame, as `Last` drops it in the game, and the
    // next frame's `FixedUpdate` runs over the result.
    assert!(
        world.contains_resource::<ResumedTransients>(),
        "both bodies are already in the window; the Load does not wait"
    );
    crate::save::restore_resumed_transients(&mut world);
    assert!(
        !world.contains_resource::<ResumedTransients>(),
        "the restore above resolves everything in one call; nothing is left waiting"
    );
    crate::save::settle_applied_resume(&mut world);
    crate::save::release_uncovered_resume(&mut world);
    frame(&mut world);

    let connections: Vec<(Entity, DockingConnection, FixedJoint)> = world
        .query::<(Entity, &DockingConnection, &FixedJoint)>()
        .iter(&world)
        .map(|(entity, record, restored)| (entity, *record, restored.clone()))
        .collect();
    let [(restored_connection, restored_record, restored_joint)] = &connections[..] else {
        panic!(
            "the Load rebuilds one connection, not {}",
            connections.len()
        );
    };
    assert_eq!(
        *restored_record,
        DockingConnection {
            first_ship: player,
            first_section: player_port,
            second_ship: station,
            second_section: station_port,
            helm: DockedHelmType::Station(station),
            measurement_fault: false,
        },
        "the restored connection and ports name the saved pair"
    );
    assert_eq!(
        (restored_joint.frame1, restored_joint.frame2),
        (joint.frame1, joint.frame2),
        "the restored joint holds the saved capture frames"
    );
    assert!(
        world.get::<DockedShip>(player).is_some(),
        "the player keeps its docked record"
    );
    assert!(
        world.get::<DockedStation>(station).is_some(),
        "the station keeps its docked record"
    );
    for port in [player_port, station_port] {
        assert_eq!(
            world.get::<DockedPort>(port).map(|port| port.0),
            Some(*restored_connection),
            "both ports are held again"
        );
    }
    assert!(
        world
            .query::<&UndockSeparation>()
            .iter(&world)
            .next()
            .is_none(),
        "a dock that stayed docked opens no undock separation"
    );

    // The first real FixedUpdate tick after the restore: avian solves the
    // joint and the assembly pass measures the pair. No panic here is part
    // of the proof: the restore path's own TODO (`connection.rs`'s
    // `drop_pair_contacts`) names a dangling-island fault a capture made
    // while the hulls already touch can hit on its first tick.
    for _ in 0..4 {
        frame(&mut world);
    }
    assert_eq!(
        world.query::<&DockingConnection>().iter(&world).count(),
        1,
        "the connection survives its first real physics tick"
    );
    assert!(
        world
            .query::<&UndockSeparation>()
            .iter(&world)
            .next()
            .is_none(),
        "the pair never separates; nothing opens an undock separation"
    );
    let assembly = world
        .get::<DockedAssembly>(player)
        .expect("the assembly pass measured the restored pair");
    assert!(
        assembly.mass.is_finite() && assembly.mass > 0.0,
        "the measured assembly carries a real mass: {assembly:?}"
    );
    assert!(
        !world.get::<DockedShip>(player).unwrap().drives,
        "a living station's own pair drives on the station, not the player"
    );
    assert!(
        world.get::<DockedStation>(station).unwrap().drives,
        "the living station flies the assembly it owns"
    );
}

/// A rock frozen in a visited cell off the window opens only as a `.nova`
/// asteroid the loaded content declares, shading as that asteroid's kind.
/// The fixture content names no `OnAsteroidMined` handler, so the known
/// designs without reward rules open normally. An unknown design, by id or in a generated
/// cell, or a kind its design no longer has, is refused alike by preview and
/// open before any cell thaws, and neither rewrites the
/// save.
#[test]
fn preview_and_open_refuse_an_off_window_rock_whose_asteroid_is_not_loaded() {
    let mut world = World::new();
    let rock = world
        .spawn((
            AsteroidMarker,
            AsteroidSeed(1),
            AsteroidRadius(1.0),
            AsteroidKind(AsteroidKindId::from("rock")),
            AsteroidDesignId::from("base/rock"),
            AsteroidTexture(AssetRef::from("asteroid.png".to_string())),
            DestroySound(None),
            LockSignature(1.0),
            BodyRadius(1.0),
        ))
        .id();
    world.spawn((DamageMarks::default(), ChildOf(rock)));
    let rock =
        FrozenBodyType::Asteroid(freeze_asteroid(&world, rock).expect("a bare rock is settled"));
    let far = SectorCoord::new(30, 0, 0);

    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Rocks").unwrap();
    drop(lock);
    let state_path = folder.path.join("state.1.ron");
    let header_path = folder.path.join("world.ron");
    let read = |open: bool| {
        if open {
            open_world(root.path(), "rocks", &content(7)).map(drop)
        } else {
            check_world(root.path(), "rocks", &content(7))
        }
    };
    let frozen = "design:\"base/rock\",kind:\"rock\"";
    let cases = [
        (Some("far_rock"), frozen, None),
        (
            Some("far_rock"),
            "design:\"base/metal\",kind:\"metal\"",
            None,
        ),
        (
            Some("far_rock"),
            "design:\"lost/rock\",kind:\"rock\"",
            Some(WorldRefusal::Reference(UnresolvedReference {
                family: SavedReferenceType::AsteroidDesign,
                id: "lost/rock".to_string(),
                holder: "the rock 'far_rock'".to_string(),
            })),
        ),
        (
            None,
            "design:\"lost/rock\",kind:\"rock\"",
            Some(WorldRefusal::Reference(UnresolvedReference {
                family: SavedReferenceType::AsteroidDesign,
                id: "lost/rock".to_string(),
                holder: "a rock in sector (30, 0, 0)".to_string(),
            })),
        ),
        (
            Some("far_rock"),
            "design:\"base/metal\",kind:\"rock\"",
            Some(WorldRefusal::Unreadable(
                "state.1.ron: the rock 'far_rock' shades as kind 'rock', but its asteroid \
                 'base/metal' is kind 'metal'"
                    .to_string(),
            )),
        ),
    ];
    for (id, fields, expected) in cases {
        let state = WorldSaveState {
            sectors: ledger_holding(far, id, &rock),
            ..state(1, 750)
        };
        write_world(&folder, &header("Rocks", 1), &state).unwrap();
        let written = std::fs::read_to_string(&state_path).unwrap();
        assert_eq!(
            written.matches(frozen).count(),
            1,
            "the frozen rock writes its design and kind once: {written}"
        );
        let text = written.replacen(frozen, fields, 1);
        std::fs::write(&state_path, &text).unwrap();
        let header_bytes = std::fs::read(&header_path).unwrap();

        let preview = read(false);
        assert_eq!(read(true), preview, "{fields}: preview and open agree");
        match expected {
            None => assert_eq!(preview, Ok(()), "{fields}: a loaded asteroid opens"),
            Some(expected) => assert_eq!(preview, Err(expected), "{fields}"),
        }
        assert_eq!(std::fs::read_to_string(&state_path).unwrap(), text);
        assert_eq!(std::fs::read(&header_path).unwrap(), header_bytes);
    }
}

/// Write `state` as the world "Refs" under `root`, then read it with
/// `content` by preview and by open: both answer `expected`, and neither
/// rewrites the header or the state.
fn read_refs(
    root: &Path,
    state: &WorldSaveState,
    content: &SaveContent,
) -> Result<(), WorldRefusal> {
    let (folder, lock) = match create_world(root, "Refs") {
        Ok(created) => created,
        Err(WorldRefusal::NameTaken) => {
            let path = root.join("refs");
            (
                super::WorldFolder {
                    path: path.clone(),
                    slug: "refs".to_string(),
                },
                super::lock_world(&path).unwrap(),
            )
        }
        Err(refusal) => panic!("cannot create the world: {refusal}"),
    };
    write_world(&folder, &header("Refs", state.generation), state).unwrap();
    drop(lock);
    let files = [
        folder.path.join("world.ron"),
        folder.path.join(format!("state.{}.ron", state.generation)),
    ];
    let written = files.each_ref().map(|file| std::fs::read(file).unwrap());
    let preview = check_world(root, "refs", content);
    let opened = open_world(root, "refs", content).map(drop);
    assert_eq!(opened, preview, "preview and open agree");
    assert_eq!(
        files.each_ref().map(|file| std::fs::read(file).unwrap()),
        written,
        "a read leaves the save as written"
    );
    preview
}

/// A running refurbishment whose accepted fit debits an item the loaded
/// catalog lacks is refused by preview and open alike as a missing item
/// held by the refurbishment fit, and the save is left as written.
#[test]
fn a_saved_refurbishment_of_an_item_the_catalog_lacks_is_refused_as_missing() {
    use nova_gameplay::prelude::{RefurbishmentDock, RefurbishmentFit, RefurbishmentJob};
    let root = tempfile::tempdir().unwrap();
    let mut saved_state = state(1, 750);
    saved_state.player.controls.refurbishment = Some(RefurbishmentJob {
        dock: RefurbishmentDock {
            payer: "player".to_string(),
            target: "wreck".to_string(),
            payer_port: "port".to_string(),
            target_port: "port".to_string(),
        },
        fit: RefurbishmentFit {
            work: default(),
            systems: default(),
            parts: [("base/Unobtainium".into(), 2)].into(),
        },
        total: 10.0,
        remaining: 5.0,
    });
    assert_eq!(
        read_refs(root.path(), &saved_state, &content(7)),
        Err(WorldRefusal::Reference(UnresolvedReference {
            family: SavedReferenceType::Item,
            id: "base/Unobtainium".to_string(),
            holder: "the refurbishment fit".to_string(),
        }))
    );
}

/// A saved asset path loads from the source the game loads it from: a file
/// of the asset folder and a downloaded mod's file under `mods://` both
/// open. A file a source no longer holds is refused by preview and open
/// alike as a missing asset file, by path and holder, whether a story icon
/// names it through an asset ref or a world one-shot by its path, and the
/// save is left as written.
#[test]
fn a_saved_asset_path_the_sources_lack_is_refused_as_a_missing_file() {
    use nova_scenario::prelude::StoryMessage;
    let root = tempfile::tempdir().unwrap();
    let saved = |generation: u64, icon: &str, song: &str| {
        let mut saved_state = state(generation, 750);
        saved_state.scenario.story.push(StoryMessage {
            objective: None,
            speaker: "Alpha".to_string(),
            text: "Hold.".to_string(),
            hint: None,
            dwell: None,
            icon: Some(icon.into()),
            said_at: None,
        });
        saved_state
            .player
            .controls
            .shown
            .one_shots
            .push(super::shown::SavedOneShot {
                sound: song.to_string(),
                category: nova_sound::prelude::SoundCategoryType::Launch,
                place: super::shown::SavedVoicePlace::At(Vec3::ZERO),
                group: super::shown::SavedOneShotGroup::Gone,
                intensity: 1.0,
                rate: 1.0,
                position: Duration::ZERO,
                age: Duration::ZERO,
            });
        saved_state
    };
    let missing = |path: &str, holder: String| {
        Err(WorldRefusal::Reference(UnresolvedReference {
            family: SavedReferenceType::AssetFile,
            id: path.to_string(),
            holder,
        }))
    };

    assert_eq!(
        read_refs(
            root.path(),
            &saved(1, "sky.png", FIXTURE_MOD_SONG),
            &content(7)
        ),
        Ok(()),
        "an asset folder file and a downloaded mod's file"
    );
    assert_eq!(
        read_refs(
            root.path(),
            &saved(2, "gone.png", FIXTURE_MOD_SONG),
            &content(7)
        ),
        missing("gone.png", format!("the scenario '{FIXTURE_SCENARIO_ID}'")),
        "a story icon the asset folder lacks"
    );
    let removed = "mods://fixture_mod/music/removed.ogg";
    assert_eq!(
        read_refs(root.path(), &saved(3, "sky.png", removed), &content(7)),
        missing(removed, "a world one-shot".to_string()),
        "a one-shot the downloaded mod no longer ships"
    );
}

/// A held, completed or posted job that names a job design opens only while
/// the loaded content holds that design. A missing design is refused by
/// preview and open alike, by family, id and job, and the save is left as
/// written. A job with no design opens.
#[test]
fn preview_and_open_refuse_a_saved_job_whose_design_is_not_loaded() {
    let root = tempfile::tempdir().unwrap();
    let station = GeneratedBodyId::new(SectorCoord::ORIGIN, "near", 0);
    let id = JobId::slot(station.clone(), 0, 0);
    let held = |design: Option<&str>| {
        let mut jobs = Jobs::default();
        jobs.accept(Job {
            job_id: design.map(Into::into),
            item_ask_cr: 0,
            target_sections: 0,
            id: id.clone(),
            kind: JobType::Delivery {
                item: "base/IronOre".into(),
                count: 2,
            },
            target: station.clone(),
            leg_m: 0,
            threat: 0,
            reward: nova_gameplay::prelude::JobReward::flat(40),
        });
        jobs
    };
    for (generation, (design, expected)) in (1..).zip([
        (None, Ok(())),
        (Some("test/0_delivery"), Ok(())),
        (
            Some("lost/delivery"),
            Err(WorldRefusal::Reference(UnresolvedReference {
                family: SavedReferenceType::JobDesign,
                id: "lost/delivery".to_string(),
                holder: format!("the job {id}"),
            })),
        ),
    ]) {
        let state = WorldSaveState {
            jobs: held(design),
            ..state(generation, 750)
        };
        assert_eq!(
            read_refs(root.path(), &state, &content(7)),
            expected,
            "{design:?}"
        );
    }
}

/// The music director's saved songs name catalog tracks. Preview and open
/// refuse a track the loaded catalog lacks, rather than let the director skip
/// it, and leave the save as written; the same save opens once the catalog
/// holds the track.
#[test]
fn preview_and_open_refuse_saved_music_whose_track_is_not_loaded() {
    use nova_scenario::prelude::{
        MusicContextType, MusicLicenceType, MusicTrackDesign, MusicTrackDesignId, SavedMusicSong,
    };
    let root = tempfile::tempdir().unwrap();
    let mut saved = state(1, 750);
    saved.music.current = Some(SavedMusicSong::Track(MusicTrackDesignId::from(
        "mod/cruise",
    )));
    assert_eq!(
        read_refs(root.path(), &saved, &content(7)),
        Err(WorldRefusal::Reference(UnresolvedReference {
            family: SavedReferenceType::MusicTrack,
            id: "mod/cruise".to_string(),
            holder: "the music director".to_string(),
        }))
    );
    let music = GameMusicTracks::new([MusicTrackDesign {
        id: MusicTrackDesignId::from("mod/cruise"),
        sound: AssetRef::from("self://music/cruise.ogg".to_string()),
        contexts: vec![MusicContextType::Cruise],
        title: "Cruise".to_string(),
        artist: "Artist".to_string(),
        licence: MusicLicenceType::Cc0,
        credit: "Cruise by Artist, CC0 1.0".to_string(),
    }]);
    assert_eq!(
        read_refs(
            root.path(),
            &saved,
            &SaveContent {
                music,
                ..content(7)
            }
        ),
        Ok(())
    );
}

#[test]
fn preview_and_open_refuse_an_off_window_dock_without_its_required_port() {
    use avian3d::prelude::{Collider, ColliderDensity};
    use nova_scenario::prelude::{
        SectionSource, ShipDesign, ShipDesignSource, SpaceshipSectionConfig,
    };
    use nova_ship::prelude::{DockingConnectionRequest, DockingSectionPlugin, HullRadius};
    use nova_world::prelude::{freeze_body, DockPolicy};

    /// A hull's own collider, under its root, as the assembly measure needs.
    fn hull_collider(world: &mut World, ship: Entity) {
        world.spawn((
            ChildOf(ship),
            Transform::default(),
            Collider::cuboid(1.0, 1.0, 1.0),
            ColliderDensity(1.0),
        ));
        world.entity_mut(ship).insert(HullRadius(1.0));
    }

    let mut app = nova_gameplay::test_support::unfinished_integrity_physics_app();
    app.add_plugins(DockingSectionPlugin { render: false });
    app.finish();
    let mut world = std::mem::take(app.world_mut());

    let home = world
        .spawn((
            SectorRoot(SectorCoord::ORIGIN),
            Transform::default(),
            SectorClusterTypes(Vec::new()),
            SectorPlanetoids(Vec::new()),
        ))
        .id();

    // Nose to nose, well inside the shipped 10 m capture distance, as the
    // real-dock fixture above places the player and its station.
    let station_position = Vec3::new(5.0, 0.0, -3.5);
    let dock_design = |id: &str| SpaceshipConfig {
        design: ShipDesignSource::Inline(ShipDesign {
            sections: vec![SpaceshipSectionConfig {
                id: id.to_string(),
                position: Vec3::ZERO,
                rotation: Quat::IDENTITY,
                source: SectionSource::prototype(id),
            }],
            ..default()
        }),
        ..default()
    };
    let station = world
        .spawn((
            spaceship_scenario_object(dock_design("station_port")),
            StationMarker,
            ShipInventory::default(),
            DamageMarks::default(),
            RcsBudget::default(),
            EntityId("station".to_string()),
            Transform::from_translation(station_position)
                .with_rotation(Quat::from_rotation_y(std::f32::consts::PI)),
            StationPost::Fixed {
                position: station_position,
            },
            rooted(),
            StationAdvancement(0.0),
            StationKeptPort("port".to_string()),
            station_market(),
            StationStorage::new(0),
            StationPdcReserve::full(),
            ChildOf(home),
        ))
        .id();
    hull_collider(&mut world, station);
    spawn_port(&mut world, station, "station_port");

    let visitor = world
        .spawn((
            spaceship_scenario_object(dock_design("visitor_port")),
            ShipInventory::default(),
            DamageMarks::default(),
            RcsBudget::default(),
            EntityId("visitor".to_string()),
            Transform::from_xyz(5.0, 0.0, -2.0),
            ChildOf(home),
        ))
        .id();
    hull_collider(&mut world, visitor);
    let port = spawn_port(&mut world, visitor, "visitor_port");
    let port_config = |id: &str| {
        let mut config = world.get::<SectionBuildConfig>(port).unwrap().0.clone();
        config.base.id = id.to_string();
        config
    };
    let sections = vec![port_config("visitor_port"), port_config("station_port")];

    for _ in 0..4 {
        frame(&mut world);
    }
    world.trigger(DockingConnectionRequest {
        entity: visitor,
        target: station,
    });
    for _ in 0..4 {
        frame(&mut world);
    }
    assert!(
        world.get::<DockedShip>(visitor).is_some(),
        "the real capture docks the visitor at the station"
    );

    let clock = WorldClock { play_seconds: 0.0 };
    let frozen_station = freeze_body(&world, station, DockPolicy::Copy, &clock)
        .expect("a settled station with a kept real dock freezes");
    let FrozenBodyType::Station(_, docked) = frozen_station.body() else {
        panic!("a station freezes as FrozenBodyType::Station, not {frozen_station:?}");
    };
    let [visitor_dock] = &docked[..] else {
        panic!("one ship froze docked at the station, not {}", docked.len());
    };
    assert_eq!(
        visitor_dock.dock().ship_port().0,
        "visitor_port",
        "the frozen dock names the visitor's own real port"
    );

    let far = SectorCoord::new(30, 0, 0);
    let sectors = ledger_holding(far, frozen_station.id(), frozen_station.body());
    let good_state = WorldSaveState {
        sectors,
        ..state(1, 750)
    };
    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Dock").unwrap();
    write_world(&folder, &header("Dock", 1), &good_state).unwrap();
    drop(lock);
    let preview = |loaded: &LoadedSectionPacks| {
        check_world(
            root.path(),
            "dock",
            &SaveContent {
                packs: loaded.clone(),
                ..content(0)
            },
        )
    };
    let reopen = |loaded: &LoadedSectionPacks| {
        open_world(
            root.path(),
            "dock",
            &SaveContent {
                packs: loaded.clone(),
                ..content(0)
            },
        )
        .map(drop)
    };
    let mut loaded = catalog(7);
    loaded.packs[0].sections = sections;
    assert_eq!(preview(&loaded), Ok(()));
    assert_eq!(reopen(&loaded), Ok(()));

    // Corrupt only the dock's `ship_port` reference, not the visitor's own
    // section id it still names: the two must read alike for the real dock
    // to open, so the field is singled out by its RON key, not its value.
    let good_text = ron::to_string(&good_state).unwrap();
    let needle = format!("ship_port:{}", ron::to_string("visitor_port").unwrap());
    assert_eq!(
        good_text.matches(&needle).count(),
        1,
        "the dock's own ship_port field must be the only match: {good_text}"
    );
    let corrupted = good_text.replacen(
        &needle,
        &format!("ship_port:{}", ron::to_string("no_such_port").unwrap()),
        1,
    );
    let state_path = folder.path.join("state.1.ron");
    let header_path = folder.path.join("world.ron");
    let header_bytes = std::fs::read(&header_path).unwrap();
    std::fs::write(&state_path, &corrupted).unwrap();

    let refused = preview(&loaded);
    assert!(
        matches!(
            &refused,
            Err(WorldRefusal::Unreadable(reason))
                if reason.contains("the ship 'visitor' docked at the station 'station' has no port 'no_such_port'")
        ),
        "a ship_port the ship lacks refuses the Load, naming the missing port: {refused:?}"
    );
    assert_eq!(reopen(&loaded), refused);
    assert_eq!(std::fs::read_to_string(&state_path).unwrap(), corrupted);

    // Hold the fixture digest fixed to exercise the resolver behind the gate.
    std::fs::write(&state_path, &good_text).unwrap();
    let mut wrong_kind = loaded.clone();
    wrong_kind.packs[0].sections[0].kind = SectionKind::Hull(HullSectionConfig::default());
    let refused = preview(&wrong_kind);
    assert!(
        matches!(&refused, Err(WorldRefusal::Unreadable(reason))
            if reason.contains(&far.to_string()) && reason.contains("visitor")
                && reason.contains("visitor_port") && reason.contains("not a docking port")),
        "a surviving section of the wrong kind must refuse before thaw: {refused:?}"
    );
    assert_eq!(reopen(&wrong_kind), refused);
    assert_eq!(std::fs::read_to_string(&state_path).unwrap(), good_text);
    assert_eq!(std::fs::read(&header_path).unwrap(), header_bytes);
    assert_eq!(reopen(&loaded), Ok(()), "refusal releases the lock");

    // A look the loaded styles lack would panic when the far cell streams in
    // and its skin resolves. Preview and open refuse it first, by owner and
    // id, for the player ship, the station and its docked visitor alike, and
    // leave the committed pair as written.
    let loaded_style = crate::ship_layout::fixture::palettes()[0]
        .styles
        .station
        .clone();
    let unstyled = "look:()";
    assert_eq!(
        good_text.matches(unstyled).count(),
        3,
        "the player ship, the station and its docked visitor each freeze one unstyled look: {good_text}"
    );
    let looks = [
        (
            format!(
                "look:(style:Some({}))",
                ron::to_string(&loaded_style).unwrap()
            ),
            None,
        ),
        (
            "look:(style:Some(\"lost_style\"))".to_string(),
            Some((SavedReferenceType::Style, "lost_style")),
        ),
        (
            format!(
                "look:(style:Some({}),palette:Some((id:\"lost_palette\",role:Industrial)))",
                ron::to_string(&loaded_style).unwrap()
            ),
            Some((SavedReferenceType::FactionPalette, "lost_palette")),
        ),
    ];
    for (look, expected) in looks {
        let mut owners = Vec::new();
        for (at, _) in good_text.match_indices(unstyled) {
            let text = format!(
                "{}{look}{}",
                &good_text[..at],
                &good_text[at + unstyled.len()..]
            );
            std::fs::write(&state_path, &text).unwrap();
            let refused = preview(&loaded);
            assert_eq!(reopen(&loaded), refused);
            assert_eq!(std::fs::read_to_string(&state_path).unwrap(), text);
            assert_eq!(std::fs::read(&header_path).unwrap(), header_bytes);
            let Some((family, id)) = expected else {
                assert_eq!(refused, Ok(()), "a loaded style opens");
                continue;
            };
            let Err(WorldRefusal::Reference(reference)) = refused else {
                panic!("{look} must refuse as an unresolved reference: {refused:?}");
            };
            assert_eq!((reference.family, reference.id.as_str()), (family, id));
            owners.push(reference.holder);
        }
        if expected.is_some() {
            owners.sort_unstable();
            assert_eq!(
                owners,
                ["'station'", "'visitor'", "the player ship 'player'"],
                "{look}"
            );
        }
    }
    std::fs::write(&state_path, &good_text).unwrap();

    // A section prototype the loaded packs lack would be skipped by the
    // spawn, and a ship design they lack would spawn an empty hull. Preview
    // and open refuse both by family, id and owner, before any cell thaws,
    // and leave the committed pair as written.
    let mut no_station_port = loaded.clone();
    no_station_port.packs[0]
        .sections
        .retain(|section| section.base.id != "station_port");
    let refused = preview(&no_station_port);
    assert_eq!(
        refused,
        Err(WorldRefusal::Reference(UnresolvedReference {
            family: SavedReferenceType::SectionPrototype,
            id: "station_port".to_string(),
            holder: "section 'station_port' of 'station'".to_string(),
        }))
    );
    assert_eq!(reopen(&no_station_port), refused);
    assert_eq!(std::fs::read_to_string(&state_path).unwrap(), good_text);
    assert_eq!(std::fs::read(&header_path).unwrap(), header_bytes);

    let inline = ron::to_string(&dock_design("visitor_port").design).unwrap();
    assert_eq!(
        good_text.matches(&inline).count(),
        1,
        "the docked visitor saves its inline design once: {good_text}"
    );
    let lost_design = ron::to_string(&ShipDesignSource::Prototype {
        id: "lost/hull".into(),
        section_patches: default(),
    })
    .unwrap();
    let text = good_text.replacen(&inline, &lost_design, 1);
    std::fs::write(&state_path, &text).unwrap();
    let refused = preview(&loaded);
    assert_eq!(
        refused,
        Err(WorldRefusal::Reference(UnresolvedReference {
            family: SavedReferenceType::ShipDesign,
            id: "lost/hull".to_string(),
            holder: "'visitor'".to_string(),
        }))
    );
    assert_eq!(reopen(&loaded), refused);
    assert_eq!(std::fs::read_to_string(&state_path).unwrap(), text);
    assert_eq!(std::fs::read(&header_path).unwrap(), header_bytes);
    std::fs::write(&state_path, &good_text).unwrap();
}

/// The fleet escort `id` of `player` on `side` at `pose`: a scenario ship
/// with its port `<id>_port`, flying the player's side.
fn spawn_escort(
    world: &mut World,
    player: Entity,
    id: &str,
    side: Vec3,
    pose: Transform,
) -> (Entity, Entity) {
    let escort = world
        .spawn((
            spaceship_scenario_object(SpaceshipConfig {
                allegiance: Some(nova_gameplay::prelude::Allegiance::Player),
                ..default()
            }),
            ShipInventory::default(),
            DamageMarks::default(),
            RcsBudget::default(),
            EntityId(id.to_string()),
            Name::new(id.to_string()),
        ))
        .id();
    // The record reads the physics pose, as a live escort's.
    world.entity_mut(escort).insert((
        pose,
        GlobalTransform::from(pose),
        Position(pose.translation),
        Rotation(pose.rotation),
        PlayerFleetMarker,
        AIFollow {
            leader: player,
            side,
        },
    ));
    (escort, spawn_port(world, escort, &format!("{id}_port")))
}

/// Thaw the fleet a Load's player record keeps beside `player` through the
/// production thaw, as the scenario's player spawn does, and give each
/// escort its port and what the section pass this fixture does not run
/// would add. Returns each escort and its port, in the record's id order.
fn thaw_saved_fleet(world: &mut World, player: Entity) -> Vec<(Entity, Entity)> {
    let resumed = world
        .remove_resource::<nova_scenario::prelude::ResumedSpaceship>()
        .expect("a Load keeps the player's record for its spawn");
    let ids: Vec<String> = resumed
        .fleet
        .iter()
        .map(|escort| escort.id.0.clone())
        .collect();
    let mut commands = world.commands();
    for escort in resumed.fleet {
        nova_scenario::prelude::thaw_fleet_escort(&mut commands, escort, player);
    }
    world.flush();
    ids.iter()
        .map(|id| {
            let escort = world
                .query_filtered::<(Entity, &EntityId), With<PlayerFleetMarker>>()
                .iter(world)
                .find(|(_, live)| live.0 == *id)
                .map(|(escort, _)| escort)
                .expect("the thaw spawns each saved escort");
            let pose = *world.get::<Transform>(escort).unwrap();
            world.entity_mut(escort).insert((
                ShipInventory::default(),
                DamageMarks::default(),
                RcsBudget::default(),
                Position(pose.translation),
                Rotation(pose.rotation),
            ));
            (escort, spawn_port(world, escort, &format!("{id}_port")))
        })
        .collect()
}

/// A living station `id` the player owns at `position`, with its port
/// `station_port`, under the cell root `cell`.
fn spawn_owned_station(
    world: &mut World,
    id: &str,
    position: Vec3,
    cell: Entity,
) -> (Entity, Entity) {
    let station = world
        .spawn((
            spaceship_scenario_object(SpaceshipConfig::default()),
            StationMarker,
            OwnedStationMarker,
            ShipInventory::default(),
            DamageMarks::default(),
            RcsBudget::default(),
            EntityId(id.to_string()),
            Transform::from_translation(position),
            Rotation::default(),
        ))
        .id();
    world.entity_mut(station).insert((
        // What the section-build pass this fixture does not run derives.
        StationPost::Fixed { position },
        rooted(),
        StationAdvancement(0.0),
        StationKeptPort("port".to_string()),
        station_market(),
        StationStorage::new(0),
        StationPdcReserve::full(),
        ChildOf(cell),
    ));
    (station, spawn_port(world, station, "station_port"))
}

/// The id of the owned station the fleet order tests dock at, and the books
/// a save needs for a station the player owns.
fn open_home_books(world: &mut World) -> String {
    let id = GeneratedBodyId::new(SectorCoord::ORIGIN, "home", 0);
    world
        .resource_mut::<crate::StationLedgers>()
        .open(id.clone(), crate::StationLedger::open(0.0));
    id.to_string()
}

/// The fleet orders the world saved under `root` holds, read through the
/// production open and RON decode, as text to compare.
fn saved_fleet_orders(root: &Path, digest: u64) -> String {
    let (_, lock, _, state) = open_world(root, "session", &content(digest)).unwrap();
    drop(lock);
    format!("{:#?}", state.player.fleet_orders)
}

/// A fleet escort's Hold, braking to rest, comes back from a Load as it
/// stood: the order, its helm, its latches and its braking STOP, and a save
/// of the loaded world writes the same order again.
#[test]
fn a_fleet_escort_s_hold_order_loads_as_it_stood() {
    use nova_ship::prelude::{
        ShipHelmOrder, ShipOrderDirective, ShipOrderEngaged, ShipOrderHelmAuthority,
        ShipOrderReported, ShipOrderReports, FLEET_SIDES,
    };

    use crate::FLEET_HOLD_KEY;

    let root = tempfile::tempdir().unwrap();
    let (mut world, player) = armed_session(root.path());
    run_until_idle(&mut world);
    let pose = Transform::from_xyz(25.0, 0.0, -10.0);
    let (escort, _) = spawn_escort(&mut world, player, "escort_hold", FLEET_SIDES[0], pose);
    let braking = Autopilot {
        action: AutopilotAction::Stop,
        phase: AutopilotPhase::Burn,
        detour: Some(Vec3::new(30.0, 2.0, -12.0)),
    };
    world.entity_mut(escort).insert((
        ShipHelmOrder::new(FLEET_HOLD_KEY.to_string(), ShipOrderDirective::Hold),
        ShipOrderHelmAuthority,
        ShipOrderEngaged,
        ShipOrderReports::default(),
        braking,
    ));
    let digest = leave_and_save(&mut world);
    drop(world);
    let saved = saved_fleet_orders(root.path(), digest);

    let mut world = load(root.path(), digest);
    let player = loaded_player(&mut world);
    let [(escort, _)] = thaw_saved_fleet(&mut world, player)[..] else {
        panic!("one escort is saved");
    };
    world.spawn((
        SectorRoot(SectorCoord::ORIGIN),
        SectorClusterTypes(Vec::new()),
        SectorPlanetoids(Vec::new()),
    ));
    frame(&mut world);
    let body = world.entity(escort);
    assert_eq!(
        body.get::<ShipHelmOrder>()
            .map(|order| (order.key.as_str(), order.directive.clone())),
        Some((FLEET_HOLD_KEY, ShipOrderDirective::Hold)),
        "the escort holds again, not on Follow"
    );
    assert!(
        body.contains::<ShipOrderHelmAuthority>()
            && body.contains::<ShipOrderEngaged>()
            && body.contains::<ShipOrderReports>()
            && !body.contains::<ShipOrderReported>(),
        "the order has the helm and is mid-brake"
    );
    assert_eq!(
        body.get::<Autopilot>(),
        Some(&braking),
        "the same STOP, detour corner included"
    );
    leave_and_save(&mut world);
    drop(world);
    assert_eq!(
        saved_fleet_orders(root.path(), digest),
        saved,
        "a save of the loaded world writes the same order"
    );
}

/// A fleet escort's order outcome that the scenario layer has not drained
/// yet comes back queued from a Load: a cancel in `Update` reports on the
/// next fixed tick, and a save between the two keeps the report for that
/// tick. A save of the loaded world writes the same escort record again.
#[test]
fn a_fleet_escort_s_undrained_order_report_loads_queued() {
    use nova_events::prelude::ShipOrderKind;
    use nova_ship::prelude::{ShipOrderOutcome, ShipOrderReport, ShipOrderReports, FLEET_SIDES};

    use crate::FLEET_HOLD_KEY;

    let saved_fleet = |root: &Path, digest: u64| {
        let (_, lock, _, state) = open_world(root, "session", &content(digest)).unwrap();
        drop(lock);
        format!("{:#?}", state.player.fleet)
    };
    let report = || ShipOrderReport {
        key: FLEET_HOLD_KEY.to_string(),
        kind: ShipOrderKind::Stop,
        outcome: ShipOrderOutcome::Canceled,
    };
    let root = tempfile::tempdir().unwrap();
    let (mut world, player) = armed_session(root.path());
    run_until_idle(&mut world);
    let pose = Transform::from_xyz(25.0, 0.0, -10.0);
    let (escort, _) = spawn_escort(&mut world, player, "escort_told", FLEET_SIDES[0], pose);
    world
        .entity_mut(escort)
        .insert(ShipOrderReports(vec![report()]));
    let digest = leave_and_save(&mut world);
    drop(world);
    let saved = saved_fleet(root.path(), digest);

    let mut world = load(root.path(), digest);
    let player = loaded_player(&mut world);
    let [(escort, _)] = thaw_saved_fleet(&mut world, player)[..] else {
        panic!("one escort is saved");
    };
    world.spawn((
        SectorRoot(SectorCoord::ORIGIN),
        SectorClusterTypes(Vec::new()),
        SectorPlanetoids(Vec::new()),
    ));
    frame(&mut world);
    assert_eq!(
        world
            .get::<ShipOrderReports>(escort)
            .map(|reports| format!("{:?}", reports.0)),
        Some(format!("{:?}", vec![report()])),
        "the cancel the scenario layer had not drained yet is still queued"
    );
    leave_and_save(&mut world);
    drop(world);
    assert_eq!(
        saved_fleet(root.path(), digest),
        saved,
        "a save of the loaded world writes the same escort"
    );
}

/// A fleet escort docked at a station fails the save, naming both hulls: no
/// record keeps that dock, and a save never drops one.
#[test]
fn a_fleet_escort_docked_at_a_station_fails_the_save() {
    use nova_ship::prelude::FLEET_SIDES;

    let root = tempfile::tempdir().unwrap();
    let (mut world, player) = armed_session(root.path());
    run_until_idle(&mut world);
    world.init_resource::<JointGraph>();
    let home = open_home_books(&mut world);
    let cell = world
        .spawn((
            SectorRoot(SectorCoord::ORIGIN),
            Transform::default(),
            SectorClusterTypes(Vec::new()),
            SectorPlanetoids(Vec::new()),
        ))
        .id();
    let at = Vec3::new(40.0, 0.0, -20.0);
    let (station, station_port) = spawn_owned_station(&mut world, &home, at, cell);
    let pose = Transform::from_xyz(40.0, 0.0, -18.5);
    let (escort, escort_port) =
        spawn_escort(&mut world, player, "escort_dock", FLEET_SIDES[1], pose);
    restore_docking_connection(
        &mut world,
        DockingConnection {
            first_ship: escort,
            first_section: escort_port,
            second_ship: station,
            second_section: station_port,
            helm: DockedHelmType::Station(station),
            measurement_fault: false,
        },
        [
            JointFrame {
                anchor: JointAnchor::Local(Vec3::new(0.0, 0.0, -0.75)),
                basis: JointBasis::Local(Quat::from_rotation_y(std::f32::consts::PI)),
            },
            JointFrame {
                anchor: JointAnchor::Local(Vec3::new(0.0, 0.0, 0.75)),
                basis: JointBasis::Local(Quat::IDENTITY),
            },
        ],
    );
    world
        .resource_mut::<WorldSaveSession>()
        .request_leave()
        .expect("no leave save is live");
    run_until_idle(&mut world);
    let status = format!("{:?}", world.resource::<WorldSaveSession>().status());
    assert!(
        status.contains(&format!("'escort_dock' is docked with '{home}'")),
        "the save fails on the dock: {status}"
    );
}

/// The player docked to a fleet escort, the Switch case, captured through a
/// real `DockingConnectionRequest`, saves and comes back docked through the
/// production resume path, with the escort thawed from the fleet record and
/// the player at its saved pose. Under real physics ticks the pair holds:
/// one connection, the saved joint frames, no undock separation, the escort
/// where the joint puts it, and no spin. A save of the loaded world writes
/// the same dock again.
#[test]
fn a_player_docked_to_a_fleet_escort_loads_docked_through_real_physics() {
    use avian3d::prelude::{AngularVelocity, Collider, ColliderDensity};
    use nova_ship::prelude::{
        DockingConnectionRequest, DockingSectionPlugin, HullRadius, UndockSeparation, FLEET_SIDES,
    };

    fn hull_collider(world: &mut World, ship: Entity) {
        world.spawn((
            ChildOf(ship),
            Transform::default(),
            Collider::cuboid(1.0, 1.0, 1.0),
            ColliderDensity(1.0),
        ));
        world.entity_mut(ship).insert(HullRadius(1.0));
    }

    fn unfinished_physics_app() -> App {
        let mut app = nova_gameplay::test_support::unfinished_integrity_physics_app();
        app.add_plugins(DockingSectionPlugin { render: false });
        app
    }

    /// The pose of `escort` in the frame of `player`.
    fn relative(world: &World, player: Entity, escort: Entity) -> (Vec3, Quat) {
        let at = |ship| {
            (
                world.get::<Position>(ship).unwrap().0,
                world.get::<Rotation>(ship).unwrap().0,
            )
        };
        let ((player_at, player_turn), (escort_at, escort_turn)) = (at(player), at(escort));
        (
            player_turn.inverse() * (escort_at - player_at),
            player_turn.inverse() * escort_turn,
        )
    }

    /// The player's saved controls, as the Load reads them.
    fn saved_dock(root: &Path, digest: u64) -> String {
        let (_, lock, _, state) = open_world(root, "session", &content(digest)).unwrap();
        drop(lock);
        format!("{:#?}", state.player.controls.dock)
    }

    let root = tempfile::tempdir().unwrap();
    let mut app = unfinished_physics_app();
    app.add_plugins(crate::test_support::WorldSaveTestPlugin);
    app.finish();
    let mut world = std::mem::take(app.world_mut());
    let player = crate::test_support::arm_save_fixture(&mut world);
    let (folder, lock) = create_world(root.path(), "Session").unwrap();
    world.insert_resource(WorldSaveSession::created(
        folder,
        lock,
        "Session".to_string(),
        42,
        FIXTURE_ROLE_ID.into(),
    ));
    run_until_idle(&mut world);
    hull_collider(&mut world, player);
    spawn_port(&mut world, player, "player_port");
    // Nose to nose with the player, half a cell down -Z, rolled so the
    // joint basis product is far from the identity cover.
    let pose = Transform::from_xyz(5.0, 0.0, -3.5)
        .with_rotation(Quat::from_rotation_y(std::f32::consts::PI) * Quat::from_rotation_z(2.5));
    let (escort, _) = spawn_escort(&mut world, player, "escort_switch", FLEET_SIDES[0], pose);
    hull_collider(&mut world, escort);
    for _ in 0..4 {
        frame(&mut world);
    }
    world.trigger(DockingConnectionRequest {
        entity: player,
        target: escort,
    });
    for _ in 0..4 {
        frame(&mut world);
    }
    let joints: Vec<FixedJoint> = world.query::<&FixedJoint>().iter(&world).cloned().collect();
    let [joint] = &joints[..] else {
        panic!("a real DOCK makes one connection, not {}", joints.len());
    };
    let joint = joint.clone();
    assert!(
        world.get::<DockedShip>(escort).is_some(),
        "the escort is docked"
    );
    let before = relative(&world, player, escort);
    let digest = leave_and_save(&mut world);
    drop(world);
    let saved = saved_dock(root.path(), digest);
    assert!(
        saved.starts_with("Some("),
        "the player's dock is saved: {saved}"
    );

    // The save systems ride along so the loaded world can save again; the
    // restore below runs by hand on the frame the bodies stand.
    let mut app = unfinished_physics_app();
    app.add_plugins(crate::test_support::WorldSaveTestPlugin);
    app.finish();
    let mut world = std::mem::take(app.world_mut());
    crate::test_support::arm_save_fixture(&mut world);
    let mut config = world
        .remove_resource::<WorldConfig<NovaLayeredWorld>>()
        .unwrap();
    config.active_radius = 0;
    let (folder, lock, header, state) =
        open_world(root.path(), "session", &content(digest)).unwrap();
    resume_world(&mut world, folder, lock, &header, state);
    world.insert_resource(config);
    restore_resumed_world(&mut world);
    // The window of the Load: one empty cell.
    world.spawn((
        SectorRoot(SectorCoord::ORIGIN),
        Transform::default(),
        SectorClusterTypes(Vec::new()),
        SectorPlanetoids(Vec::new()),
    ));
    // The player at its saved pose and motion, as the scenario's player
    // spawn thaws it from the record.
    let player = loaded_player(&mut world);
    let (transform, (linear, angular)) = {
        let record = world.resource::<nova_scenario::prelude::ResumedSpaceship>();
        (record.transform, record.motion)
    };
    world.entity_mut(player).insert((
        transform,
        GlobalTransform::from(transform),
        Position(transform.translation),
        Rotation(transform.rotation),
        LinearVelocity(linear),
        AngularVelocity(angular),
    ));
    hull_collider(&mut world, player);
    let player_port = spawn_port(&mut world, player, "player_port");
    let [(escort, escort_port)] = thaw_saved_fleet(&mut world, player)[..] else {
        panic!("one escort is saved");
    };
    hull_collider(&mut world, escort);
    crate::save::restore_resumed_transients(&mut world);
    assert!(
        !world.contains_resource::<ResumedTransients>(),
        "the restore resolves the dock in one call"
    );
    let restored: Vec<(DockingConnection, FixedJoint)> = world
        .query::<(&DockingConnection, &FixedJoint)>()
        .iter(&world)
        .map(|(record, joint)| (*record, joint.clone()))
        .collect();
    let [(record, restored_joint)] = &restored[..] else {
        panic!("the Load rebuilds one connection, not {}", restored.len());
    };
    assert!(
        record.joins(player)
            && record.joins(escort)
            && [record.first_section, record.second_section]
                .iter()
                .all(|port| [player_port, escort_port].contains(port)),
        "the restored connection joins the saved pair at their ports: {record:?}"
    );
    let anchors = |joint: &FixedJoint| (joint.frame1.anchor, joint.frame2.anchor);
    assert_eq!(
        anchors(restored_joint),
        anchors(&joint),
        "the saved anchors"
    );
    let restored_at = relative(&world, player, escort);
    for _ in 0..120 {
        frame(&mut world);
    }
    assert_eq!(
        world.query::<&DockingConnection>().iter(&world).count(),
        1,
        "the dock holds through 120 physics frames"
    );
    assert!(
        world
            .query::<&UndockSeparation>()
            .iter(&world)
            .next()
            .is_none(),
        "nothing opens an undock separation"
    );
    let after = relative(&world, player, escort);
    assert!(
        restored_at.0.distance(before.0) < 1e-3 && restored_at.1.angle_between(before.1) < 1e-3,
        "the escort thaws where it was docked: {before:?} vs {restored_at:?}"
    );
    assert!(
        after.0.distance(before.0) < 0.05 && after.1.angle_between(before.1) < 0.01,
        "the joint holds the pair as saved: {before:?} vs {after:?}"
    );
    for ship in [player, escort] {
        let spin = world.get::<AngularVelocity>(ship).unwrap().0.length();
        let drift = world.get::<LinearVelocity>(ship).unwrap().0.length();
        assert!(
            spin < 0.01 && drift < 0.05,
            "no spin and no blast on {ship}: {spin} rad/s, {drift} u/s"
        );
    }
    leave_and_save(&mut world);
    drop(world);
    assert_eq!(
        saved_dock(root.path(), digest),
        saved,
        "a save of the loaded world writes the same dock"
    );
}

/// A script's Patrol order on a fleet escort saves with the escort: the
/// Load flies the same leg of the same route under the script's key, and a
/// save of the loaded world writes the same escort again.
#[test]
fn a_fleet_escort_under_a_script_order_saves_and_loads_under_it() {
    use nova_ship::prelude::{
        ShipHelmOrder, ShipOrderDirective, ShipOrderEngaged, ShipOrderHelmAuthority,
        ShipOrderReports, FLEET_SIDES,
    };

    let root = tempfile::tempdir().unwrap();
    let (mut world, player) = armed_session(root.path());
    run_until_idle(&mut world);
    let pose = Transform::from_xyz(25.0, 0.0, -10.0);
    let (escort, _) = spawn_escort(&mut world, player, "escort_beat", FLEET_SIDES[0], pose);
    let waypoints = vec![Vec3::new(60.0, 0.0, 0.0), Vec3::new(0.0, 0.0, -80.0)];
    let leg = Autopilot {
        action: AutopilotAction::GotoPos {
            position: waypoints[1],
        },
        phase: AutopilotPhase::Burn,
        detour: None,
    };
    let directive = ShipOrderDirective::Patrol { waypoints, leg: 1 };
    world.entity_mut(escort).insert((
        ShipHelmOrder::new("beat".to_string(), directive.clone()),
        ShipOrderHelmAuthority,
        ShipOrderEngaged,
        ShipOrderReports::default(),
        leg,
    ));
    let digest = leave_and_save(&mut world);
    drop(world);

    let mut world = load(root.path(), digest);
    let player = loaded_player(&mut world);
    let [(escort, _)] = thaw_saved_fleet(&mut world, player)[..] else {
        panic!("one escort is saved");
    };
    world.spawn((
        SectorRoot(SectorCoord::ORIGIN),
        SectorClusterTypes(Vec::new()),
        SectorPlanetoids(Vec::new()),
    ));
    frame(&mut world);
    let body = world.entity(escort);
    assert_eq!(
        body.get::<ShipHelmOrder>()
            .map(|order| (order.key.as_str(), order.directive.clone())),
        Some(("beat", directive)),
        "the escort flies the script's route again"
    );
    assert!(body.contains::<ShipOrderHelmAuthority>() && body.contains::<ShipOrderEngaged>());
    assert_eq!(body.get::<Autopilot>(), Some(&leg), "on the same leg");
}

/// A save while a scenario sequence waits on a beat writes on that frame,
/// and the save carries the sequence on that beat.
#[test]
fn a_save_mid_sequence_writes_with_the_sequence_on_its_step() {
    use nova_events::prelude::{EventAction, GameEventInfo};
    use nova_scenario::prelude::{NovaEventWorld, SequenceActionConfig, SequenceStepConfig};

    let root = tempfile::tempdir().unwrap();
    let (mut world, _) = armed_session(root.path());
    run_until_idle(&mut world);
    let step = |after: f64| SequenceStepConfig {
        after: Some(after),
        ..default()
    };
    SequenceActionConfig {
        key: "briefing".to_string(),
        steps: vec![step(1.0), step(600.0)],
    }
    .action(
        &mut world.resource_mut::<NovaEventWorld>(),
        &GameEventInfo::default(),
    );
    let digest = leave_and_save(&mut world);
    drop(world);

    let (_, _, _, state) = open_world(root.path(), "session", &content(digest)).unwrap();
    let [saved] = &state.scenario.sequences[..] else {
        panic!("one sequence is saved: {:?}", state.scenario.sequences);
    };
    assert_eq!(saved.key, "briefing");
    assert_eq!(saved.step, 0, "the save stands on the first beat");
    assert_eq!(saved.steps.len(), 2, "with the beats still to run");
}

/// An app whose world can load clips by path, as the game's can.
fn asset_app() -> App {
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()));
    app.init_asset::<bevy::audio::AudioSource>();
    app
}

/// The saved music of the world under `root`, as RON.
fn saved_music(root: &Path, digest: u64) -> String {
    let (_, _lock, _, state) = open_world(root, "session", &content(digest)).unwrap();
    ron::to_string(&state.music).unwrap()
}

/// The music of a world saved mid-crossfade from a cruise song into the
/// scenario's song, under the pause duck, with a hit not read yet.
fn crossfading_music() -> SavedMusic {
    use nova_scenario::prelude::{
        MusicContextType, MusicInCombatType, MusicThenType, SavedMusicSong, SavedScenarioSong,
    };
    use nova_sound::prelude::{MusicDeckStatusType, SavedMusicDeck, SavedMusicVoice};

    let song = SavedScenarioSong {
        sound: "music/beat.ogg".to_string(),
        fade_in: Duration::from_secs(2),
        then: MusicThenType::Resume,
        in_combat: MusicInCombatType::Keep,
    };
    SavedMusic {
        context: MusicContextType::Scenario,
        current: Some(SavedMusicSong::Scenario(song.sound.clone())),
        leaving: Some((
            MusicContextType::Cruise,
            SavedMusicSong::Track("cruise_a".into()),
            41.5,
        )),
        ducked: true,
        scenario_song: Some(song),
        hit: true,
        deck: SavedMusicDeck {
            request: None,
            duck: (-4.0, -8.0, 16.0),
            status: MusicDeckStatusType::Playing,
            next_serial: 2,
            voices: vec![
                SavedMusicVoice {
                    sound: "music/cruise_a.ogg".to_string(),
                    fade: (0.4, 0.0, 0.5),
                    serial: 0,
                    since_built: Some(Duration::from_millis(42_100)),
                    position: Duration::from_millis(41_500),
                },
                SavedMusicVoice {
                    sound: "music/beat.ogg".to_string(),
                    fade: (0.6, 1.0, 0.5),
                    serial: 1,
                    since_built: Some(Duration::from_millis(1_300)),
                    position: Duration::from_millis(1_200),
                },
            ],
        },
        ..SavedMusic::default()
    }
}

/// A world saved mid-song keeps its music: the director's situation, the
/// song that leaves and the one that comes in, the scenario's song, the
/// duck and each deck voice at its fade and its place in the song. The Load
/// cuts the music that played before it and puts the saved music back on
/// the frame play resumes, and a save of the loaded world writes it again.
#[test]
fn music_saved_mid_crossfade_loads_at_the_same_songs_fades_and_places() {
    let root = tempfile::tempdir().unwrap();
    let mut app = asset_app();
    app.add_plugins(crate::test_support::WorldSaveTestPlugin);
    let mut world = std::mem::take(app.world_mut());
    crate::test_support::arm_save_fixture(&mut world);
    let (folder, lock) = create_world(root.path(), "Session").unwrap();
    world.insert_resource(WorldSaveSession::created(
        folder,
        lock,
        "Session".to_string(),
        42,
        FIXTURE_ROLE_ID.into(),
    ));
    run_until_idle(&mut world);
    restore_music(&mut world, crossfading_music());
    let digest = leave_and_save(&mut world);
    drop(world);
    let first = saved_music(root.path(), digest);

    let mut world = load_in(asset_app(), root.path(), digest, &roles());
    // The menu's song plays until the Load resumes.
    restore_music(
        &mut world,
        SavedMusic {
            deck: nova_sound::prelude::SavedMusicDeck {
                voices: vec![nova_sound::prelude::SavedMusicVoice {
                    sound: "music/theme.ogg".to_string(),
                    fade: (1.0, 1.0, 0.5),
                    serial: 0,
                    since_built: Some(Duration::from_secs(5)),
                    position: Duration::from_secs(5),
                }],
                next_serial: 1,
                ..default()
            },
            ..SavedMusic::default()
        },
    );
    world.spawn((
        SectorRoot(SectorCoord::ORIGIN),
        SectorClusterTypes(Vec::new()),
        SectorPlanetoids(Vec::new()),
    ));
    frame(&mut world);
    assert!(
        !world.contains_resource::<ResumedTransients>(),
        "the Load resumed"
    );
    assert_eq!(
        save_music(&mut world).unwrap(),
        crossfading_music(),
        "the loaded world plays the saved music, and only it"
    );

    let digest = leave_and_save(&mut world);
    drop(world);
    assert_eq!(
        saved_music(root.path(), digest),
        first,
        "a save of the loaded world writes the same music"
    );
}

/// One second of a quiet 1 kHz sine as a 16-bit mono PCM WAV file: a clip
/// that loads and measures.
fn sine_wav() -> Vec<u8> {
    let rate: u32 = 44_100;
    let samples: Vec<i16> = (0..rate)
        .map(|n| {
            let phase = std::f32::consts::TAU * 1000.0 * n as f32 / rate as f32;
            (0.1 * phase.sin() * f32::from(i16::MAX)) as i16
        })
        .collect();
    let data_len = (samples.len() * 2) as u32;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&rate.to_le_bytes());
    bytes.extend_from_slice(&(rate * 2).to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_len.to_le_bytes());
    for sample in samples {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    bytes
}

/// An app that loads and measures clips as the game does, from a memory
/// asset folder: `music/good.wav` decodes, `music/garbage.wav` loads but
/// does not decode.
fn measuring_app() -> App {
    use bevy::asset::io::{
        memory::{Dir, MemoryAssetReader},
        AssetSourceBuilder, AssetSourceId,
    };
    let folder = Dir::default();
    folder.insert_asset(Path::new("music/good.wav"), sine_wav());
    folder.insert_asset(Path::new("music/garbage.wav"), b"not a wave file".to_vec());
    let mut app = App::new();
    app.register_asset_source(
        AssetSourceId::Default,
        AssetSourceBuilder::new(move || {
            Box::new(MemoryAssetReader {
                root: folder.clone(),
            })
        }),
    )
    .add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()))
    .init_asset::<bevy::audio::AudioSource>()
    .init_asset_loader::<bevy::audio::AudioLoader>()
    .add_plugins(nova_sound::prelude::SoundLoudnessPlugin);
    app
}

/// Music with one deck voice that plays `clip`.
fn one_voice(clip: &str) -> SavedMusic {
    SavedMusic {
        deck: nova_sound::prelude::SavedMusicDeck {
            voices: vec![nova_sound::prelude::SavedMusicVoice {
                sound: clip.to_string(),
                fade: (1.0, 1.0, 0.5),
                serial: 0,
                since_built: Some(Duration::from_millis(500)),
                position: Duration::from_millis(500),
            }],
            next_serial: 1,
            ..default()
        },
        ..SavedMusic::default()
    }
}

/// Save a world under `root` whose music plays `clip`, and return the
/// catalog digest.
fn saved_with_clip(root: &Path, clip: &str) -> u64 {
    let mut app = asset_app();
    app.add_plugins(crate::test_support::WorldSaveTestPlugin);
    let mut world = std::mem::take(app.world_mut());
    crate::test_support::arm_save_fixture(&mut world);
    let (folder, lock) = create_world(root, "Session").unwrap();
    world.insert_resource(WorldSaveSession::created(
        folder,
        lock,
        "Session".to_string(),
        42,
        FIXTURE_ROLE_ID.into(),
    ));
    run_until_idle(&mut world);
    restore_music(&mut world, one_voice(clip));
    leave_and_save(&mut world)
}

/// The header and state files of the world under `root`, by path.
fn save_files(root: &Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut files: Vec<_> = std::fs::read_dir(root.join("session"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "ron"))
        .map(|path| {
            let bytes = std::fs::read(&path).unwrap();
            (path, bytes)
        })
        .collect();
    files.sort();
    files
}

/// Run the Load of `world` under its cover until it resumes or refuses.
fn resume_until_settled(world: &mut World) {
    world.spawn((
        SectorRoot(SectorCoord::ORIGIN),
        SectorClusterTypes(Vec::new()),
        SectorPlanetoids(Vec::new()),
    ));
    for _ in 0..2_000 {
        frame(world);
        if !world.contains_resource::<ResumedTransients>() {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    panic!("the Load neither resumed nor refused");
}

/// A saved music clip that can never play refuses the Load under its cover
/// through the Load's own refusal, by path and cause, and does not wait for
/// the time limit: a label the file lacks fails its load, and a file that is
/// not audio fails its measure. The attempt lets go of the world and its
/// clocks, no world is handed back, nothing is saved over the save, and the
/// save stays as written. A clip that loads and measures resumes the Load.
#[test]
fn a_saved_music_clip_that_cannot_load_or_decode_refuses_the_load_under_cover() {
    for (clip, cause) in [
        ("music/good.wav#Nope", "did not load"),
        ("music/garbage.wav", "did not measure: cannot be decoded"),
    ] {
        let root = tempfile::tempdir().unwrap();
        let digest = saved_with_clip(root.path(), clip);
        let written = save_files(root.path());
        assert_eq!(
            written
                .iter()
                .map(|(path, _)| path.file_name().unwrap().to_str().unwrap())
                .filter(|name| *name == "world.ron" || name.starts_with("state."))
                .count(),
            2,
            "the save is a header and its state: {written:?}"
        );

        let mut world = load_in(measuring_app(), root.path(), digest, &roles());
        resume_until_settled(&mut world);
        let refused = world
            .get_resource::<WorldResumeRefused>()
            .unwrap_or_else(|| panic!("the Load of '{clip}' is refused"));
        assert_eq!(refused.slug, "session");
        assert!(
            refused
                .reason
                .contains(&format!("the music director's clip '{clip}' {cause}")),
            "{}",
            refused.reason
        );
        assert!(
            !refused.reason.contains("did not come back within"),
            "the fault refuses before the time limit: {}",
            refused.reason
        );
        assert!(!world.contains_resource::<super::transients::WorldResumeApplied>());
        assert!(!world.contains_resource::<super::transients::WorldResumeUncovering>());
        assert!(!world.contains_resource::<ResumedInterface>());
        assert!(!world
            .resource::<ClockFreeze>()
            .is_held_by(FreezeOwner::WorldResume));
        assert!(world.resource::<WorldSaveSession>().is_spent());
        for _ in 0..10 {
            frame(&mut world);
        }
        assert!(world.resource::<WorldSaveSession>().is_idle());
        assert_eq!(
            save_files(root.path()),
            written,
            "the refused Load leaves the save as written"
        );
    }

    let root = tempfile::tempdir().unwrap();
    let digest = saved_with_clip(root.path(), "music/good.wav");
    let mut world = load_in(measuring_app(), root.path(), digest, &roles());
    resume_until_settled(&mut world);
    assert!(
        world.get_resource::<WorldResumeRefused>().is_none(),
        "{:?}",
        world
            .get_resource::<WorldResumeRefused>()
            .map(|refused| &refused.reason)
    );
    assert_eq!(
        world.resource::<nova_sound::prelude::SoundLoudness>().len(),
        1,
        "the Load resumed once its clip was measured"
    );
    assert_eq!(
        save_music(&mut world).unwrap(),
        one_voice("music/good.wav"),
        "the loaded world plays the saved music"
    );
}

/// What the saved frame showed comes back on the Load's apply frame as it
/// stood: a HUD ease halfway, a velocity sphere mid-orbit, a juice cue
/// inside its repeat interval and the map codes, with no code the Load
/// minted before the apply.
#[test]
fn the_hud_eases_spheres_juice_throttle_and_map_codes_load_as_saved() {
    use nova_gameplay::prelude::{
        DirectionalSphereOrbit, DirectionalSphereOrbitState, JuiceThrottle, JuiceThrottleKey,
        MapContactCode,
    };
    use nova_hud::prelude::{
        HudEmphasis, HudEmphasisKey, VelocityHudSource, VelocityHudTargetEntity,
    };
    use nova_sound::CueGroup;

    let key = || HudEmphasisKey("speed_chip".to_string());
    let sphere = |player: Entity| {
        (
            VelocityHudSource::Velocity,
            VelocityHudTargetEntity::new(player),
            DirectionalSphereOrbit::default(),
            DirectionalSphereOrbitState::default(),
        )
    };
    let stamp = JuiceThrottleKey::Impact(CueGroup::Cell(IVec3::new(1, 2, 3)));

    let root = tempfile::tempdir().unwrap();
    let (mut world, player) = armed_session(root.path());
    run_until_idle(&mut world);
    let mut node = HudEmphasis::settle(1.14);
    node.set_held(true);
    let mut ease = node.ease();
    ease.amount = 0.4;
    node.set_ease(ease);
    world.spawn((key(), node));
    let orbit = DirectionalSphereOrbitState {
        theta: 0.7,
        phi: -0.2,
    };
    world.spawn(sphere(player)).insert(orbit);
    let mut throttle = JuiceThrottle::default();
    throttle.stamp(stamp, 12.5);
    world.insert_resource(throttle);
    world
        .entity_mut(player)
        .insert(MapContactCode("SELF".to_string()));
    let digest = leave_and_save(&mut world);
    drop(world);

    let mut world = load(root.path(), digest);
    let player = loaded_player(&mut world);
    world.spawn((key(), HudEmphasis::settle(1.14)));
    world.spawn(sphere(player));
    world.init_resource::<JuiceThrottle>();
    let minted = world.spawn(MapContactCode("AST-1".to_string())).id();
    world.spawn((
        SectorRoot(SectorCoord::ORIGIN),
        SectorClusterTypes(Vec::new()),
        SectorPlanetoids(Vec::new()),
    ));
    frame(&mut world);

    let eases: Vec<_> = world
        .query::<&HudEmphasis>()
        .iter(&world)
        .map(HudEmphasis::ease)
        .collect();
    assert_eq!(eases, vec![ease], "the ease loads halfway, not done");
    let orbits: Vec<_> = world
        .query::<&DirectionalSphereOrbitState>()
        .iter(&world)
        .copied()
        .collect();
    assert_eq!(orbits, vec![orbit], "the sphere loads where it stood");
    let stamps: Vec<_> = world.resource::<JuiceThrottle>().stamps().collect();
    assert_eq!(
        stamps,
        vec![(stamp, 12.5)],
        "the juice cue loads in its interval"
    );
    assert_eq!(
        world.get::<MapContactCode>(player),
        Some(&MapContactCode("SELF".to_string())),
        "the player's code loads"
    );
    assert!(
        world.get::<MapContactCode>(minted).is_none(),
        "a code the save does not hold goes, for the Map to mint again"
    );
}

/// The saved player controls of the world under `root`.
fn saved_controls(root: &Path, digest: u64) -> SavedControls {
    let (_, _lock, _, state) = open_world(root, "session", &content(digest)).unwrap();
    state.player.controls
}

/// The notices saved with a job line on its way out, an objective and a
/// pickup loads the same lines in their order, kinds, tails
/// and ages, in place of a line the column showed, once the column stands;
/// a save of the loaded world writes the same lines.
#[test]
fn the_notice_column_loads_its_lines_in_order_at_their_ages() {
    use nova_hud::prelude::{
        hud_notice_column_hud, hud_notice_lines, restore_hud_notice_lines, HudNoticeCueType,
        HudNoticeLine, HudNoticeLineType, HudNoticeType, HudPickup,
    };

    let line = |text: &str, tail: &str, kind, age_secs| HudNoticeLine {
        line: HudNoticeLineType::Text {
            text: text.to_string(),
            tail: tail.to_string(),
            kind,
        },
        cue: HudNoticeCueType::Notice,
        age_secs,
        waited_secs: 1.5,
    };
    let lines = vec![
        line("JOB-3 PAID 1,460 CR", "", HudNoticeType::Job, 4.2),
        line(
            "DELIVER 20 IRON ORE TO HOME",
            "",
            HudNoticeType::Objective,
            0.0,
        ),
        HudNoticeLine {
            line: HudNoticeLineType::Pickup(HudPickup {
                item: "base/IronOre".into(),
                amount: 4,
                hold_total: 16,
            }),
            cue: HudNoticeCueType::Silent,
            age_secs: 0.0,
            waited_secs: 0.5,
        },
    ];
    let root = tempfile::tempdir().unwrap();
    let (mut world, _) = armed_session(root.path());
    run_until_idle(&mut world);
    world.spawn(hud_notice_column_hud());
    restore_hud_notice_lines(&mut world, lines.clone());
    let digest = leave_and_save(&mut world);
    drop(world);
    let first = saved_controls(root.path(), digest).shown.notices;
    assert_eq!(first.len(), 3);

    let mut world = load(root.path(), digest);
    world.spawn((
        SectorRoot(SectorCoord::ORIGIN),
        SectorClusterTypes(Vec::new()),
        SectorPlanetoids(Vec::new()),
    ));
    frame(&mut world);
    assert!(
        world.contains_resource::<ResumedTransients>(),
        "the Load waits for the notice column"
    );
    world.spawn(hud_notice_column_hud());
    // A line the menu left: the Load shows the saved ones in its place.
    restore_hud_notice_lines(
        &mut world,
        vec![line("UNDOCKED", "", HudNoticeType::Plain, 0.5)],
    );
    frame(&mut world);
    assert!(!world.contains_resource::<ResumedTransients>());
    assert_eq!(
        hud_notice_lines(&world),
        lines,
        "the lines load oldest first at their ages, and only they show"
    );

    let digest = leave_and_save(&mut world);
    drop(world);
    assert_eq!(
        saved_controls(root.path(), digest).shown.notices,
        first,
        "a save of the loaded world writes the same lines"
    );
}

/// The keybind ribbon's show window loads with the same time left and the
/// same cause, over the window the scenario start opened, and a save of the
/// loaded world writes the same window.
#[test]
fn the_ribbon_show_window_loads_with_its_time_left() {
    use nova_hud::prelude::{RibbonShow, RibbonShowCauseType};

    let fading = RibbonShow {
        left_secs: 0.25,
        cause: RibbonShowCauseType::TabClosed,
    };
    let root = tempfile::tempdir().unwrap();
    let (mut world, _) = armed_session(root.path());
    run_until_idle(&mut world);
    world.insert_resource(fading);
    let digest = leave_and_save(&mut world);
    drop(world);
    assert_eq!(
        saved_controls(root.path(), digest).shown.ribbon,
        Some(fading)
    );

    let mut world = load(root.path(), digest);
    world.insert_resource(RibbonShow::world_start());
    world.spawn((
        SectorRoot(SectorCoord::ORIGIN),
        SectorClusterTypes(Vec::new()),
        SectorPlanetoids(Vec::new()),
    ));
    frame(&mut world);
    assert!(!world.contains_resource::<ResumedTransients>());
    assert_eq!(
        *world.resource::<RibbonShow>(),
        fading,
        "the window loads as saved"
    );

    let digest = leave_and_save(&mut world);
    drop(world);
    assert_eq!(
        saved_controls(root.path(), digest).shown.ribbon,
        Some(fading),
        "a save of the loaded world writes the same window"
    );
}

/// A half-charged lock dwell loads at the same fill on the respawned
/// target, its candidate and slot with it, and a save of the loaded world
/// writes the same dwell.
#[test]
fn a_half_charged_lock_dwell_loads_at_its_fill_on_its_target() {
    use nova_ship::prelude::{RadarSlot, RadarState};

    let radar = |target: Entity| RadarState {
        engaged: Some(RadarSlot::Combat),
        candidate: Some(target),
        acquired: false,
        dwell_target: Some(target),
        dwell_secs: 0.45,
        dwell_needed: 0.9,
    };
    let root = tempfile::tempdir().unwrap();
    let (mut world, player) = armed_session(root.path());
    run_until_idle(&mut world);
    world.insert_resource(ledger(&[(SectorCoord::new(1, 0, 0), &["target"])]));
    let target = spawn_target(&mut world, "target");
    world.entity_mut(player).insert(radar(target));
    let digest = leave_and_save(&mut world);
    drop(world);
    let first = format!("{:?}", saved_controls(root.path(), digest).radar);

    let mut world = load(root.path(), digest);
    world.spawn((
        SectorRoot(SectorCoord::ORIGIN),
        SectorClusterTypes(Vec::new()),
        SectorPlanetoids(Vec::new()),
    ));
    frame(&mut world);
    assert!(
        world.contains_resource::<ResumedTransients>(),
        "the Load waits while the dwell target is not in the window"
    );
    let target = spawn_target(&mut world, "target");
    frame(&mut world);
    assert!(!world.contains_resource::<ResumedTransients>());
    let player = loaded_player(&mut world);
    let loaded = *world.get::<RadarState>(player).expect("the radar is open");
    assert_eq!(loaded, radar(target), "the dwell loads on its target");
    assert_eq!(loaded.dwell_fill(), 0.5, "at the same fill");

    let digest = leave_and_save(&mut world);
    drop(world);
    assert_eq!(
        format!("{:?}", saved_controls(root.path(), digest).radar),
        first,
        "a save of the loaded world writes the same dwell"
    );
}

/// The interface record a test saves, with every pane off its default: the
/// Jobs tab, the Map's Sectors layer at -2, and a Goal pick with a drop ask
/// on the Jobs pane. The Inventory source and draft and the Ships pane pick
/// `pick`; Factions picks `civilization`. No owned station: a save keeps its books only with its
/// body.
fn interface_record<P: Clone>(pick: P, civilization: CivilizationId) -> SavedInterfaceState<P> {
    let station = GeneratedBodyId::new(SectorCoord::new(1, 0, 0), "cluster_1_0_0_station", 0);
    let sort = |column| {
        Some(SavedTableSort {
            column,
            descending: true,
        })
    };
    let plate: ItemDesignId = "base/HullPlate".into();
    SavedInterfaceState {
        pane: SavedPaneType::Jobs,
        hull: SavedHullPane {
            catalogue_filter: nova_ship::prelude::GalleryCategory::Weapons,
            catalogue_sort: sort(2),
            rescue_refused: true,
        },
        inventory: SavedInventoryPane {
            filter: Some(ItemCategoryType::Repair),
            source: Some(SavedInventorySideType::Hold(pick.clone())),
            selected: Some(SavedInventoryPickType::Item(
                SavedInventorySideType::Own,
                plate.clone(),
            )),
            draft: Some(SavedInventoryDraft {
                action: SavedInventoryActionType::Store(SavedInventoryStoreType::Ship(
                    pick.clone(),
                )),
                item: plate,
                quantity: 2,
            }),
            own_descending: true,
            partner_descending: false,
        },
        craft: SavedCraftPane {
            batches: 3,
            descending: true,
        },
        jobs: SavedJobsPane {
            picked: Some(SavedJobsPickType::Goal(1)),
            confirm_drop: Some(JobId::slot(station, 0, 0)),
            confirm_refresh: None,
        },
        ships: SavedShipsPane {
            picked: Some(SavedShipKeyType::Ship(pick)),
            job: SavedShipJobFilterType::Fleet,
            station: None,
            state: Some("Docked".to_string()),
            sort: sort(4),
        },
        stations: SavedStationsPane {
            picked: Some(SavedStationPickType::Docked),
            amount: 250,
        },
        production: SavedProductionPane {
            picked: None,
            station: None,
            state: Some(SavedSlotStateType::Blocked),
            sort: sort(5),
        },
        research: SavedResearchPane::default(),
        factions: SavedFactionsPane {
            picked: Some(civilization),
            relation: Some(RelationType::Enemy),
            sort: sort(3),
        },
    }
}

/// The civilization the interface tests meet.
const MET: CivilizationId = CivilizationId {
    world_seed: 42,
    node: [1, 2, 3],
};

/// A save keeps the interface as the player left it, and a Load puts it
/// back on its release frame: the tab, the Map's Sectors layer, the Hull
/// pane's Catalogue filter, sort and SOS tag, the
/// Inventory pane with an item pick or a recipe pick and each name sort
/// either way, the Craft batches and sort, the Jobs pick and ask, and the Ships,
/// Stations, Production and Factions picks, filters and sorts, with every
/// picked body on the respawned body. The Load waits while that body is not
/// in the window.
#[test]
fn a_load_puts_back_the_interface_the_player_left_with_its_pick_on_the_respawned_body() {
    type Pick = fn(SavedInterfaceState<Entity>) -> SavedInterfaceState<Entity>;
    let item_pick: Pick = |record| record;
    let recipe_pick: Pick = |mut record| {
        record.inventory.selected = Some(SavedInventoryPickType::Recipe(FIXTURE_RECIPE.into()));
        record
    };
    for pick in [item_pick, recipe_pick] {
        let root = tempfile::tempdir().unwrap();
        let (mut world, _player) = armed_session(root.path());
        run_until_idle(&mut world);
        world.insert_resource(ledger(&[(SectorCoord::new(1, 0, 0), &["target"])]));
        world.resource_mut::<CivilizationRelations>().meet(MET);
        let target = spawn_target(&mut world, "target");
        world.insert_resource(InterfaceRecord {
            shown: false,
            state: pick(interface_record(target, MET)),
        });
        let digest = leave_and_save(&mut world);
        drop(world);

        let mut world = load_in(App::new(), root.path(), digest, &roles());
        world.spawn((
            SectorRoot(SectorCoord::ORIGIN),
            SectorClusterTypes(Vec::new()),
            SectorPlanetoids(Vec::new()),
        ));
        frame(&mut world);
        assert!(
            !world.contains_resource::<ResumedInterface>(),
            "the Load waits while the picked body is not in the window"
        );
        let target = spawn_target(&mut world, "target");
        frame(&mut world);
        assert_eq!(
            world.get_resource::<ResumedInterface>(),
            Some(&ResumedInterface(pick(interface_record(target, MET))))
        );
    }
}

/// The save of a sector crossing is written with the interface on screen: the
/// world runs behind it, and a long GOTO flown from the Map crosses sectors.
#[test]
fn a_crossing_save_does_not_wait_for_the_interface() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, _player) = armed_session(root.path());
    world.insert_resource(InterfaceRecord {
        shown: true,
        state: SavedInterfaceState::default(),
    });
    run_until_idle(&mut world);
    assert!(
        matches!(
            world.resource::<WorldSaveSession>().status(),
            WorldSaveStatus::Saved { .. }
        ),
        "the save is written: {:?}",
        world.resource::<WorldSaveSession>().status()
    );
}

/// A leave save waits while the interface is on screen, as the window's close
/// button asks for the leave save over it: the close clears what the panes
/// do not keep. Once the interface is closed the save writes.
#[test]
fn a_leave_save_waits_while_the_interface_is_on_screen() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, _player) = armed_session(root.path());
    run_until_idle(&mut world);
    world.insert_resource(InterfaceRecord {
        shown: true,
        state: SavedInterfaceState::default(),
    });
    world
        .resource_mut::<WorldSaveSession>()
        .request_leave()
        .expect("no leave save is live");
    for _ in 0..3 {
        frame(&mut world);
    }
    assert!(
        matches!(
            world.resource::<WorldSaveSession>().status(),
            WorldSaveStatus::Waiting(reason) if reason.contains("the interface")
        ),
        "the save waits: {:?}",
        world.resource::<WorldSaveSession>().status()
    );
    world.resource_mut::<InterfaceRecord>().shown = false;
    run_until_idle(&mut world);
    assert!(matches!(
        world.resource::<WorldSaveSession>().status(),
        WorldSaveStatus::Saved { .. }
    ));
}

/// A save drops what the panes would show as no pick: a picked body that is
/// gone, an owned station the player lost, a slot past its station's slots
/// and a civilization not met. The save writes, and its Load reads the same
/// panes.
#[test]
fn a_save_drops_a_pick_the_world_no_longer_holds() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, _player) = armed_session(root.path());
    run_until_idle(&mut world);
    let gone = world.spawn_empty().id();
    world.despawn(gone);
    let lost = GeneratedBodyId::new(SectorCoord::new(1, 0, 0), "cluster_1_0_0_station", 0);
    let mut record = interface_record(gone, MET);
    record.inventory.selected = Some(SavedInventoryPickType::Item(
        SavedInventorySideType::Station(lost.clone()),
        "base/HullPlate".into(),
    ));
    record.ships.station = Some(lost.clone());
    record.stations.picked = Some(SavedStationPickType::Owned(lost.clone()));
    record.production.picked = Some(SavedSlotKey {
        station: lost.clone(),
        slot: 0,
    });
    record.production.station = Some(lost);
    world.insert_resource(InterfaceRecord {
        shown: false,
        state: record,
    });
    let digest = leave_and_save(&mut world);
    drop(world);
    let (_, _lock, _, state) = open_world(root.path(), "session", &content(digest)).unwrap();
    let saved = state.interface;
    assert!(saved.inventory.source.is_none(), "the gone hold");
    assert!(saved.inventory.selected.is_none(), "the lost station's row");
    assert!(
        saved.inventory.draft.is_none(),
        "the draft into the gone hold"
    );
    assert!(saved.ships.picked.is_none(), "the gone Ships pick");
    assert_eq!(saved.ships.station, None, "the lost station filter");
    assert_eq!(saved.stations.picked, None, "the lost station pick");
    assert_eq!(saved.production.picked, None, "the lost slot");
    assert_eq!(saved.production.station, None, "the lost slot filter");
    assert_eq!(saved.factions.picked, None, "the civilization not met");
    assert_eq!(
        saved.craft,
        interface_record((), MET).craft,
        "and keeps the rest"
    );
}

/// A save whose interface record names what it does not keep is refused on
/// open: a picked body the save does not hold, a station the player does
/// not own and a civilization not met as unreadable, and an item or recipe
/// the catalogs lack and a Research pick the tree lacks as a missing item,
/// recipe or research node by holder, in preview and open alike, with the
/// save left as written. A pick of a body the
/// generator mints is kept: the window regenerates it.
#[test]
fn a_world_whose_interface_record_names_what_it_does_not_keep_is_refused_on_open() {
    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Interface").unwrap();
    drop(lock);
    let station = GeneratedBodyId::new(SectorCoord::new(1, 0, 0), "cluster_1_0_0_station", 0);
    let body = |id: &str| SavedBodyPickType::Body(SavedBodyRef(EntityId(id.to_string())));
    let ships = |pick: SavedBodyPickType| SavedInterface {
        ships: SavedShipsPane {
            picked: Some(SavedShipKeyType::Ship(pick)),
            ..SavedShipsPane::default()
        },
        ..SavedInterface::default()
    };
    let cases = [
        (
            ships(body("ghost")),
            "the Ships pick 'ghost' is not saved".to_string(),
        ),
        (
            SavedInterface {
                stations: SavedStationsPane {
                    picked: Some(SavedStationPickType::Owned(station.clone())),
                    amount: 0,
                },
                ..SavedInterface::default()
            },
            format!("the Stations pick {station} is not an owned station"),
        ),
        (
            SavedInterface {
                production: SavedProductionPane {
                    station: Some(station.clone()),
                    ..SavedProductionPane::default()
                },
                ..SavedInterface::default()
            },
            format!("the Production station filter {station} is not an owned station"),
        ),
        (
            SavedInterface {
                factions: SavedFactionsPane {
                    picked: Some(MET),
                    ..SavedFactionsPane::default()
                },
                ..SavedInterface::default()
            },
            format!("the Factions pick {MET:?} is not met"),
        ),
    ];
    let open = || open_world(root.path(), "interface", &content(7)).map(|_| ());
    let count = cases.len() as u64;
    for (generation, (interface, expected)) in (1..).zip(cases) {
        let mut state = state(generation, 750);
        state.interface = interface;
        write_world(&folder, &header("Interface", generation), &state).unwrap();
        assert_eq!(
            open(),
            Err(WorldRefusal::Unreadable(format!(
                "state.{generation}.ron: {expected}"
            ))),
            "case at generation {generation}"
        );
    }

    let picked = |pick| SavedInterface {
        inventory: SavedInventoryPane {
            selected: Some(pick),
            ..SavedInventoryPane::default()
        },
        ..SavedInterface::default()
    };
    let typed = [
        (
            picked(SavedInventoryPickType::Item(
                SavedInventorySideType::Own,
                "ghost_item".into(),
            )),
            SavedReferenceType::Item,
            "ghost_item",
            "the Inventory pane",
        ),
        (
            picked(SavedInventoryPickType::Recipe("ghost_recipe".into())),
            SavedReferenceType::Recipe,
            "ghost_recipe",
            "the Inventory pick",
        ),
        (
            SavedInterface {
                research: SavedResearchPane {
                    picked: Some("ghost/node".into()),
                },
                ..SavedInterface::default()
            },
            SavedReferenceType::ResearchNode,
            "ghost/node",
            "the Research pick",
        ),
    ];
    for (generation, (interface, family, id, holder)) in (100..).zip(typed) {
        let saved_state = WorldSaveState {
            interface,
            ..state(generation, 750)
        };
        assert_eq!(
            read_refs(root.path(), &saved_state, &content(7)),
            Err(WorldRefusal::Reference(UnresolvedReference {
                family,
                id: id.to_string(),
                holder: holder.to_string(),
            })),
            "typed case at generation {generation}"
        );
    }

    let generation = count + 1;
    let rock = GeneratedBodyId::new(SectorCoord::new(1, 0, 0), "rock", 0).to_string();
    let mut state = state(generation, 750);
    state.interface = ships(body(&rock));
    write_world(&folder, &header("Interface", generation), &state).unwrap();
    assert_eq!(open(), Ok(()));
}

/// A frozen station's research set comes back from a save exactly. A save
/// whose station holds the node of a mod the game no longer loads is
/// refused by the Load list's check and by open as a missing research node
/// with its holder, never dropped, and the save is left as written. A set
/// that lacks the root is refused as invalid. A held node without a need
/// the content added since is kept: the station runtime reads only the set.
#[test]
fn a_frozen_station_research_set_round_trips_and_a_missing_mod_node_is_refused() {
    use nova_gameplay::prelude::{ResearchEffectType, ResearchNodeDesignId};
    let base_nodes = nova_gameplay::test_support::test_research_tree(&[]);
    let mut modded_nodes = base_nodes.clone();
    modded_nodes.push(nova_gameplay::prelude::ResearchNodeDesign {
        id: ResearchNodeDesignId::from("lab/plating"),
        name: "Plating".to_string(),
        about: "Plating for tests.".to_string(),
        needs: vec![ResearchNodeDesignId::from("base/t1_core")],
        costs: vec![nova_gameplay::prelude::ResearchCostLine {
            item: ItemDesignId::from("base/ResearchPack"),
            count: 1,
            duration_secs: 1.0,
        }],
        effects: vec![ResearchEffectType::UnlockRecipe(
            format!("assemble_{}", "hull").as_str().into(),
        )],
        repeats: false,
        repeat_scale: None,
    });
    let modded = GameResearchTree::new(modded_nodes);
    let base = GameResearchTree::new(base_nodes);
    let set = |ids: &[&str]| {
        StationResearch(
            ids.iter()
                .map(|id| ResearchNodeDesignId::from(*id))
                .collect(),
        )
    };
    let held = set(&["base/t1_core", "base/t2", "lab/plating"]);

    let frozen_station = |held: &StationResearch| {
        let mut world = World::new();
        let station = world
            .spawn((
                spaceship_scenario_object(SpaceshipConfig::default()),
                ShipInventory::default(),
                DamageMarks::default(),
                RcsBudget::default(),
                StationMarker,
                StationPost::Fixed {
                    position: Vec3::ZERO,
                },
                held.clone(),
                StationAdvancement(0.3),
                StationKeptPort("port".to_string()),
                station_market(),
                StationPdcReserve::full(),
                StationStorage::new(10_000),
            ))
            .id();
        world.spawn((
            SectionMarker,
            EntityId("section".to_string()),
            Health::new(100.0),
            SectionAnimations::new(Vec::new()),
            SectionBuildConfig(SectionConfig {
                base: BaseSectionConfig {
                    id: "hull".to_string(),
                    ..default()
                },
                kind: SectionKind::Hull(HullSectionConfig::default()),
            }),
            ChildOf(station),
        ));
        FrozenBodyType::Station(
            Box::new(freeze_station(&world, station).expect("a bare station is settled")),
            Vec::new(),
        )
    };
    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Research").unwrap();
    let east = SectorCoord::new(1, 0, 0);
    let saved_state = |generation: u64, held: &StationResearch| WorldSaveState {
        sectors: ledger_holding(east, Some("lab_station"), &frozen_station(held)),
        research: PlayerResearch::new(&modded, &[]),
        ..state(generation, 750)
    };
    let saved = |generation: u64, held: &StationResearch| {
        write_world(
            &folder,
            &header("Research", generation),
            &saved_state(generation, held),
        )
        .unwrap();
    };
    let check = |research: &GameResearchTree| {
        check_world(
            root.path(),
            "research",
            &SaveContent {
                research: research.clone(),
                ..content(7)
            },
        )
    };
    let refused = |generation: u64, fault: &str| {
        Err(WorldRefusal::Unreadable(format!(
            "state.{generation}.ron: the station 'lab_station' {fault}"
        )))
    };

    saved(1, &held);
    drop(lock);
    let (_, lock, _, opened) = open_world(
        root.path(),
        "research",
        &SaveContent {
            research: modded.clone(),
            ..content(7)
        },
    )
    .expect("the modded game opens the world");
    let stations: Vec<&StationResearch> = opened
        .sectors
        .iter()
        .flat_map(|(_, record)| record.each_body())
        .filter_map(|body| match body.body() {
            FrozenBodyType::Station(station, _) => Some(station.research()),
            _ => None,
        })
        .collect();
    assert_eq!(stations, [&held]);
    drop(lock);

    assert_eq!(
        read_refs(
            root.path(),
            &saved_state(1, &held),
            &SaveContent {
                research: base.clone(),
                ..content(7)
            }
        ),
        Err(WorldRefusal::Reference(UnresolvedReference {
            family: SavedReferenceType::ResearchNode,
            id: "lab/plating".to_string(),
            holder: "the station 'lab_station'".to_string(),
        })),
        "a node the game no longer loads is a missing research node, by its holder"
    );

    saved(2, &set(&["base/t1_core", "base/t3"]));
    assert!(
        check(&modded).is_ok(),
        "a held 'base/t3' without its need 'base/t2' is kept"
    );
    saved(3, &set(&[]));
    assert_eq!(
        check(&modded),
        refused(
            3,
            "holds no research root 'base/t1_core'; every station holds it"
        )
    );
}

/// The player's research comes back from a save exactly: its done set,
/// levels, queue, kept units, banked time and settle second, with no owned
/// station. Load refuses saved research the tree does not hold, levels of a
/// node that does not repeat or is not done, 0 levels or a level whose
/// units do not fit, a queued node with no next level or ahead of a need it
/// lacks, a queue or units the done set and levels contradict, and a settle
/// second after the saved play clock. A done node without a need it holds
/// is earned state, not a fault.
#[test]
fn the_player_research_round_trips_and_invalid_saved_research_is_refused() {
    use nova_gameplay::prelude::{
        ResearchEffectType, ResearchNodeDesign, ResearchNodeDesignId, ResearchStatType,
    };
    let id = |id: &str| ResearchNodeDesignId::from(id);
    let mut nodes = nova_gameplay::test_support::test_research_tree(&[]);
    nodes.push(ResearchNodeDesign {
        id: id("lab/speed"),
        name: "Speed".to_string(),
        needs: vec![id("base/t1_core")],
        effects: vec![ResearchEffectType::Approach {
            stat: ResearchStatType::ResearchTime,
            percent: 50,
        }],
        repeats: true,
        ..nodes[1].clone()
    });
    let pack = ItemDesignId::from("base/ResearchPack");
    let tree = GameResearchTree::new(nodes.into_iter().map(|mut node| {
        if node.id == id("lab/speed") {
            node.costs = vec![nova_gameplay::prelude::ResearchCostLine {
                item: pack.clone(),
                count: 6,
                duration_secs: 1.0,
            }];
            node.repeat_scale = Some(nova_gameplay::nova_lang::ast::Expr::Binary {
                lhs: Box::new(nova_gameplay::nova_lang::ast::Expr::Number(1.0)),
                op: nova_gameplay::nova_lang::ast::BinaryOp::Add,
                rhs: Box::new(nova_gameplay::nova_lang::ast::Expr::Var("level".into())),
            });
        }
        node
    }));
    let mut research = PlayerResearch::new(&tree, &[]);
    research.done.insert(id("base/t2"));
    research.done.insert(id("lab/speed"));
    research.levels.insert(id("lab/speed"), 2);
    research
        .progress
        .insert(id("lab/speed"), [(pack.clone(), 3)].into());
    research.queue = vec![id("base/t3"), id("lab/speed")];
    research.head_banked.insert(pack.clone(), 0.5);
    research.settled_at = 100.0;
    let good = || WorldSaveState {
        research: research.clone(),
        clock: WorldClock {
            play_seconds: 100.0,
        },
        ..state(1, 750)
    };
    assert!(super::check_saved_research(&good(), &tree).is_ok());
    let text = ron::to_string(&research).unwrap();
    assert_eq!(ron::from_str::<PlayerResearch>(&text).unwrap(), research);

    let refused = |change: &dyn Fn(&mut WorldSaveState), fault: &str| {
        let mut bad = good();
        change(&mut bad);
        match super::check_saved_research(&bad, &tree) {
            Err(ReadFault::Invalid(text)) => {
                assert_eq!(text, format!("the player's research {fault}"));
            }
            other => panic!("expected the invalid research '{fault}', got {other:?}"),
        }
    };
    let missing = |change: &dyn Fn(&mut WorldSaveState)| {
        let mut bad = good();
        change(&mut bad);
        match super::check_saved_research(&bad, &tree) {
            Err(ReadFault::Reference(reference)) => assert_eq!(
                reference,
                UnresolvedReference {
                    family: SavedReferenceType::ResearchNode,
                    id: "lab/plating".to_string(),
                    holder: "the player's research".to_string(),
                }
            ),
            other => panic!("expected the missing node 'lab/plating', got {other:?}"),
        }
    };
    missing(&|state| {
        state.research.done.insert(id("lab/plating"));
    });
    missing(&|state| {
        state.research.levels.insert(id("lab/plating"), 1);
    });
    missing(&|state| state.research.queue.push(id("lab/plating")));
    missing(&|state| {
        state
            .research
            .progress
            .insert(id("lab/plating"), [(pack.clone(), 1)].into());
    });
    refused(
        &|state| {
            state.research.done.remove(&id("base/t2"));
        },
        "queues the research node 'base/t3' ahead of 'base/t2', which it needs",
    );
    refused(
        &|state| {
            state
                .research
                .progress
                .insert(id("base/t2"), [(pack.clone(), 0)].into());
        },
        "keeps progress of 'base/t2', which it holds",
    );
    refused(
        &|state| {
            state.research.levels.insert(id("base/t2"), 1);
        },
        "keeps levels of 'base/t2', which does not repeat",
    );
    refused(
        &|state| {
            state.research.done.remove(&id("lab/speed"));
        },
        "keeps levels of 'lab/speed', which is not done",
    );
    refused(
        &|state| {
            state.research.levels.insert(id("lab/speed"), 0);
        },
        "keeps 0 levels of 'lab/speed'",
    );
    refused(
        &|state| {
            state.research.levels.insert(id("lab/speed"), u32::MAX);
        },
        "keeps 4294967295 levels of 'lab/speed'; its level's costs do not fit",
    );
    refused(
        &|state| state.research.queue.push(id("lab/speed")),
        "queues the research node 'lab/speed' twice",
    );
    refused(
        &|state| {
            state.research.progress.clear();
            // Extra level `u32::MAX / 6 - 1` fits (`6 * (u32::MAX / 6)`),
            // while the queued next level (`u32::MAX / 6`) overflows `u32`.
            state
                .research
                .levels
                .insert(id("lab/speed"), u32::MAX / 6 - 1);
        },
        "queues the research node 'lab/speed', whose next level's costs do not fit",
    );
    refused(
        &|state| state.research.settled_at = 100.25,
        "settled at 100.25 s, after the 100 s of play the save holds",
    );

    // Units and banked time of a known item the cost no longer spends are
    // inert earned state; an item the catalog lacks refuses as a reference.
    let items = nova_gameplay::test_support::test_items();
    let frame = ItemDesignId::from("base/Frame");
    let mut inert = good();
    inert
        .research
        .progress
        .get_mut(&id("lab/speed"))
        .unwrap()
        .insert(frame.clone(), 4);
    inert.research.head_banked.insert(frame.clone(), 0.25);
    assert!(super::check_saved_items(&inert, &items).is_ok());
    assert!(super::check_saved_research(&inert, &tree).is_ok());
    let gone = |change: &dyn Fn(&mut WorldSaveState)| {
        let mut bad = good();
        change(&mut bad);
        match super::check_saved_items(&bad, &items) {
            Err(ReadFault::Reference(reference)) => assert_eq!(
                reference,
                UnresolvedReference {
                    family: SavedReferenceType::Item,
                    id: "base/Gone".to_string(),
                    holder: "the player's research".to_string(),
                }
            ),
            other => panic!("expected the missing item 'base/Gone', got {other:?}"),
        }
    };
    gone(&|state| {
        state
            .research
            .progress
            .get_mut(&id("lab/speed"))
            .unwrap()
            .insert(ItemDesignId::from("base/Gone"), 1);
    });
    gone(&|state| {
        state
            .research
            .head_banked
            .insert(ItemDesignId::from("base/Gone"), 0.5);
    });
}

/// A start grant comes back from a save held alone: `base/t3` granted
/// without `base/t2`, which stays to research. The saved grants are the
/// world's start terms, kept whatever the role grants now. Load refuses a
/// grant the tree does not hold or the player has done, and a queue that
/// names a granted node.
#[test]
fn a_saved_start_grant_is_held_alone_and_kept_as_the_world_start_terms() {
    use nova_gameplay::prelude::ResearchNodeDesignId;
    let tree = GameResearchTree::new(nova_gameplay::test_support::test_research_tree(&[]));
    let id = |id: &str| ResearchNodeDesignId::from(id);
    let grants = [id("base/t3")];
    let research = PlayerResearch::new(&tree, &grants);
    assert!(research.holds(&id("base/t3")) && !research.holds(&id("base/t2")));
    let good = || WorldSaveState {
        research: research.clone(),
        ..state(1, 750)
    };
    assert!(super::check_saved_research(&good(), &tree).is_ok());
    let text = ron::to_string(&research).unwrap();
    assert_eq!(ron::from_str::<PlayerResearch>(&text).unwrap(), research);
    let queued = WorldSaveState {
        research: PlayerResearch {
            queue: vec![id("base/t2")],
            ..research.clone()
        },
        ..state(1, 750)
    };
    assert!(
        super::check_saved_research(&queued, &tree).is_ok(),
        "the granted node's prerequisite is still the player's to research"
    );

    let text = |checked: Result<(), ReadFault>| match checked {
        Err(ReadFault::Invalid(text)) => text,
        other => panic!("expected invalid research, got {other:?}"),
    };
    let refused = |change: &dyn Fn(&mut WorldSaveState), fault: &str| {
        let mut bad = good();
        change(&mut bad);
        assert_eq!(
            text(super::check_saved_research(&bad, &tree)),
            format!("the player's research {fault}"),
        );
    };
    let mut lost = good();
    lost.research.granted.insert(id("lab/plating"));
    match super::check_saved_research(&lost, &tree) {
        Err(ReadFault::Reference(reference)) => assert_eq!(
            reference,
            UnresolvedReference {
                family: SavedReferenceType::ResearchNode,
                id: "lab/plating".to_string(),
                holder: "the player's research".to_string(),
            }
        ),
        other => panic!("expected the missing granted node 'lab/plating', got {other:?}"),
    }
    refused(
        &|state| {
            state.research.done.insert(id("base/t3"));
        },
        "grants the research node 'base/t3', which is done",
    );
    refused(
        &|state| state.research.queue = vec![id("base/t3")],
        "queues the research node 'base/t3', which it holds",
    );
}

/// The market every living station carries: a Load refuses a living station
/// that prices by none.
fn station_market() -> TraderMarket {
    TraderMarket {
        cluster: ClusterType::RockOnly,
        civilization: CivilizationId {
            world_seed: 1,
            node: [0, 0, 0],
        },
        role_preference: [1.0; 4],
        target: BTreeMap::new(),
    }
}

/// The research set every fixture station holds: the root of
/// [`fixture_research`], which every station holds.
fn rooted() -> StationResearch {
    StationResearch(
        fixture_research()
            .starting_nodes()
            .next()
            .map(|root| root.id.clone())
            .into_iter()
            .collect(),
    )
}

use nova_assets::test_support as nova_fixture;

/// The section packs and digest the production merge publishes over the base
/// and frontier `.nova` fixture after `edit` rewrites one of its files.
fn nova_catalog(edit: Option<(&str, &str, &str)>) -> LoadedSectionPacks {
    let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
    nova_fixture::write_base_and_frontier(tmp.path());
    if let Some((rel, from, to)) = edit {
        let text = std::fs::read_to_string(tmp.path().join(rel)).unwrap();
        assert!(text.contains(from), "{rel} has no `{from}`");
        nova_fixture::write_asset(tmp.path(), rel, &text.replacen(from, to, 1));
    }
    let app = nova_fixture::load_catalog_and_merge(tmp.path(), &["base", "frontier"]);
    app.world().resource::<LoadedSectionPacks>().clone()
}

/// A world saved on a `.nova` catalog opens after a gameplay edit that
/// changes the catalog digest, as after a description edit that does not:
/// a save holds world state, not the catalog that made it. The open writes
/// nothing.
#[test]
fn a_world_opens_after_a_nova_gameplay_edit_of_the_catalog_it_was_saved_on() {
    let saved_on = nova_catalog(None);
    let redescribed = nova_catalog(Some((
        "base/items.nova",
        "Unrefined ferric asteroid rock.",
        "Raw iron rock.",
    )));
    let repriced = nova_catalog(Some((
        "base/items.nova",
        "target_price_cr = 18",
        "target_price_cr = 19",
    )));
    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Nova").unwrap();
    let header = header("Nova", 1);
    write_world(&folder, &header, &state(1, 750)).unwrap();
    drop(lock);
    let open = |loaded: &LoadedSectionPacks| {
        open_world(
            root.path(),
            "nova",
            &SaveContent {
                packs: loaded.clone(),
                ..content(0)
            },
        )
        .map(|(_, _, header, _)| header)
    };
    let bytes = || -> Vec<(String, Vec<u8>)> {
        files(&folder.path)
            .into_iter()
            .map(|name| {
                let bytes = std::fs::read(folder.path.join(&name)).unwrap();
                (name, bytes)
            })
            .collect()
    };

    assert_eq!(redescribed.digest, saved_on.digest);
    assert_ne!(repriced.digest, saved_on.digest);
    let before = bytes();
    assert_eq!(open(&saved_on).unwrap(), header);
    assert_eq!(open(&redescribed).unwrap(), header);
    assert_eq!(open(&repriced).unwrap(), header);
    let listed = list_worlds(root.path(), &roles()).unwrap();
    assert_eq!(listed[0].header.as_ref().unwrap(), &header);
    assert_eq!(bytes(), before, "an open does not rewrite the world");
}

/// A ledger of one visited cell at `coord` whose generation drew `planets`
/// in an asteroid-rich cluster and that holds `bodies` back, each under its
/// descriptor's id.
fn held_ledger(
    coord: SectorCoord,
    planets: &[nova_world::prelude::SectorPlanet],
    bodies: &[FrozenBodyType],
) -> FrozenSectors {
    let transform = ron::to_string(&Transform::IDENTITY).unwrap();
    let bodies: Vec<String> = bodies
        .iter()
        .map(|body| {
            let id = match body {
                FrozenBodyType::PendingShip(ship) => ship.id.to_string(),
                FrozenBodyType::PendingStation(station) => station.id.to_string(),
                _ => unreachable!("the fixture holds bodies back only"),
            };
            format!(
                "(id: Some({}), name: None, transform: {transform}, visibility: None, \
                 motion: None, body: {}, frozen_at: 0.0)",
                ron::to_string(&id).unwrap(),
                ron::to_string(body).unwrap()
            )
        })
        .collect();
    let planets: Vec<String> = planets
        .iter()
        .map(|planet| ron::to_string(planet).unwrap())
        .collect();
    ron::from_str(&format!(
        "{{{}: Visited((cluster_types: [AsteroidRich], planets: [{}], bodies: [{}]))}}",
        ron::to_string(&coord).unwrap(),
        planets.join(", "),
        bodies.join(", ")
    ))
    .unwrap()
}

/// A visited cell's record keeps what generation wrote for it: its cluster
/// types, its planetoids and the whole descriptor of each ship and station
/// held back from spawning. A save reads them back as written. A record no
/// generation writes is refused by preview and open alike, and the save is
/// left as written: a held station whose design names a catalog prototype, a
/// planetoid with no name and a worker of a station the save lacks as
/// invalid; a section, a research node and a market target the loaded
/// content lacks as missing, by id and holder.
#[test]
fn a_held_body_reads_back_as_its_descriptor_and_one_no_generation_writes_is_refused() {
    use nova_gameplay::prelude::{StationAssignment, WorkerRunType};
    use nova_scenario::prelude::{PlanetConfig, PlanetType, StationDesignSource};
    use nova_world::prelude::SectorPlanet;

    let root = tempfile::tempdir().unwrap();
    let coord = SectorCoord::new(3, 0, 0);
    let station_id = GeneratedBodyId::new(coord, "cluster_3_0_0_station", 0);
    let ship_id = GeneratedBodyId::new(coord, "cluster_3_0_0_hull", 0);
    let planet = SectorPlanet {
        id: GeneratedBodyId::new(coord, "planet", 0),
        position: Meters3::ZERO,
        name: "Home I".to_string(),
        config: PlanetConfig::new(
            PlanetType::BarrenRock,
            nova_events::prelude::Meters(800.0),
            3,
            5.0,
        ),
    };
    let station = crate::test_support::held_station(station_id.clone());
    let mut ship = crate::test_support::held_ship(ship_id.clone());
    ship.assignment = Some(StationAssignment {
        station: station_id.clone(),
        run: WorkerRunType::Trade,
    });
    let saved = |generation: u64,
                 planet: &SectorPlanet,
                 ship: &nova_world::prelude::SectorShip,
                 station: &nova_world::prelude::SectorStation| WorldSaveState {
        sectors: held_ledger(
            coord,
            std::slice::from_ref(planet),
            &[
                FrozenBodyType::PendingShip(Box::new(ship.clone())),
                FrozenBodyType::PendingStation(Box::new(station.clone())),
            ],
        ),
        ..state(generation, 750)
    };
    let invalid = |result: Result<(), WorldRefusal>, cause: &str| match result {
        Err(WorldRefusal::Unreadable(reason)) => assert!(
            reason.contains(cause),
            "refused for '{cause}', not: {reason}"
        ),
        other => panic!("refused as unreadable for '{cause}', not: {other:?}"),
    };
    let missing = |family, id: &str, holder: &str| {
        Err(WorldRefusal::Reference(UnresolvedReference {
            family,
            id: id.to_string(),
            holder: holder.to_string(),
        }))
    };

    let whole = saved(1, &planet, &ship, &station);
    assert_eq!(read_refs(root.path(), &whole, &content(7)), Ok(()));
    let (_, _, _, opened) = open_world(root.path(), "refs", &content(7)).unwrap();
    assert_eq!(
        ron::to_string(&opened.sectors).unwrap(),
        ron::to_string(&whole.sectors).unwrap(),
        "the record reads back as written: cluster types, planetoid and descriptors"
    );

    let mut prototype = station.clone();
    prototype.spawn.design = StationDesignSource::Prototype("base/ring".into());
    invalid(
        read_refs(
            root.path(),
            &saved(2, &planet, &ship, &prototype),
            &content(7),
        ),
        "the catalog design 'base/ring', not an inline design",
    );
    let blank = SectorPlanet {
        name: String::new(),
        ..planet.clone()
    };
    invalid(
        read_refs(root.path(), &saved(3, &blank, &ship, &station), &content(7)),
        "a planetoid of sector",
    );
    let mut stray = ship.clone();
    stray.assignment = Some(StationAssignment {
        station: GeneratedBodyId::new(coord, "cluster_3_0_0_station", 9),
        run: WorkerRunType::Trade,
    });
    invalid(
        read_refs(
            root.path(),
            &saved(4, &planet, &stray, &station),
            &content(7),
        ),
        "which is no saved station",
    );

    let mut no_hull = content(7);
    no_hull.packs.packs[0].sections.clear();
    assert_eq!(
        read_refs(root.path(), &saved(5, &planet, &ship, &station), &no_hull),
        missing(
            SavedReferenceType::SectionPrototype,
            crate::test_support::HELD_HULL_SECTION,
            &format!("section 'hull' of '{ship_id}'"),
        )
    );
    let mut unknown_node = station.clone();
    if let StationDesignSource::Inline(design) = &mut unknown_node.spawn.design {
        design.research.push("gone/node".into());
    }
    assert_eq!(
        read_refs(
            root.path(),
            &saved(6, &planet, &ship, &unknown_node),
            &content(7)
        ),
        missing(
            SavedReferenceType::ResearchNode,
            "gone/node",
            &format!("the station '{station_id}'"),
        )
    );
    let mut gone_target = ship.clone();
    gone_target
        .market
        .as_mut()
        .unwrap()
        .target
        .insert("gone/Item".into(), 3);
    assert_eq!(
        read_refs(
            root.path(),
            &saved(7, &planet, &gone_target, &station),
            &content(7)
        ),
        missing(
            SavedReferenceType::Item,
            "gone/Item",
            &format!("'{ship_id}'")
        )
    );
}

/// A 1x1 PNG.
const DOT_PNG: [u8; 70] = [
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0,
    0, 0, 31, 21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 218, 99, 100, 96, 248, 95, 15, 0, 2,
    135, 1, 128, 235, 71, 186, 146, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

/// An app that loads images as the game does, from a memory asset folder:
/// `icons/dot.png` decodes and `icons/garbage.png` does not.
fn image_app() -> App {
    use bevy::asset::io::{
        memory::{Dir, MemoryAssetReader},
        AssetSourceBuilder, AssetSourceId,
    };
    let folder = Dir::default();
    folder.insert_asset(Path::new("icons/dot.png"), DOT_PNG.to_vec());
    folder.insert_asset(Path::new("icons/garbage.png"), b"not a png".to_vec());
    let mut app = App::new();
    app.register_asset_source(
        AssetSourceId::Default,
        AssetSourceBuilder::new(move || {
            Box::new(MemoryAssetReader {
                root: folder.clone(),
            })
        }),
    )
    .add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()))
    .init_asset::<Image>()
    .register_asset_loader(bevy::image::ImageLoader::new(
        bevy::image::CompressedImageFormats::NONE,
    ));
    app
}

/// Whether the asset at `path` and everything it depends on loaded.
fn path_loaded(world: &World, path: &str) -> bool {
    let server = world.resource::<AssetServer>();
    server
        .get_handle_untyped(path.to_string())
        .is_some_and(|handle| server.is_loaded_with_dependencies(&handle))
}

/// A story line that shows `icon`.
fn story_icon(icon: &str) -> nova_scenario::prelude::StoryMessage {
    nova_scenario::prelude::StoryMessage {
        objective: None,
        speaker: "Alpha".to_string(),
        text: "Hold.".to_string(),
        hint: None,
        dwell: None,
        icon: Some(icon.into()),
        said_at: None,
    }
}

/// A world can end between its Load and the first physics step. The rows that
/// step waits for name bodies that went with the world, so they go with it, and
/// the hold does too.
#[test]
fn a_world_that_ends_before_its_first_step_takes_the_rows_of_its_load_along() {
    let root = tempfile::tempdir().unwrap();
    let (mut world, _player) = armed_session(root.path());
    run_until_idle(&mut world);
    let digest = leave_and_save(&mut world);
    drop(world);

    let mut world = load_in(image_app(), root.path(), digest, &roles());
    resume_until_settled(&mut world);
    assert!(
        world.contains_resource::<nova_gameplay::prelude::PriorColliderQueries>(),
        "the Load is back and no step has run"
    );
    super::drop_ended_resume(&mut world);
    assert!(!world.contains_resource::<nova_gameplay::prelude::PriorColliderQueries>());
    assert!(!world.contains_resource::<super::contacts::ResumedContacts>());
    assert!(!world
        .resource::<ClockFreeze>()
        .is_held_by(FreezeOwner::WorldResume));
}

/// An asset file the resumed world shows on its first frame outside the
/// cells' records, here a story icon, holds the Load's cover until it
/// loaded whole. One that cannot load refuses the Load through the Load's
/// own refusal by path, holder and cause, before the time limit: the attempt
/// lets go of the world and its clocks, nothing is saved over the save, and
/// the save stays as written.
#[test]
fn a_first_frame_asset_file_that_does_not_load_refuses_the_load_under_cover() {
    for (icon, refused) in [("icons/garbage.png", true), ("icons/dot.png", false)] {
        let root = tempfile::tempdir().unwrap();
        let (mut world, _player) = armed_session(root.path());
        run_until_idle(&mut world);
        let digest = leave_and_save(&mut world);
        drop(world);
        let written = save_files(root.path());

        let mut world = load_edited_in(image_app(), root.path(), digest, &roles(), |state| {
            state.scenario.story.push(story_icon(icon));
        });
        resume_until_settled(&mut world);
        let loaded = path_loaded(&world, icon);
        if !refused {
            assert!(
                world.get_resource::<WorldResumeRefused>().is_none(),
                "{:?}",
                world
                    .get_resource::<WorldResumeRefused>()
                    .map(|refused| &refused.reason)
            );
            assert!(loaded, "the Load resumed once its icon loaded");
            continue;
        }
        let refusal = world
            .get_resource::<WorldResumeRefused>()
            .unwrap_or_else(|| panic!("the Load showing '{icon}' is refused"));
        assert!(
            refusal.reason.contains(&format!(
                "the saved asset file '{icon}' of the scenario '{FIXTURE_SCENARIO_ID}' did not \
                 load: "
            )),
            "{}",
            refusal.reason
        );
        assert!(
            !refusal.reason.contains("did not come back within"),
            "the fault refuses before the time limit: {}",
            refusal.reason
        );
        assert!(!loaded);
        assert!(!world.contains_resource::<super::transients::WorldResumeApplied>());
        assert!(!world
            .resource::<ClockFreeze>()
            .is_held_by(FreezeOwner::WorldResume));
        assert!(world.resource::<WorldSaveSession>().is_spent());
        for _ in 0..10 {
            frame(&mut world);
        }
        assert_eq!(
            save_files(root.path()),
            written,
            "the refused Load leaves the save as written"
        );
    }
}

/// A cell that thaws after handback starts loading every asset file its
/// record names, and does not wait on them: the cell is live at once. A file
/// that loads whole ends its watch. One that does not load is a sector fault
/// of its cell by path, body and cause, which stops the world as any sector
/// fault does: the session saves nothing more and the menu gets the world,
/// the cell and the cause.
#[test]
fn a_thawed_record_asset_file_that_does_not_load_stops_the_world_after_handback() {
    use nova_world::prelude::{FrozenSector, SectorFault, SectorFaults, SectorThawed};
    let mut app = image_app();
    app.add_plugins(crate::test_support::WorldSaveTestPlugin);
    let mut world = std::mem::take(app.world_mut());
    crate::test_support::arm_save_fixture(&mut world);
    let root = tempfile::tempdir().unwrap();
    let (folder, lock) = create_world(root.path(), "Session").unwrap();
    world.insert_resource(WorldSaveSession::created(
        folder,
        lock,
        "Session".to_string(),
        42,
        FIXTURE_ROLE_ID.into(),
    ));
    run_until_idle(&mut world);
    let before = file_bytes(&root.path().join("session"));

    let record = |texture: &str| {
        let mut rocks = World::new();
        let rock = rocks
            .spawn((
                AsteroidMarker,
                AsteroidSeed(1),
                AsteroidRadius(1.0),
                AsteroidKind(AsteroidKindId::from("rock")),
                AsteroidDesignId::from("base/rock"),
                AsteroidTexture(AssetRef::from(texture.to_string())),
                DestroySound(None),
                LockSignature(1.0),
                BodyRadius(1.0),
            ))
            .id();
        rocks.spawn((DamageMarks::default(), ChildOf(rock)));
        let rock = FrozenBodyType::Asteroid(freeze_asteroid(&rocks, rock).unwrap());
        let record: FrozenSector = ron::from_str(&format!(
            "Visited((cluster_types: [], planets: [], bodies: [(id: Some(\"thawed_rock\"), \
             name: None, transform: {}, visibility: None, motion: None, body: {}, \
             frozen_at: 0.0)]))",
            ron::to_string(&Transform::IDENTITY).unwrap(),
            ron::to_string(&rock).unwrap()
        ))
        .unwrap();
        std::sync::Arc::new(record)
    };
    let cell = SectorCoord::new(1, 0, 0);
    world.spawn((
        SectorRoot(cell),
        SectorClusterTypes(Vec::new()),
        SectorPlanetoids(Vec::new()),
    ));
    let settle = |world: &mut World, icon: &str| {
        for _ in 0..2_000 {
            frame(world);
            if path_loaded(world, icon) || world.contains_resource::<super::WorldSectorFaulted>() {
                frame(world);
                return;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        panic!("'{icon}' neither loaded nor failed");
    };

    world.write_message(SectorThawed {
        coord: cell,
        record: record("icons/dot.png"),
    });
    settle(&mut world, "icons/dot.png");
    assert!(world.resource::<SectorFaults>().0.is_empty());
    assert!(world.get_resource::<super::WorldSectorFaulted>().is_none());
    assert!(!world.resource::<WorldSaveSession>().is_spent());

    world.write_message(SectorThawed {
        coord: cell,
        record: record("icons/garbage.png"),
    });
    settle(&mut world, "icons/garbage.png");
    let fault = world.resource::<SectorFaults>().0.get(&cell).cloned();
    let Some(SectorFault::AssetFile {
        path,
        holder,
        cause,
    }) = fault
    else {
        panic!("the cell faults on its asset file: {fault:?}");
    };
    assert_eq!(
        (path.as_str(), holder.as_str()),
        ("icons/garbage.png", "'thawed_rock'")
    );
    let faulted = world.resource::<super::WorldSectorFaulted>();
    assert_eq!((faulted.slug.as_str(), faulted.coord), ("session", cell));
    assert!(
        faulted.cause.contains(&format!(
            "the asset file 'icons/garbage.png' of 'thawed_rock' did not load: {cause}"
        )),
        "{}",
        faulted.cause
    );
    assert!(world.get_resource::<WorldResumeRefused>().is_none());
    assert!(world.resource::<WorldSaveSession>().is_spent());
    for x in 2..5 {
        world.insert_resource(CurrentSector(SectorCoord::new(x, 0, 0)));
        frame(&mut world);
    }
    assert_eq!(
        file_bytes(&root.path().join("session")),
        before,
        "nothing is written after the fault"
    );
}

/// `save_wanted` gates the `Last` checkpoint while no save is requested and
/// opens immediately when arming, crossing or leave wants a snapshot.
#[test]
fn save_wanted_gates_checkpoint_when_no_save_is_requested() {
    use bevy::ecs::system::RunSystemOnce;

    let root = tempfile::tempdir().unwrap();
    let mut empty = World::new();
    assert!(
        !empty.run_system_once(super::save_wanted).unwrap(),
        "no session wants no checkpoint"
    );

    let (mut world, _player) = armed_session(root.path());
    assert!(
        !world.run_system_once(super::save_wanted).unwrap(),
        "before the first Update request, no checkpoint is wanted yet"
    );
    // Run until the initial arming save completes and the session is idle.
    run_until_idle(&mut world);
    assert!(
        !world.run_system_once(super::save_wanted).unwrap(),
        "an idle session does not trigger the Last checkpoint"
    );

    // A leave request opens the checkpoint gate immediately.
    world
        .resource_mut::<WorldSaveSession>()
        .request_leave()
        .expect("no leave save is live");
    assert!(
        world.run_system_once(super::save_wanted).unwrap(),
        "a leave request wants a checkpoint"
    );
    run_until_idle(&mut world);
    assert!(
        !world.run_system_once(super::save_wanted).unwrap(),
        "once the leave save finishes, the checkpoint gate closes again"
    );
    assert_eq!(
        world.resource::<WorldSaveSession>().status(),
        &WorldSaveStatus::Saved { generation: 2 }
    );
}
