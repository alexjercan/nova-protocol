//! Opt-in desktop proof of the real Inventory action, using a seeded world.
//! The runner stays on the main thread for winit. It refuses to open a window
//! without an isolated display, configuration, and muted startup audio.
//!
//! `NOVA_REFURBISHMENT_CASE=job` claims the wreck of a held Salvage job and
//! drives the claimed ship through the Ships pane. `station` claims a staged
//! combat station, freezes and thaws it, then claims a derelict ship and
//! assigns it to the claimed station from the Ships pane.
//!
//! `NOVA_REFURBISHMENT_PRIOR_SAVE` may name a world folder saved by an earlier
//! build. Before the walk the driver checks a copy with the real Load check and
//! logs the refusal, then checks it again with the current catalog digest
//! written into the copy's header, to show which state item the catalog lacks.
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
    nova_interface::{
        inventory::INVENTORY_REFURBISH_BUTTON,
        pane::InterfacePaneType,
        ships::prelude::{SHIPS_ORDER_PREFIX, SHIPS_WORKER_JOB_PREFIX},
    },
    prelude::*,
};
use nova_world::prelude::FrozenSectors;

/// Where a claim stands: the shared dock, quote, cancel, save and finish.
#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
enum Claim {
    #[default]
    Park,
    Stage,
    Dock,
    Chip,
    Menu,
    Press,
    Starve,
    Short,
    Undock,
    Undocked,
    Redock,
    Restart,
    Run,
    Pause,
    Save,
    Load,
    Finish,
}

#[derive(Resource, Default)]
struct Walk {
    phase: u32,
    claim: Claim,
    frames: u32,
    station: bool,
    path: PathBuf,
    /// The hull of the current claim, by stable id.
    target: Option<GeneratedBodyId>,
    /// Shot tag, staged station, mid-work Save/Load and cancel checks.
    tag: &'static str,
    staged_station: bool,
    save_mid: bool,
    cancels: bool,
    /// The station this run claimed first.
    owned_station: Option<GeneratedBodyId>,
    job: Option<Job>,
    fit: BTreeMap<ItemDesignId, u32>,
    seconds: f64,
    payer: BTreeMap<ItemDesignId, u32>,
    cargo: BTreeMap<ItemDesignId, u32>,
    credits: u32,
    optional: Option<(String, f32)>,
    pending: Option<RefurbishmentJob>,
    payer_before_load: Option<Entity>,
    hud_resume_seen: bool,
    hud_fill_shot: bool,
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
    let case =
        std::env::var("NOVA_REFURBISHMENT_CASE").expect("NOVA_REFURBISHMENT_CASE job|station");
    assert!(case == "job" || case == "station", "unknown case {case}");
    let station = case == "station";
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
        "base/scavenger".into(),
    ));
    app.add_plugins(stage::OpenWorldStartPlugin {
        seed: 115,
        role: "base/scavenger".into(),
    });
    app.add_systems(Startup, resolution);
    app.add_systems(
        Update,
        (check_refurbishment_hud, step)
            .chain()
            .after(NovaHudSystems)
            .run_if(in_state(GameStates::Playing)),
    );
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

