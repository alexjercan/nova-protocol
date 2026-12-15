//! Opt-in desktop proof of the real Inventory action, using a seeded world.
//! The runner stays on the main thread for winit. It refuses to open a window
//! without an isolated display, configuration, and muted startup audio.
#![cfg(feature = "debug")]
#![feature(custom_test_frameworks)]
#![test_runner(run)]

#[path = "../examples/playable/shared/open_world_stage.rs"]
mod stage;

use std::{collections::BTreeMap, path::PathBuf};

use avian3d::prelude::Position;
use bevy::{
    prelude::*,
    render::view::screenshot::{save_to_disk, Screenshot},
    ui_widgets::Activate,
    window::PrimaryWindow,
};
use nova_protocol::{
    nova_interface::{inventory::INVENTORY_REFURBISH_BUTTON, pane::InterfacePaneType},
    prelude::*,
};

#[derive(Resource, Default)]
struct Walk {
    phase: u32,
    frames: u32,
    station: bool,
    path: PathBuf,
    target: Option<GeneratedBodyId>,
    fit: BTreeMap<ItemDesignId, u32>,
    payer: BTreeMap<ItemDesignId, u32>,
    cargo: BTreeMap<ItemDesignId, u32>,
    credits: u32,
    optional: Option<(String, f32)>,
    dock: Option<Entity>,
    pending: Option<RefurbishmentJob>,
    payer_before_load: Option<Entity>,
}

fn run(_: &[&dyn Fn()]) {
    let Some(path) = std::env::var_os("NOVA_REFURBISHMENT_PROOF") else {
        return;
    };
    let display = std::env::var("DISPLAY").expect("isolated Xvfb display");
    assert!(display.starts_with(':') && display != ":0" && display != ":0.0");
    assert_eq!(std::env::var("NOVA_MUTE").as_deref(), Ok("1"));
    assert!(std::env::var_os("ALSA_CONFIG_PATH").is_some());
    stage::isolate_the_profile("refurbishment-proof");
    std::env::set_var("BEVY_ASSET_ROOT", env!("CARGO_MANIFEST_DIR"));
    let mut app = nova_protocol::prelude::editor_app(true, None);
    assert!(app.world().resource::<nova_sound::prelude::HarnessMute>().0);
    let station = std::env::var("NOVA_REFURBISHMENT_CASE").as_deref() == Ok("station");
    app.insert_resource(Walk {
        path: path.into(),
        station,
        ..default()
    });
    let save_root = app.world().resource::<Walk>().path.join("saves");
    std::fs::create_dir_all(&save_root).unwrap();
    let (folder, lock) = create_world(&save_root, "Refurbishment Proof").expect("scratch save");
    app.insert_resource(WorldSaveSession::created(
        folder,
        lock,
        "Refurbishment Proof".into(),
        115,
        "scavenger".into(),
    ));
    app.add_plugins(stage::OpenWorldStartPlugin {
        seed: 115,
        role: "scavenger".into(),
    });
    app.add_systems(Startup, resolution);
    app.add_systems(Update, step.run_if(in_state(GameStates::Playing)));
    assert_eq!(app.run(), AppExit::Success);
}

fn resolution(mut window: Query<&mut Window, With<PrimaryWindow>>) {
    let narrow = std::env::var_os("NOVA_REFURBISHMENT_NARROW").is_some();
    let mut window = window.single_mut().unwrap();
    window.resolution.set_physical_resolution(
        if narrow { 1000 } else { 1920 },
        if narrow { 760 } else { 1080 },
    );
}

fn stacks(world: &World, hull: Entity) -> BTreeMap<ItemDesignId, u32> {
    world
        .get::<ShipInventory>(hull)
        .unwrap()
        .stacks()
        .map(|(id, count)| (id.clone(), count))
        .collect()
}

fn shot(world: &mut World, path: PathBuf) {
    world
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(path));
}

fn open(world: &mut World, pane: InterfacePaneType) {
    world.insert_resource(pane);
    world
        .resource_mut::<NextState<PauseStates>>()
        .set(PauseStates::Interface);
}