/// Check a copy of the prior-build world in `prior` against the loaded
/// content, as the Load list does, once as saved and once with the current
/// catalog digest. Both must refuse; neither substitutes an item.
fn check_prior_save(world: &World, walk: &Walk, prior: &std::path::Path) {
    let root = walk.path.join("prior");
    let check = |slug: &str| {
        check_world(
            &root,
            slug,
            world.resource::<LoadedSectionPacks>(),
            world.resource::<GameStartRoles>(),
            world.resource::<GameItems>(),
            &RegisteredScenarios::of(world),
            world.resource::<GameShipDesigns>(),
            world.resource::<GameRecipes>(),
            world.resource::<GameNovaWorld>().item_use_rules(),
            world.resource::<GameEncounters>(),
            world.resource::<GameResearchTree>(),
            world.resource::<GameStyles>(),
            &KnownAsteroidDesigns::from_world(&world.resource::<GameNovaWorld>().0),
        )
    };
    let copy = |slug: &str| {
        let to = root.join(slug);
        std::fs::create_dir_all(&to).unwrap();
        for file in std::fs::read_dir(prior).unwrap() {
            let file = file.unwrap();
            if file.file_name() != "world.lock" {
                std::fs::copy(file.path(), to.join(file.file_name())).unwrap();
            }
        }
        to
    };
    copy("as-saved");
    let refusal = check("as-saved").expect_err("the prior catalog refuses");
    assert!(
        matches!(refusal, WorldRefusal::Catalog { .. }),
        "{refusal:?}"
    );
    info!("PROOF prior save as saved: {refusal:?}");

    let forced = copy("current-digest");
    let header = std::fs::read_to_string(forced.join("world.ron")).unwrap();
    let digest = world.resource::<LoadedSectionPacks>().digest.0;
    let header: String = header
        .lines()
        .map(|line| {
            if line.trim_start().starts_with("catalog:") {
                format!("    catalog: {digest},")
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(forced.join("world.ron"), header).unwrap();
    let refusal = check("current-digest").expect_err("the removed item refuses");
    let WorldRefusal::Unreadable(reason) = &refusal else {
        panic!("{refusal:?}")
    };
    // A prior save names the first state item the catalog lacks: the
    // retired `SalvagedParts`, or any id from before the `base/` namespace.
    // The refusal must name it and the catalog must not hold it.
    let item = reason
        .split("unknown item '")
        .nth(1)
        .and_then(|rest| rest.split('\'').next())
        .unwrap_or_else(|| panic!("the refusal names no unknown item: {reason}"));
    assert!(world
        .resource::<GameItems>()
        .get(&ItemDesignId::from(item))
        .is_none());
    info!("PROOF prior save with the current digest: {reason}");
}

fn read_checkpoint(
    world: &World,
    path: &std::path::Path,
) -> (WorldFolder, WorldLock, WorldSaveHeader, WorldSaveState) {
    let scenarios = RegisteredScenarios::of(world);
    open_world(
        &path.join("saves"),
        "refurbishment-proof",
        world.resource::<LoadedSectionPacks>(),
        world.resource::<GameStartRoles>(),
        world.resource::<GameItems>(),
        &scenarios,
        world.resource::<GameShipDesigns>(),
        world.resource::<GameRecipes>(),
        world.resource::<GameNovaWorld>().item_use_rules(),
        world.resource::<GameEncounters>(),
        world.resource::<GameResearchTree>(),
        world.resource::<GameStyles>(),
        &KnownAsteroidDesigns::from_world(&world.resource::<GameNovaWorld>().0),
    )
    .expect("open the desktop checkpoint")
}

fn named(world: &mut World, name: &str) -> Option<Entity> {
    world
        .query::<(Entity, &Name)>()
        .iter(world)
        .find(|(_, each)| each.as_str() == name)
        .map(|(entity, _)| entity)
}

fn activate(world: &mut World, name: &str) {
    let entity = named(world, name).unwrap_or_else(|| panic!("'{name}' is shown"));
    world.trigger(Activate { entity });
    world.flush();
}

fn set_pause(world: &mut World, state: PauseStates) {
    world.resource_mut::<NextState<PauseStates>>().set(state);
}

fn paused(world: &World) -> bool {
    *world.resource::<State<PauseStates>>().get() == PauseStates::Paused
}

/// Whether the requested leave save landed; panics on a failed write.
fn leave_saved(world: &mut World) -> bool {
    let save = world.resource::<WorldSaveSession>();
    if let WorldSaveStatus::Failed(reason) = save.status() {
        panic!("save failed: {reason}");
    }
    if !matches!(save.leave_save(), Some(LeaveSaveType::Saved { .. })) {
        return false;
    }
    drop(world.remove_resource::<WorldSaveSession>());
    true
}

fn load(world: &mut World, walk: &Walk, check: impl FnOnce(&WorldSaveState)) {
    let (folder, lock, header, state) = read_checkpoint(world, &walk.path);
    check(&state);
    resume_world(world, folder, lock, &header, state);
    let id = world.resource::<ResumedScenario>().0.scenario_id.clone();
    let scenario = world.resource::<GameScenarios>().get(&id).unwrap().clone();
    world.trigger(LoadScenario::strict(scenario));
}

fn target(world: &mut World, walk: &Walk) -> Option<Entity> {
    stage::body_by_id(world, walk.target.as_ref()?)
}

/// One claim of `walk.target`: dock, quote, optional cancel checks, start,
/// optional mid-work Save/Load, finish. True once the claim completed.
fn claim(world: &mut World, walk: &mut Walk, payer: Entity) -> bool {
    let next = match walk.claim {
        Claim::Park => {
            let Some(hull) = target(world, walk) else {
                return false;
            };
            let at = world.get::<Position>(hull).unwrap().0;
            stage::park_beside(world, payer, Meters3::from_engine(at), Meters(2000.0));
            Claim::Stage
        }
        Claim::Stage => {
            if walk.frames < 6 || !stage::window_settled(world) {
                return false;
            }
            let hull = target(world, walk).expect("target streamed back");
            // Stage a combat station without committing an attack or a defeat reward.
            if walk.staged_station && !world.entity(hull).contains::<DerelictShipMarker>() {
                world.entity_mut(hull).insert((
                    DefeatedMarker,
                    NeutralizedMarker,
                    SalvageReleasedMarker,
                ));
                world.flush();
            }
            // A missing controller exercises the normal section rebuild,
            // not a free restore from a fresh factory loadout.
            let children: Vec<_> = world.get::<Children>(hull).unwrap().iter().collect();
            let kept_berth = walk
                .staged_station
                .then(|| stage::kept_port(world, hull))
                .flatten();
            let mut removed = 0;
            walk.optional = None;
            for part in children {
                if world.entity(part).contains::<ControllerSectionMarker>() {
                    world.despawn(part);
                    removed += 1;
                } else if Some(part) == kept_berth {
                    world.despawn(part);
                } else if walk.optional.is_none()
                    && world.entity(part).contains::<TurretSectionMarker>()
                {
                    let id = world.get::<EntityId>(part).unwrap().0.clone();
                    let mut health = world.get_mut::<Health>(part).unwrap();
                    health.current *= 0.75;
                    walk.optional = Some((id, health.current));
                }
            }
            assert!(removed > 0);
            info!(
                "PROOF {} fixture: missing {removed} controllers, removed kept berth {} on '{}'",
                walk.tag,
                kept_berth.is_some(),
                walk.target.as_ref().unwrap()
            );
            Claim::Dock
        }
        Claim::Dock => {
            let hull = target(world, walk).unwrap();
            if world.get::<DockedShip>(payer).is_none() {
                stage::berth_and_dock(world, payer, hull);
                return false;
            }
            let Some(quote) = refurbishment_quote(world, payer) else {
                assert!(walk.frames < 120, "a docked fixture gets no quote");
                return false;
            };
            assert!(!quote.fleet_full);
            let items = world.resource::<GameItems>().clone();
            let materials_cr = quote
                .fit
                .parts
                .iter()
                .map(|(id, count)| items.design(id).traded_price().buy_cr(*count))
                .sum::<u64>();
            let recipes = world.resource::<GameRecipes>();
            let design_cr = world
                .get::<ShipDesignSections>(hull)
                .unwrap()
                .0
                .iter()
                .map(|s| {
                    let recipe = recipes
                        .section_recipe(&s.config.base.id)
                        .unwrap_or_else(|| panic!("no recipe for '{}'", s.config.base.id));
                    section_parts_value_cr(&recipe.inputs, &items)
                })
                .sum::<u64>();
            assert_eq!(
                quote.seconds,
                REFURBISHMENT_SECONDS_PER_UNIT * f64::from(quote.fit.units())
            );
            if !walk.station || walk.tag == "assign" {
                assert!(
                    quote.fit.units()
                        >= world
                            .resource::<GameNovaWorld>()
                            .world()
                            .refurbishment
                            .as_ref()
                            .expect("base declares consts refurbishment")
                            .ship_min_units,
                    "a ship pays the minimum"
                );
            }
            info!(
                "PROOF {} quote: {} units, {} s work, {materials_cr} cr of material at reference ask / {design_cr} cr full authored build, {:?}",
                walk.tag,
                quote.fit.units(),
                quote.seconds,
                quote.fit.parts
            );
            let mut hold = world.get_mut::<ShipInventory>(payer).unwrap();
            for (id, count) in &quote.fit.parts {
                let missing = count.saturating_sub(hold.count(id));
                if missing > 0 {
                    hold.add(&items, id, missing);
                }
            }
            walk.seconds = quote.seconds;
            walk.fit = quote.fit.parts;
            walk.payer = stacks(world, payer);
            walk.cargo = stacks(world, hull);
            walk.credits = world.get::<ShipCredits>(hull).unwrap().0;
            Claim::Chip
        }
        Claim::Chip => {
            if walk.job.is_some() {
                if walk.frames < 40 {
                    return false;
                }
                let hull = target(world, walk).unwrap();
                let tag = world
                    .get::<ObjectiveMarkerTarget>(hull)
                    .map(|tag| tag.label.clone());
                info!("PROOF job chip before claim: {tag:?}");
                assert!(
                    tag.is_some_and(|tag| tag.ends_with("Recover")),
                    "the unowned job wreck wears its chip"
                );
                shot(world, walk.path.join("chip-before.png"));
            }
            open(world, InterfacePaneType::Inventory);
            Claim::Menu
        }
        Claim::Menu => {
            if walk.job.is_some() && !walk.path.join("chip-before.png").is_file() {
                return false;
            }
            if walk.frames < 20 {
                return false;
            }
            if std::env::var_os("NOVA_REFURBISHMENT_NARROW").is_some() && walk.frames == 20 {
                if let Some(entity) = named(world, "InventoryList-Target") {
                    world.trigger(Activate { entity });
                }
                return false;
            }
            if walk.frames < 30 {
                return false;
            }
            shot(world, walk.path.join(format!("{}-menu.png", walk.tag)));
            Claim::Press
        }
        Claim::Press => {
            if !walk.path.join(format!("{}-menu.png", walk.tag)).is_file() {
                return false;
            }
            press(world);
            assert_eq!(stacks(world, payer), walk.payer, "start is unpaid");
            let job = world
                .get::<RefurbishmentJob>(payer)
                .expect("work starts")
                .clone();
            assert_eq!(
                job.remaining, walk.seconds,
                "the quote and the started work agree"
            );
            let hull = target(world, walk).unwrap();
            assert!(
                !world.entity(hull).contains::<RefurbishedHullMarker>(),
                "start is unowned"
            );
            if !walk.cancels {
                set_pause(world, PauseStates::Unpaused);
                walk.claim = Claim::Run;
                walk.frames = 0;
                return false;
            }
            Claim::Starve
        }
        Claim::Starve => {
            let (id, &needed) = walk.fit.first_key_value().unwrap();
            let mut hold = world.get_mut::<ShipInventory>(payer).unwrap();
            let remove = hold.count(id) - needed + 1;
            hold.remove(id, remove);
            Claim::Short
        }
        Claim::Short => {
            assert!(
                world.get::<RefurbishmentJob>(payer).is_none(),
                "short materials cancel"
            );
            let mut expected = walk.payer.clone();
            let (id, &needed) = walk.fit.first_key_value().unwrap();
            if needed == 1 {
                expected.remove(id);
            } else {
                expected.insert(id.clone(), needed - 1);
            }
            assert_eq!(
                stacks(world, payer),
                expected,
                "cancellation does not spend the other ingredients"
            );
            let items = world.resource::<GameItems>().clone();
            world.get_mut::<ShipInventory>(payer).unwrap().add(
                &items,
                id,
                walk.payer[id] - needed + 1,
            );
            info!("PROOF lost materials: cancelled with no debit");
            Claim::Undock
        }
        Claim::Undock => {
            if walk.frames < 6 {
                return false;
            }
            press(world);
            world.trigger(DockingReleaseRequest { entity: payer });
            set_pause(world, PauseStates::Unpaused);
            Claim::Undocked
        }
        Claim::Undocked => {
            assert!(
                world.get::<RefurbishmentJob>(payer).is_none(),
                "undock cancels"
            );
            assert_eq!(stacks(world, payer), walk.payer);
            assert!(world.get::<DockedShip>(payer).is_none());
            info!("PROOF undock: cancelled without debit");
            let hull = target(world, walk).unwrap();
            let at = world.get::<Position>(hull).unwrap().0;
            stage::park_beside(world, payer, Meters3::from_engine(at), Meters(2000.0));
            Claim::Redock
        }
        Claim::Redock => {
            if walk.frames < 6 {
                return false;
            }
            let hull = target(world, walk).unwrap();
            if world.get::<DockedShip>(payer).is_none() {
                stage::berth_and_dock(world, payer, hull);
                return false;
            }
            open(world, InterfacePaneType::Inventory);
            Claim::Restart
        }
        Claim::Restart => {
            if walk.frames < 6 {
                return false;
            }
            press(world);
            set_pause(world, PauseStates::Unpaused);
            Claim::Run
        }
        Claim::Run => {
            let Some(job) = world.get::<RefurbishmentJob>(payer) else {
                panic!("work stopped before {} s", walk.seconds);
            };
            if job.remaining > walk.seconds - 0.75 {
                return false;
            }
            if !walk.save_mid {
                walk.claim = Claim::Finish;
                walk.frames = 0;
                return false;
            }
            set_pause(world, PauseStates::Paused);
            Claim::Pause
        }
        Claim::Pause => {
            // A just-entered pause can still carry the previous frame's
            // play delta. Read at the same settled pause as the checkpoint.
            if walk.frames < 3 || !paused(world) {
                return false;
            }
            walk.pending = world.get::<RefurbishmentJob>(payer).cloned();
            walk.payer_before_load = Some(payer);
            world
                .resource_mut::<WorldSaveSession>()
                .request_leave()
                .expect("request a mid-work save");
            Claim::Save
        }
        Claim::Save => {
            if !leave_saved(world) {
                return false;
            }
            let pending = walk.pending.clone();
            load(world, walk, |state| {
                assert_eq!(state.player.controls.refurbishment, pending)
            });
            set_pause(world, PauseStates::Paused);
            Claim::Load
        }
        Claim::Load => {
            if walk.payer_before_load == Some(payer) {
                return false;
            }
            let Some(job) = world.get::<RefurbishmentJob>(payer) else {
                return false;
            };
            assert_eq!(
                Some(job),
                walk.pending.as_ref(),
                "load holds the exact unpaid work"
            );
            assert!(job.remaining < job.total && job.total == walk.seconds);
            assert_eq!(stacks(world, payer), walk.payer);
            info!(
                "PROOF {} Save/Load: same ports, plan and {:.3}s of {} s remaining, no payment yet",
                walk.tag, job.remaining, walk.seconds
            );
            set_pause(world, PauseStates::Unpaused);
            Claim::Finish
        }
        Claim::Finish => {
            if let Some(job) = world.get::<RefurbishmentJob>(payer) {
                assert!(job.remaining <= walk.seconds);
                return false;
            }
            let hull = target(world, walk).expect("same claimed hull");
            assert!(
                world.entity(hull).contains::<RefurbishedHullMarker>(),
                "work finished with a claim"
            );
            assert_eq!(stacks(world, hull), walk.cargo);
            assert_eq!(world.get::<ShipCredits>(hull).unwrap().0, walk.credits);
            assert!(world.get::<TraderMarket>(hull).is_none());
            assert!(
                world.get::<HullIdentity>(hull).is_none(),
                "no faction identity"
            );
            for (id, &count) in &walk.fit {
                assert_eq!(
                    world.get::<ShipInventory>(payer).unwrap().count(id),
                    walk.payer[id] - count
                );
            }
            if let Some((id, health)) = &walk.optional {
                let section = world
                    .get::<Children>(hull)
                    .unwrap()
                    .iter()
                    .find(|&part| {
                        world
                            .get::<EntityId>(part)
                            .is_some_and(|part| &part.0 == id)
                    })
                    .expect("optional weapon survived");
                assert_eq!(world.get::<Health>(section).unwrap().current, *health);
            }
            assert!(world.get::<Children>(hull).unwrap().iter().any(|part| {
                world.entity(part).contains::<ControllerSectionMarker>()
                    && !world.entity(part).contains::<SectionInactiveMarker>()
            }));
            press_refurbishment(world, payer);
            assert!(
                world.get::<RefurbishmentJob>(payer).is_none(),
                "cannot start a second payment on the claimed hull"
            );
            info!(
                "PROOF {} claim: exact single debit, same hull id, target cargo/credits and optional damage conserved",
                walk.tag
            );
            walk.claim = Claim::Park;
            walk.frames = 0;
            return true;
        }
    };
    walk.claim = next;
    walk.frames = 0;
    false
}

/// The checks every claimed ship passes: the player's own fleet ship.
fn assert_fleet_ship(world: &mut World, ship: Entity, payer: Entity) {
    let hull = world.entity(ship);
    assert!(
        hull.contains::<OwnedShipMarker>() && hull.contains::<PlayerFleetMarker>(),
        "an owned fleet ship"
    );
    assert!(!hull.contains::<HireContract>(), "no hire, fee or contract");
    assert_eq!(
        hull.get::<AIFollow>().map(|follow| follow.leader),
        Some(payer),
        "follows the player"
    );
    assert!(hull.get::<ChildOf>().is_none(), "no sector body");
    assert_eq!(hull.get::<Allegiance>(), Some(&Allegiance::Player));
    assert_eq!(hull.get::<Name>().map(Name::as_str), Some(OWNED_SHIP_NAME));
}

fn check_refurbishment_hud(world: &mut World) {
    world.resource_scope(|world, mut walk: Mut<Walk>| {
        if walk.phase != 20 {
            return;
        }
        let Some(payer) = stage::the_player(world) else {
            return;
        };
        let sample = world
            .query::<(&SpeedChipState, &ChildOf)>()
            .iter(world)
            .find(|(_, parent)| {
                world
                    .get::<FlightStatusHudTargetEntity>(parent.parent())
                    .is_some_and(|target| **target == payer)
            })
            .map(|(state, _)| state.job);
        let Some(active) = world.get::<RefurbishmentJob>(payer) else {
            if matches!(walk.claim, Claim::Short | Claim::Finish) {
                assert_eq!(sample, Some(None), "the payer's ring clears when work ends");
                if walk.claim == Claim::Finish {
                    assert!(walk.hud_resume_seen && walk.hud_fill_shot);
                }
                info!("PROOF Refurbish HUD clear: {:?}", walk.claim);
            }
            return;
        };
        let icon = sample.flatten().expect("active payer's speed chip job");
        let expected = (1.0 - active.remaining / walk.seconds) as f32;
        assert_eq!(icon.kind, ShipJobType::Refurbish);
        assert_eq!(icon.tone, ShipJobToneType::Plain);
        assert_eq!(icon.ring, expected);
        if walk.claim == Claim::Starve {
            assert_eq!(icon.ring, 0.0, "fresh paused work has an empty ring");
            info!("PROOF Refurbish HUD start: fill={:.3}", icon.ring);
        }
        if walk.claim == Claim::Load && walk.payer_before_load != Some(payer) {
            let saved = walk.pending.as_ref().expect("saved work");
            assert_eq!(active.remaining, saved.remaining);
            assert!(icon.ring > 0.0);
            walk.hud_resume_seen = true;
            info!(
                "PROOF Refurbish HUD first Load sample: fill={:.3}",
                icon.ring
            );
        }
        if walk.claim == Claim::Finish && icon.ring >= 0.45 && !walk.hud_fill_shot {
            shot(world, walk.path.join("job-refurbish-ring.png"));
            walk.hud_fill_shot = true;
            info!("PROOF Refurbish HUD captured: fill={:.3}", icon.ring);
        }
    });
}

fn step(world: &mut World) {
    world.resource_scope(|world, mut walk: Mut<Walk>| {
        let Some(payer) = stage::the_player(world) else { return; };
        let phase = walk.phase;
        walk.frames += 1;
        assert!(walk.frames < 20_000, "proof stalled in stage {phase} {:?}", walk.claim);
        let next = match phase {
            0 => {
                if !stage::window_settled(world) || world.get::<DockedShip>(payer).is_none() { return; }
                if let Ok(prior) = std::env::var("NOVA_REFURBISHMENT_PRIOR_SAVE") {
                    check_prior_save(world, &walk, std::path::Path::new(&prior));
                }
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
                if walk.station {
                    let mut candidates: Vec<_> = world.query::<(Entity, &GeneratedBodyId, &Position, Has<StationMarker>, Has<DerelictShipMarker>, Has<OwnedStationMarker>)>()
                        .iter(world).filter(|(_, _, _, station, dead, owned)| *station && !owned && !dead)
                        .map(|(entity, id, pos, ..)| (entity, id.clone(), pos.0)).collect();
                    candidates.sort_by(|a, b| a.2.length_squared().total_cmp(&b.2.length_squared()));
                    let (_, id, _) = candidates.into_iter().find(|(entity, ..)| !stage::free_ports(world, *entity).is_empty()).expect("seed 115 fixture station");
                    walk.target = Some(id);
                    walk.tag = "station";
                    walk.staged_station = true;
                    walk.save_mid = true;
                    10
                } else {
                    // Accept a Salvage posting as the Jobs pane does. Its
                    // wreck is a field derelict or one the accept spawns.
                    let stations: Vec<GeneratedBodyId> = world.query_filtered::<&GeneratedBodyId, With<StationMarker>>().iter(world).cloned().collect();
                    let postings = world.resource::<JobPostings>();
                    let job = stations.iter().filter_map(|station| postings.board(station)).flatten()
                        .map(|slot| slot.offer.clone())
                        .find(|job| matches!(job.kind, JobType::Salvage { .. }))
                        .expect("a live board posts a Salvage job");
                    world.resource_mut::<Jobs>().accept(job.clone());
                    world.trigger(JobAccepted { job: job.clone() });
                    world.flush();
                    info!("PROOF job accepted: {} '{}'", job.id, job.title(world.resource::<GameItems>()));
                    walk.target = job.located_body().cloned();
                    walk.job = Some(job);
                    walk.tag = "job";
                    walk.save_mid = true;
                    walk.cancels = true;
                    20
                }
            }
            // Station: claim, owner view, freeze and thaw, then a ship to assign.
            10 => {
                if !claim(world, &mut walk, payer) { return; }
                let station = target(world, &walk).unwrap();
                let id = walk.target.clone().unwrap();
                assert!(world.entity(station).contains::<OwnedStationMarker>());
                assert_eq!(world.get::<Name>(station).map(Name::as_str), Some(OWNED_STATION_NAME));
                assert_eq!(world.get::<Allegiance>(station), Some(&Allegiance::Player));
                assert!(!world.query::<&StationAssignment>().iter(world).any(|job| job.station == id));
                let ledger = world.resource::<StationLedgers>().get(&id).expect("claim opens owner services");
                assert!(ledger.workers.is_empty());
                assert!(stage::kept_port(world, station).is_some(), "the named owner berth was restored");
                let owned = world.query_filtered::<(), With<OwnedStationMarker>>().iter(world).count();
                info!("PROOF station owner: '{id}' named {OWNED_STATION_NAME}, ledger open with no workers, {owned} owned station(s) for progression");
                walk.owned_station = Some(id);
                open(world, InterfacePaneType::Stations);
                11
            }
            11 => {
                if walk.frames < 20 { return; }
                shot(world, walk.path.join("station-owned.png"));
                12
            }
            12 => {
                if !walk.path.join("station-owned.png").is_file() { return; }
                set_pause(world, PauseStates::Unpaused);
                world.trigger(DockingReleaseRequest { entity: payer });
                13
            }
            13 => {
                if world.get::<DockedShip>(payer).is_some() { return; }
                let edge = stage::sector_edge(world).unwrap();
                stage::jump_to(world, payer, Meters3::new(edge.0 * 6.0, 0.0, 0.0));
                14
            }
            14 => {
                if !stage::window_settled(world) { return; }
                let id = walk.owned_station.clone().unwrap();
                if stage::body_by_id(world, &id).is_some() { return; }
                let frozen = world.resource::<FrozenSectors>();
                let (body, station) = frozen.station(&id.to_string()).expect("the owned station froze with its cell");
                assert!(station.owned() && station.ship().refurbished() && station.ship().market().is_none());
                assert_eq!(body.name(), Some(OWNED_STATION_NAME));
                info!("PROOF freeze: '{id}' frozen owned and refurbished, named {:?}", body.name());
                stage::jump_to(world, payer, Meters3::ZERO);
                15
            }
            15 => {
                if !stage::window_settled(world) { return; }
                let id = walk.owned_station.clone().unwrap();
                let Some(station) = stage::body_by_id(world, &id) else { return; };
                if walk.frames < 30 { return; }
                assert!(world.entity(station).contains::<OwnedStationMarker>());
                assert_eq!(world.get::<Name>(station).map(Name::as_str), Some(OWNED_STATION_NAME));
                assert!(world.resource::<StationLedgers>().get(&id).is_some());
                info!("PROOF thaw: '{id}' owned with its ledger");
                let mut candidates: Vec<_> = world.query_filtered::<(Entity, &GeneratedBodyId, &Position), (With<DerelictShipMarker>, Without<StationMarker>)>()
                    .iter(world).map(|(entity, id, pos)| (entity, id.clone(), pos.0)).collect();
                candidates.sort_by(|a, b| a.2.length_squared().total_cmp(&b.2.length_squared()));
                let (_, ship, _) = candidates.into_iter().find(|(entity, ..)| !stage::free_ports(world, *entity).is_empty()).expect("seed 115 derelict ship");
                walk.target = Some(ship);
                walk.tag = "assign";
                walk.staged_station = false;
                walk.save_mid = false;
                16
            }
            16 => {
                if !claim(world, &mut walk, payer) { return; }
                let ship = target(world, &walk).unwrap();
                assert_fleet_ship(world, ship, payer);
                open(world, InterfacePaneType::Ships);
                17
            }
            17 => {
                if walk.frames < 10 { return; }
                activate(world, &format!("ShipsRow-{OWNED_SHIP_NAME}"));
                18
            }
            18 => {
                if walk.frames < 10 { return; }
                activate(world, &format!("{SHIPS_WORKER_JOB_PREFIX}Idle"));
                19
            }
            19 => {
                let ship = target(world, &walk).unwrap();
                let Some(assignment) = world.get::<StationAssignment>(ship) else {
                    assert!(walk.frames < 120, "Assign took no effect");
                    return;
                };
                assert_eq!(Some(&assignment.station), walk.owned_station.as_ref());
                assert!(world.entity(ship).contains::<RefurbishedHullMarker>());
                assert!(!world.entity(ship).contains::<PlayerFleetMarker>());
                let ledger = world.resource::<StationLedgers>().get(walk.owned_station.as_ref().unwrap()).unwrap();
                assert!(ledger.workers.contains_key(walk.target.as_ref().unwrap()), "the station books the claimed ship");
                if walk.frames < 20 { return; }
                info!("PROOF Assign: '{}' homed at the claimed station '{}'", walk.target.as_ref().unwrap(), walk.owned_station.as_ref().unwrap());
                shot(world, walk.path.join("assign-ships.png"));
                40
            }
            // Job wreck: claim, chip gone, the job unchanged, Ships Follow and Hold.
            20 => {
                if !claim(world, &mut walk, payer) { return; }
                let ship = target(world, &walk).unwrap();
                assert_fleet_ship(world, ship, payer);
                let job = walk.job.clone().unwrap();
                let jobs = world.resource::<Jobs>();
                assert_eq!(jobs.job(&job.id), Some(&job), "the held job is unchanged");
                assert!(!jobs.is_done(&job.id) && !jobs.is_completed(&job.id), "claiming completes nothing");
                let hold = world.get::<ShipInventory>(payer);
                assert!(!jobs.is_ready(&job, hold), "no automatic reward");
                assert!(jobs.marked_body(&job, hold).is_none(), "no surface marks the owned hull");
                info!("PROOF job kept: {} '{}' held, not done, reward {} cr; no surface marks the owned hull", job.id, job.title(world.resource::<GameItems>()), job.reward.total_cr());
                21
            }
            21 => {
                if walk.frames < 40 { return; }
                let ship = target(world, &walk).unwrap();
                assert!(!world.entity(ship).contains::<ObjectiveMarkerTarget>(), "the owned hull's job chip is gone");
                info!("PROOF chip after claim: none");
                shot(world, walk.path.join("chip-after.png"));
                open(world, InterfacePaneType::Ships);
                22
            }
            22 => {
                if walk.frames < 10 || !walk.path.join("chip-after.png").is_file() { return; }
                activate(world, &format!("ShipsRow-{OWNED_SHIP_NAME}"));
                23
            }
            23 => {
                if walk.frames < 10 { return; }
                shot(world, walk.path.join("ships-follow.png"));
                24
            }
            24 => {
                if !walk.path.join("ships-follow.png").is_file() { return; }
                activate(world, &format!("{SHIPS_ORDER_PREFIX}Hold"));
                25
            }
            25 => {
                let ship = target(world, &walk).unwrap();
                let held = world.get::<ShipHelmOrder>(ship).is_some_and(|order| order.key == FLEET_HOLD_KEY);
                if !held { assert!(walk.frames < 120, "Hold took no effect"); return; }
                if walk.frames < 20 { return; }
                info!("PROOF Hold: the claimed ship holds under '{FLEET_HOLD_KEY}'");
                shot(world, walk.path.join("ships-hold.png"));
                26
            }
            26 => {
                if !walk.path.join("ships-hold.png").is_file() { return; }
                activate(world, &format!("{SHIPS_ORDER_PREFIX}Follow"));
                27
            }
            27 => {
                let ship = target(world, &walk).unwrap();
                if world.get::<ShipHelmOrder>(ship).is_some_and(|order| order.key == FLEET_HOLD_KEY) {
                    assert!(walk.frames < 120, "Follow took no effect");
                    return;
                }
                assert!(world.entity(ship).contains::<PlayerFleetMarker>());
                info!("PROOF Follow: the hold came off; the ship follows in the fleet");
                40
            }
            // Leave save, then reopen it.
            40 => {
                set_pause(world, PauseStates::Paused);
                41
            }
            41 => {
                if !paused(world) { return; }
                world.resource_mut::<WorldSaveSession>().request_leave().expect("request a post-claim save");
                42
            }
            42 => {
                if !leave_saved(world) { return; }
                let walked = &*walk;
                load(world, walked, |saved| {
                assert!(saved.player.controls.refurbishment.is_none());
                let id = walk.target.as_ref().unwrap().to_string();
                if walk.station {
                    let station = walk.owned_station.as_ref().unwrap().to_string();
                    let (body, record) = saved.sectors.station(&station).expect("owned station record");
                    assert!(record.owned() && record.ship().refurbished() && record.ship().market().is_none());
                    assert_eq!(body.name(), Some(OWNED_STATION_NAME));
                    let (_, worker) = saved.sectors.ship(&id).expect("the assigned ship is a body of the station's cell");
                    assert!(worker.refurbished());
                    assert_eq!(worker.assignment().map(|job| job.station.to_string()), Some(station));
                } else {
                    let escort = saved.player.fleet.iter().find(|escort| escort.id.0 == id).expect("the fleet record keeps the claimed ship");
                    assert!(escort.contract.is_none() && escort.ship.refurbished());
                    assert_eq!(escort.name, OWNED_SHIP_NAME);
                    let job = walk.job.as_ref().unwrap();
                    assert_eq!(saved.jobs.job(&job.id), Some(job));
                    assert!(saved.jobs.is_claimed(walk.target.as_ref().unwrap()));
                }
                info!("PROOF checkpoint: permanent title, no pending work");
                });
                43
            }
            43 => {
                let Some(hull) = target(world, &walk) else { return; };
                if walk.frames < 60 { return; }
                if walk.station {
                    assert!(world.get::<StationAssignment>(hull).is_some_and(|job| Some(&job.station) == walk.owned_station.as_ref()));
                } else {
                    assert_fleet_ship(world, hull, payer);
                    assert!(world.resource::<Jobs>().job(&walk.job.as_ref().unwrap().id).is_some());
                }
                info!("PROOF reopened checkpoint: the claimed hull is still the player's");
                world.write_message(AppExit::Success);
                44
            }
            _ => return,
        };
        walk.phase = next;
        walk.frames = 0;
    });
}