fn press(world: &mut World) {
    let (button, _) = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .find(|(_, name)| name.as_str() == INVENTORY_REFURBISH_BUTTON)
        .expect("Inventory Refurbish button");
    assert_eq!(
        world.get::<nova_ui::prelude::VerbGate>(button),
        Some(&nova_ui::prelude::VerbGate::Ready)
    );
    world.trigger(Activate { entity: button });
    world.flush();
}

fn read_checkpoint(
    world: &World,
    path: &std::path::Path,
) -> (WorldFolder, WorldLock, WorldSaveHeader, WorldSaveState) {
    let scenarios = RegisteredScenarios::from(world.resource::<GameScenarios>());
    open_world(
        &path.join("saves"),
        "refurbishment-proof",
        world.resource::<LoadedSectionPacks>(),
        world.resource::<GameStartRoles>(),
        world.resource::<GameItems>(),
        &scenarios,
        world.resource::<GameShipDesigns>(),
        world.resource::<GameTradeProfiles>(),
        world.resource::<GameRecipes>(),
        world.resource::<GameConsumables>(),
        world.resource::<GameEncounters>(),
        world.resource::<GameResearchTree>(),
    )
    .expect("open the desktop checkpoint")
}

fn step(world: &mut World) {
    world.resource_scope(|world, mut walk: Mut<Walk>| {
        let Some(payer) = stage::the_player(world) else { return; };
        let phase = walk.phase;
        walk.frames += 1;
        assert!(walk.frames < 20_000, "proof stalled in stage {phase}");
        let next = match phase {
            0 => {
                if !stage::window_settled(world) || world.get::<DockedShip>(payer).is_none() { return; }
                world.trigger(DockingReleaseRequest { entity: payer });
                1
            }
            1 => {
                if world.get::<DockedShip>(payer).is_some() { return; }
                stage::jump_to(world, payer, Meters3::ZERO);
                2
            }
            2 => {
                if !stage::window_settled(world) || stage::player_cell(world) != Some(SectorCoord::new(0, 0, 0)) { return; }
                let mut candidates: Vec<_> = world.query::<(Entity, &GeneratedBodyId, &Position, Has<StationMarker>, Has<DerelictShipMarker>, Has<OwnedStationMarker>)>()
                    .iter(world).filter(|(_, _, _, station, dead, owned)| *station == walk.station && !owned && (*dead != walk.station))
                    .map(|(entity, id, pos, ..)| (entity, id.clone(), pos.0)).collect();
                candidates.sort_by(|a, b| a.2.length_squared().total_cmp(&b.2.length_squared()));
                let (_, id, pos) = candidates.into_iter().find(|(entity, ..)| !stage::free_ports(world, *entity).is_empty()).expect("seed 115 fixture wreck or station");
                stage::park_beside(world, payer, Meters3::from_engine(pos), Meters(2000.0));
                walk.target = Some(id);
                3
            }
            3 => {
                if !stage::window_settled(world) { return; }
                let target = stage::body_by_id(world, walk.target.as_ref().unwrap()).expect("target streamed back");
                // Stage a combat station without committing an attack or a defeat reward.
                if walk.station && !world.entity(target).contains::<DerelictShipMarker>() {
                    world.entity_mut(target).insert((DefeatedMarker, NeutralizedMarker, SalvageReleasedMarker));
                    world.flush();
                }
                // A missing controller exercises the normal section rebuild,
                // not a free restore from a fresh factory loadout.
                let children: Vec<_> = world.get::<Children>(target).unwrap().iter().collect();
                let kept_berth = walk.station.then(|| stage::kept_port(world, target)).flatten();
                let mut removed = 0;
                for part in children {
                    if world.entity(part).contains::<ControllerSectionMarker>() {
                        world.despawn(part);
                        removed += 1;
                    } else if Some(part) == kept_berth {
                        world.despawn(part);
                    } else if walk.optional.is_none() && world.entity(part).contains::<TurretSectionMarker>() {
                        let id = world.get::<EntityId>(part).unwrap().0.clone();
                        let mut health = world.get_mut::<Health>(part).unwrap();
                        health.current *= 0.75;
                        walk.optional = Some((id, health.current));
                    }
                }
                assert!(removed > 0);
                info!("PROOF Fixture: missing {removed} controllers, removed kept berth {} on '{}'", kept_berth.is_some(), walk.target.as_ref().unwrap());
                4
            }
            4 => {
                let target = stage::body_by_id(world, walk.target.as_ref().unwrap()).unwrap();
                if world.get::<DockedShip>(payer).is_none() {
                    stage::berth_and_dock(world, payer, target);
                    return;
                }
                let Some(quote) = refurbishment_quote(world, payer) else {
                    if walk.frames < 60 { return; }
                    let link = world.get::<DockingConnection>(world.get::<DockedShip>(payer).unwrap().connection).unwrap();
                    let port = if link.first_ship == target { link.first_section } else { link.second_section };
                    let design = world.get::<ShipDesignSections>(target).unwrap();
                    let graph = derive_link_point_graph(&design.0.iter().map(|section| PlacedSectionLinkPoints { position: section.position, rotation: section.rotation, link_points: &section.config.base.link_points }).collect::<Vec<_>>());
                    panic!("a docked fixture gets no quote: {link:?}, kept {:?}, fit {:?}, graph faults {:?}, unsettled {:?}, services {}, {}",
                        world.get::<StationKeptPort>(target), plan_refurbishment_fit(world, target, port), graph.err(),
                        unsettled_structure(world, target), world.get::<StationBuilds>(target).is_some(), world.get::<StationStorage>(target).is_some());
                };
                let items = world.resource::<GameItems>().clone();
                let materials_cr = quote.fit.parts.iter().map(|(id, count)| items.design(id).traded_price().buy_cr(*count)).sum::<u64>();
                let design_cr = world.get::<ShipDesignSections>(target).unwrap().0.iter().map(|s| s.config.base.build.value_cr(&items)).sum::<u64>();
                info!("PROOF value: {materials_cr} cr of material at reference ask / {design_cr} cr full authored build, {} s work", quote.fit.seconds());
                let mut hold = world.get_mut::<ShipInventory>(payer).unwrap();
                for (id, count) in &quote.fit.parts {
                    let missing = count.saturating_sub(hold.count(id));
                    if missing > 0 { hold.add(&items, id, missing); }
                }
                walk.fit = quote.fit.parts;
                walk.payer = stacks(world, payer);
                walk.cargo = stacks(world, target);
                walk.credits = world.get::<ShipCredits>(target).unwrap().0;
                walk.dock = Some(world.get::<DockedShip>(payer).unwrap().connection);
                info!("PROOF quote {} {:?}, target hold {:?}, {} future owner credits", walk.target.as_ref().unwrap(), walk.fit, walk.cargo, walk.credits);
                open(world, InterfacePaneType::Inventory);
                5
            }
            5 => {
                if walk.frames < 10 { return; }
                if std::env::var_os("NOVA_REFURBISHMENT_NARROW").is_some() && walk.frames == 10 {
                    let target = world.query::<(Entity, &Name)>().iter(world)
                        .find(|(_, name)| name.as_str() == "InventoryList-Target").map(|(entity, _)| entity);
                    if let Some(entity) = target { world.trigger(Activate { entity }); }
                    return;
                }
                if walk.frames < 20 { return; }
                shot(world, walk.path.join("menu.png"));
                6
            }
            6 => {
                if !walk.path.join("menu.png").is_file() { return; }
                press(world);
                assert_eq!(stacks(world, payer), walk.payer, "start is unpaid");
                let target = stage::body_by_id(world, walk.target.as_ref().unwrap()).unwrap();
                assert!(!world.entity(target).contains::<RefurbishedHullMarker>(), "start is unowned");
                let (id, &needed) = walk.fit.first_key_value().unwrap();
                let mut hold = world.get_mut::<ShipInventory>(payer).unwrap();
                let remove = hold.count(id) - needed + 1;
                hold.remove(id, remove);
                7
            }
            7 => {
                assert!(world.get::<RefurbishmentJob>(payer).is_none(), "short materials cancel");
                let mut expected = walk.payer.clone();
                let (id, &needed) = walk.fit.first_key_value().unwrap();
                if needed == 1 { expected.remove(id); } else { expected.insert(id.clone(), needed - 1); }
                assert_eq!(stacks(world, payer), expected, "cancellation does not spend the other ingredients");
                let items = world.resource::<GameItems>().clone();
                world.get_mut::<ShipInventory>(payer).unwrap().add(&items, id, walk.payer[id] - needed + 1);
                info!("PROOF lost materials: cancelled with no debit");
                8
            }
            8 => {
                if walk.frames < 6 { return; }
                press(world);
                world.trigger(DockingReleaseRequest { entity: payer });
                world.resource_mut::<NextState<PauseStates>>().set(PauseStates::Unpaused);
                16
            }
            16 => {
                assert!(world.get::<RefurbishmentJob>(payer).is_none(), "undock cancels");
                assert_eq!(stacks(world, payer), walk.payer);
                assert!(world.get::<DockedShip>(payer).is_none());
                info!("PROOF undock: cancelled without debit");
                let target = stage::body_by_id(world, walk.target.as_ref().unwrap()).unwrap();
                let at = world.get::<Position>(target).unwrap().0;
                stage::park_beside(world, payer, Meters3::from_engine(at), Meters(2000.0));
                17
            }
            17 => {
                if walk.frames < 6 { return; }
                let target = stage::body_by_id(world, walk.target.as_ref().unwrap()).unwrap();
                if world.get::<DockedShip>(payer).is_none() {
                    stage::berth_and_dock(world, payer, target);
                    return;
                }
                open(world, InterfacePaneType::Inventory);
                18
            }
            18 => {
                if walk.frames < 6 { return; }
                press(world);
                world.resource_mut::<NextState<PauseStates>>().set(PauseStates::Unpaused);
                20
            }
            20 => {
                let job = world.get::<RefurbishmentJob>(payer).expect("waiting on progress");
                if job.remaining > job.fit.seconds() - 0.75 { return; }
                world.resource_mut::<NextState<PauseStates>>().set(PauseStates::Paused);
                21
            }
            21 => {
                // A just-entered pause can still carry the previous frame's
                // play delta. Read at the same settled pause as the checkpoint.
                if walk.frames < 3 || *world.resource::<State<PauseStates>>().get() != PauseStates::Paused { return; }
                walk.pending = world.get::<RefurbishmentJob>(payer).cloned();
                walk.payer_before_load = Some(payer);
                world.resource_mut::<WorldSaveSession>().request_leave().expect("request a mid-job save");
                22
            }
            22 => {
                let save = world.resource::<WorldSaveSession>();
                if let WorldSaveStatus::Failed(reason) = save.status() { panic!("mid-job save failed: {reason}"); }
                if !matches!(save.leave_save(), Some(LeaveSaveType::Saved { .. })) { return; }
                drop(world.remove_resource::<WorldSaveSession>());
                let (folder, lock, header, state) = read_checkpoint(world, &walk.path);
                assert_eq!(state.player.controls.refurbishment, walk.pending);
                resume_world(world, folder, lock, &header, state);
                let id = world.resource::<ResumedScenario>().0.scenario_id.clone();
                let scenario = world.resource::<GameScenarios>().get(&id).unwrap().clone();
                world.trigger(LoadScenario(scenario));
                world.resource_mut::<NextState<PauseStates>>().set(PauseStates::Paused);
                23
            }
            23 => {
                if walk.payer_before_load == Some(payer) { return; }
                let Some(job) = world.get::<RefurbishmentJob>(payer) else { return; };
                assert_eq!(Some(job), walk.pending.as_ref(), "load holds the exact unpaid work");
                assert_eq!(stacks(world, payer), walk.payer);
                walk.dock = Some(world.get::<DockedShip>(payer).expect("saved joint restored").connection);
                info!("PROOF Save/Load: same ports, plan and {:.3}s remaining, no payment yet", job.remaining);
                world.resource_mut::<NextState<PauseStates>>().set(PauseStates::Unpaused);
                9
            }
            9 => {
                if world.get::<RefurbishmentJob>(payer).is_some() { return; }
                let target = stage::body_by_id(world, walk.target.as_ref().unwrap()).expect("same claimed hull");
                assert!(world.entity(target).contains::<RefurbishedHullMarker>());
                assert_eq!(world.get::<DockedShip>(payer).map(|ship| ship.connection), walk.dock);
                assert_eq!(stacks(world, target), walk.cargo);
                assert_eq!(world.get::<ShipCredits>(target).unwrap().0, walk.credits);
                assert!(world.get::<TraderMarket>(target).is_none());
                for (id, &count) in &walk.fit {
                    assert_eq!(world.get::<ShipInventory>(payer).unwrap().count(id), walk.payer[id] - count);
                }
                if let Some((id, health)) = &walk.optional {
                    let section = world.get::<Children>(target).unwrap().iter().find(|&part| world.get::<EntityId>(part).is_some_and(|part| &part.0 == id)).expect("optional weapon survived");
                    assert_eq!(world.get::<Health>(section).unwrap().current, *health);
                }
                assert!(world.get::<Children>(target).unwrap().iter().any(|part| world.entity(part).contains::<ControllerSectionMarker>() && !world.entity(part).contains::<SectionInactiveMarker>()));
                let pane = if walk.station {
                    assert!(world.entity(target).contains::<OwnedStationMarker>());
                    assert!(!world.query::<&StationAssignment>().iter(world).any(|job| Some(&job.station) == walk.target.as_ref()));
                    let ledger = world.resource::<StationLedgers>().get(walk.target.as_ref().unwrap()).expect("claim opens owner services");
                    assert!(ledger.workers.is_empty());
                    assert!(stage::kept_port(world, target).is_some(), "the named owner berth was restored");
                    InterfacePaneType::Stations
                } else {
                    assert!(world.entity(target).contains::<OwnedShipMarker>());
                    assert!(world.get::<Children>(target).unwrap().iter().any(|part| world.entity(part).contains::<ThrusterSectionMarker>() && !world.entity(part).contains::<SectionInactiveMarker>()));
                    InterfacePaneType::Ships
                };
                press_refurbishment(world, payer);
                assert!(world.get::<RefurbishmentJob>(payer).is_none(), "cannot start a second payment on the claimed hull");
                info!("PROOF claim: exact single debit, same hull/dock, target cargo/credits and optional damage conserved");
                open(world, pane);
                10
            }
            10 => {
                if walk.frames < 12 { return; }
                shot(world, walk.path.join("owned.png"));
                11
            }
            11 => {
                if !walk.path.join("owned.png").is_file() { return; }
                world.resource_mut::<NextState<PauseStates>>().set(PauseStates::Paused);
                14
            }
            14 => {
                if *world.resource::<State<PauseStates>>().get() != PauseStates::Paused { return; }
                world.resource_mut::<WorldSaveSession>().request_leave().expect("request a post-claim save");
                12
            }
            12 => {
                let save = world.resource::<WorldSaveSession>();
                if let WorldSaveStatus::Failed(reason) = save.status() { panic!("owned checkpoint failed: {reason}"); }
                if !matches!(save.leave_save(), Some(LeaveSaveType::Saved { .. })) { return; }
                drop(world.remove_resource::<WorldSaveSession>());
                let (_, _, _, saved) = read_checkpoint(world, &walk.path);
                assert!(saved.player.controls.refurbishment.is_none());
                let id = walk.target.as_ref().unwrap().to_string();
                if walk.station {
                    let (_, station) = saved.sectors.station(&id).expect("owned station record");
                    assert!(station.owned() && station.ship().refurbished());
                    assert!(station.ship().market().is_none());
                } else {
                    assert!(saved.sectors.ship(&id).expect("owned ship record").1.titled_ship());
                }
                let (_, payer_record) = saved.player.controlled_ship().unwrap();
                for (id, &count) in &walk.fit {
                    assert_eq!(payer_record.inventory().count(id), walk.payer[id] - count);
                }
                info!("PROOF owned checkpoint: permanent title, no pending job, exact debit");
                world.write_message(AppExit::Success);
                13
            }
            _ => return,
        };
        walk.phase = next;
        walk.frames = 0;
    });
}
